//! The JSON surface: what the page asks for, and what it gets back.
//!
//! The views here are the only place the domain is reshaped for the browser.
//! Amounts cross as both minor units and rendered text, so the page can sort
//! on the number without reimplementing how money is written.

mod backup;
mod budget;
mod categories;
mod common;
mod groups;
mod import;
mod meta;
mod profit;
mod rates;
mod rules;
mod summary;
mod transactions;

pub use self::backup::backup;
pub use self::budget::{budget, copy_budget, set_budget, set_budget_exclude, set_budget_income};
pub use self::categories::{categories, remove_category, rename_category};
pub use self::groups::{groups, rename_group, set_group};
pub use self::import::{import, preview};
pub use self::meta::{meta, set_settings};
pub use self::profit::budget_profit;
pub use self::rates::{load_rates, stored_rates};
pub use self::rules::{preview_rule, remove_rule, rules, set_rule};
pub use self::summary::summary;
pub use self::transactions::{
    add_transaction, edit_transaction, export, pin_category, remove_transaction, transactions,
};
