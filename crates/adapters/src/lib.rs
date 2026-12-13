//! Driven adapters of the budget management system.
//!
//! Each module implements a port declared in [`bms_app::ports`]:
//!
//! * [`import::UniversalCsvParser`] implements [`bms_app::StatementParser`]
//!   for the universal CSV format, under whatever plan maps the file;
//! * [`persistence::SqliteStore`] implements
//!   [`bms_app::TransactionRepository`];
//! * [`fs::FileStatementReader`] implements [`bms_app::StatementReader`];
//! * [`rates::CurrencyApi`] implements [`bms_app::RateSource`], and is the
//!   only thing in this program that reaches the internet.
//!
//! Nothing here is referenced by the application layer: the binary picks the
//! implementations it wants at start-up.

pub mod fs;
pub mod import;
pub mod persistence;
pub mod rates;
pub mod text;

pub use fs::FileStatementReader;
pub use import::{ColumnPreview, FilePreview, UniversalCsvParser, preview};
pub use persistence::{SqliteStore, default_database};
pub use rates::CurrencyApi;
