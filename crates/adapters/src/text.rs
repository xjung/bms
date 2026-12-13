//! Text handling shared by the statement parser: decoding and the date
//! formats statements print.

use std::borrow::Cow;

use bms_app::ParseError;
use thiserror::Error;
use time::macros::format_description;
use time::{Date, PrimitiveDateTime, Time};

const UTF8_BOM: &[u8] = &[0xef, 0xbb, 0xbf];

const STATEMENT_DATE: &[time::format_description::BorrowedFormatItem<'static>] =
    format_description!("[day].[month].[year]");

const STATEMENT_DATE_SLASHED: &[time::format_description::BorrowedFormatItem<'static>] =
    format_description!("[day]/[month]/[year]");

const ISO_DATE: &[time::format_description::BorrowedFormatItem<'static>] =
    format_description!("[year]-[month]-[day]");

const STATEMENT_TIME: &[time::format_description::BorrowedFormatItem<'static>] =
    format_description!("[hour]:[minute]:[second]");

const STATEMENT_TIME_SHORT: &[time::format_description::BorrowedFormatItem<'static>] =
    format_description!("[hour]:[minute]");

/// A timestamp field that does not look like a statement timestamp.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
#[error("`{0}` is not a statement timestamp")]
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
        Err(_) => Ok(Cow::Owned(
            encoding_rs::WINDOWS_1251.decode(bytes).0.into_owned(),
        )),
    }
}

/// Parse a statement timestamp such as `08.04.2026 12:40:11`.
///
/// The day may be separated by dots or by slashes — the banks here do one or
/// the other and all of them put the day first — or written the way this
/// program itself stores time, `YYYY-MM-DD`, which is what a file already in
/// the universal format carries. The time part may be omitted, in which case
/// midnight is assumed, and may lack seconds.
///
/// # Errors
///
/// Returns [`DateTimeError`] if the date part is missing or malformed.
///
/// # Examples
///
/// ```
/// use bms_adapters::text::parse_datetime;
/// assert_eq!(parse_datetime("01.02.2026 09:11:45")?.to_string(), "2026-02-01 9:11:45.0");
/// assert_eq!(parse_datetime("2026-02-21 15:03:23")?.to_string(), "2026-02-21 15:03:23.0");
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
        .or_else(|_| Date::parse(date_text, ISO_DATE))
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
            parse_datetime("08.04.2026 12:40:11"),
            Ok(datetime!(2026-04-08 12:40:11))
        );
        assert_eq!(
            parse_datetime(" 05.03.2026  09:42 "),
            Ok(datetime!(2026-03-05 9:42:00))
        );
        assert_eq!(
            parse_datetime("01.02.2026"),
            Ok(datetime!(2026-02-01 0:00:00))
        );
        assert_eq!(
            parse_datetime("21/02/2026 15:03:23"),
            Ok(datetime!(2026-02-21 15:03:23))
        );
        assert_eq!(
            parse_datetime("21/02/2026"),
            Ok(datetime!(2026-02-21 0:00:00))
        );
    }

    #[test]
    fn parses_the_timestamps_the_universal_format_carries() {
        assert_eq!(
            parse_datetime("2026-02-21 15:03:23"),
            Ok(datetime!(2026-02-21 15:03:23))
        );
        assert_eq!(
            parse_datetime("2026-02-21 15:03"),
            Ok(datetime!(2026-02-21 15:03:00))
        );
        assert_eq!(
            parse_datetime("2026-02-21"),
            Ok(datetime!(2026-02-21 0:00:00))
        );
    }

    #[test]
    fn rejects_non_timestamps() {
        assert!(parse_datetime("").is_err());
        assert!(parse_datetime("08.04.2026 25:40:11").is_err());
        assert!(parse_datetime("2026-13-08").is_err());
    }
}
