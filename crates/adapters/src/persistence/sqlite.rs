//! SQLite implementation of the transaction repository.
//!
//! One table holds every transaction, keyed by the domain fingerprint, so
//! `INSERT OR IGNORE` makes re-importing an overlapping statement idempotent.
//! Timestamps are stored in the canonical `YYYY-MM-DD HH:MM:SS` form, which
//! sorts and ranges correctly as text and lets `substr` group by month.

use std::path::Path;
use std::sync::Mutex;

use bms_app::{
    BackupRepository, BudgetRepository, CategoryGroupRepository, CategoryRuleRepository,
    CategoryUsage, CategoryVocabularyRepository, DescriptionUsage, ExchangeRateRepository,
    RepositoryError, RuleMatch, RuleMatches, SaveOutcome, SettingsRepository, SummaryDimension,
    SummaryQuery, SummaryRow, TransactionQuery, TransactionRepository,
};
use bms_domain::{
    Budget, Category, CategoryAlias, CategoryGroup, CategoryRule, Condition, Currency,
    ExchangeRate, Facts, Fingerprint, Matching, Mcc, Money, Month, RateTable, Source, Transaction,
    TransactionKind, datetime, label_key, rate,
};
use rusqlite::functions::FunctionFlags;
use rusqlite::types::Value;
use rusqlite::{Connection, OptionalExtension, Row, params, params_from_iter};
use time::Date;

/// Migrations in order; the applied count is kept in `PRAGMA user_version`.
const MIGRATIONS: [&str; 11] = [
    SCHEMA_V1, SCHEMA_V2, SCHEMA_V3, SCHEMA_V4, SCHEMA_V5, SCHEMA_V6, SCHEMA_V7, SCHEMA_V8,
    SCHEMA_V9, SCHEMA_V10, SCHEMA_V11,
];

/// Connection level settings.
///
/// Write-ahead logging keeps reads from blocking the import transaction, and
/// `NORMAL` synchronous mode is the usual durability trade for a local file.
const PRAGMAS: &str = "\
PRAGMA journal_mode = WAL;
PRAGMA synchronous = NORMAL;
PRAGMA foreign_keys = ON;
PRAGMA busy_timeout = 5000;";

/// The original schema.
const SCHEMA_V1: &str = "\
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
    imported_at           TEXT    NOT NULL
) STRICT;
CREATE INDEX idx_transactions_occurred_at ON transactions (occurred_at);
CREATE INDEX idx_transactions_source ON transactions (source);
CREATE INDEX idx_transactions_category ON transactions (category);";

/// Adds the bank's operation type and the learned category map.
const SCHEMA_V2: &str = "\
ALTER TABLE transactions ADD COLUMN operation_type TEXT;
CREATE TABLE category_rules (
    description_key TEXT NOT NULL PRIMARY KEY,
    description     TEXT NOT NULL,
    category        TEXT NOT NULL,
    updated_at      TEXT NOT NULL
) STRICT;";

/// Adds the approved category vocabulary and the aliases onto it.
///
/// Categories named by an existing rule were typed by the account owner, so
/// they are approved as they stand; the labels banks put on transactions are
/// not, and the review walk works through those.
const SCHEMA_V3: &str = "\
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
INSERT OR IGNORE INTO categories (name_key, name, created_at)
SELECT rust_label_key(category), category, datetime('now') FROM category_rules;
INSERT OR IGNORE INTO category_aliases (label_key, label, name_key, decided_at)
SELECT name_key, name, name_key, datetime('now') FROM categories;";

/// Lets a rule match by pattern as well as by description.
///
/// SQLite cannot add a column to a primary key, so the table is rebuilt: a
/// pattern and a description spelled the same way are two different rules, and
/// only the pair identifies one. Every rule written before this migration
/// names one description.
const SCHEMA_V4: &str = "\
CREATE TABLE category_rules_v4 (
    description_key TEXT    NOT NULL,
    description     TEXT    NOT NULL,
    category        TEXT    NOT NULL,
    is_pattern      INTEGER NOT NULL,
    updated_at      TEXT    NOT NULL,
    PRIMARY KEY (is_pattern, description_key)
) STRICT;
INSERT INTO category_rules_v4 (description_key, description, category, is_pattern, updated_at)
SELECT description_key, description, category, 0, updated_at FROM category_rules;
DROP TABLE category_rules;
ALTER TABLE category_rules_v4 RENAME TO category_rules;";

/// Lets one transaction keep a category its description's rule disagrees with.
///
/// The case it exists for: the same counterparty, the same wording, two
/// different reasons for the money. Everything written before this migration
/// was decided by a rule, so nothing is pinned.
const SCHEMA_V5: &str = "\
ALTER TABLE transactions ADD COLUMN pinned INTEGER NOT NULL DEFAULT 0;";

/// Marks the rows a person typed rather than a bank exported.
///
/// Only those can be changed or taken out again: a row from a statement is the
/// bank's record of what happened, and the next import would write it back.
///
/// Rows written before this migration say nothing about where they came from,
/// but their bank does: `bms import` refuses a bank it cannot read, so a row
/// naming any other is one somebody typed. The converse does not hold — a
/// hand-written row may well name `sample` — and that is the right way round to
/// be wrong: it leaves a row uneditable rather than offering to rewrite a
/// statement.
const SCHEMA_V6: &str = "\
ALTER TABLE transactions ADD COLUMN manual INTEGER NOT NULL DEFAULT 0;
UPDATE transactions SET manual = 1 WHERE source NOT IN ('sample', 'demo');";

/// Turns the rules that were bare regular expressions into conditions.
///
/// A rule's second kind used to be a pattern — a regular expression matched
/// against the description and nothing else. It is now a condition, a sentence
/// about the whole transaction, and `description like \"…\"` is exactly what
/// the old pattern meant. So every stored pattern is rewritten into the
/// sentence it always was, and nobody has to retype a rule.
///
/// The quoting is the fiddly part, and only the quote needs escaping. A
/// condition's reader passes every other backslash through untouched, so that
/// `\*` and `\d` mean in a condition what they mean in a regular expression —
/// which is the whole point of not doubling them here. (A pattern ending in a
/// lone backslash would break that, and cannot exist: it is not a regular
/// expression, so it was refused when it was written.)
///
/// `description_key` holds the rule's identity, which for this kind is the
/// text as written, so it is rewritten the same way.
const SCHEMA_V7: &str = r#"
UPDATE category_rules
SET description = 'description like "' || replace(description, '"', '\"') || '"',
    description_key =
        'description like "' || replace(description_key, '"', '\"') || '"',
    updated_at = datetime('now')
WHERE is_pattern = 1;"#;

/// Adds the two tables the approximate total needs: what a person chose, and
/// what the rates were.
///
/// `settings` is a key/value table rather than a column per choice, because
/// there are two or three of these and a column each would mean a migration
/// each. A rate is keyed by day, base and quote: reading a day again replaces
/// what it held rather than storing a second opinion about the same morning.
/// The rate itself is a `REAL`, the one number in this database that is not an
/// integer count of minor units — it is not money anybody holds, and the
/// figure it produces is labelled approximate wherever it is shown.
const SCHEMA_V8: &str = "\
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
CREATE INDEX exchange_rates_pair ON exchange_rates (base, quote, on_day);";

/// Adds what a month was meant to cost, and renames the currency setting now
/// that it is not only the report's.
///
/// A budget is keyed by month and folded category, the way a rule is keyed by
/// its folded description; the spelling is kept beside the key so the page can
/// show the category as it was approved. The amount keeps the currency it was
/// typed in rather than the one reports are read in: a plan is a decision
/// somebody made in a currency they were thinking in, and rewriting it at a
/// rate would lose the round number they chose.
const SCHEMA_V9: &str = "\
CREATE TABLE budgets (
    month        TEXT NOT NULL,
    category_key TEXT NOT NULL,
    category     TEXT NOT NULL,
    amount_minor INTEGER NOT NULL,
    currency     TEXT NOT NULL,
    updated_at   TEXT NOT NULL,
    PRIMARY KEY (month, category_key)
);
UPDATE settings SET key = 'main_currency' WHERE key = 'report_currency';";

/// Groups the categories, and moves budgets onto groups.
///
/// A budget belongs to a group and never to a category: nobody plans
/// `Рестораны` and `Кафе` apart, they plan eating out. v9 keyed a budget by
/// category, which was the wrong unit, so the table is rebuilt — SQLite
/// cannot alter a primary key — and the few rows v9 could have held are not
/// carried over, because a category's budget is not a group's and inventing a
/// group to hold it would be worse than starting again. v9 was only ever an
/// unreleased step, so in practice there is nothing to carry.
///
/// `category_groups` is keyed by the category, which is what makes a category
/// belong to one group at a time, and that in turn is what lets a group's
/// spending be added up without counting a payment twice.
const SCHEMA_V10: &str = "\
DROP TABLE IF EXISTS budgets;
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
CREATE INDEX category_groups_group ON category_groups (group_key);";

/// Version 11: what a month is expected to bring in.
///
/// One figure per month, not per group: a plan to be paid is a single number
/// a person has in mind, and the groups money arrives through are named in a
/// setting rather than planned one at a time. Kept beside `budgets` and in
/// the same shape — the currency it was typed in travels with it, so
/// changing the main currency converts nothing and loses nothing.
const SCHEMA_V11: &str = "\
CREATE TABLE monthly_income (
    month        TEXT PRIMARY KEY,
    amount_minor INTEGER NOT NULL,
    currency     TEXT NOT NULL,
    updated_at   TEXT NOT NULL
);";

/// Insert that silently ignores a transaction already stored.
/// A row written by an import carries neither flag; one put back by
/// [`SqliteStore::replace`] keeps both, which is how an edited row stays
/// editable and stays pinned.
const INSERT: &str = "\
INSERT OR IGNORE INTO transactions (
    fingerprint, source, account, card, occurred_at, booked_at, amount_minor, currency,
    original_amount_minor, original_currency, description, operation_type, category, mcc, city,
    include_in_analytics, pinned, manual, imported_at
) VALUES (
    ?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?18,
    datetime('now')
)";

/// Columns read back, in the order [`transaction_from_row`] expects.
///
/// A macro rather than a constant because `concat!` takes literals only, and
/// two statements need this list: the plain read below, and the rule preview,
/// which appends a column of its own after it. Spelling seventeen column
/// names twice is how the two quietly drift apart.
macro_rules! transaction_columns {
    () => {
        "source, account, card, occurred_at, booked_at, amount_minor, currency,
       original_amount_minor, original_currency, description, category, mcc, city,
       include_in_analytics, operation_type, pinned, manual"
    };
}

/// Every stored transaction, columns in the order the mapper expects.
const SELECT: &str = concat!("SELECT ", transaction_columns!(), "\nFROM transactions");

/// Label used for transactions the bank left uncategorised.
const UNCATEGORISED: &str = "(uncategorised)";

/// Label used, in a report by group, for everything in no group at all.
///
/// One bucket for two cases — a category belonging to no group, and a row
/// carrying no category — because both answer "not planned for" the same way,
/// and it is the same figure the Budget page shows beside its groups.
const UNGROUPED: &str = "(no group)";

/// Name of the label folding function registered on the connection.
///
/// SQLite's own `lower()` only folds ASCII, so matching Cyrillic categories
/// and descriptions goes through [`bms_domain::label_key`] instead.
const LABEL_KEY: &str = "rust_label_key";

/// Name of the condition function registered on the connection.
///
/// A rule's condition is a sentence in a language SQL does not speak, so the
/// rows a condition selects are chosen by [`bms_domain::Condition`] — the same
/// type that decides it during an import, so the two can never disagree about
/// what a rule covers.
const CONDITION: &str = "rust_condition";

/// Every category label in use, with how many transactions carry it.
const SELECT_CATEGORY_USAGE: &str = "\
SELECT category, COUNT(*) FROM transactions
WHERE category IS NOT NULL
GROUP BY category
ORDER BY COUNT(*) DESC, category";

/// The descriptions carrying one label, with money in and out per currency.
///
/// The two directions are summed apart on purpose: a pair of offsetting
/// transfers nets to zero, which tells a person nothing about their size.
const SELECT_DESCRIPTION_USAGE: &str = "\
SELECT MIN(description),
       currency,
       COALESCE(SUM(CASE WHEN amount_minor > 0 THEN amount_minor END), 0),
       COALESCE(SUM(CASE WHEN amount_minor < 0 THEN amount_minor END), 0),
       COUNT(*)
FROM transactions
WHERE rust_label_key(category) = ?1
GROUP BY rust_label_key(description), currency
ORDER BY COUNT(*) DESC";

/// Rewrite every spelling of one label to an approved category.
const RELABEL: &str = "\
UPDATE transactions SET category = ?1
WHERE rust_label_key(category) = ?2 AND category <> ?1";

/// The approved vocabulary.
const SELECT_VOCABULARY: &str = "SELECT name FROM categories ORDER BY name";

/// Every alias, resolved to the category it points at.
const SELECT_ALIASES: &str = "\
SELECT aliases.label, categories.name
FROM category_aliases AS aliases
JOIN categories ON categories.name_key = aliases.name_key
ORDER BY aliases.label";

/// Approve a category, keeping the spelling approved first.
const UPSERT_CATEGORY: &str = "\
INSERT INTO categories (name_key, name, created_at) VALUES (?1, ?2, datetime('now'))
ON CONFLICT (name_key) DO NOTHING";

/// Approve a category under a chosen spelling, replacing the one stored.
///
/// The counterpart of [`UPSERT_CATEGORY`] for a rename, where the spelling is
/// the point of the exercise.
const UPSERT_CATEGORY_NAME: &str = "\
INSERT INTO categories (name_key, name, created_at) VALUES (?1, ?2, datetime('now'))
ON CONFLICT (name_key) DO UPDATE SET name = ?2";

/// Point every label of one category at another.
const MOVE_ALIASES: &str = "UPDATE category_aliases SET name_key = ?1 WHERE name_key = ?2";

/// Forget a category; the foreign key takes its aliases with it.
const DELETE_CATEGORY: &str = "DELETE FROM categories WHERE name_key = ?1";

/// Forget what one label resolves to.
const DELETE_ALIAS: &str = "DELETE FROM category_aliases WHERE label_key = ?1";

/// Record that a category answers to its own name, without disturbing a
/// decision that already sends that label elsewhere.
const INSERT_IDENTITY_ALIAS: &str = "\
INSERT OR IGNORE INTO category_aliases (label_key, label, name_key, decided_at)
VALUES (?1, ?2, ?1, datetime('now'))";

/// Record what a label resolves to.
const UPSERT_ALIAS: &str = "\
INSERT INTO category_aliases (label_key, label, name_key, decided_at)
VALUES (?1, ?2, ?3, datetime('now'))
ON CONFLICT (label_key) DO UPDATE
SET label = ?2, name_key = ?3, decided_at = datetime('now')";

/// Write the whole database to another file.
///
/// `VACUUM INTO` rather than a file copy: it runs inside a read transaction,
/// so the copy is consistent even while the page is being used, it folds the
/// write-ahead log in, and it refuses to overwrite an existing file.
const BACKUP: &str = "VACUUM INTO ?1";

/// Every budget planned for one month.
const SELECT_BUDGETS: &str = "\
SELECT group_name, amount_minor, currency FROM budgets
WHERE month = ?1 ORDER BY group_name";

/// Plan a figure, replacing whatever that month and group held.
const UPSERT_BUDGET: &str = "\
INSERT INTO budgets (month, group_key, group_name, amount_minor, currency, updated_at)
VALUES (?1, ?2, ?3, ?4, ?5, datetime('now'))
ON CONFLICT (month, group_key) DO UPDATE SET
    group_name = excluded.group_name,
    amount_minor = excluded.amount_minor,
    currency = excluded.currency,
    updated_at = excluded.updated_at";

/// Forget one month's plan for one group.
const DELETE_BUDGET: &str = "DELETE FROM budgets WHERE month = ?1 AND group_key = ?2";

/// Every budget filed under one group key, whatever month.
const SELECT_BUDGETS_OF: &str = "\
SELECT month, group_name, amount_minor, currency FROM budgets
WHERE group_key = ?1 ORDER BY month";

/// What one month is expected to bring in.
const SELECT_INCOME: &str = "\
SELECT amount_minor, currency FROM monthly_income WHERE month = ?1";

/// Expect a figure, replacing whatever that month held.
const UPSERT_INCOME: &str = "\
INSERT INTO monthly_income (month, amount_minor, currency, updated_at)
VALUES (?1, ?2, ?3, datetime('now'))
ON CONFLICT (month) DO UPDATE SET
    amount_minor = excluded.amount_minor,
    currency = excluded.currency,
    updated_at = excluded.updated_at";

/// Expect nothing of a month after all.
const DELETE_INCOME: &str = "DELETE FROM monthly_income WHERE month = ?1";

/// Every group membership.
const SELECT_GROUPS: &str = "\
SELECT group_name, category FROM category_groups ORDER BY group_name, category";

/// Put a category in a group, taking it out of whichever it was in.
const UPSERT_GROUP: &str = "\
INSERT INTO category_groups (category_key, category, group_key, group_name, updated_at)
VALUES (?1, ?2, ?3, ?4, datetime('now'))
ON CONFLICT (category_key) DO UPDATE SET
    category = excluded.category,
    group_key = excluded.group_key,
    group_name = excluded.group_name,
    updated_at = excluded.updated_at";

/// Take a category out of its group.
const DELETE_GROUP: &str = "DELETE FROM category_groups WHERE category_key = ?1";

/// Rename a group, which is a rewrite of every membership naming it.
const RENAME_GROUP: &str = "\
UPDATE category_groups SET group_key = ?1, group_name = ?2, updated_at = datetime('now')
WHERE group_key = ?3";

/// Point the memberships of one category key at another.
const REGROUP: &str = "\
UPDATE OR REPLACE category_groups
SET category_key = ?1, category = ?2, updated_at = datetime('now')
WHERE category_key = ?3";

/// Read one setting.
const SELECT_SETTING: &str = "SELECT value FROM settings WHERE key = ?1";

/// Write one setting, replacing whatever it held.
const UPSERT_SETTING: &str = "\
INSERT INTO settings (key, value, updated_at) VALUES (?1, ?2, datetime('now'))
ON CONFLICT (key) DO UPDATE SET value = excluded.value, updated_at = excluded.updated_at";

/// Forget one setting.
const DELETE_SETTING: &str = "DELETE FROM settings WHERE key = ?1";

/// Store one rate, replacing the one held for that day and pair.
const UPSERT_RATE: &str = "\
INSERT INTO exchange_rates (on_day, base, quote, units, read_at)
VALUES (?1, ?2, ?3, ?4, datetime('now'))
ON CONFLICT (on_day, base, quote)
DO UPDATE SET units = excluded.units, read_at = excluded.read_at";

/// The rate for a pair read nearest a given day.
///
/// The pair is matched in either direction, because a rate read backwards is
/// the same rate and the caller may ask for it either way round; which way the
/// stored row runs is read back from `base`.
///
/// Ordering by the distance in days needs the dates as dates, which is what
/// `julianday` gives: the column is text so that it sorts chronologically, and
/// subtracting text would subtract nothing. Among two days equally far off the
/// earlier wins, which is the second ordering term: that is the rate that
/// existed at the time rather than one from after the fact.
const SELECT_RATE_NEAR: &str = "\
SELECT on_day, base, units FROM exchange_rates
WHERE (base = ?1 AND quote = ?2) OR (base = ?2 AND quote = ?1)
ORDER BY abs(julianday(on_day) - julianday(?3)), julianday(on_day) - julianday(?4)
LIMIT 1";

/// Apply a rule to stored transactions, leaving rows that already match alone.
///
/// A pinned row is excluded: its category was set on the row itself, which is
/// a decision about that transaction rather than about the merchant.
const RECATEGORIZE: &str = "\
UPDATE transactions SET category = ?1
WHERE rust_label_key(description) = ?2 AND (category IS NULL OR category <> ?1)
  AND pinned = 0";

/// Every field the condition language can name, in the order
/// [`register_condition`] reads them.
///
/// The amount is the one the merchant charged, in the currency they charged it
/// in, which is what `amount` means to somebody writing a rule — the account's
/// conversion of it is a different figure and a different currency.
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

/// Rows a rule naming one description has already claimed.
///
/// Such a rule outranks every condition, and there may be hundreds of them, so
/// they are asked about as a set with the primary key behind it rather than
/// handed over one parameter at a time. The caller passes the stored rules, so
/// this is the same question with an index to answer it.
const A_NAMED_DESCRIPTION: &str = "\
  AND NOT EXISTS (SELECT 1 FROM category_rules
                  WHERE is_pattern = 0
                    AND description_key = rust_label_key(transactions.description))";

/// Apply a rule written as a condition, leaving alone the rows a rule that
/// outranks it has already decided.
///
/// `stricter` is how many conditions outrank it. They arrive as parameters
/// from `?3` on, `?1` being the category and `?2` the rule's own sentence, and
/// each one subtracts the rows it covers from what this rule may claim. The
/// text is built rather than stored because the number of them is not known
/// until a person writes the rule; `prepare_cached` keeps one statement per
/// shape, and there are as many shapes as there are rules.
fn recategorize_condition(stricter: usize) -> String {
    let mut sql = format!(
        "UPDATE transactions SET category = ?1
WHERE rust_condition(?2,
{CONDITION_ROW}
      )
{A_NAMED_DESCRIPTION}"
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

/// Whether applying a rule would actually move the row, as a SQL expression.
///
/// Exactly the conditions [`recategorize_condition`] puts after its own
/// match — the stricter rules, a literal rule's claim, the category it
/// already has, the pin — but asked about rather than acted on. Written from
/// the same pieces so the preview and the update cannot answer differently.
fn would_move(stricter: usize) -> String {
    // The newline is load-bearing: the constant's own leading space is eaten
    // by its line continuation, and its other caller supplies one too.
    let mut sql = format!("1 = 1\n{A_NAMED_DESCRIPTION}");
    for parameter in 0..stricter {
        let index = parameter + 3;
        sql.push_str(&format!(
            "\n  AND NOT rust_condition(?{index},\n{CONDITION_ROW}\n      )"
        ));
    }
    sql.push_str("\n  AND (category IS NULL OR category <> ?1)\n  AND pinned = 0");
    sql
}

/// Rows a condition is true of, each flagged with whether it would move.
///
/// `?1` is the category and `?2` the sentence, as [`recategorize_condition`]
/// takes them, so the two are built from one set of parameters.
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

/// The same, for a rule naming one description: nothing outranks it, so the
/// only questions left are the category it already has and the pin.
fn preview_literal(counting: bool) -> String {
    let matches = "rust_label_key(description) = ?2";
    let moves = "(category IS NULL OR category <> ?1) AND pinned = 0";
    if counting {
        return format!(
            "SELECT COUNT(*), COALESCE(SUM(CASE WHEN {moves} THEN 1 ELSE 0 END), 0)
             FROM transactions WHERE {matches}"
        );
    }
    format!(
        "SELECT {}, CASE WHEN {moves} THEN 1 ELSE 0 END
         FROM transactions WHERE {matches}
         ORDER BY occurred_at DESC, description LIMIT ?3",
        transaction_columns!()
    )
}

/// Set the category of one transaction by hand and keep the rules off it.
const PIN_CATEGORY: &str = "\
UPDATE transactions SET category = ?1, pinned = 1 WHERE fingerprint = ?2";

/// Let the rules decide one transaction again.
const RELEASE_CATEGORY: &str = "\
UPDATE transactions SET pinned = 0 WHERE fingerprint = ?1 AND pinned = 1";

/// Forget one transaction entirely.
const DELETE_TRANSACTION: &str = "DELETE FROM transactions WHERE fingerprint = ?1";

/// Every stored rule, descriptions before patterns.
const SELECT_RULES: &str = "\
SELECT description, category, is_pattern FROM category_rules
ORDER BY is_pattern, description";

/// Store a rule, replacing any rule matching the same way on the same key.
const UPSERT_RULE: &str = "\
INSERT INTO category_rules (description_key, description, category, is_pattern, updated_at)
VALUES (?1, ?2, ?3, ?4, datetime('now'))
ON CONFLICT (is_pattern, description_key)
DO UPDATE SET description = ?2, category = ?3, updated_at = datetime('now')";

/// Forget a rule.
const DELETE_RULE: &str = "\
DELETE FROM category_rules WHERE description_key = ?1 AND is_pattern = ?2";

/// Repoint every rule assigning one label at a category.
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
    connection: Mutex<Connection>,
}

impl SqliteStore {
    /// Open (creating if needed) the database at `path` and migrate it.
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

    /// Apply pragmas, register helper functions and migrate the schema.
    ///
    /// # Errors
    ///
    /// Returns [`RepositoryError::Backend`] on any SQLite failure.
    fn prepare(connection: Connection) -> Result<Self, RepositoryError> {
        connection.execute_batch(PRAGMAS).map_err(backend)?;
        register_label_key(&connection)?;
        register_condition(&connection)?;
        migrate(&connection)?;
        Ok(Self {
            connection: Mutex::new(connection),
        })
    }

    /// Lock the connection.
    ///
    /// # Errors
    ///
    /// Returns [`RepositoryError::Backend`] if another thread panicked while
    /// holding the lock.
    fn lock(&self) -> Result<std::sync::MutexGuard<'_, Connection>, RepositoryError> {
        self.connection
            .lock()
            .map_err(|_| RepositoryError::Backend("database lock is poisoned".to_owned()))
    }
}

impl TransactionRepository for SqliteStore {
    fn save_all(&self, transactions: &[Transaction]) -> Result<SaveOutcome, RepositoryError> {
        let mut connection = self.lock()?;
        // One SQLite transaction for the whole batch: a partial import would
        // leave the database in a state no statement file corresponds to, and
        // per-row commits are orders of magnitude slower.
        let batch = connection.transaction().map_err(backend)?;
        let mut inserted = 0;
        {
            let mut statement = batch.prepare_cached(INSERT).map_err(backend)?;
            for transaction in transactions {
                inserted += insert(&mut statement, transaction)?;
            }
        }
        batch.commit().map_err(backend)?;
        Ok(SaveOutcome {
            inserted,
            duplicates: transactions.len() - inserted,
        })
    }

    fn list(&self, query: &TransactionQuery) -> Result<Vec<Transaction>, RepositoryError> {
        let (filter, mut values) = filter_clause(query);
        let mut sql = format!("{SELECT}{filter} ORDER BY occurred_at DESC, id DESC");
        if let Some(limit) = query.limit {
            sql.push_str(" LIMIT ?");
            values.push(Value::Integer(limit as i64));
        }

        let connection = self.lock()?;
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
            // The membership is keyed by the folded category, the way every
            // other label comparison in this schema is, so the lookup goes
            // through `rust_label_key` rather than SQLite's ASCII-only
            // `lower()`. A row with no category cannot match any membership
            // and falls to the same bucket as a category in no group.
            SummaryDimension::Group => format!(
                "COALESCE((SELECT group_name FROM category_groups
                           WHERE category_key = {LABEL_KEY}(transactions.category)),
                          '{UNGROUPED}')"
            ),
            SummaryDimension::Month => "substr(occurred_at, 1, 7)".to_owned(),
            SummaryDimension::Source => "source".to_owned(),
        };
        // Currencies are never added together, so a summary is really one
        // summary per currency: they are kept apart first and sorted within.
        // Months read chronologically there; the other dimensions are most
        // useful ordered by how much was spent.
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

        let connection = self.lock()?;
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

        // Currencies are validated after the query so a corrupt row is
        // reported as corrupt rather than as a backend failure.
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
        let connection = self.lock()?;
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

    fn description_usage(&self, label: &str) -> Result<Vec<DescriptionUsage>, RepositoryError> {
        let connection = self.lock()?;
        let mut statement = connection
            .prepare(SELECT_DESCRIPTION_USAGE)
            .map_err(backend)?;
        let rows = statement
            .query_map(params![label_key(label)], |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, i64>(2)?,
                    row.get::<_, i64>(3)?,
                    row.get::<_, u64>(4)?,
                ))
            })
            .map_err(backend)?
            .collect::<Result<Vec<_>, _>>()
            .map_err(backend)?;

        // A description spanning two currencies arrives as two rows; fold them
        // into one entry carrying the totals of both.
        let mut usage: Vec<DescriptionUsage> = Vec::new();
        for (description, code, income, expense, transactions) in rows {
            let currency = Currency::new(&code).map_err(corrupt)?;
            let mut totals: Vec<Money> = [income, expense]
                .into_iter()
                .filter(|minor_units| *minor_units != 0)
                .map(|minor_units| Money::from_minor_units(minor_units, currency))
                .collect();
            // Nothing but zero-amount rows still deserves a figure.
            if totals.is_empty() {
                totals.push(Money::from_minor_units(0, currency));
            }
            match usage
                .iter_mut()
                .find(|seen| label_key(&seen.description) == label_key(&description))
            {
                Some(seen) => {
                    seen.transactions += transactions;
                    seen.totals.extend(totals);
                }
                None => usage.push(DescriptionUsage {
                    description,
                    transactions,
                    totals,
                }),
            }
        }
        usage.sort_by_key(|entry| std::cmp::Reverse(entry.transactions));
        Ok(usage)
    }

    fn recategorize(
        &self,
        rule: &CategoryRule,
        outranking: &[CategoryRule],
    ) -> Result<usize, RepositoryError> {
        let connection = self.lock()?;
        if !rule.is_condition() {
            // Nothing outranks a rule naming one description, so the plain
            // statement is the whole of it.
            return connection
                .prepare_cached(RECATEGORIZE)
                .map_err(backend)?
                .execute(params![rule.category(), rule.key()])
                .map_err(backend);
        }
        // The literals among them are answered by [`A_NAMED_DESCRIPTION`].
        let stricter = outranking
            .iter()
            .filter(|above| above.is_condition())
            .map(CategoryRule::description);
        let mut arguments = Vec::with_capacity(outranking.len() + 2);
        arguments.push(rule.category());
        arguments.push(rule.description());
        arguments.extend(stricter);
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
        let connection = self.lock()?;
        let limit = i64::try_from(limit).unwrap_or(i64::MAX);
        // The parameters are the ones `recategorize` passes, in the same
        // order, with the row limit last: one list, so the preview cannot be
        // asking a differently-shaped question.
        let stricter: Vec<&str> = if rule.is_condition() {
            outranking
                .iter()
                .filter(|above| above.is_condition())
                .map(CategoryRule::description)
                .collect()
        } else {
            Vec::new()
        };
        let key = rule.key();
        let subject: &str = if rule.is_condition() {
            rule.description()
        } else {
            &key
        };
        let category = rule.category();
        let mut arguments: Vec<&dyn rusqlite::ToSql> = vec![&category, &subject];
        arguments.extend(stricter.iter().map(|text| text as &dyn rusqlite::ToSql));

        let counting = if rule.is_condition() {
            preview_condition(stricter.len(), true)
        } else {
            preview_literal(true)
        };
        let (matched, moving): (i64, i64) = connection
            .prepare_cached(&counting)
            .map_err(backend)?
            .query_row(params_from_iter(arguments.iter().copied()), |row| {
                Ok((row.get(0)?, row.get(1)?))
            })
            .map_err(backend)?;

        let listing = if rule.is_condition() {
            preview_condition(stricter.len(), false)
        } else {
            preview_literal(false)
        };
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
        let connection = self.lock()?;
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
        let connection = self.lock()?;
        let changed = connection
            .prepare_cached(PIN_CATEGORY)
            .map_err(backend)?
            .execute(params![category, fingerprint.to_hex()])
            .map_err(backend)?;
        Ok(changed > 0)
    }

    fn release_category(&self, fingerprint: &Fingerprint) -> Result<bool, RepositoryError> {
        let connection = self.lock()?;
        let changed = connection
            .prepare_cached(RELEASE_CATEGORY)
            .map_err(backend)?
            .execute(params![fingerprint.to_hex()])
            .map_err(backend)?;
        Ok(changed > 0)
    }

    fn find(&self, fingerprint: &Fingerprint) -> Result<Option<Transaction>, RepositoryError> {
        let connection = self.lock()?;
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
        let mut connection = self.lock()?;
        // One SQLite transaction: an edit is a delete and an insert, and a
        // ledger that lost the old row without gaining the new one would be
        // worse than one that refused the edit.
        let batch = connection.transaction().map_err(backend)?;
        let removed = batch
            .execute(DELETE_TRANSACTION, params![previous.to_hex()])
            .map_err(backend)?;
        let written = {
            let mut statement = batch.prepare_cached(INSERT).map_err(backend)?;
            insert(&mut statement, transaction)?
        };
        if written == 0 {
            // `INSERT OR IGNORE` passed over a row that is already there, so
            // the edit would have merged two transactions into one. Dropping
            // the batch unwritten puts the old row back.
            return Err(RepositoryError::Backend(
                "another transaction is already stored with those details".to_owned(),
            ));
        }
        batch.commit().map_err(backend)?;
        Ok(removed > 0)
    }

    fn remove_transaction(&self, fingerprint: &Fingerprint) -> Result<bool, RepositoryError> {
        let connection = self.lock()?;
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
        let connection = self.lock()?;
        connection
            .execute(BACKUP, params![path.to_string_lossy()])
            .map_err(backend)?;
        Ok(())
    }
}

impl CategoryGroupRepository for SqliteStore {
    fn groups(&self) -> Result<Vec<CategoryGroup>, RepositoryError> {
        let connection = self.lock()?;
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
        let connection = self.lock()?;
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
        let connection = self.lock()?;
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
        let connection = self.lock()?;
        // Renamed onto a group that exists, the two become one, and the
        // spelling already stored is the one that stays.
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
        let connection = self.lock()?;
        // `OR REPLACE` because a merge can bring two categories onto one key,
        // and the primary key is what holds "one category, one group".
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
        let connection = self.lock()?;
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
        let connection = self.lock()?;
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
        let connection = self.lock()?;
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
        // Read, merge, write, in one transaction: a merge adds two plans
        // together and must not be able to lose one halfway through.
        let mut connection = self.lock()?;
        let moving = read_budgets_of(&connection, &from_key)?;
        if moving.is_empty() {
            return Ok(0);
        }
        let existing = read_budgets_of(&connection, &to_key)?;
        let named = existing
            .first()
            .map_or_else(|| to.trim().to_owned(), |budget| budget.group().to_owned());
        let written = connection.transaction().map_err(backend)?;
        {
            let mut delete = written.prepare_cached(DELETE_BUDGET).map_err(backend)?;
            let mut upsert = written.prepare_cached(UPSERT_BUDGET).map_err(backend)?;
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
        written.commit().map_err(backend)?;
        Ok(moving.len())
    }

    fn income(&self, month: Month) -> Result<Option<Money>, RepositoryError> {
        let connection = self.lock()?;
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
        let connection = self.lock()?;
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

/// Every budget filed under one group key.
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
        let connection = self.lock()?;
        connection
            .prepare_cached(SELECT_SETTING)
            .map_err(backend)?
            .query_one(params![key], |row| row.get(0))
            .optional()
            .map_err(backend)
    }

    fn set_setting(&self, key: &str, value: Option<&str>) -> Result<(), RepositoryError> {
        let connection = self.lock()?;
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
        let mut connection = self.lock()?;
        let day = rate::format_day(table.on());
        // One transaction for the whole table: a reading is one fact about one
        // morning, and half of it stored would be a day nobody could trust.
        let written = connection.transaction().map_err(backend)?;
        let mut stored = 0;
        {
            let mut statement = written.prepare_cached(UPSERT_RATE).map_err(backend)?;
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
        written.commit().map_err(backend)?;
        Ok(stored)
    }

    fn rate_near(
        &self,
        base: Currency,
        quote: Currency,
        on: Date,
    ) -> Result<Option<(ExchangeRate, Date)>, RepositoryError> {
        let connection = self.lock()?;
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
        // The statement matches the pair in either order, so which way round
        // the stored rate runs is read back from the row rather than assumed.
        let (held_base, held_quote) = if stored_base == base.as_str() {
            (base, quote)
        } else {
            (quote, base)
        };
        let rate = ExchangeRate::new(held_base, held_quote, units).map_err(corrupt)?;
        Ok(Some((rate, day)))
    }
}

impl CategoryVocabularyRepository for SqliteStore {
    fn categories(&self) -> Result<Vec<Category>, RepositoryError> {
        let connection = self.lock()?;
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
        let connection = self.lock()?;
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
        let mut connection = self.lock()?;
        // The category and the alias that makes it answer to its own name are
        // one decision, so they are written together.
        let batch = connection.transaction().map_err(backend)?;
        let key = category.key();
        batch
            .prepare_cached(UPSERT_CATEGORY)
            .map_err(backend)?
            .execute(params![key, category.name()])
            .map_err(backend)?;
        batch
            .prepare_cached(INSERT_IDENTITY_ALIAS)
            .map_err(backend)?
            .execute(params![key, category.name()])
            .map_err(backend)?;
        batch.commit().map_err(backend)
    }

    fn save_alias(&self, alias: &CategoryAlias) -> Result<(), RepositoryError> {
        let connection = self.lock()?;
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
        let mut connection = self.lock()?;
        // Moving the labels, dropping the old category and keeping its name
        // resolving are one decision: half of it would leave labels pointing
        // at a category that no longer exists, or a category with no labels.
        let batch = connection.transaction().map_err(backend)?;
        let (source, target) = (from.key(), to.key());
        batch
            .prepare_cached(UPSERT_CATEGORY_NAME)
            .map_err(backend)?
            .execute(params![target, to.name()])
            .map_err(backend)?;
        if source != target {
            batch
                .prepare_cached(MOVE_ALIASES)
                .map_err(backend)?
                .execute(params![target, source])
                .map_err(backend)?;
            batch
                .prepare_cached(DELETE_CATEGORY)
                .map_err(backend)?
                .execute(params![source])
                .map_err(backend)?;
            batch
                .prepare_cached(UPSERT_ALIAS)
                .map_err(backend)?
                .execute(params![source, from.name(), target])
                .map_err(backend)?;
        }
        // The new name answers for itself, whatever it answered to before:
        // this is what claims a name back from a merge it was folded into.
        batch
            .prepare_cached(UPSERT_ALIAS)
            .map_err(backend)?
            .execute(params![target, to.name(), target])
            .map_err(backend)?;
        batch.commit().map_err(backend)
    }

    fn remove_category(&self, category: &Category) -> Result<bool, RepositoryError> {
        let connection = self.lock()?;
        let removed = connection
            .prepare_cached(DELETE_CATEGORY)
            .map_err(backend)?
            .execute(params![category.key()])
            .map_err(backend)?;
        Ok(removed > 0)
    }

    fn remove_alias(&self, label: &str) -> Result<bool, RepositoryError> {
        let connection = self.lock()?;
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
        let connection = self.lock()?;
        let mut statement = connection.prepare(SELECT_RULES).map_err(backend)?;
        let rows = statement
            .query_map([], |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, bool>(2)?,
                ))
            })
            .map_err(backend)?;
        rows.collect::<Result<Vec<_>, _>>()
            .map_err(backend)?
            .iter()
            .map(|(description, category, is_pattern)| {
                CategoryRule::matching(description, category, matching(*is_pattern))
                    .map_err(corrupt)
            })
            .collect()
    }

    fn save(&self, rule: &CategoryRule) -> Result<(), RepositoryError> {
        let connection = self.lock()?;
        connection
            .prepare_cached(UPSERT_RULE)
            .map_err(backend)?
            .execute(params![
                rule.key(),
                rule.description(),
                rule.category(),
                rule.is_condition()
            ])
            .map_err(backend)?;
        Ok(())
    }

    fn remove(&self, description: &str, matching: Matching) -> Result<bool, RepositoryError> {
        let condition = matches!(matching, Matching::Condition);
        // A condition is stored as written; only a description is folded.
        let key = if condition {
            description.trim().to_owned()
        } else {
            label_key(description)
        };
        let connection = self.lock()?;
        let removed = connection
            .prepare_cached(DELETE_RULE)
            .map_err(backend)?
            .execute(params![key, condition])
            .map_err(backend)?;
        Ok(removed > 0)
    }

    fn reassign(&self, alias: &CategoryAlias) -> Result<usize, RepositoryError> {
        let connection = self.lock()?;
        connection
            .prepare_cached(RELABEL_RULES)
            .map_err(backend)?
            .execute(params![alias.category(), alias.key()])
            .map_err(backend)
    }
}

/// A [`SummaryRow`] whose currency is still raw text, as SQLite returns it.
struct RawSummaryRow {
    /// Value of the grouping dimension.
    group: String,
    /// Currency code as stored.
    currency: String,
    /// Sum of positive amounts.
    income_minor: i64,
    /// Magnitude of the sum of negative amounts.
    expense_minor: i64,
    /// Rows in the group.
    count: u64,
}

/// Build the shared `WHERE` clause of listings and summaries.
///
/// Returns the clause (empty when unfiltered) and its bind values in order.
/// `column IN (?, ?, …)` for `count` values, or nothing when there are none.
///
/// An empty list is not an impossible filter: it is no filter at all, which is
/// what "any" means on every one of these.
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
        // An uncategorised row carries no category, so no exclusion names it;
        // without the null check SQL would drop it, `NOT IN` being unknown
        // rather than true.
        clauses.push(format!("(category IS NULL OR {LABEL_KEY}(category) <> ?)"));
        values.push(Value::Text(excluded));
    }
    for excluded in query
        .exclude_descriptions
        .iter()
        .map(|text| label_key(text))
        .filter(|key| !key.is_empty())
    {
        // Folded on both sides, so `переводы` finds `Переводы`; every clause
        // has to hold, which is what makes the list read as "none of these".
        clauses.push(format!("{LABEL_KEY}(description) NOT LIKE '%' || ? || '%'"));
        values.push(Value::Text(excluded));
    }
    if !query.categories.is_empty() {
        // Folded on both sides, so a filter picked from the page's list finds
        // every spelling of it that a bank ever wrote.
        let holes = vec![format!("{LABEL_KEY}(?)"); query.categories.len()].join(", ");
        clauses.push(format!("{LABEL_KEY}(category) IN ({holes})"));
        values.extend(query.categories.iter().cloned().map(Value::Text));
    }
    if !query.groups.is_empty() {
        // Membership rather than a name on the row: the group lives in
        // `category_groups`, so this asks whether the row's category is in
        // one of the named groups. A row with no category matches no
        // membership and is left out, which is what asking for a group means.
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

/// Rebuild a domain transaction from a stored row.
///
/// The fingerprint is recomputed by the builder rather than read back: it is a
/// pure function of the columns it hashes, so a round trip cannot change it.
///
/// # Errors
///
/// Returns [`RepositoryError::Corrupt`] if a column holds a value the domain
/// rejects, and [`RepositoryError::Backend`] if a column cannot be read.
/// Bind one transaction onto a prepared [`INSERT`] and run it.
///
/// Shared by storing a batch and by putting an edited row back, so the two can
/// never drift apart over which columns a transaction is made of.
///
/// # Errors
///
/// Returns [`RepositoryError::Backend`] if SQLite rejects the write.
fn insert(
    statement: &mut rusqlite::CachedStatement<'_>,
    transaction: &Transaction,
) -> Result<usize, RepositoryError> {
    let amount = transaction.amount();
    let original = transaction.original_amount();
    // Bound here so the `&str` below borrows a local rather than a temporary
    // that would not outlive the argument list.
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

/// Register [`LABEL_KEY`], exposing the domain's label folding to SQL.
///
/// This is what makes `--category супермаркеты` find `Супермаркеты` and a
/// category rule match a description whose spacing changed between exports:
/// the same function decides label identity in Rust and in the database.
///
/// # Errors
///
/// Returns [`RepositoryError::Backend`] if the function cannot be registered.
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

/// Register [`CONDITION`], so a rule's sentence selects rows inside SQLite.
///
/// The condition is read once and cached against the argument, so a statement
/// that scans a table parses the sentence once rather than once per row. The
/// row's fields arrive in the order [`RECATEGORIZE_CONDITION`] passes them;
/// what the language may ask about is decided in [`bms_domain::Facts`], and
/// this is the only place the two have to agree.
///
/// # Errors
///
/// Returns [`RepositoryError::Backend`] if the function cannot be registered.
fn register_condition(connection: &Connection) -> Result<(), RepositoryError> {
    /// Fields of a row, plus the condition itself.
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

                // A currency the domain cannot read is a corrupt row, and a
                // corrupt row matches nothing rather than stopping the update.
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

/// The matching a stored rule was written with.
const fn matching(is_condition: bool) -> Matching {
    if is_condition {
        Matching::Condition
    } else {
        Matching::Literal
    }
}

/// Bring the database up to the newest schema version.
///
/// Each migration runs in its own transaction and bumps `user_version`, so an
/// interrupted upgrade leaves a consistent database that resumes where it
/// stopped.
///
/// # Errors
///
/// Returns [`RepositoryError::Backend`] if a migration fails, or if the file
/// was written by a build with more migrations than this one has.
fn migrate(connection: &Connection) -> Result<(), RepositoryError> {
    let applied: i64 = connection
        .query_row("PRAGMA user_version", [], |row| row.get(0))
        .map_err(backend)?;
    let applied = usize::try_from(applied).map_err(backend)?;
    if applied > MIGRATIONS.len() {
        return Err(RepositoryError::Backend(format!(
            "database schema version {applied} is newer than supported version {}",
            MIGRATIONS.len()
        )));
    }
    for (index, migration) in MIGRATIONS.iter().enumerate().skip(applied) {
        connection
            .execute_batch(&format!(
                "BEGIN; {migration} PRAGMA user_version = {}; COMMIT;",
                index + 1
            ))
            .map_err(backend)?;
    }
    Ok(())
}

/// Wrap a SQLite failure.
fn backend(error: impl std::fmt::Display) -> RepositoryError {
    RepositoryError::Backend(error.to_string())
}

/// Wrap a domain rejection of stored data.
fn corrupt(error: impl std::fmt::Display) -> RepositoryError {
    RepositoryError::Corrupt(error.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The version a freshly prepared database reports.
    fn version(store: &SqliteStore) -> i64 {
        store
            .lock()
            .expect("the lock is held by nobody")
            .query_row("PRAGMA user_version", [], |row| row.get(0))
            .expect("the pragma is readable")
    }

    #[test]
    fn a_new_database_is_migrated_to_the_newest_version() {
        let store = SqliteStore::in_memory().expect("in-memory database opens");

        assert_eq!(version(&store), MIGRATIONS.len() as i64);
        // Both tables exist, so every migration ran.
        let connection = store.lock().expect("the lock is held by nobody");
        connection
            .query_row("SELECT count(*) FROM category_rules", [], |row| {
                row.get::<_, i64>(0)
            })
            .expect("the rules table exists");
        connection
            .query_row(
                "SELECT operation_type FROM transactions LIMIT 1",
                [],
                |row| row.get::<_, Option<String>>(0),
            )
            .or_else(|error| match error {
                rusqlite::Error::QueryReturnedNoRows => Ok(None),
                other => Err(other),
            })
            .expect("the operation type column exists");
    }

    #[test]
    fn migrating_again_changes_nothing() {
        let store = SqliteStore::in_memory().expect("in-memory database opens");
        let connection = store.lock().expect("the lock is held by nobody");

        migrate(&connection).expect("a migrated database needs no work");

        assert_eq!(
            connection
                .query_row("PRAGMA user_version", [], |row| row.get::<_, i64>(0))
                .expect("readable"),
            MIGRATIONS.len() as i64
        );
    }

    #[test]
    fn a_database_from_a_newer_build_is_refused() {
        let connection = Connection::open_in_memory().expect("in-memory database opens");
        connection
            .execute_batch("PRAGMA user_version = 99;")
            .expect("the pragma is writable");

        let error = migrate(&connection).expect_err("a newer schema cannot be understood");

        assert!(error.to_string().contains("newer than supported"));
    }

    #[test]
    fn an_older_database_is_upgraded_in_place() {
        // A database as the first release wrote it.
        let connection = Connection::open_in_memory().expect("in-memory database opens");
        // Migrations call into the domain's label folding, which the store
        // registers before it migrates.
        register_label_key(&connection).expect("the function registers");
        connection
            .execute_batch(&format!(
                "BEGIN; {SCHEMA_V1} PRAGMA user_version = 1; COMMIT;"
            ))
            .expect("the original schema applies");
        connection
            .execute_batch(
                "INSERT INTO transactions (
                     fingerprint, source, occurred_at, amount_minor, currency, description,
                     category, include_in_analytics, imported_at
                 ) VALUES ('abc', 'demo', '2026-07-19 00:18:36', -2000, 'EUR',
                           'MARKETPAY*FRESH', 'Безналичная оплата', 1, '2026-07-20 10:00:00');",
            )
            .expect("a v1 row inserts");

        migrate(&connection).expect("the upgrade applies");

        // The row survives, with an empty operation type.
        let (description, operation_type): (String, Option<String>) = connection
            .query_row(
                "SELECT description, operation_type FROM transactions",
                [],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .expect("the row is still readable");
        assert_eq!(description, "MARKETPAY*FRESH");
        assert_eq!(operation_type, None);
        // The bank's label on that row is left alone: deciding what it means
        // is exactly what a review is for.
        assert_eq!(
            connection
                .query_row("SELECT count(*) FROM categories", [], |row| row
                    .get::<_, i64>(0))
                .expect("the vocabulary table exists"),
            0
        );
    }

    #[test]
    fn a_row_from_a_bank_nobody_parses_was_written_by_hand() {
        // A database as the release before the flag wrote it.
        let connection = Connection::open_in_memory().expect("in-memory database opens");
        register_label_key(&connection).expect("the function registers");
        let before: String = MIGRATIONS[..5].concat();
        connection
            .execute_batch(&format!("BEGIN; {before} PRAGMA user_version = 5; COMMIT;"))
            .expect("the previous schema applies");
        connection
            .execute_batch(
                "INSERT INTO transactions (
                     fingerprint, source, occurred_at, amount_minor, currency, description,
                     include_in_analytics, imported_at
                 ) VALUES
                     ('abc', 'demo', '2026-07-19 00:18:36', -2000, 'EUR', 'MARKETPAY', 1, 'now'),
                     ('def', 'наличные', '2026-10-03 00:00:00', -1250, 'EUR', 'Рынок', 1, 'now');",
            )
            .expect("both rows insert");

        migrate(&connection).expect("the upgrade applies");

        let flagged = |fingerprint: &str| -> bool {
            connection
                .query_row(
                    "SELECT manual FROM transactions WHERE fingerprint = ?1",
                    params![fingerprint],
                    |row| row.get::<_, bool>(0),
                )
                .expect("the row is still readable")
        };
        // `bms import` refuses a bank it cannot read, so nothing but a person
        // can have written the second row.
        assert!(!flagged("abc"), "a parsed bank's row is the bank's record");
        assert!(flagged("def"), "and this one can only have been typed");
    }

    #[test]
    fn rules_written_before_patterns_existed_stay_descriptions() {
        // A database as the third release wrote it: rules with no notion of
        // how they match.
        let connection = Connection::open_in_memory().expect("in-memory database opens");
        register_label_key(&connection).expect("the function registers");
        connection
            .execute_batch(&format!(
                "BEGIN; {SCHEMA_V1} {SCHEMA_V2} {SCHEMA_V3} PRAGMA user_version = 3; COMMIT;"
            ))
            .expect("the first three schemas apply");
        connection
            .execute_batch(
                "INSERT INTO category_rules (description_key, description, category, updated_at)
                 VALUES ('uber* trip-4821', 'Uber* TRIP-4821', 'Такси',
                         '2026-07-20 10:00:00');",
            )
            .expect("a v3 rule inserts");

        migrate(&connection).expect("the upgrade applies");

        let (description, is_pattern): (String, bool) = connection
            .query_row(
                "SELECT description, is_pattern FROM category_rules",
                [],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .expect("the rule survives the rebuild");
        assert_eq!(description, "Uber* TRIP-4821");
        assert!(!is_pattern, "every rule written until now named a merchant");
    }

    #[test]
    fn a_rule_that_was_a_bare_pattern_becomes_the_condition_it_meant() {
        // A database as the release before conditions wrote it: a pattern is
        // a regular expression and nothing else.
        let connection = Connection::open_in_memory().expect("in-memory database opens");
        register_label_key(&connection).expect("the function registers");
        let before: String = MIGRATIONS[..6].concat();
        connection
            .execute_batch(&format!("BEGIN; {before} PRAGMA user_version = 6; COMMIT;"))
            .expect("the previous schemas apply");
        connection
            .execute_batch(
                r#"INSERT INTO category_rules
                       (description_key, description, category, is_pattern, updated_at)
                   VALUES ('Uber\*.*', 'Uber\*.*', 'Такси', 1, 'then'),
                          ('Кафе "Пушкин"', 'Кафе "Пушкин"', 'Кафе', 1, 'then'),
                          ('магазин 21', 'Магазин 21', 'Продукты', 0, 'then');"#,
            )
            .expect("three v6 rules insert");

        migrate(&connection).expect("the upgrade applies");

        let mut statement = connection
            .prepare(
                "SELECT description, description_key, is_pattern FROM category_rules
                      ORDER BY category",
            )
            .expect("readable");
        let rules: Vec<(String, String, bool)> = statement
            .query_map([], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)))
            .expect("readable")
            .collect::<Result<_, _>>()
            .expect("readable");

        // Ordered by category: Кафе, Продукты, Такси.
        // The pattern now says what it always meant, and its key with it.
        assert_eq!(
            rules[2],
            (
                r#"description like "Uber\*.*""#.to_owned(),
                r#"description like "Uber\*.*""#.to_owned(),
                true
            )
        );
        // A pattern holding a quote of its own is escaped on the way in, so
        // the reader gets the expression back exactly as it was.
        assert_eq!(rules[0].0, r#"description like "Кафе \"Пушкин\"""#);
        // A plain description is left alone.
        assert_eq!(
            rules[1],
            ("Магазин 21".to_owned(), "магазин 21".to_owned(), false)
        );

        // And every rewritten rule reads, which is the point of rewriting.
        for (written, _, is_condition) in &rules {
            if *is_condition {
                Condition::parse(written).unwrap_or_else(|error| panic!("`{written}`: {error}"));
            }
        }
    }

    #[test]
    fn rules_from_the_previous_release_seed_the_vocabulary() {
        // A database as the second release wrote it, holding a rule the owner
        // answered at import time.
        let connection = Connection::open_in_memory().expect("in-memory database opens");
        register_label_key(&connection).expect("the function registers");
        connection
            .execute_batch(&format!(
                "BEGIN; {SCHEMA_V1} {SCHEMA_V2} PRAGMA user_version = 2; COMMIT;"
            ))
            .expect("the first two schemas apply");
        connection
            .execute_batch(
                "INSERT INTO category_rules (description_key, description, category, updated_at)
                 VALUES ('marketpay*fresh', 'MARKETPAY*FRESH', 'Путешествия',
                         '2026-07-20 10:00:00');",
            )
            .expect("a v2 rule inserts");

        migrate(&connection).expect("the upgrade applies");

        // A category the owner typed is approved as it stands, and answers to
        // its own name.
        let (name, label): (String, String) = connection
            .query_row(
                "SELECT categories.name, aliases.label
                 FROM categories
                 JOIN category_aliases AS aliases ON aliases.name_key = categories.name_key",
                [],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .expect("the vocabulary was seeded from the rules");
        assert_eq!(
            (name.as_str(), label.as_str()),
            ("Путешествия", "Путешествия")
        );
    }
}
