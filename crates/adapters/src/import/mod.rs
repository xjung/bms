//! Statement parsing adapters, one module per bank.

pub mod demo;
pub mod bank-s;
pub mod sample;

pub use demo::CardCsvParser;
pub use bank-s::SheetXlsxParser;
pub use sample::WalletCsvParser;
