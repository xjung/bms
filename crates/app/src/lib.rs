//! Application layer: the use cases of the budget management system and the
//! ports they depend on.
//!
//! The use cases orchestrate [`bms_domain`] types through trait objects only,
//! so the same [`import::ImportStatements`] runs against SQLite in production
//! and against in-memory stubs in tests.

pub mod budget;
pub mod categorize;
pub mod import;
pub mod maintain;
pub mod ports;
pub mod query;
pub mod rates;
pub mod review;
pub mod testing;

pub use budget::{
    BUDGET_EXCLUDE, BudgetLine, BudgetMonth, BudgetsError, GroupEntry, INCOME_GROUPS, ManageBudget,
    ManageGroups, ProfitPoint, ProfitReport, ReadBudget,
};
pub use categorize::{
    CategorizationError, CategorizeTransactions, CategoryOutcome, ManageRules, PinCategory,
    PinChange, ReleaseChange, RuleChange, UnreviewedLabel,
};
pub use import::{
    FileReport, ImportError, ImportReport, ImportStatements, SOURCES, StatementError,
    StatementSummary,
};
pub use maintain::{AddTransaction, BackupDatabase, EditTransaction, Entry, EntryError};
pub use ports::{
    BackupRepository, Binding, BudgetRepository, CategoryGroupRepository, CategoryRuleRepository,
    CategoryUsage, CategoryVocabularyRepository, ExchangeRateRepository, Field, ImportPlan,
    ParseError, ParsedStatement, ProgressReporter, RateSource, RateSourceError, ReaderError,
    RepositoryError, RuleMatch, RuleMatches, SaveOutcome, SettingsRepository, SilentProgress,
    SkippedRecord, StatementParser, StatementReader, SummaryDimension, SummaryQuery, SummaryRow,
    TransactionQuery, TransactionRepository,
};
pub use query::{QueryTransactions, SummaryReport};
pub use rates::{
    ApproximateRow, ApproximateTotal, Approximation, LoadRates, MAIN_CURRENCY, RateLoad, RatesError,
};
pub use review::{
    CategoryRemoval, CategoryRename, LabelGroup, RelabelChange, Removal, Renaming,
    ReviewCategories, VocabularyEntry, VocabularyReport,
};
