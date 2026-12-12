//! Statement parsing: the universal CSV format, matched onto whatever columns
//! a bank's file happens to carry.

pub mod universal;

pub use universal::{ColumnPreview, FilePreview, UniversalCsvParser, preview};
