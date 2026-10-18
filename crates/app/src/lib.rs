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
#[cfg(test)]
pub(crate) mod testing;

pub use budget::{
    BUDGET_EXCLUDE, BudgetLine, BudgetMonth, BudgetsError, GroupEntry, INCOME_GROUPS, ManageBudget,
    ManageGroups, ProfitPoint, ProfitReport, ReadBudget,
};
pub use categorize::{
    CategorizationError, CategorizeTransactions, CategoryOutcome, ManageRules, PinCategory,
    PinChange, RuleChange, UnreviewedLabel,
};
pub use import::{
    FileReport, ImportError, ImportReport, ImportStatements, ParserRegistry, StatementError,
    StatementSummary,
};
pub use maintain::{AddTransaction, BackupDatabase, EditTransaction, Entry, EntryError};
pub use ports::{
    BackupRepository, BudgetRepository, CategoryAnswer, CategoryGroupRepository, CategoryPrompt,
    CategoryRequest, CategoryRuleRepository, CategoryUsage, CategoryVocabularyRepository,
    DescriptionUsage, ExchangeRateRepository, LabelDecision, LabelReview, ParseError,
    ParsedStatement, ProgressReporter, PromptError, RateSource, RateSourceError, ReaderError,
    RepositoryError, RequestContext, RuleMatch, RuleMatches, SaveOutcome, SettingsRepository,
    SilentProgress, SilentPrompt, SkippedRecord, StatementParser, StatementReader,
    SummaryDimension, SummaryQuery, SummaryRow, TransactionQuery, TransactionRepository,
};
pub use query::{QueryTransactions, SummaryReport};
pub use rates::{
    ApproximateRow, ApproximateTotal, Approximation, LoadRates, MAIN_CURRENCY, RateLoad, RatesError,
};
pub use review::{
    CategoryRemoval, CategoryRename, LabelGroup, RelabelChange, Removal, Renaming,
    ReviewCategories, ReviewOutcome, VocabularyEntry, VocabularyReport,
};
