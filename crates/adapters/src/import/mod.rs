//! Statement parsing adapters, one module per bank, over one shared way of
//! reading a spreadsheet cell.

pub mod demo-bank;
pub mod demo;
pub mod bank-s;
pub mod sheet;
pub mod sample;

pub use demo-bank::WorkbookXlsxParser;
pub use demo::CardCsvParser;
pub use bank-s::SheetXlsxParser;
pub use sample::WalletCsvParser;
