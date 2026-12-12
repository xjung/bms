//! Ports: the traits and data shapes through which the application talks to
//! the outside world.
//!
//! Every trait here is implemented by a driven adapter (SQLite, a CSV reader,
//! a progress bar) and consumed by the use cases. The application never names
//! a concrete adapter, which is what keeps the hexagon closed.

use std::collections::HashMap;
use std::path::Path;
use std::str::FromStr;

use bms_domain::{
    Budget, Category, CategoryAlias, CategoryGroup, CategoryRule, Currency, ExchangeRate,
    Fingerprint, Matching, Money, Month, RateTable, Source, Transaction, TransactionKind,
};
use thiserror::Error;
use time::{Date, PrimitiveDateTime};

/// Failure to obtain the raw bytes of a statement.
#[derive(Debug, Error)]
pub enum ReaderError {
    /// The statement could not be read from its location.
    #[error("cannot read `{location}`: {detail}")]
    Unavailable {
        /// Human readable location of the statement.
        location: String,
        /// Underlying cause reported by the adapter.
        detail: String,
    },
    /// The statement held no bytes.
    #[error("`{0}` is empty")]
    Empty(String),
}

/// Failure to turn statement bytes into transactions.
///
/// Only whole-file problems are errors: a single unparseable record is
/// reported as a [`SkippedRecord`] so one bad line never costs a whole import.
#[derive(Debug, Error)]
pub enum ParseError {
    /// The bytes were not valid text in any supported encoding.
    #[error("cannot decode statement text: {0}")]
    Decode(String),
    /// A column the adapter cannot work without is absent.
    #[error("statement has no `{0}` column")]
    MissingColumn(String),
    /// The statement structure itself is unusable.
    #[error("malformed statement: {0}")]
    Malformed(String),
    /// Nothing that looks like a transaction was found.
    #[error("statement contains no transactions")]
    Empty,
}

/// Failure of the storage adapter.
#[derive(Debug, Error)]
pub enum RepositoryError {
    /// The storage backend rejected an operation.
    #[error("storage failure: {0}")]
    Backend(String),
    /// A stored row could not be mapped back onto the domain model.
    #[error("stored transaction is corrupt: {0}")]
    Corrupt(String),
}

/// A record the parser recognised but could not use.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SkippedRecord {
    /// The raw record text, truncated by the adapter if long.
    pub raw: String,
    /// Why the record was skipped.
    pub reason: String,
}

impl SkippedRecord {
    const MAX_RAW: usize = 160;

    /// Record a skip, collapsing the record onto one line and truncating it.
    #[must_use]
    pub fn new(raw: impl AsRef<str>, reason: impl Into<String>) -> Self {
        let collapsed = raw
            .as_ref()
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ");
        Self {
            raw: collapsed.chars().take(Self::MAX_RAW).collect(),
            reason: reason.into(),
        }
    }
}

/// Everything one statement file yielded.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ParsedStatement {
    /// Transactions ready to be stored.
    pub transactions: Vec<Transaction>,
    /// Records that were recognised but unusable.
    pub skipped: Vec<SkippedRecord>,
}

/// Source of statement bytes, keeping file system access out of the use cases.
pub trait StatementReader: Send + Sync {
    /// Read the whole statement located at `path`.
    ///
    /// # Errors
    ///
    /// Returns [`ReaderError`] if the location cannot be read or is empty.
    fn read(&self, path: &Path) -> Result<Vec<u8>, ReaderError>;
}

/// One field of the universal statement format.
///
/// The storage-backed fields spell the same as the columns of the universal
/// CSV format itself, so a file already in that format needs no matching.
/// `Status` stores nothing: matching it asks the parser to drop rows the bank
/// has not settled yet, which is a fact about the row, not a column of it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Field {
    /// When the operation was performed; mandatory.
    OccurredAt,
    /// When the operation was booked, when reported separately.
    BookedAt,
    /// Where the line came from; mandatory, chosen or matched.
    Source,
    /// Account name.
    Account,
    /// Masked card number.
    Card,
    /// Merchant or counterparty text.
    Description,
    /// The bank's own name for the kind of operation.
    OperationType,
    /// Category label as the statement spells it.
    Category,
    /// Signed amount in the account's currency; mandatory.
    Amount,
    /// The currency of [`Field::Amount`].
    Currency,
    /// Signed amount in the operation's currency, when it differs.
    OriginalAmount,
    /// The currency of [`Field::OriginalAmount`].
    OriginalCurrency,
    /// Where the operation happened.
    City,
    /// Merchant category code.
    Mcc,
    /// A settlement status; rows that are not settled are skipped.
    Status,
}

impl Field {
    /// Every field, in the order the matching table shows them.
    pub const ALL: [Self; 15] = [
        Self::OccurredAt,
        Self::BookedAt,
        Self::Source,
        Self::Account,
        Self::Card,
        Self::Description,
        Self::OperationType,
        Self::Category,
        Self::Amount,
        Self::Currency,
        Self::OriginalAmount,
        Self::OriginalCurrency,
        Self::City,
        Self::Mcc,
        Self::Status,
    ];

    /// The column name this field has in the universal format itself.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::OccurredAt => "occurred_at",
            Self::BookedAt => "booked_at",
            Self::Source => "source",
            Self::Account => "account",
            Self::Card => "card",
            Self::Description => "description",
            Self::OperationType => "operation_type",
            Self::Category => "category",
            Self::Amount => "amount",
            Self::Currency => "currency",
            Self::OriginalAmount => "original_amount",
            Self::OriginalCurrency => "original_currency",
            Self::City => "city",
            Self::Mcc => "mcc",
            Self::Status => "status",
        }
    }
}

impl FromStr for Field {
    type Err = String;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        Self::ALL
            .into_iter()
            .find(|field| field.as_str() == value.trim())
            .ok_or_else(|| format!("`{value}` is not a field of the universal format"))
    }
}

/// Where one field's value comes from: a column of the imported file, or a
/// constant filled into every row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Binding {
    /// The file column with this header, matched ignoring case and spacing.
    Column(String),
    /// The same value in every row.
    Constant(String),
}

impl Binding {
    /// The column header, if this binding names one.
    #[must_use]
    pub fn as_column(&self) -> Option<&str> {
        match self {
            Self::Column(header) => Some(header),
            Self::Constant(_) => None,
        }
    }

    /// The constant's text, if this binding is one.
    #[must_use]
    pub fn as_constant(&self) -> Option<&str> {
        match self {
            Self::Constant(value) => Some(value),
            Self::Column(_) => None,
        }
    }
}

/// How one import maps a file onto the universal format: which file column (or
/// constant) fills each field, and the source every row is recorded under when
/// one was chosen outright.
#[derive(Debug, Clone, Default)]
pub struct ImportPlan {
    source: Option<Source>,
    bindings: HashMap<Field, Binding>,
}

impl ImportPlan {
    /// A plan from a run-wide source and the given field bindings.
    #[must_use]
    pub fn new(source: Option<Source>, bindings: HashMap<Field, Binding>) -> Self {
        Self { source, bindings }
    }

    /// The plan a file already in the universal format needs: every field read
    /// from the column that spells its own name.
    #[must_use]
    pub fn identity() -> Self {
        Self::new(
            None,
            Field::ALL
                .into_iter()
                .map(|field| (field, Binding::Column(field.as_str().to_owned())))
                .collect(),
        )
    }

    /// The same plan, recording every row under `source` instead of the file's
    /// own `source` column.
    #[must_use]
    pub fn with_source(self, source: Source) -> Self {
        Self {
            source: Some(source),
            ..self
        }
    }

    /// The source every row is recorded under, when one was chosen.
    #[must_use]
    pub fn source(&self) -> Option<&Source> {
        self.source.as_ref()
    }

    /// The binding for `field`, if the plan names one.
    #[must_use]
    pub fn binding(&self, field: Field) -> Option<&Binding> {
        self.bindings.get(&field)
    }

    /// The file column `field` is read from, if it is read from one.
    #[must_use]
    pub fn column(&self, field: Field) -> Option<&str> {
        self.bindings.get(&field).and_then(Binding::as_column)
    }

    /// The constant filled into `field`, if there is one.
    #[must_use]
    pub fn constant(&self, field: Field) -> Option<&str> {
        self.bindings.get(&field).and_then(Binding::as_constant)
    }

    /// Whether the plan can import anything.
    ///
    /// Amounts and timestamps are facts about single rows, so they cannot be
    /// constants; and a source must come from somewhere, or every row would
    /// arrive unnamed.
    ///
    /// # Errors
    ///
    /// Returns a message meant for the person who built the plan.
    pub fn validate(&self) -> Result<(), String> {
        for field in [Field::Amount, Field::OccurredAt] {
            if self.column(field).is_none() {
                return Err(format!(
                    "the `{}` field must be matched to a file column",
                    field.as_str()
                ));
            }
        }
        if self.source.is_none() && self.column(Field::Source).is_none() {
            return Err(
                "a source must be chosen, or the file's own `source` column matched".to_owned(),
            );
        }
        Ok(())
    }
}

/// Parser for the universal statement format: one format for every bank, with
/// the file's own columns mapped onto it by an [`ImportPlan`].
pub trait StatementParser: Send + Sync {
    /// Turn raw statement bytes into domain transactions.
    ///
    /// # Errors
    ///
    /// Returns [`ParseError`] when the statement as a whole cannot be read.
    fn parse(&self, plan: &ImportPlan, bytes: &[u8]) -> Result<ParsedStatement, ParseError>;
}

/// Outcome of storing a batch of transactions.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct SaveOutcome {
    /// Rows newly written.
    pub inserted: usize,
    /// Rows already present, identified by fingerprint.
    pub duplicates: usize,
}

/// Filter applied when reading transactions back.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TransactionQuery {
    /// Earliest operation timestamp to include, inclusive.
    pub from: Option<PrimitiveDateTime>,
    /// Latest operation timestamp to include, inclusive.
    pub to: Option<PrimitiveDateTime>,
    /// Restrict to any of these banks; an empty list means every bank.
    ///
    /// A list rather than one value because "groceries or restaurants, in
    /// euros or dong" is a question a person actually asks. Every list here
    /// reads as "any of these", and the lists are combined with "and".
    pub sources: Vec<Source>,
    /// Restrict to any of these category labels, matched through
    /// [`bms_domain::label_key`].
    pub categories: Vec<String>,
    /// Restrict to rows whose category belongs to any of these budget
    /// groups, matched through [`bms_domain::label_key`].
    ///
    /// Membership, not spelling: a group names several categories and this
    /// asks for all of them at once, which is the point of having groups.
    /// A row in no group matches no name here, so it is left out — the same
    /// way an uncategorised row is left out by a category filter.
    pub groups: Vec<String>,
    /// Restrict to any of these currencies of the account amount.
    pub currencies: Vec<Currency>,
    /// Restrict to income or expense.
    pub kind: Option<TransactionKind>,
    /// Drop rows whose category is any of these, matched through
    /// [`bms_domain::label_key`].
    ///
    /// Uncategorised rows are kept: they carry no category, so no exclusion
    /// can name them.
    pub exclude_categories: Vec<String>,
    /// Drop rows whose description contains any of these, matched through
    /// [`bms_domain::label_key`].
    ///
    /// A report of what was spent is not a report of money moved: this is how
    /// transfers between the owner's own accounts, and anything else that is
    /// bookkeeping rather than spending, are kept out of it. Blank entries are
    /// ignored, so an empty box in a form does not exclude everything.
    pub exclude_descriptions: Vec<String>,
    /// Drop rows the bank excludes from analytics, such as transfers between
    /// the owner's own accounts.
    pub analytics_only: bool,
    /// Maximum number of rows to return; ignored when summarising.
    pub limit: Option<usize>,
}

/// The dimension a summary groups by.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SummaryDimension {
    /// Group by bank supplied category label.
    Category,
    /// Group by the budget group the category belongs to.
    ///
    /// The same membership the Budget page plans against, so a report by
    /// group and a month's plan are about the same thing. A category in no
    /// group, and a row with no category, fall together into one bucket
    /// rather than disappearing.
    Group,
    /// Group by calendar month of the operation.
    Month,
    /// Group by bank.
    Source,
}

impl SummaryDimension {
    /// Column header for this dimension.
    #[must_use]
    pub const fn as_str(&self) -> &'static str {
        match self {
            Self::Category => "category",
            Self::Group => "group",
            Self::Month => "month",
            Self::Source => "source",
        }
    }
}

/// A summary request: the same filter as a listing, plus a grouping.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SummaryQuery {
    /// Which transactions to include.
    pub filter: TransactionQuery,
    /// How to group them.
    pub group_by: SummaryDimension,
}

/// One aggregated group of transactions.
///
/// Amounts stay in minor units and are never mixed across currencies: a group
/// with both `EUR` and `RUB` rows produces one row per currency.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SummaryRow {
    /// Value of the grouping dimension, e.g. a category name or `2026-07`.
    pub group: String,
    /// Currency of the aggregated amounts.
    pub currency: Currency,
    /// Sum of positive amounts, in minor units.
    pub income_minor: i64,
    /// Sum of negative amounts as a positive magnitude, in minor units.
    pub expense_minor: i64,
    /// Number of transactions in the group.
    pub count: u64,
}

impl SummaryRow {
    /// Income less expenses, in minor units.
    #[must_use]
    pub const fn net_minor(&self) -> i64 {
        self.income_minor - self.expense_minor
    }
}

/// One transaction a rule's sentence is true of.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RuleMatch {
    /// The transaction as stored.
    pub transaction: Transaction,
    /// Whether saving the rule would actually change this row's category.
    ///
    /// False when a stricter rule has already claimed the row, when it is
    /// pinned, or when it already carries the category the rule assigns. The
    /// row is still listed: "this matches but stays where it is" is the
    /// answer somebody testing a rule most needs to see.
    pub would_move: bool,
}

/// What a rule would do to the history already stored.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RuleMatches {
    /// The first rows, newest first, up to the limit asked for.
    pub rows: Vec<RuleMatch>,
    /// How many rows the sentence is true of, the limit notwithstanding.
    pub matched: usize,
    /// How many of those saving the rule would move.
    pub moving: usize,
}

/// Persistence port for transactions.
pub trait TransactionRepository: Send + Sync {
    /// Store a batch, ignoring transactions already present.
    ///
    /// Implementations must be idempotent with respect to
    /// [`bms_domain::Fingerprint`] and should write the batch atomically.
    ///
    /// # Errors
    ///
    /// Returns [`RepositoryError`] if the backend rejects the write.
    fn save_all(&self, transactions: &[Transaction]) -> Result<SaveOutcome, RepositoryError>;

    /// Read transactions matching `query`, newest operation first.
    ///
    /// # Errors
    ///
    /// Returns [`RepositoryError`] on backend failure or corrupt rows.
    fn list(&self, query: &TransactionQuery) -> Result<Vec<Transaction>, RepositoryError>;

    /// Aggregate transactions matching `query.filter`.
    ///
    /// # Errors
    ///
    /// Returns [`RepositoryError`] on backend failure.
    fn summarize(&self, query: &SummaryQuery) -> Result<Vec<SummaryRow>, RepositoryError>;

    /// Every category label in use, with how many transactions carry it, most
    /// used first.
    ///
    /// One entry per spelling: folding them together is the vocabulary
    /// report's job, which needs to see that `Кафе` and `кафе` are two
    /// spellings of one label.
    ///
    /// # Errors
    ///
    /// Returns [`RepositoryError`] on backend failure.
    fn category_usage(&self) -> Result<Vec<CategoryUsage>, RepositoryError>;

    /// Apply `rule` to transactions already stored, returning how many changed.
    ///
    /// Matching follows the rule: one description through
    /// [`bms_domain::label_key`], or every transaction its condition is true
    /// of. Rows that already carry the rule's category are left alone and not
    /// counted, and so are rows pinned by [`Self::pin_category`].
    ///
    /// # Arguments
    ///
    /// * `rule` - the rule to apply
    /// * `outranking` - the rules whose decision comes before this one's, from
    ///   [`bms_domain::RuleMap::outranking`]. A row any of them covers is
    ///   theirs and must be left alone, so that a rule written late does not
    ///   claim what a stricter rule already decided. An import walks the rules
    ///   in order and so never needs this; applying one rule to a history
    ///   already stored is the case that does.
    ///
    /// # Errors
    ///
    /// Returns [`RepositoryError`] on backend failure.
    fn recategorize(
        &self,
        rule: &CategoryRule,
        outranking: &[CategoryRule],
    ) -> Result<usize, RepositoryError>;

    /// What [`Self::recategorize`] would do, without doing it.
    ///
    /// The same question asked the same way: a row counts as matched when the
    /// rule's sentence is true of it, and as moving when the rule would
    /// actually claim it — which is a narrower thing, because a stricter
    /// rule's rows stay that rule's, a pinned row answers to nobody, and a row
    /// already in the category has nowhere to move to. Reporting only the
    /// first number would overstate what saving does, sometimes by most of it.
    ///
    /// # Arguments
    ///
    /// * `rule` - the rule to try
    /// * `outranking` - as [`Self::recategorize`] takes it
    /// * `limit` - how many rows to return; the counts cover every match,
    ///   not only the rows returned
    ///
    /// # Errors
    ///
    /// Returns [`RepositoryError`] on backend failure.
    fn matching(
        &self,
        rule: &CategoryRule,
        outranking: &[CategoryRule],
        limit: usize,
    ) -> Result<RuleMatches, RepositoryError>;

    /// Set the category of one transaction by hand and pin it there.
    ///
    /// A pinned row is the one place a category belongs to the row rather than
    /// to the merchant, which is what settles the case of one counterparty
    /// sending money for two different reasons. Implementations must keep
    /// [`Self::recategorize`] off it afterwards, and must still let
    /// [`Self::relabel`] rename it.
    ///
    /// Returns whether a transaction with that fingerprint was stored.
    ///
    /// # Errors
    ///
    /// Returns [`RepositoryError`] on backend failure.
    fn pin_category(
        &self,
        fingerprint: &Fingerprint,
        category: &str,
    ) -> Result<bool, RepositoryError>;

    /// Release a pinned transaction, letting the rules decide it again.
    ///
    /// Returns whether a pinned transaction with that fingerprint was stored.
    ///
    /// # Errors
    ///
    /// Returns [`RepositoryError`] on backend failure.
    fn release_category(&self, fingerprint: &Fingerprint) -> Result<bool, RepositoryError>;

    /// Write `category` on the one transaction `fingerprint` names.
    ///
    /// This is the rules' own write onto a row, as [`Self::recategorize`] is
    /// their write onto a history: a pinned row is not theirs to decide and is
    /// left alone. Returns whether a row with that fingerprint was stored and
    /// written.
    ///
    /// # Errors
    ///
    /// Returns [`RepositoryError`] on backend failure.
    fn set_category(
        &self,
        fingerprint: &Fingerprint,
        category: &str,
    ) -> Result<bool, RepositoryError>;

    /// The transaction stored under `fingerprint`, if one is.
    ///
    /// # Errors
    ///
    /// Returns [`RepositoryError`] on backend failure or a corrupt row.
    fn find(&self, fingerprint: &Fingerprint) -> Result<Option<Transaction>, RepositoryError>;

    /// Put `transaction` in the place of the row stored under `previous`,
    /// reporting whether that row was there.
    ///
    /// Editing a transaction changes what it is, and so changes its
    /// [`Fingerprint`]: there is no update that keeps the same identity. The
    /// two halves must be applied together, or a failure would leave the
    /// ledger with neither row. Implementations must refuse to overwrite a
    /// different transaction that already carries the new identity, and must
    /// leave nothing behind when they refuse.
    ///
    /// # Errors
    ///
    /// Returns [`RepositoryError`] on backend failure, which includes another
    /// row already holding the new fingerprint.
    fn replace(
        &self,
        previous: &Fingerprint,
        transaction: &Transaction,
    ) -> Result<bool, RepositoryError>;

    /// Delete the transaction stored under `fingerprint`, reporting whether
    /// one was there.
    ///
    /// Named apart from [`CategoryRuleRepository::remove`], which forgets a
    /// rule, because one store implements both.
    ///
    /// # Errors
    ///
    /// Returns [`RepositoryError`] on backend failure.
    fn remove_transaction(&self, fingerprint: &Fingerprint) -> Result<bool, RepositoryError>;

    /// Apply `alias` to transactions already stored, returning how many
    /// changed.
    ///
    /// Matching is by category label, so every spelling of the label is
    /// rewritten to the approved category. Pinned rows are rewritten too: a
    /// rename is the same category under a new name, not a new decision about
    /// what a row means.
    ///
    /// # Errors
    ///
    /// Returns [`RepositoryError`] on backend failure.
    fn relabel(&self, alias: &CategoryAlias) -> Result<usize, RepositoryError>;
}

/// How many transactions carry one spelling of a category label.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CategoryUsage {
    /// The label as stored.
    pub label: String,
    /// Transactions carrying it.
    pub transactions: u64,
}

/// Persistence port for copying the database somewhere safe.
pub trait BackupRepository: Send + Sync {
    /// Write a consistent copy of the whole database to `path`.
    ///
    /// Implementations must not overwrite a file that is already there, and
    /// must produce a copy that can be opened on its own — copying the file
    /// behind the program's back would miss whatever is still in the
    /// write-ahead log.
    ///
    /// # Errors
    ///
    /// Returns [`RepositoryError`] if the copy cannot be written.
    fn backup(&self, path: &Path) -> Result<(), RepositoryError>;
}

/// Persistence port for the approved category vocabulary.
pub trait CategoryVocabularyRepository: Send + Sync {
    /// Every approved category, ordered by name.
    ///
    /// # Errors
    ///
    /// Returns [`RepositoryError`] on backend failure or a corrupt row.
    fn categories(&self) -> Result<Vec<Category>, RepositoryError>;

    /// Every stored alias, ordered by label.
    ///
    /// # Errors
    ///
    /// Returns [`RepositoryError`] on backend failure or a corrupt row.
    fn aliases(&self) -> Result<Vec<CategoryAlias>, RepositoryError>;

    /// Approve `category`, so its own label resolves to it.
    ///
    /// Implementations must also record the identity alias, and must be
    /// idempotent: approving a category twice is not an error.
    ///
    /// # Errors
    ///
    /// Returns [`RepositoryError`] on backend failure.
    fn approve(&self, category: &Category) -> Result<(), RepositoryError>;

    /// Store `alias`, replacing any decision about the same label.
    ///
    /// # Errors
    ///
    /// Returns [`RepositoryError`] on backend failure.
    fn save_alias(&self, alias: &CategoryAlias) -> Result<(), RepositoryError>;

    /// Rename `from` to `to`, moving every label of `from` onto `to`.
    ///
    /// `to` is approved when it is new and merged into when it already
    /// exists, so this is also how two categories become one; passing the
    /// same key on both sides only re-spells it. Implementations must apply
    /// the whole change at once, must adopt `to`'s spelling, and must keep
    /// the old name resolving to `to`, so a statement still using it is not
    /// suddenly unreviewed.
    ///
    /// # Errors
    ///
    /// Returns [`RepositoryError`] on backend failure.
    fn rename(&self, from: &Category, to: &Category) -> Result<(), RepositoryError>;

    /// Forget `category` and every alias onto it, reporting whether it was
    /// there.
    ///
    /// Transactions keep the label they carry: it simply stops resolving, and
    /// the next review offers it again.
    ///
    /// # Errors
    ///
    /// Returns [`RepositoryError`] on backend failure.
    fn remove_category(&self, category: &Category) -> Result<bool, RepositoryError>;

    /// Forget what `label` resolves to, reporting whether anything did.
    ///
    /// # Errors
    ///
    /// Returns [`RepositoryError`] on backend failure.
    fn remove_alias(&self, label: &str) -> Result<bool, RepositoryError>;
}

/// Persistence port for the learned category map.
pub trait CategoryRuleRepository: Send + Sync {
    /// Every stored rule, ordered by description.
    ///
    /// # Errors
    ///
    /// Returns [`RepositoryError`] on backend failure or a corrupt row.
    fn all(&self) -> Result<Vec<CategoryRule>, RepositoryError>;

    /// Store `rule`, replacing any rule for the same description.
    ///
    /// # Errors
    ///
    /// Returns [`RepositoryError`] on backend failure.
    fn save(&self, rule: &CategoryRule) -> Result<(), RepositoryError>;

    /// Remove the rule for `description`, reporting whether one existed.
    ///
    /// A pattern and a description spelled the same way are two rules, so the
    /// kind of matching is part of what identifies the one to remove.
    ///
    /// # Errors
    ///
    /// Returns [`RepositoryError`] on backend failure.
    fn remove(&self, description: &str, matching: Matching) -> Result<bool, RepositoryError>;

    /// Repoint every rule assigning `alias.label()` at `alias.category()`,
    /// returning how many changed.
    ///
    /// Matching is by the category a rule assigns, through
    /// [`bms_domain::label_key`], so a renamed category takes the rules that
    /// named it with it instead of leaving them writing a label nobody
    /// approved. Named apart from [`TransactionRepository::relabel`], which
    /// does the same to the history, because one store implements both.
    ///
    /// # Errors
    ///
    /// Returns [`RepositoryError`] on backend failure.
    fn reassign(&self, alias: &CategoryAlias) -> Result<usize, RepositoryError>;
}

/// Progress feedback port, so use cases can report long running work without
/// depending on a terminal.
pub trait ProgressReporter: Send + Sync {
    /// Announce the start of a stage covering `total` units of work.
    fn start(&self, total: u64, message: &str);

    /// Report one completed unit, describing what it was.
    fn advance(&self, message: &str);

    /// Close the current stage.
    fn finish(&self, message: &str);
}

/// Persistence port for exchange rates.
pub trait ExchangeRateRepository: Send + Sync {
    /// Store every rate in `table`, replacing any already held for the same
    /// day, base and quote. Returns how many were written.
    ///
    /// # Errors
    ///
    /// Returns [`RepositoryError`] on backend failure.
    fn save_rates(&self, table: &RateTable) -> Result<usize, RepositoryError>;

    /// The rate between `base` and `quote` read nearest to `on`, and the day
    /// it was read for.
    ///
    /// Implementations must look in both directions — a rate stored as
    /// base-to-quote answers a quote-to-base question — and must prefer, among
    /// equally distant days, the earlier one: that is the rate that existed at
    /// the time rather than one from after the fact.
    ///
    /// # Errors
    ///
    /// Returns [`RepositoryError`] on backend failure or a corrupt row.
    fn rate_near(
        &self,
        base: Currency,
        quote: Currency,
        on: Date,
    ) -> Result<Option<(ExchangeRate, Date)>, RepositoryError>;
}

/// Persistence port for which categories are grouped together.
///
/// A group is nothing but its members: it exists because categories are in
/// it, and stops existing when the last one leaves. A category is in at most
/// one group, which is what lets a group's spending be added up without
/// counting a payment twice.
pub trait CategoryGroupRepository: Send + Sync {
    /// Every membership stored.
    ///
    /// # Errors
    ///
    /// Returns [`RepositoryError`] on backend failure or a corrupt row.
    fn groups(&self) -> Result<Vec<CategoryGroup>, RepositoryError>;

    /// Put a category in a group, taking it out of whichever it was in.
    ///
    /// # Errors
    ///
    /// Returns [`RepositoryError`] on backend failure.
    fn assign(&self, member: &CategoryGroup) -> Result<(), RepositoryError>;

    /// Take a category out of its group, reporting whether it was in one.
    ///
    /// # Errors
    ///
    /// Returns [`RepositoryError`] on backend failure.
    fn unassign(&self, category: &str) -> Result<bool, RepositoryError>;

    /// Rename a group, merging it into `to` if that one exists. Returns how
    /// many memberships moved.
    ///
    /// # Errors
    ///
    /// Returns [`RepositoryError`] on backend failure.
    fn rename_group(&self, from: &str, to: &str) -> Result<usize, RepositoryError>;

    /// Rewrite memberships of `alias`'s label to name its category instead.
    ///
    /// A renamed category keeps its place in its group; a merge leaves one
    /// membership where there were two. Returns how many rows changed.
    ///
    /// # Errors
    ///
    /// Returns [`RepositoryError`] on backend failure.
    fn regroup(&self, alias: &CategoryAlias) -> Result<usize, RepositoryError>;
}

/// Persistence port for what a month was meant to cost.
pub trait BudgetRepository: Send + Sync {
    /// Every budget planned for `month`, by group.
    ///
    /// # Errors
    ///
    /// Returns [`RepositoryError`] on backend failure or a corrupt row.
    fn budgets(&self, month: Month) -> Result<Vec<Budget>, RepositoryError>;

    /// Store `budget`, replacing whatever was planned for that month and
    /// category.
    ///
    /// # Errors
    ///
    /// Returns [`RepositoryError`] on backend failure.
    fn set_budget(&self, budget: &Budget) -> Result<(), RepositoryError>;

    /// Forget what was planned for one group in one month, reporting whether
    /// anything was.
    ///
    /// # Errors
    ///
    /// Returns [`RepositoryError`] on backend failure.
    fn remove_budget(&self, month: Month, group: &str) -> Result<bool, RepositoryError>;

    /// Move every budget of the group `from` onto the group `to`, adding the
    /// two together where both are planned for the same month.
    ///
    /// A renamed group takes its plans with it; a merge adds what was planned
    /// for each side, because the spending is being added too. Returns how
    /// many budgets moved.
    ///
    /// # Errors
    ///
    /// Returns [`RepositoryError`] on backend failure, and on two budgets
    /// for the same month planned in different currencies — adding those
    /// would mean inventing a rate.
    fn rebudget(&self, from: &str, to: &str) -> Result<usize, RepositoryError>;

    /// What `month` is expected to bring in, if anybody has said.
    ///
    /// One figure for the month rather than one per group: the groups money
    /// actually arrives through are named in a setting, and planning each of
    /// them separately would be two places to say the same thing.
    ///
    /// # Errors
    ///
    /// Returns [`RepositoryError`] on backend failure or a corrupt row.
    fn income(&self, month: Month) -> Result<Option<Money>, RepositoryError>;

    /// Expect `amount` in `month`, or forget the expectation when `None`.
    ///
    /// # Errors
    ///
    /// Returns [`RepositoryError`] on backend failure.
    fn set_income(&self, month: Month, amount: Option<Money>) -> Result<(), RepositoryError>;
}

/// Persistence port for the handful of choices a person makes about the
/// program itself, rather than about their money.
///
/// A key/value store, because there are three of these and they are read one
/// at a time. A column per setting would mean a migration per setting.
pub trait SettingsRepository: Send + Sync {
    /// The value stored under `key`, if any.
    ///
    /// # Errors
    ///
    /// Returns [`RepositoryError`] on backend failure.
    fn setting(&self, key: &str) -> Result<Option<String>, RepositoryError>;

    /// Store `value` under `key`, or forget the key when `value` is `None`.
    ///
    /// # Errors
    ///
    /// Returns [`RepositoryError`] on backend failure.
    fn set_setting(&self, key: &str, value: Option<&str>) -> Result<(), RepositoryError>;
}

/// Failure to read rates from wherever they are published.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum RateSourceError {
    /// The site could not be reached, or did not answer in time.
    #[error("cannot reach {site}: {detail}")]
    Unreachable {
        /// The site that was asked.
        site: String,
        /// What the network or the server said.
        detail: String,
    },
    /// The answer arrived and was not what this program can read.
    #[error("{site} answered with something this program cannot read: {detail}")]
    Unreadable {
        /// The site that was asked.
        site: String,
        /// Which part of the answer did not make sense.
        detail: String,
    },
    /// The site has no rates for that day.
    #[error("{site} has no rates for {day}")]
    NoSuchDay {
        /// The site that was asked.
        site: String,
        /// The day asked about.
        day: String,
    },
}

/// Where exchange rates are read from: the one port in this program that
/// reaches the internet.
///
/// It is a port like any other, so the use case neither knows nor cares which
/// site answers, and a test can answer for it. [`Self::site`] exists because
/// a person is asked to approve the reading before it happens, and a question
/// that does not name who is about to be contacted is not worth asking.
pub trait RateSource: Send + Sync {
    /// The host rates are read from, for naming in that question.
    fn site(&self) -> &str;

    /// Read the rates against `base` that the source published for `on`,
    /// keeping only `quotes`.
    ///
    /// Sources publish a few hundred currencies at once, almost none of which
    /// any one person holds. The wanted ones are named here rather than
    /// filtered afterwards so that a reading stores two or three rows a day
    /// instead of three hundred.
    ///
    /// # Errors
    ///
    /// Returns [`RateSourceError`] if the site cannot be reached, answers
    /// with something unreadable, or has nothing for that day.
    fn rates_on(
        &self,
        base: Currency,
        quotes: &[Currency],
        on: Date,
    ) -> Result<RateTable, RateSourceError>;
}

/// Progress reporter that discards everything, for tests and quiet runs.
#[derive(Debug, Clone, Copy, Default)]
pub struct SilentProgress;

impl ProgressReporter for SilentProgress {
    fn start(&self, _total: u64, _message: &str) {}

    fn advance(&self, _message: &str) {}

    fn finish(&self, _message: &str) {}
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use super::*;

    #[test]
    fn an_identity_plan_reads_every_field_from_its_own_column() {
        let plan = ImportPlan::identity();

        for field in Field::ALL {
            assert_eq!(plan.column(field), Some(field.as_str()));
        }
        assert!(
            plan.validate().is_ok(),
            "the source column decides each row"
        );
    }

    #[test]
    fn a_plan_without_amount_or_occurred_at_is_refused() {
        let plan = ImportPlan::new(
            Some(Source::new("sample").expect("a labelled source")),
            HashMap::new(),
        );
        assert_eq!(
            plan.validate(),
            Err("the `amount` field must be matched to a file column".to_owned())
        );

        let with_amount = ImportPlan::new(
            Some(Source::new("sample").expect("a labelled source")),
            HashMap::from([(Field::Amount, Binding::Column("Summa".to_owned()))]),
        );
        assert_eq!(
            with_amount.validate(),
            Err("the `occurred_at` field must be matched to a file column".to_owned())
        );
    }

    #[test]
    fn a_plan_with_no_source_at_all_is_refused() {
        let plan = ImportPlan::new(
            None,
            HashMap::from([
                (Field::Amount, Binding::Column("sum".to_owned())),
                (Field::OccurredAt, Binding::Column("date".to_owned())),
            ]),
        );
        assert_eq!(
            plan.validate(),
            Err("a source must be chosen, or the file's own `source` column matched".to_owned())
        );
    }

    #[test]
    fn a_constant_cannot_stand_in_for_the_mandatory_fields() {
        let plan = ImportPlan::new(
            Some(Source::new("sample").expect("a labelled source")),
            HashMap::from([
                (Field::Amount, Binding::Constant("5.00".to_owned())),
                (Field::OccurredAt, Binding::Column("date".to_owned())),
            ]),
        );
        assert_eq!(
            plan.validate(),
            Err("the `amount` field must be matched to a file column".to_owned())
        );
    }

    #[test]
    fn fields_parse_from_their_column_names() {
        assert_eq!(
            " original_amount ".parse::<Field>(),
            Ok(Field::OriginalAmount)
        );
        assert!("sum".parse::<Field>().is_err());
    }

    #[test]
    fn skipped_records_collapse_whitespace_and_truncate() {
        let skipped = SkippedRecord::new("  a\n\nb   c ", "because");
        assert_eq!(skipped.raw, "a b c");

        let long = "\u{441}".repeat(200);
        let skipped = SkippedRecord::new(&long, "too long");
        assert!(skipped.raw.chars().count() <= SkippedRecord::MAX_RAW);
        assert!(long.starts_with(&skipped.raw));
    }

    #[test]
    fn summary_net_is_income_less_expense() {
        let row = SummaryRow {
            group: "Supermarkets".to_owned(),
            currency: Currency::new("RUB").expect("valid code"),
            income_minor: 1000,
            expense_minor: 2500,
            count: 3,
        };
        assert_eq!(row.net_minor(), -1500);
    }
}
