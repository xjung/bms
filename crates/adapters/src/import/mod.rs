//! Statement parsing adapters, one module per bank.

pub mod demo;
pub mod sample;

pub use demo::CardTextParser;
pub use sample::WalletCsvParser;
