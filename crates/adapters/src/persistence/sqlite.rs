//! SQLite implementation of the transaction repository.
//!
//! One table holds every transaction, keyed by the domain fingerprint, so
//! `INSERT OR IGNORE` makes re-importing an overlapping statement idempotent.
//! Timestamps are stored in the canonical `YYYY-MM-DD HH:MM:SS` form, which
//! sorts and ranges correctly as text and lets `substr` group by month.

use parking_lot::ReentrantMutex;
use std::path::Path;

use bms_app::{
    BackupRepository, BudgetRepository, CategoryGroupRepository, CategoryRuleRepository,
    CategoryUsage, CategoryVocabularyRepository, ExchangeRateRepository, RepositoryError,
    RuleMatch, RuleMatches, SaveOutcome, SettingsRepository, SummaryDimension, SummaryQuery,
    SummaryRow, TransactionQuery, TransactionRepository,
};
use bms_domain::{
    Budget, Category, CategoryAlias, CategoryGroup, CategoryRule, Condition, Currency,
    ExchangeRate, Facts, Fingerprint, Mcc, Money, Month, RateTable, Source, Transaction,
    TransactionKind, datetime, label_key, rate,
};
use rusqlite::functions::FunctionFlags;
use rusqlite::types::Value;
use rusqlite::{Connection, OptionalExtension, Row, params, params_from_iter};
use time::Date;

const SCHEMA_VERSION: i64 = 2;

const PRAGMAS: &str = "\
PRAGMA journal_mode = WAL;
PRAGMA synchronous = NORMAL;
PRAGMA foreign_keys = ON;
PRAGMA busy_timeout = 5000;";

const SCHEMA: &str = "\
CREATE TABLE transactions (
    id                    INTEGER PRIMARY KEY,
    fingerprint           TEXT    NOT NULL UNIQUE,
    source                TEXT    NOT NULL,
    account               TEXT,
    card                  TEXT,
    occurred_at           TEXT    NOT NULL,
    booked_at             TEXT,
    amount_minor          INTEGER NOT NULL,
    currency              TEXT    NOT NULL,
    original_amount_minor INTEGER,
    original_currency     TEXT,
    description           TEXT    NOT NULL,
    category              TEXT,
    mcc                   INTEGER,
    city                  TEXT,
    include_in_analytics  INTEGER NOT NULL CHECK (include_in_analytics IN (0, 1)),
    imported_at           TEXT    NOT NULL,
    operation_type        TEXT,
    pinned                INTEGER NOT NULL DEFAULT 0,
    manual                INTEGER NOT NULL DEFAULT 0
) STRICT;
CREATE INDEX idx_transactions_occurred_at ON transactions (occurred_at);
CREATE INDEX idx_transactions_source ON transactions (source);
CREATE INDEX idx_transactions_category ON transactions (category);
CREATE TABLE category_rules (
    description_key TEXT    NOT NULL PRIMARY KEY,
    description     TEXT    NOT NULL,
    category        TEXT    NOT NULL,
    updated_at      TEXT    NOT NULL
) STRICT;
CREATE TABLE categories (
    name_key   TEXT NOT NULL PRIMARY KEY,
    name       TEXT NOT NULL,
    created_at TEXT NOT NULL
) STRICT;
CREATE TABLE category_aliases (
    label_key  TEXT NOT NULL PRIMARY KEY,
    label      TEXT NOT NULL,
    name_key   TEXT NOT NULL REFERENCES categories (name_key) ON DELETE CASCADE,
    decided_at TEXT NOT NULL
) STRICT;
CREATE INDEX idx_category_aliases_name ON category_aliases (name_key);
CREATE TABLE settings (
    key        TEXT PRIMARY KEY,
    value      TEXT NOT NULL,
    updated_at TEXT NOT NULL
);
CREATE TABLE exchange_rates (
    on_day     TEXT NOT NULL,
    base       TEXT NOT NULL,
    quote      TEXT NOT NULL,
    units      REAL NOT NULL,
    read_at    TEXT NOT NULL,
    PRIMARY KEY (on_day, base, quote)
);
CREATE INDEX exchange_rates_pair ON exchange_rates (base, quote, on_day);
CREATE TABLE budgets (
    month        TEXT NOT NULL,
    group_key    TEXT NOT NULL,
    group_name   TEXT NOT NULL,
    amount_minor INTEGER NOT NULL,
    currency     TEXT NOT NULL,
    updated_at   TEXT NOT NULL,
    PRIMARY KEY (month, group_key)
);
CREATE TABLE category_groups (
    category_key TEXT PRIMARY KEY,
    category     TEXT NOT NULL,
    group_key    TEXT NOT NULL,
    group_name   TEXT NOT NULL,
    updated_at   TEXT NOT NULL
);
CREATE INDEX category_groups_group ON category_groups (group_key);
CREATE TABLE monthly_income (
    month        TEXT PRIMARY KEY,
    amount_minor INTEGER NOT NULL,
    currency     TEXT NOT NULL,
    updated_at   TEXT NOT NULL
);";

const INSERT: &str = "\
INSERT OR IGNORE INTO transactions (
    fingerprint, source, account, card, occurred_at, booked_at, amount_minor, currency,
    original_amount_minor, original_currency, description, operation_type, category, mcc, city,
    include_in_analytics, pinned, manual, imported_at
) VALUES (
    ?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?18,
    datetime('now')
)";

macro_rules! transaction_columns {
    () => {
        "source, account, card, occurred_at, booked_at, amount_minor, currency,
       original_amount_minor, original_currency, description, category, mcc, city,
       include_in_analytics, operation_type, pinned, manual"
    };
}

const SELECT: &str = concat!("SELECT ", transaction_columns!(), "\nFROM transactions");

const UNCATEGORISED: &str = "(uncategorised)";

const UNGROUPED: &str = "(no group)";

const LABEL_KEY: &str = "rust_label_key";

const CONDITION: &str = "rust_condition";

const SELECT_CATEGORY_USAGE: &str = "\
SELECT category, COUNT(*) FROM transactions
WHERE category IS NOT NULL
GROUP BY category
ORDER BY COUNT(*) DESC, category";

const RELABEL: &str = "\
UPDATE transactions SET category = ?1
WHERE rust_label_key(category) = ?2 AND category <> ?1";

const SELECT_VOCABULARY: &str = "SELECT name FROM categories ORDER BY name";

const SELECT_ALIASES: &str = "\
SELECT aliases.label, categories.name
FROM category_aliases AS aliases
JOIN categories ON categories.name_key = aliases.name_key
ORDER BY aliases.label";

const UPSERT_CATEGORY: &str = "\
INSERT INTO categories (name_key, name, created_at) VALUES (?1, ?2, datetime('now'))
ON CONFLICT (name_key) DO NOTHING";

const UPSERT_CATEGORY_NAME: &str = "\
INSERT INTO categories (name_key, name, created_at) VALUES (?1, ?2, datetime('now'))
ON CONFLICT (name_key) DO UPDATE SET name = ?2";

const MOVE_ALIASES: &str = "UPDATE category_aliases SET name_key = ?1 WHERE name_key = ?2";

const DELETE_CATEGORY: &str = "DELETE FROM categories WHERE name_key = ?1";

const DELETE_ALIAS: &str = "DELETE FROM category_aliases WHERE label_key = ?1";

const INSERT_IDENTITY_ALIAS: &str = "\
INSERT OR IGNORE INTO category_aliases (label_key, label, name_key, decided_at)
VALUES (?1, ?2, ?1, datetime('now'))";

const UPSERT_ALIAS: &str = "\
INSERT INTO category_aliases (label_key, label, name_key, decided_at)
VALUES (?1, ?2, ?3, datetime('now'))
ON CONFLICT (label_key) DO UPDATE
SET label = ?2, name_key = ?3, decided_at = datetime('now')";

const BACKUP: &str = "VACUUM INTO ?1";

const SELECT_BUDGETS: &str = "\
SELECT group_name, amount_minor, currency FROM budgets
WHERE month = ?1 ORDER BY group_name";

const UPSERT_BUDGET: &str = "\
INSERT INTO budgets (month, group_key, group_name, amount_minor, currency, updated_at)
VALUES (?1, ?2, ?3, ?4, ?5, datetime('now'))
ON CONFLICT (month, group_key) DO UPDATE SET
    group_name = excluded.group_name,
    amount_minor = excluded.amount_minor,
    currency = excluded.currency,
    updated_at = excluded.updated_at";

const DELETE_BUDGET: &str = "DELETE FROM budgets WHERE month = ?1 AND group_key = ?2";

const SELECT_BUDGETS_OF: &str = "\
SELECT month, group_name, amount_minor, currency FROM budgets
WHERE group_key = ?1 ORDER BY month";

const SELECT_INCOME: &str = "\
SELECT amount_minor, currency FROM monthly_income WHERE month = ?1";

const UPSERT_INCOME: &str = "\
INSERT INTO monthly_income (month, amount_minor, currency, updated_at)
VALUES (?1, ?2, ?3, datetime('now'))
ON CONFLICT (month) DO UPDATE SET
    amount_minor = excluded.amount_minor,
    currency = excluded.currency,
    updated_at = excluded.updated_at";

const DELETE_INCOME: &str = "DELETE FROM monthly_income WHERE month = ?1";

const SELECT_GROUPS: &str = "\
SELECT group_name, category FROM category_groups ORDER BY group_name, category";

const UPSERT_GROUP: &str = "\
INSERT INTO category_groups (category_key, category, group_key, group_name, updated_at)
VALUES (?1, ?2, ?3, ?4, datetime('now'))
ON CONFLICT (category_key) DO UPDATE SET
    category = excluded.category,
    group_key = excluded.group_key,
    group_name = excluded.group_name,
    updated_at = excluded.updated_at";

const DELETE_GROUP: &str = "DELETE FROM category_groups WHERE category_key = ?1";

const RENAME_GROUP: &str = "\
UPDATE category_groups SET group_key = ?1, group_name = ?2, updated_at = datetime('now')
WHERE group_key = ?3";

const REGROUP: &str = "\
UPDATE OR REPLACE category_groups
SET category_key = ?1, category = ?2, updated_at = datetime('now')
WHERE category_key = ?3";

const SELECT_SETTING: &str = "SELECT value FROM settings WHERE key = ?1";

const UPSERT_SETTING: &str = "\
INSERT INTO settings (key, value, updated_at) VALUES (?1, ?2, datetime('now'))
ON CONFLICT (key) DO UPDATE SET value = excluded.value, updated_at = excluded.updated_at";

const DELETE_SETTING: &str = "DELETE FROM settings WHERE key = ?1";

const UPSERT_RATE: &str = "\
INSERT INTO exchange_rates (on_day, base, quote, units, read_at)
VALUES (?1, ?2, ?3, ?4, datetime('now'))
ON CONFLICT (on_day, base, quote)
DO UPDATE SET units = excluded.units, read_at = excluded.read_at";

const SELECT_RATE_NEAR: &str = "\
SELECT on_day, base, units FROM exchange_rates
WHERE (base = ?1 AND quote = ?2) OR (base = ?2 AND quote = ?1)
ORDER BY abs(julianday(on_day) - julianday(?3)), julianday(on_day) - julianday(?4)
LIMIT 1";

const CONDITION_ROW: &str = "\
        description,
        abs(COALESCE(original_amount_minor, amount_minor)),
        COALESCE(original_currency, currency),
        source,
        category,
        operation_type,
        city,
        mcc,
        amount_minor >= 0";

fn recategorize_condition(stricter: usize) -> String {
    let mut sql = format!(
        "UPDATE transactions SET category = ?1
WHERE rust_condition(?2,
{CONDITION_ROW}
      )"
    );
    for parameter in 0..stricter {
        let index = parameter + 3;
        sql.push_str(&format!(
            "\n  AND NOT rust_condition(?{index},\n{CONDITION_ROW}\n      )"
        ));
    }
    sql.push_str("\n  AND (category IS NULL OR category <> ?1)\n  AND pinned = 0");
    sql
}

fn would_move(stricter: usize) -> String {
    let mut sql = String::from("1 = 1");
    for parameter in 0..stricter {
        let index = parameter + 3;
        sql.push_str(&format!(
            "\n  AND NOT rust_condition(?{index},\n{CONDITION_ROW}\n      )"
        ));
    }
    sql.push_str("\n  AND (category IS NULL OR category <> ?1)\n  AND pinned = 0");
    sql
}

fn preview_condition(stricter: usize, counting: bool) -> String {
    let matches = format!("rust_condition(?2,\n{CONDITION_ROW}\n      )");
    let moves = would_move(stricter);
    if counting {
        return format!(
            "SELECT COUNT(*), COALESCE(SUM(CASE WHEN {moves} THEN 1 ELSE 0 END), 0)
             FROM transactions WHERE {matches}"
        );
    }
    format!(
        "SELECT {}, CASE WHEN {moves} THEN 1 ELSE 0 END
         FROM transactions WHERE {matches}
         ORDER BY occurred_at DESC, description LIMIT ?{}",
        transaction_columns!(),
        stricter + 3
    )
}

const PIN_CATEGORY: &str = "\
UPDATE transactions SET category = ?1, pinned = 1 WHERE fingerprint = ?2";

const RELEASE_CATEGORY: &str = "\
UPDATE transactions SET pinned = 0 WHERE fingerprint = ?1 AND pinned = 1";

const SET_CATEGORY: &str = "\
UPDATE transactions SET category = ?1 WHERE fingerprint = ?2 AND pinned = 0";

const DELETE_TRANSACTION: &str = "DELETE FROM transactions WHERE fingerprint = ?1";

const SELECT_RULES: &str = "\
SELECT description, category FROM category_rules
ORDER BY description";

const UPSERT_RULE: &str = "\
INSERT INTO category_rules (description_key, description, category, updated_at)
VALUES (?1, ?2, ?3, datetime('now'))
ON CONFLICT (description_key)
DO UPDATE SET description = ?2, category = ?3, updated_at = datetime('now')";

const DELETE_RULE: &str = "DELETE FROM category_rules WHERE description_key = ?1";

const RELABEL_RULES: &str = "\
UPDATE category_rules SET category = ?1, updated_at = datetime('now')
WHERE rust_label_key(category) = ?2 AND category <> ?1";

/// SQLite backed store, implementing both the transaction repository and the
/// category map ports over one connection.
///
/// The connection sits behind a [`Mutex`] because `rusqlite::Connection` is
/// not `Sync`, and because both reads and writes need exclusive access while a
/// statement or transaction is in flight.
pub struct SqliteStore {
    connection: ReentrantMutex<Connection>,
}

impl SqliteStore {
    /// Open (creating if needed) the database at `path`, writing the whole
    /// schema into an empty file.
    ///
    /// # Errors
    ///
    /// Returns [`RepositoryError::Backend`] if the file cannot be opened or
    /// the schema cannot be applied, and if the file was written by a newer
    /// schema version than this build knows.
    pub fn open(path: &Path) -> Result<Self, RepositoryError> {
        let connection = Connection::open(path).map_err(backend)?;
        Self::prepare(connection)
    }

    /// Open a private in-memory database, used by tests.
    ///
    /// # Errors
    ///
    /// Returns [`RepositoryError::Backend`] if the schema cannot be applied.
    pub fn in_memory() -> Result<Self, RepositoryError> {
        let connection = Connection::open_in_memory().map_err(backend)?;
        Self::prepare(connection)
    }

    fn prepare(connection: Connection) -> Result<Self, RepositoryError> {
        connection.execute_batch(PRAGMAS).map_err(backend)?;
        register_label_key(&connection)?;
        register_condition(&connection)?;
        migrate(&connection)?;
        Ok(Self {
            connection: ReentrantMutex::new(connection),
        })
    }

    fn lock(&self) -> parking_lot::ReentrantMutexGuard<'_, Connection> {
        self.connection.lock()
    }

    /// Run `work` as one transaction against this store's connection.
    ///
    /// A use case that writes in several statements — releasing a row,
    /// re-deciding the history after a rule changes — is one decision, and
    /// this makes it one write: everything the closure stores lands together
    /// or not at all. The guard is held for the closure's length and the
    /// mutex is reentrant, so `work` — which receives the store itself —
    /// calls any port method freely, and every statement lands in the one
    /// transaction; other threads wait until it commits. Reading and rate
    /// loading stay on the per-method path on purpose: a long rates load
    /// must not hold the connection.
    ///
    /// # Errors
    ///
    /// Returns whatever `work` returns; if the transaction cannot be begun or
    /// committed, that failure is returned instead, as `E`.
    pub fn transactionally<T, E: From<RepositoryError>>(
        &self,
        work: impl FnOnce(&Self) -> Result<T, E>,
    ) -> Result<T, E> {
        let connection = self.lock();
        connection
            .execute_batch("BEGIN IMMEDIATE")
            .map_err(backend)
            .map_err(E::from)?;
        match work(self) {
            Ok(value) => {
                connection
                    .execute_batch("COMMIT")
                    .map_err(backend)
                    .map_err(E::from)?;
                Ok(value)
            }
            Err(error) => {
                let _ = connection.execute_batch("ROLLBACK");
                Err(error)
            }
        }
    }
}

/// Run `work` inside a savepoint: a nested transaction that behaves as one on
/// its own and as part of the caller's transaction when there is one.
///
/// # Errors
///
/// Returns whatever `work` returns; a failure to establish or release the
/// savepoint is returned instead, and when `work` fails the savepoint is
/// rolled back and `work`'s error returned.
fn savepoint<T>(
    connection: &Connection,
    work: impl FnOnce(&Connection) -> Result<T, RepositoryError>,
) -> Result<T, RepositoryError> {
    connection
        .execute_batch("SAVEPOINT bms_point")
        .map_err(backend)?;
    match work(connection) {
        Ok(value) => {
            connection
                .execute_batch("RELEASE SAVEPOINT bms_point")
                .map_err(backend)?;
            Ok(value)
        }
        Err(error) => {
            let _ = connection.execute_batch("ROLLBACK TO SAVEPOINT bms_point");
            let _ = connection.execute_batch("RELEASE SAVEPOINT bms_point");
            Err(error)
        }
    }
}

impl TransactionRepository for SqliteStore {
    fn save_all(&self, transactions: &[Transaction]) -> Result<SaveOutcome, RepositoryError> {
        let connection = self.lock();
        savepoint(&connection, |connection| {
            let mut inserted = 0;
            {
                let mut statement = connection.prepare_cached(INSERT).map_err(backend)?;
                for transaction in transactions {
                    inserted += insert(&mut statement, transaction)?;
                }
            }
            Ok(SaveOutcome {
                inserted,
                duplicates: transactions.len() - inserted,
            })
        })
    }

    fn list(&self, query: &TransactionQuery) -> Result<Vec<Transaction>, RepositoryError> {
        let (filter, mut values) = filter_clause(query);
        let mut sql = format!("{SELECT}{filter} ORDER BY occurred_at DESC, id DESC");
        if let Some(limit) = query.limit {
            sql.push_str(" LIMIT ?");
            values.push(Value::Integer(limit as i64));
        }

        let connection = self.lock();
        let mut statement = connection.prepare(&sql).map_err(backend)?;
        let rows = statement
            .query_map(params_from_iter(values), |row| {
                Ok(transaction_from_row(row))
            })
            .map_err(backend)?;
        rows.collect::<Result<Vec<_>, _>>()
            .map_err(backend)?
            .into_iter()
            .collect()
    }

    fn summarize(&self, query: &SummaryQuery) -> Result<Vec<SummaryRow>, RepositoryError> {
        let (filter, values) = filter_clause(&query.filter);
        let group = match query.group_by {
            SummaryDimension::Category => format!("COALESCE(category, '{UNCATEGORISED}')"),
            SummaryDimension::Group => format!(
                "COALESCE((SELECT group_name FROM category_groups
                           WHERE category_key = {LABEL_KEY}(transactions.category)),
                          '{UNGROUPED}')"
            ),
            SummaryDimension::Month => "substr(occurred_at, 1, 7)".to_owned(),
            SummaryDimension::Source => "source".to_owned(),
        };
        let order = match query.group_by {
            SummaryDimension::Month => "currency, \"group\"",
            SummaryDimension::Category | SummaryDimension::Group | SummaryDimension::Source => {
                "currency, expense_minor DESC, \"group\""
            }
        };
        let sql = format!(
            "SELECT {group} AS \"group\", currency,
                    COALESCE(SUM(CASE WHEN amount_minor > 0 THEN amount_minor END), 0)
                        AS income_minor,
                    -COALESCE(SUM(CASE WHEN amount_minor < 0 THEN amount_minor END), 0)
                        AS expense_minor,
                    COUNT(*) AS count
             FROM transactions{filter}
             GROUP BY \"group\", currency
             ORDER BY {order}"
        );

        let connection = self.lock();
        let mut statement = connection.prepare(&sql).map_err(backend)?;
        let rows = statement
            .query_map(params_from_iter(values), |row| {
                Ok(RawSummaryRow {
                    group: row.get(0)?,
                    currency: row.get(1)?,
                    income_minor: row.get(2)?,
                    expense_minor: row.get(3)?,
                    count: row.get(4)?,
                })
            })
            .map_err(backend)?;

        rows.collect::<Result<Vec<_>, _>>()
            .map_err(backend)?
            .into_iter()
            .map(|row| {
                Ok(SummaryRow {
                    group: row.group,
                    currency: Currency::new(&row.currency).map_err(corrupt)?,
                    income_minor: row.income_minor,
                    expense_minor: row.expense_minor,
                    count: row.count,
                })
            })
            .collect()
    }

    fn category_usage(&self) -> Result<Vec<CategoryUsage>, RepositoryError> {
        let connection = self.lock();
        let mut statement = connection.prepare(SELECT_CATEGORY_USAGE).map_err(backend)?;
        let rows = statement
            .query_map([], |row| {
                Ok(CategoryUsage {
                    label: row.get(0)?,
                    transactions: row.get(1)?,
                })
            })
            .map_err(backend)?;
        rows.collect::<Result<Vec<_>, _>>().map_err(backend)
    }

    fn recategorize(
        &self,
        rule: &CategoryRule,
        outranking: &[CategoryRule],
    ) -> Result<usize, RepositoryError> {
        let connection = self.lock();
        let mut arguments = Vec::with_capacity(outranking.len() + 2);
        arguments.push(rule.category());
        arguments.push(rule.description());
        arguments.extend(outranking.iter().map(CategoryRule::description));
        connection
            .prepare_cached(&recategorize_condition(arguments.len() - 2))
            .map_err(backend)?
            .execute(params_from_iter(arguments))
            .map_err(backend)
    }

    fn matching(
        &self,
        rule: &CategoryRule,
        outranking: &[CategoryRule],
        limit: usize,
    ) -> Result<RuleMatches, RepositoryError> {
        let connection = self.lock();
        let limit = i64::try_from(limit).unwrap_or(i64::MAX);
        let stricter: Vec<&str> = outranking.iter().map(CategoryRule::description).collect();
        let category = rule.category();
        let subject = rule.description();
        let mut arguments: Vec<&dyn rusqlite::ToSql> = vec![&category, &subject];
        arguments.extend(stricter.iter().map(|text| text as &dyn rusqlite::ToSql));

        let counting = preview_condition(stricter.len(), true);
        let (matched, moving): (i64, i64) = connection
            .prepare_cached(&counting)
            .map_err(backend)?
            .query_row(params_from_iter(arguments.iter().copied()), |row| {
                Ok((row.get(0)?, row.get(1)?))
            })
            .map_err(backend)?;

        let listing = preview_condition(stricter.len(), false);
        arguments.push(&limit);
        let mut statement = connection.prepare_cached(&listing).map_err(backend)?;
        let rows = statement
            .query_map(params_from_iter(arguments.iter().copied()), |row| {
                Ok((transaction_from_row(row), row.get::<_, i64>(17)?))
            })
            .map_err(backend)?
            .collect::<Result<Vec<_>, _>>()
            .map_err(backend)?
            .into_iter()
            .map(|(transaction, moves)| {
                transaction.map(|transaction| RuleMatch {
                    transaction,
                    would_move: moves != 0,
                })
            })
            .collect::<Result<Vec<_>, _>>()?;

        Ok(RuleMatches {
            rows,
            matched: usize::try_from(matched).unwrap_or(0),
            moving: usize::try_from(moving).unwrap_or(0),
        })
    }

    fn relabel(&self, alias: &CategoryAlias) -> Result<usize, RepositoryError> {
        let connection = self.lock();
        connection
            .prepare_cached(RELABEL)
            .map_err(backend)?
            .execute(params![alias.category(), alias.key()])
            .map_err(backend)
    }

    fn pin_category(
        &self,
        fingerprint: &Fingerprint,
        category: &str,
    ) -> Result<bool, RepositoryError> {
        let connection = self.lock();
        let changed = connection
            .prepare_cached(PIN_CATEGORY)
            .map_err(backend)?
            .execute(params![category, fingerprint.to_hex()])
            .map_err(backend)?;
        Ok(changed > 0)
    }

    fn release_category(&self, fingerprint: &Fingerprint) -> Result<bool, RepositoryError> {
        let connection = self.lock();
        let changed = connection
            .prepare_cached(RELEASE_CATEGORY)
            .map_err(backend)?
            .execute(params![fingerprint.to_hex()])
            .map_err(backend)?;
        Ok(changed > 0)
    }

    fn set_category(
        &self,
        fingerprint: &Fingerprint,
        category: &str,
    ) -> Result<bool, RepositoryError> {
        let connection = self.lock();
        let changed = connection
            .prepare_cached(SET_CATEGORY)
            .map_err(backend)?
            .execute(params![category, fingerprint.to_hex()])
            .map_err(backend)?;
        Ok(changed > 0)
    }

    fn find(&self, fingerprint: &Fingerprint) -> Result<Option<Transaction>, RepositoryError> {
        let connection = self.lock();
        let mut statement = connection
            .prepare_cached(&format!("{SELECT} WHERE fingerprint = ?1"))
            .map_err(backend)?;
        let mut rows = statement
            .query(params![fingerprint.to_hex()])
            .map_err(backend)?;
        rows.next()
            .map_err(backend)?
            .map(transaction_from_row)
            .transpose()
    }

    fn replace(
        &self,
        previous: &Fingerprint,
        transaction: &Transaction,
    ) -> Result<bool, RepositoryError> {
        let connection = self.lock();
        savepoint(&connection, |connection| {
            let removed = connection
                .execute(DELETE_TRANSACTION, params![previous.to_hex()])
                .map_err(backend)?;
            let written = {
                let mut statement = connection.prepare_cached(INSERT).map_err(backend)?;
                insert(&mut statement, transaction)?
            };
            if written == 0 {
                return Err(RepositoryError::Backend(
                    "another transaction is already stored with those details".to_owned(),
                ));
            }
            Ok(removed > 0)
        })
    }

    fn remove_transaction(&self, fingerprint: &Fingerprint) -> Result<bool, RepositoryError> {
        let connection = self.lock();
        let removed = connection
            .prepare_cached(DELETE_TRANSACTION)
            .map_err(backend)?
            .execute(params![fingerprint.to_hex()])
            .map_err(backend)?;
        Ok(removed > 0)
    }
}

impl BackupRepository for SqliteStore {
    fn backup(&self, path: &Path) -> Result<(), RepositoryError> {
        let connection = self.lock();
        connection
            .execute(BACKUP, params![path.to_string_lossy()])
            .map_err(backend)?;
        Ok(())
    }
}

impl CategoryGroupRepository for SqliteStore {
    fn groups(&self) -> Result<Vec<CategoryGroup>, RepositoryError> {
        let connection = self.lock();
        let mut statement = connection.prepare_cached(SELECT_GROUPS).map_err(backend)?;
        let rows = statement
            .query_map([], |row| {
                Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
            })
            .map_err(backend)?
            .collect::<Result<Vec<_>, _>>()
            .map_err(backend)?;
        rows.into_iter()
            .map(|(group, category)| CategoryGroup::new(&group, &category).map_err(corrupt))
            .collect()
    }

    fn assign(&self, member: &CategoryGroup) -> Result<(), RepositoryError> {
        let connection = self.lock();
        connection
            .prepare_cached(UPSERT_GROUP)
            .map_err(backend)?
            .execute(params![
                member.category_key(),
                member.category(),
                member.group_key(),
                member.group()
            ])
            .map_err(backend)?;
        Ok(())
    }

    fn unassign(&self, category: &str) -> Result<bool, RepositoryError> {
        let connection = self.lock();
        let removed = connection
            .prepare_cached(DELETE_GROUP)
            .map_err(backend)?
            .execute(params![label_key(category)])
            .map_err(backend)?;
        Ok(removed > 0)
    }

    fn rename_group(&self, from: &str, to: &str) -> Result<usize, RepositoryError> {
        let (from_key, to_key) = (label_key(from), label_key(to));
        if from_key == to_key {
            return Ok(0);
        }
        let connection = self.lock();
        let named: Option<String> = connection
            .prepare_cached("SELECT group_name FROM category_groups WHERE group_key = ?1 LIMIT 1")
            .map_err(backend)?
            .query_one(params![to_key], |row| row.get(0))
            .optional()
            .map_err(backend)?;
        let moved = connection
            .prepare_cached(RENAME_GROUP)
            .map_err(backend)?
            .execute(params![
                to_key,
                named.as_deref().unwrap_or(to.trim()),
                from_key
            ])
            .map_err(backend)?;
        Ok(moved)
    }

    fn regroup(&self, alias: &CategoryAlias) -> Result<usize, RepositoryError> {
        let (from, to) = (alias.key(), label_key(alias.category()));
        if from == to {
            return Ok(0);
        }
        let connection = self.lock();
        let moved = connection
            .prepare_cached(REGROUP)
            .map_err(backend)?
            .execute(params![to, alias.category(), from])
            .map_err(backend)?;
        Ok(moved)
    }
}

impl BudgetRepository for SqliteStore {
    fn budgets(&self, month: Month) -> Result<Vec<Budget>, RepositoryError> {
        let connection = self.lock();
        let mut statement = connection.prepare_cached(SELECT_BUDGETS).map_err(backend)?;
        let planned = statement
            .query_map(params![month.to_string()], |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, i64>(1)?,
                    row.get::<_, String>(2)?,
                ))
            })
            .map_err(backend)?
            .collect::<Result<Vec<_>, _>>()
            .map_err(backend)?;
        planned
            .into_iter()
            .map(|(group, minor, code)| {
                let currency = Currency::new(&code).map_err(corrupt)?;
                Budget::new(month, &group, Money::from_minor_units(minor, currency))
                    .map_err(corrupt)
            })
            .collect()
    }

    fn set_budget(&self, budget: &Budget) -> Result<(), RepositoryError> {
        let connection = self.lock();
        connection
            .prepare_cached(UPSERT_BUDGET)
            .map_err(backend)?
            .execute(params![
                budget.month().to_string(),
                budget.key(),
                budget.group(),
                budget.amount().minor_units(),
                budget.amount().currency().as_str()
            ])
            .map_err(backend)?;
        Ok(())
    }

    fn remove_budget(&self, month: Month, group: &str) -> Result<bool, RepositoryError> {
        let connection = self.lock();
        let removed = connection
            .prepare_cached(DELETE_BUDGET)
            .map_err(backend)?
            .execute(params![month.to_string(), label_key(group)])
            .map_err(backend)?;
        Ok(removed > 0)
    }

    fn rebudget(&self, from: &str, to: &str) -> Result<usize, RepositoryError> {
        let (from_key, to_key) = (label_key(from), label_key(to));
        if from_key == to_key {
            return Ok(0);
        }
        let connection = self.lock();
        let moving = read_budgets_of(&connection, &from_key)?;
        if moving.is_empty() {
            return Ok(0);
        }
        let existing = read_budgets_of(&connection, &to_key)?;
        let named = existing
            .first()
            .map_or_else(|| to.trim().to_owned(), |budget| budget.group().to_owned());
        savepoint(&connection, |connection| {
            {
                let mut delete = connection.prepare_cached(DELETE_BUDGET).map_err(backend)?;
                let mut upsert = connection.prepare_cached(UPSERT_BUDGET).map_err(backend)?;
                for budget in &moving {
                    let under = budget.under(&named);
                    let merged = match existing.iter().find(|kept| kept.month() == under.month()) {
                        Some(kept) => kept.plus(&under).ok_or_else(|| {
                            RepositoryError::Corrupt(format!(
                                "budgets for {} are planned in two currencies, \
                                 which cannot be added without a rate",
                                under.month()
                            ))
                        })?,
                        None => under,
                    };
                    delete
                        .execute(params![budget.month().to_string(), from_key])
                        .map_err(backend)?;
                    upsert
                        .execute(params![
                            merged.month().to_string(),
                            merged.key(),
                            merged.group(),
                            merged.amount().minor_units(),
                            merged.amount().currency().as_str()
                        ])
                        .map_err(backend)?;
                }
            }
            Ok(())
        })?;
        Ok(moving.len())
    }

    fn income(&self, month: Month) -> Result<Option<Money>, RepositoryError> {
        let connection = self.lock();
        let found = connection
            .prepare_cached(SELECT_INCOME)
            .map_err(backend)?
            .query_row(params![month.to_string()], |row| {
                Ok((row.get::<_, i64>(0)?, row.get::<_, String>(1)?))
            })
            .optional()
            .map_err(backend)?;
        found
            .map(|(minor, code)| {
                let currency = Currency::new(&code).map_err(corrupt)?;
                Ok(Money::from_minor_units(minor, currency))
            })
            .transpose()
    }

    fn set_income(&self, month: Month, amount: Option<Money>) -> Result<(), RepositoryError> {
        let connection = self.lock();
        match amount {
            Some(amount) => connection
                .prepare_cached(UPSERT_INCOME)
                .map_err(backend)?
                .execute(params![
                    month.to_string(),
                    amount.minor_units(),
                    amount.currency().as_str()
                ])
                .map(|_| ())
                .map_err(backend),
            None => connection
                .prepare_cached(DELETE_INCOME)
                .map_err(backend)?
                .execute(params![month.to_string()])
                .map(|_| ())
                .map_err(backend),
        }
    }
}

fn read_budgets_of(connection: &Connection, key: &str) -> Result<Vec<Budget>, RepositoryError> {
    let mut statement = connection
        .prepare_cached(SELECT_BUDGETS_OF)
        .map_err(backend)?;
    let rows = statement
        .query_map(params![key], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, i64>(2)?,
                row.get::<_, String>(3)?,
            ))
        })
        .map_err(backend)?
        .collect::<Result<Vec<_>, _>>()
        .map_err(backend)?;
    rows.into_iter()
        .map(|(month, group, minor, code)| {
            let month = Month::parse(&month).map_err(corrupt)?;
            let currency = Currency::new(&code).map_err(corrupt)?;
            Budget::new(month, &group, Money::from_minor_units(minor, currency)).map_err(corrupt)
        })
        .collect()
}
impl SettingsRepository for SqliteStore {
    fn setting(&self, key: &str) -> Result<Option<String>, RepositoryError> {
        let connection = self.lock();
        connection
            .prepare_cached(SELECT_SETTING)
            .map_err(backend)?
            .query_one(params![key], |row| row.get(0))
            .optional()
            .map_err(backend)
    }

    fn set_setting(&self, key: &str, value: Option<&str>) -> Result<(), RepositoryError> {
        let connection = self.lock();
        let statement = match value {
            Some(_) => UPSERT_SETTING,
            None => DELETE_SETTING,
        };
        let mut prepared = connection.prepare_cached(statement).map_err(backend)?;
        match value {
            Some(value) => prepared.execute(params![key, value]),
            None => prepared.execute(params![key]),
        }
        .map_err(backend)?;
        Ok(())
    }
}

impl ExchangeRateRepository for SqliteStore {
    fn save_rates(&self, table: &RateTable) -> Result<usize, RepositoryError> {
        let connection = self.lock();
        let day = rate::format_day(table.on());
        savepoint(&connection, |connection| {
            let mut stored = 0;
            {
                let mut statement = connection.prepare_cached(UPSERT_RATE).map_err(backend)?;
                for rate in table.rates() {
                    stored += statement
                        .execute(params![
                            day,
                            rate.base().as_str(),
                            rate.quote().as_str(),
                            rate.units()
                        ])
                        .map_err(backend)?;
                }
            }
            Ok(stored)
        })
    }

    fn rate_near(
        &self,
        base: Currency,
        quote: Currency,
        on: Date,
    ) -> Result<Option<(ExchangeRate, Date)>, RepositoryError> {
        let connection = self.lock();
        let nearest = connection
            .prepare_cached(SELECT_RATE_NEAR)
            .map_err(backend)?
            .query_one(
                params![
                    base.as_str(),
                    quote.as_str(),
                    rate::format_day(on),
                    rate::format_day(on)
                ],
                |row| {
                    let day: String = row.get(0)?;
                    let stored_base: String = row.get(1)?;
                    let units: f64 = row.get(2)?;
                    Ok((day, stored_base, units))
                },
            )
            .optional()
            .map_err(backend)?;
        let Some((day, stored_base, units)) = nearest else {
            return Ok(None);
        };
        let day = rate::parse_day(&day).map_err(corrupt)?;
        let (held_base, held_quote) = if stored_base == base.as_str() {
            (base, quote)
        } else {
            (quote, base)
        };
        let rate = ExchangeRate::new(held_base, held_quote, units).map_err(corrupt)?;
        Ok(Some((rate, day)))
    }

    fn rates_between(
        &self,
        base: Currency,
        quotes: &[Currency],
        from: Date,
        to: Date,
    ) -> Result<Vec<(Date, ExchangeRate)>, RepositoryError> {
        let connection = self.lock();
        let names: Vec<String> = quotes
            .iter()
            .map(Currency::as_str)
            .map(str::to_owned)
            .collect();
        let holes = vec!["?"; names.len()].join(", ");
        let sql = format!(
            "SELECT on_day, quote, units FROM exchange_rates
             WHERE base = ? AND quote IN ({holes})
               AND on_day BETWEEN ? AND ?
             ORDER BY on_day, quote"
        );
        let mut arguments: Vec<Value> = vec![Value::Text(base.as_str().to_owned())];
        arguments.extend(names.into_iter().map(Value::Text));
        arguments.push(Value::Text(rate::format_day(from)));
        arguments.push(Value::Text(rate::format_day(to)));
        let rows = {
            let mut statement = connection.prepare(&sql).map_err(backend)?;
            statement
                .query_map(params_from_iter(arguments.iter()), |row| {
                    Ok((
                        row.get::<_, String>(0)?,
                        row.get::<_, String>(1)?,
                        row.get::<_, f64>(2)?,
                    ))
                })
                .map_err(backend)?
                .collect::<Result<Vec<_>, _>>()
                .map_err(backend)?
        };
        rows.into_iter()
            .map(|(day, quote, units)| {
                let day = rate::parse_day(&day).map_err(corrupt)?;
                let quote = Currency::new(&quote).map_err(corrupt)?;
                let held = ExchangeRate::new(base, quote, units).map_err(corrupt)?;
                Ok((day, held))
            })
            .collect()
    }
}

impl CategoryVocabularyRepository for SqliteStore {
    fn categories(&self) -> Result<Vec<Category>, RepositoryError> {
        let connection = self.lock();
        let mut statement = connection.prepare(SELECT_VOCABULARY).map_err(backend)?;
        let names = statement
            .query_map([], |row| row.get::<_, String>(0))
            .map_err(backend)?
            .collect::<Result<Vec<_>, _>>()
            .map_err(backend)?;
        names
            .iter()
            .map(|name| Category::new(name).map_err(corrupt))
            .collect()
    }

    fn aliases(&self) -> Result<Vec<CategoryAlias>, RepositoryError> {
        let connection = self.lock();
        let mut statement = connection.prepare(SELECT_ALIASES).map_err(backend)?;
        let rows = statement
            .query_map([], |row| {
                Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
            })
            .map_err(backend)?
            .collect::<Result<Vec<_>, _>>()
            .map_err(backend)?;
        rows.iter()
            .map(|(label, category)| CategoryAlias::new(label, category).map_err(corrupt))
            .collect()
    }

    fn approve(&self, category: &Category) -> Result<(), RepositoryError> {
        let connection = self.lock();
        savepoint(&connection, |connection| {
            let key = category.key();
            connection
                .prepare_cached(UPSERT_CATEGORY)
                .map_err(backend)?
                .execute(params![key, category.name()])
                .map_err(backend)?;
            connection
                .prepare_cached(INSERT_IDENTITY_ALIAS)
                .map_err(backend)?
                .execute(params![key, category.name()])
                .map_err(backend)?;
            Ok(())
        })
    }

    fn save_alias(&self, alias: &CategoryAlias) -> Result<(), RepositoryError> {
        let connection = self.lock();
        connection
            .prepare_cached(UPSERT_ALIAS)
            .map_err(backend)?
            .execute(params![
                alias.key(),
                alias.label(),
                label_key(alias.category())
            ])
            .map_err(backend)?;
        Ok(())
    }

    fn rename(&self, from: &Category, to: &Category) -> Result<(), RepositoryError> {
        let connection = self.lock();
        savepoint(&connection, |connection| {
            let (source, target) = (from.key(), to.key());
            connection
                .prepare_cached(UPSERT_CATEGORY_NAME)
                .map_err(backend)?
                .execute(params![target, to.name()])
                .map_err(backend)?;
            if source != target {
                connection
                    .prepare_cached(MOVE_ALIASES)
                    .map_err(backend)?
                    .execute(params![target, source])
                    .map_err(backend)?;
                connection
                    .prepare_cached(DELETE_CATEGORY)
                    .map_err(backend)?
                    .execute(params![source])
                    .map_err(backend)?;
                connection
                    .prepare_cached(UPSERT_ALIAS)
                    .map_err(backend)?
                    .execute(params![source, from.name(), target])
                    .map_err(backend)?;
            }
            connection
                .prepare_cached(UPSERT_ALIAS)
                .map_err(backend)?
                .execute(params![target, to.name(), target])
                .map_err(backend)?;
            Ok(())
        })
    }

    fn remove_category(&self, category: &Category) -> Result<bool, RepositoryError> {
        let connection = self.lock();
        let removed = connection
            .prepare_cached(DELETE_CATEGORY)
            .map_err(backend)?
            .execute(params![category.key()])
            .map_err(backend)?;
        Ok(removed > 0)
    }

    fn remove_alias(&self, label: &str) -> Result<bool, RepositoryError> {
        let connection = self.lock();
        let removed = connection
            .prepare_cached(DELETE_ALIAS)
            .map_err(backend)?
            .execute(params![label_key(label)])
            .map_err(backend)?;
        Ok(removed > 0)
    }
}

impl CategoryRuleRepository for SqliteStore {
    fn all(&self) -> Result<Vec<CategoryRule>, RepositoryError> {
        let connection = self.lock();
        let mut statement = connection.prepare(SELECT_RULES).map_err(backend)?;
        let rows = statement
            .query_map([], |row| {
                Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
            })
            .map_err(backend)?;
        rows.collect::<Result<Vec<_>, _>>()
            .map_err(backend)?
            .iter()
            .map(|(description, category)| {
                CategoryRule::new(description, category).map_err(corrupt)
            })
            .collect()
    }

    fn save(&self, rule: &CategoryRule) -> Result<(), RepositoryError> {
        let connection = self.lock();
        connection
            .prepare_cached(UPSERT_RULE)
            .map_err(backend)?
            .execute(params![rule.key(), rule.description(), rule.category()])
            .map_err(backend)?;
        Ok(())
    }

    fn remove(&self, description: &str) -> Result<bool, RepositoryError> {
        let connection = self.lock();
        let removed = connection
            .prepare_cached(DELETE_RULE)
            .map_err(backend)?
            .execute(params![description.trim()])
            .map_err(backend)?;
        Ok(removed > 0)
    }

    fn reassign(&self, alias: &CategoryAlias) -> Result<usize, RepositoryError> {
        let connection = self.lock();
        connection
            .prepare_cached(RELABEL_RULES)
            .map_err(backend)?
            .execute(params![alias.category(), alias.key()])
            .map_err(backend)
    }
}

struct RawSummaryRow {
    group: String,
    currency: String,
    income_minor: i64,
    expense_minor: i64,
    count: u64,
}

fn any_of(column: &str, count: usize) -> Option<String> {
    (count > 0).then(|| {
        let holes = vec!["?"; count].join(", ");
        format!("{column} IN ({holes})")
    })
}

fn filter_clause(query: &TransactionQuery) -> (String, Vec<Value>) {
    let mut clauses: Vec<String> = Vec::new();
    let mut values: Vec<Value> = Vec::new();

    if let Some(from) = query.from {
        clauses.push("occurred_at >= ?".to_owned());
        values.push(Value::Text(datetime::format(from)));
    }
    if let Some(to) = query.to {
        clauses.push("occurred_at <= ?".to_owned());
        values.push(Value::Text(datetime::format(to)));
    }
    if let Some(clause) = any_of("source", query.sources.len()) {
        clauses.push(clause);
        values.extend(
            query
                .sources
                .iter()
                .map(|source| Value::Text(source.as_str().to_owned())),
        );
    }
    if let Some(clause) = any_of("currency", query.currencies.len()) {
        clauses.push(clause);
        values.extend(
            query
                .currencies
                .iter()
                .map(|currency| Value::Text(currency.as_str().to_owned())),
        );
    }
    for excluded in query
        .exclude_categories
        .iter()
        .map(|text| label_key(text))
        .filter(|key| !key.is_empty())
    {
        clauses.push(format!("(category IS NULL OR {LABEL_KEY}(category) <> ?)"));
        values.push(Value::Text(excluded));
    }
    if !query.categories.is_empty() {
        let holes = vec![format!("{LABEL_KEY}(?)"); query.categories.len()].join(", ");
        clauses.push(format!("{LABEL_KEY}(category) IN ({holes})"));
        values.extend(query.categories.iter().cloned().map(Value::Text));
    }
    if !query.groups.is_empty() {
        let holes = vec![format!("{LABEL_KEY}(?)"); query.groups.len()].join(", ");
        clauses.push(format!(
            "EXISTS (SELECT 1 FROM category_groups
                     WHERE category_key = {LABEL_KEY}(transactions.category)
                       AND group_key IN ({holes}))"
        ));
        values.extend(query.groups.iter().cloned().map(Value::Text));
    }
    if let Some(kind) = query.kind {
        clauses.push(
            match kind {
                TransactionKind::Expense => "amount_minor < 0",
                TransactionKind::Income => "amount_minor >= 0",
            }
            .to_owned(),
        );
    }
    if query.analytics_only {
        clauses.push("include_in_analytics = 1".to_owned());
    }

    if clauses.is_empty() {
        return (String::new(), values);
    }
    (format!(" WHERE {}", clauses.join(" AND ")), values)
}

fn insert(
    statement: &mut rusqlite::CachedStatement<'_>,
    transaction: &Transaction,
) -> Result<usize, RepositoryError> {
    let amount = transaction.amount();
    let original = transaction.original_amount();
    let currency = amount.currency();
    let original_currency = original.map(Money::currency);
    statement
        .execute(params![
            transaction.fingerprint().to_hex(),
            transaction.source().as_str(),
            transaction.account(),
            transaction.card(),
            datetime::format(transaction.occurred_at()),
            transaction.booked_at().map(datetime::format),
            amount.minor_units(),
            currency.as_str(),
            original.map(Money::minor_units),
            original_currency.as_ref().map(Currency::as_str),
            transaction.description(),
            transaction.operation_type(),
            transaction.category(),
            transaction.mcc().map(Mcc::get),
            transaction.city(),
            transaction.include_in_analytics(),
            transaction.is_pinned(),
            transaction.is_manual(),
        ])
        .map_err(backend)
}

fn transaction_from_row(row: &Row<'_>) -> Result<Transaction, RepositoryError> {
    let source: String = row.get(0).map_err(backend)?;
    let occurred_at: String = row.get(3).map_err(backend)?;
    let booked_at: Option<String> = row.get(4).map_err(backend)?;
    let currency: String = row.get(6).map_err(backend)?;
    let original_minor: Option<i64> = row.get(7).map_err(backend)?;
    let original_currency: Option<String> = row.get(8).map_err(backend)?;
    let mcc: Option<u16> = row.get(11).map_err(backend)?;

    let currency = Currency::new(&currency).map_err(corrupt)?;
    let original = original_minor
        .zip(original_currency)
        .map(|(minor, code)| {
            Currency::new(&code).map(|currency| Money::from_minor_units(minor, currency))
        })
        .transpose()
        .map_err(corrupt)?;

    Ok(Transaction::builder(
        source.parse::<Source>().map_err(corrupt)?,
        datetime::parse(&occurred_at).map_err(corrupt)?,
        Money::from_minor_units(row.get(5).map_err(backend)?, currency),
        row.get::<_, String>(9).map_err(backend)?,
    )
    .account(row.get(1).map_err(backend)?)
    .card(row.get(2).map_err(backend)?)
    .booked_at(
        booked_at
            .as_deref()
            .map(datetime::parse)
            .transpose()
            .map_err(corrupt)?,
    )
    .original_amount(original)
    .operation_type(row.get(14).map_err(backend)?)
    .pinned(row.get(15).map_err(backend)?)
    .manual(row.get(16).map_err(backend)?)
    .category(row.get(10).map_err(backend)?)
    .mcc(mcc.map(Mcc::new).transpose().map_err(corrupt)?)
    .city(row.get(12).map_err(backend)?)
    .include_in_analytics(row.get(13).map_err(backend)?)
    .build())
}

fn register_label_key(connection: &Connection) -> Result<(), RepositoryError> {
    connection
        .create_scalar_function(
            LABEL_KEY,
            1,
            FunctionFlags::SQLITE_UTF8 | FunctionFlags::SQLITE_DETERMINISTIC,
            |context| {
                let value: Option<String> = context.get(0)?;
                Ok(value.as_deref().map(label_key))
            },
        )
        .map_err(backend)
}

fn register_condition(connection: &Connection) -> Result<(), RepositoryError> {
    const ARGUMENTS: i32 = 10;

    connection
        .create_scalar_function(
            CONDITION,
            ARGUMENTS,
            FunctionFlags::SQLITE_UTF8 | FunctionFlags::SQLITE_DETERMINISTIC,
            |context| {
                let condition: std::sync::Arc<Condition> = context.get_or_create_aux(
                    0,
                    |value| -> Result<Condition, Box<dyn std::error::Error + Send + Sync>> {
                        Ok(Condition::parse(value.as_str()?)?)
                    },
                )?;
                let description: String = context.get(1)?;
                let currency: String = context.get(3)?;
                let bank: String = context.get(4)?;
                let category: Option<String> = context.get(5)?;
                let operation_type: Option<String> = context.get(6)?;
                let city: Option<String> = context.get(7)?;
                let mcc: Option<u16> = context.get(8)?;

                let Ok(currency) = Currency::new(&currency) else {
                    return Ok(false);
                };
                Ok(condition.matches(&Facts {
                    description: &description,
                    amount_minor: context.get(2)?,
                    currency,
                    bank: &bank,
                    category: category.as_deref(),
                    operation_type: operation_type.as_deref(),
                    city: city.as_deref(),
                    mcc,
                    income: context.get(9)?,
                }))
            },
        )
        .map_err(backend)
}

/// Steps from each past version to the next, walked in order by [`migrate`].
/// Version 1 kept literal descriptions beside condition sentences; version 2
/// keeps sentences only, a former literal becoming `description = "…"`.
const MIGRATIONS: &[(i64, &str)] = &[(
    1,
    r#"CREATE TABLE category_rules_migrated (
    description_key TEXT    NOT NULL PRIMARY KEY,
    description     TEXT    NOT NULL,
    category        TEXT    NOT NULL,
    updated_at      TEXT    NOT NULL
) STRICT;
INSERT OR IGNORE INTO category_rules_migrated
SELECT description, description, category, updated_at
FROM category_rules WHERE is_pattern = 1;
INSERT OR REPLACE INTO category_rules_migrated
SELECT 'description = "' || replace(description, '"', '\"') || '"',
       'description = "' || replace(description, '"', '\"') || '"',
       category, updated_at
FROM category_rules WHERE is_pattern = 0;
DROP TABLE category_rules;
ALTER TABLE category_rules_migrated RENAME TO category_rules;"#,
)];

fn migrate(connection: &Connection) -> Result<(), RepositoryError> {
    let found: i64 = connection
        .query_row("PRAGMA user_version", [], |row| row.get(0))
        .map_err(backend)?;
    if found > SCHEMA_VERSION {
        return Err(RepositoryError::Backend(format!(
            "database schema version {found} is newer than this build supports: \
             it knows only schema version {SCHEMA_VERSION}; move the old database \
             file aside and start a new database"
        )));
    }
    if found == 0 {
        return connection
            .execute_batch(&format!(
                "BEGIN; {SCHEMA} PRAGMA user_version = {SCHEMA_VERSION}; COMMIT;"
            ))
            .map_err(backend);
    }
    for (from, step) in MIGRATIONS {
        if found > *from {
            continue;
        }
        /* A description ending in a backslash cannot be quoted into a
        sentence the reader closes; name it rather than half-convert. */
        if *from == 1 {
            let unquotable = connection
                .query_row(
                    r#"SELECT description FROM category_rules
                       WHERE is_pattern = 0 AND substr(description, -1, 1) = '\' LIMIT 1"#,
                    [],
                    |row| row.get::<_, String>(0),
                )
                .optional()
                .map_err(backend)?;
            if let Some(description) = unquotable {
                return Err(RepositoryError::Backend(format!(
                    "the rule for `{description}`, which ends in a backslash, cannot be \
                     written as a condition sentence; rename it in version 1 first"
                )));
            }
        }
        connection
            .execute_batch(&format!(
                "BEGIN; {step} PRAGMA user_version = {}; COMMIT;",
                from + 1
            ))
            .map_err(backend)?;
    }
    Ok(())
}

fn backend(error: impl std::fmt::Display) -> RepositoryError {
    RepositoryError::Backend(error.to_string())
}

fn corrupt(error: impl std::fmt::Display) -> RepositoryError {
    RepositoryError::Corrupt(error.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_failing_closure_leaves_nothing_written() {
        let store = SqliteStore::in_memory().expect("in-memory database opens");
        let alias = bms_domain::CategoryAlias::new("Кафе", "Еда").expect("a filled alias");
        {
            use bms_app::CategoryVocabularyRepository;
            store
                .approve(&bms_domain::Category::new("Еда").expect("a filled category"))
                .expect("the category is approvable");
        }

        let broken: Result<(), RepositoryError> = store.transactionally(|store| {
            use bms_app::CategoryVocabularyRepository;
            store.save_alias(&alias)?;
            Err(RepositoryError::Backend(
                "half the work, then a failure".to_owned(),
            ))
        });

        assert!(broken.is_err());
        assert!(
            store
                .aliases()
                .expect("readable")
                .iter()
                .all(|kept| kept.label() != "Кафе"),
            "the alias did not land"
        );
    }

    #[test]
    fn a_committing_closure_lands_whole() {
        let store = SqliteStore::in_memory().expect("in-memory database opens");
        let alias = bms_domain::CategoryAlias::new("Кафе", "Еда").expect("a filled alias");

        store
            .transactionally::<_, RepositoryError>(|store| {
                use bms_app::CategoryVocabularyRepository;
                store.approve(&bms_domain::Category::new("Еда").expect("a filled category"))?;
                store.save_alias(&alias)
            })
            .expect("the work commits");

        assert!(
            store
                .aliases()
                .expect("readable")
                .iter()
                .any(|kept| kept.label() == "Кафе")
        );
    }

    fn version(store: &SqliteStore) -> i64 {
        store
            .lock()
            .query_row("PRAGMA user_version", [], |row| row.get(0))
            .expect("the pragma is readable")
    }

    #[test]
    fn a_fresh_database_is_created_at_the_current_version_with_every_table_and_index() {
        let store = SqliteStore::in_memory().expect("in-memory database opens");

        assert_eq!(version(&store), SCHEMA_VERSION);
        let connection = store.lock();
        let names = |kind: &str| -> Vec<String> {
            let mut statement = connection
                .prepare(&format!(
                    "SELECT name FROM sqlite_schema
                     WHERE type = '{kind}' AND name NOT LIKE 'sqlite_%' ORDER BY name"
                ))
                .expect("the schema is readable");
            statement
                .query_map([], |row| row.get(0))
                .expect("the names are listed")
                .collect::<Result<_, _>>()
                .expect("the names are listed")
        };

        assert_eq!(
            names("table"),
            [
                "budgets",
                "categories",
                "category_aliases",
                "category_groups",
                "category_rules",
                "exchange_rates",
                "monthly_income",
                "settings",
                "transactions",
            ]
        );
        assert_eq!(
            names("index"),
            [
                "category_groups_group",
                "exchange_rates_pair",
                "idx_category_aliases_name",
                "idx_transactions_category",
                "idx_transactions_occurred_at",
                "idx_transactions_source",
            ]
        );
    }

    #[test]
    fn a_fresh_database_keeps_the_added_transaction_columns_after_imported_at() {
        let store = SqliteStore::in_memory().expect("in-memory database opens");
        let connection = store.lock();

        let mut statement = connection
            .prepare("PRAGMA table_info(transactions)")
            .expect("the table exists");
        let columns: Vec<String> = statement
            .query_map([], |row| row.get(1))
            .expect("the columns are listed")
            .collect::<Result<_, _>>()
            .expect("the columns are listed");

        assert_eq!(
            columns,
            [
                "id",
                "fingerprint",
                "source",
                "account",
                "card",
                "occurred_at",
                "booked_at",
                "amount_minor",
                "currency",
                "original_amount_minor",
                "original_currency",
                "description",
                "category",
                "mcc",
                "city",
                "include_in_analytics",
                "imported_at",
                "operation_type",
                "pinned",
                "manual",
            ]
        );
    }

    #[test]
    fn preparing_an_up_to_date_database_again_changes_nothing() {
        let store = SqliteStore::in_memory().expect("in-memory database opens");
        let connection = store.lock();

        migrate(&connection).expect("an up-to-date database needs no work");

        assert_eq!(
            connection
                .query_row("PRAGMA user_version", [], |row| row.get::<_, i64>(0))
                .expect("the pragma is readable"),
            SCHEMA_VERSION
        );
    }

    #[test]
    fn a_database_claiming_an_unknown_version_is_refused() {
        let connection = Connection::open_in_memory().expect("in-memory database opens");
        connection
            .execute_batch("PRAGMA user_version = 99;")
            .expect("the pragma is writable");

        let error = migrate(&connection).expect_err("an unknown schema cannot be opened");

        let message = error.to_string();
        assert!(message.contains("schema version 99"), "{message}");
        assert!(
            message.contains("move the old database file aside"),
            "{message}"
        );
    }

    #[test]
    fn a_version_one_database_has_its_literal_rules_rewritten_as_sentences() {
        use bms_app::CategoryRuleRepository;

        let connection = Connection::open_in_memory().expect("in-memory database opens");
        connection
            .execute_batch(
                "PRAGMA user_version = 1;
                 CREATE TABLE category_rules (
                     description_key TEXT    NOT NULL,
                     description     TEXT    NOT NULL,
                     category        TEXT    NOT NULL,
                     is_pattern      INTEGER NOT NULL,
                     updated_at      TEXT    NOT NULL,
                     PRIMARY KEY (is_pattern, description_key)
                 ) STRICT;
                 INSERT INTO category_rules VALUES
                     ('пятёрочка', 'Пятёрочка', 'Супермаркеты', 0, '2026-01-01'),
                     ('cafe \"Пушкин\"', 'cafe \"Пушкин\"', 'Кафе', 0, '2026-01-01'),
                     ('description like \".*кофе.*\"', 'description like \".*кофе.*\"',
                      'Кофе', 1, '2026-01-01');",
            )
            .expect("the version 1 fixture is writable");

        migrate(&connection).expect("the step reads");

        assert_eq!(
            connection
                .query_row("PRAGMA user_version", [], |row| row.get::<_, i64>(0))
                .expect("the pragma is readable"),
            SCHEMA_VERSION
        );
        let store = SqliteStore {
            connection: ReentrantMutex::new(connection),
        };
        let rules = store.all().expect("the rules are readable");
        let sentences: Vec<&str> = rules.iter().map(CategoryRule::description).collect();
        assert!(sentences.contains(&r#"description = "Пятёрочка""#));
        assert!(sentences.contains(&r#"description = "cafe \"Пушкин\"""#));
        assert!(sentences.contains(&"description like \".*кофе.*\""));
        assert_eq!(sentences.len(), 3);

        let spelling: Vec<String> = store
            .lock()
            .prepare("SELECT description_key FROM category_rules ORDER BY description_key")
            .expect("the table is readable")
            .query_map([], |row| row.get(0))
            .expect("the keys are listed")
            .collect::<Result<_, _>>()
            .expect("the keys are listed");
        assert_eq!(
            spelling,
            [
                r#"description = "cafe \"Пушкин\"""#.to_owned(),
                r#"description = "Пятёрочка""#.to_owned(),
                "description like \".*кофе.*\"".to_owned(),
            ]
        );
    }

    #[test]
    fn a_version_one_rule_ending_in_a_backslash_is_refused_by_name() {
        let connection = Connection::open_in_memory().expect("in-memory database opens");
        connection
            .execute_batch(
                "PRAGMA user_version = 1;
                 CREATE TABLE category_rules (
                     description_key TEXT    NOT NULL,
                     description     TEXT    NOT NULL,
                     category        TEXT    NOT NULL,
                     is_pattern      INTEGER NOT NULL,
                     updated_at      TEXT    NOT NULL,
                     PRIMARY KEY (is_pattern, description_key)
                 ) STRICT;
                 INSERT INTO category_rules VALUES
                     ('old disk', 'Old disk \\', 'Разное', 0, '2026-01-01');",
            )
            .expect("the version 1 fixture is writable");

        let error = migrate(&connection).expect_err("the sentence cannot be closed");

        let message = error.to_string();
        assert!(message.contains("Old disk \\"), "{message}");
        assert_eq!(
            connection
                .query_row("PRAGMA user_version", [], |row| row.get::<_, i64>(0))
                .expect("the pragma is readable"),
            1,
            "nothing was half-converted"
        );
    }
}
