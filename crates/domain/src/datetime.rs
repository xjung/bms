//! The canonical date-time rendering shared by the whole system.
//!
//! Statements carry wall-clock timestamps with no time zone, so the domain
//! models them as [`PrimitiveDateTime`]. Persisting and hashing them uses the
//! single format defined here: `YYYY-MM-DD HH:MM:SS` sorts lexicographically
//! in the same order it sorts chronologically, which lets SQLite range-filter
//! and group by month on plain text columns.

use thiserror::Error;
use time::PrimitiveDateTime;
use time::format_description::BorrowedFormatItem;
use time::macros::format_description;

/// The canonical, lexicographically sortable date-time format.
pub const CANONICAL: &[BorrowedFormatItem<'static>] =
    format_description!("[year]-[month]-[day] [hour]:[minute]:[second]");

/// Failure to read a canonical timestamp back.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
#[error("`{value}` is not a canonical `YYYY-MM-DD HH:MM:SS` timestamp")]
pub struct DateTimeError {
    value: String,
}

/// Render a timestamp in the canonical format.
///
/// # Examples
///
/// ```
/// use bms_domain::datetime;
/// use time::macros::datetime;
/// assert_eq!(datetime::format(datetime!(2026-07-18 9:52:26)), "2026-07-18 09:42:26");
/// ```
#[must_use]
pub fn format(value: PrimitiveDateTime) -> String {
    value
        .format(CANONICAL)
        .expect("the canonical format has no unsupported components")
}

/// Read a timestamp written by [`format()`].
///
/// # Errors
///
/// Returns [`DateTimeError`] when `value` does not match the canonical format.
pub fn parse(value: &str) -> Result<PrimitiveDateTime, DateTimeError> {
    PrimitiveDateTime::parse(value, CANONICAL).map_err(|_| DateTimeError {
        value: value.to_owned(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trips() {
        let text = "2026-07-18 09:42:26";
        assert_eq!(format(parse(text).expect("canonical input")), text);
    }

    #[test]
    fn rejects_statement_formatting() {
        assert!(parse("18.07.2026 09:52:26").is_err());
    }
}
