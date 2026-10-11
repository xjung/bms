//! Driven adapters of the budget management system.
//!
//! Each module implements a port declared in [`bms_app::ports`]:
//!
//! * [`import::WalletCsvParser`] and [`import::CardCsvParser`] implement
//!   [`bms_app::StatementParser`] for the two supported banks;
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
pub use import::{WorkbookXlsxParser, CardCsvParser, SheetXlsxParser, WalletCsvParser};
pub use persistence::SqliteStore;
pub use rates::CurrencyApi;
