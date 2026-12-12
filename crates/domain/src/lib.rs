//! Pure domain model of the budget management system.
//!
//! This crate is the centre of the hexagon: it has no knowledge of SQLite,
//! CSV, the file system or the command line, and its only dependencies are a
//! hash function, an error derive and a calendar. Every adapter maps its own
//! wire format onto the types defined here.
//!
//! # Examples
//!
//! ```
//! use bms_domain::{Currency, Money, Source, Transaction, TransactionKind};
//! use time::macros::datetime;
//!
//! let rub = Currency::new("RUB")?;
//! let transaction = Transaction::builder(
//!     Source::new("sample")?,
//!     datetime!(2026-08-11 18:45:00),
//!     Money::parse("-600,00", rub)?,
//!     "Monetka",
//! )
//! .category(Some("Supermarkets".to_owned()))
//! .build();
//!
//! assert_eq!(transaction.kind(), TransactionKind::Expense);
//! assert_eq!(transaction.amount().to_string(), "-600.00 RUB");
//! # Ok::<(), Box<dyn std::error::Error>>(())
//! ```

mod budget;
mod category;
mod condition;
pub mod datetime;
mod money;
pub mod rate;
mod transaction;

pub use budget::{Budget, BudgetError, CategoryGroup, Grouping, Month};
pub use category::{
    Category, CategoryAlias, CategoryError, CategoryRule, Matching, RuleMap, Vocabulary, label_key,
};
pub use condition::{Condition, ConditionError, Facts, Field};
pub use money::{Currency, Money, MoneyError, SCALE};
pub use rate::{ExchangeRate, RateError, RateTable};
pub use transaction::{
    Fingerprint, Mcc, Source, Transaction, TransactionBuilder, TransactionError, TransactionKind,
};
