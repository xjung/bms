//! Text handling shared by both statement parsers: decoding and the date
//! format Russian and Belarusian banks print.

use std::borrow::Cow;

use bms_app::ParseError;
use thiserror::Error;
use time::macros::format_description;
use time::{Date, PrimitiveDateTime, Time};

/// UTF-8 byte order mark, which spreadsheet exports often prepend.
const UTF8_BOM: &[u8] = &[0xef, 0xbb, 0xbf];

/// `DD.MM.YYYY` as printed in statements.
const STATEMENT_DATE: &[time::format_description::BorrowedFormatItem<'static>] =
    format_description!("[day].[month].[year]");

/// `DD/MM/YYYY`, which is how BankB writes the same date.
///
/// Day first either way: no statement this program reads puts the month in
/// front, so the two forms cannot be confused for one another.
const STATEMENT_DATE_SLASHED: &[time::format_description::BorrowedFormatItem<'static>] =
    format_description!("[day]/[month]/[year]");

/// `HH:MM:SS` as printed in statements.
const STATEMENT_TIME: &[time::format_description::BorrowedFormatItem<'static>] =
    format_description!("[hour]:[minute]:[second]");

/// `HH:MM`, for statements that omit seconds.
const STATEMENT_TIME_SHORT: &[time::format_description::BorrowedFormatItem<'static>] =
    format_description!("[hour]:[minute]");

/// A timestamp field that does not look like a statement timestamp.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
#[error("`{0}` is not a `DD.MM.YYYY HH:MM:SS` timestamp")]
pub struct DateTimeError(String);

/// Decode statement bytes into text.
///
/// Banks export either UTF-8 (optionally with a byte order mark) or, for the
/// Russian-language market, Windows-1251. UTF-8 input is borrowed rather than
/// copied, so the common case allocates nothing.
///
/// # Errors
///
/// Returns [`ParseError::Decode`] if the bytes are empty.
pub fn decode(bytes: &[u8]) -> Result<Cow<'_, str>, ParseError> {
    let bytes = bytes.strip_prefix(UTF8_BOM).unwrap_or(bytes);
    if bytes.is_empty() {
        return Err(ParseError::Decode("statement is empty".to_owned()));
    }
    match std::str::from_utf8(bytes) {
        Ok(text) => Ok(Cow::Borrowed(text)),
        // Windows-1251 has no invalid byte sequences, so this cannot fail; it
        // is the only legacy encoding these banks emit.
        Err(_) => Ok(Cow::Owned(
            encoding_rs::WINDOWS_1251.decode(bytes).0.into_owned(),
        )),
    }
}

/// Parse a statement timestamp such as `08.09.2026 12:50:11`.
///
/// The day may be separated by dots or by slashes — the banks here do one or
/// the other and all of them put the day first. The time part may be omitted,
/// in which case midnight is assumed, and may lack seconds.
///
/// # Errors
///
/// Returns [`DateTimeError`] if the date part is missing or malformed.
///
/// # Examples
///
/// ```
/// use bms_adapters::text::parse_datetime;
/// assert_eq!(parse_datetime("30.06.2026 09:21:45")?.to_string(), "2026-06-30 9:21:45.0");
/// assert_eq!(parse_datetime("21/09/2026 15:33:23")?.to_string(), "2026-08-21 15:33:23.0");
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
pub fn parse_datetime(text: &str) -> Result<PrimitiveDateTime, DateTimeError> {
    let trimmed = text.trim();
    let (date_text, time_text) = match trimmed.split_once(char::is_whitespace) {
        Some((date, time)) => (date, time.trim()),
        None => (trimmed, ""),
    };
    let error = || DateTimeError(text.to_owned());

    let date = Date::parse(date_text, STATEMENT_DATE)
        .or_else(|_| Date::parse(date_text, STATEMENT_DATE_SLASHED))
        .map_err(|_| error())?;
    let time = if time_text.is_empty() {
        Time::MIDNIGHT
    } else {
        Time::parse(time_text, STATEMENT_TIME)
            .or_else(|_| Time::parse(time_text, STATEMENT_TIME_SHORT))
            .map_err(|_| error())?
    };
    Ok(PrimitiveDateTime::new(date, time))
}

#[cfg(test)]
mod tests {
    use time::macros::datetime;

    use super::*;

    #[test]
    fn borrows_utf8_and_strips_the_bom() {
        let mut bytes = UTF8_BOM.to_vec();
        bytes.extend_from_slice("Имя счёта".as_bytes());
        let decoded = decode(&bytes).expect("valid utf-8");
        assert_eq!(decoded, "Имя счёта");
        assert!(matches!(
            decode("plain".as_bytes()),
            Ok(Cow::Borrowed("plain"))
        ));
    }

    #[test]
    fn falls_back_to_windows_1251() {
        // `Имя` encoded in Windows-1251 is not valid UTF-8.
        let bytes = [0xc8, 0xec, 0xff];
        assert_eq!(decode(&bytes).expect("cp1251 always decodes"), "Имя");
    }

    #[test]
    fn rejects_empty_input() {
        assert!(decode(&[]).is_err());
        assert!(decode(UTF8_BOM).is_err());
    }

    #[test]
    fn parses_statement_timestamps() {
        assert_eq!(
            parse_datetime("08.09.2026 12:50:11"),
            Ok(datetime!(2026-09-08 12:50:11))
        );
        assert_eq!(
            parse_datetime(" 18.07.2026  09:52 "),
            Ok(datetime!(2026-07-18 9:42:00))
        );
        assert_eq!(
            parse_datetime("30.06.2026"),
            Ok(datetime!(2026-06-30 0:00:00))
        );
        // BankB writes the same thing with slashes, day first either way.
        assert_eq!(
            parse_datetime("21/09/2026 15:33:23"),
            Ok(datetime!(2026-08-21 15:33:23))
        );
        assert_eq!(
            parse_datetime("21/09/2026"),
            Ok(datetime!(2026-08-21 0:00:00))
        );
    }

    #[test]
    fn rejects_non_timestamps() {
        assert!(parse_datetime("").is_err());
        assert!(parse_datetime("2026-09-08 12:50:11").is_err());
        assert!(parse_datetime("08.09.2026 25:40:11").is_err());
    }
}
