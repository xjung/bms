use std::str::FromStr;

use bms_app::TransactionQuery;
use bms_domain::{Currency, Money, Source, TransactionKind};
use serde::{Deserialize, Serialize};
use time::macros::format_description;
use time::{Date, PrimitiveDateTime, Time};

use crate::error::AppError;

const SLASHED_DATE: &[time::format_description::BorrowedFormatItem<'static>] =
    format_description!("[day]/[month]/[year]");

const DOTTED_DATE: &[time::format_description::BorrowedFormatItem<'static>] =
    format_description!("[day].[month].[year]");

const ISO_DATE: &[time::format_description::BorrowedFormatItem<'static>] =
    format_description!("[year]-[month]-[day]");

const DATE_FORMS: [&[time::format_description::BorrowedFormatItem<'static>]; 3] =
    [SLASHED_DATE, DOTTED_DATE, ISO_DATE];

const END_OF_DAY: Time = match Time::from_hms(23, 59, 59) {
    Ok(time) => time,
    Err(_) => unreachable!(),
};

/// The filters every read shares, as the query string carries them.
#[derive(Debug, Default, Deserialize)]
pub struct FilterParams {
    from: Option<String>,
    to: Option<String>,
    source: Option<String>,
    category: Option<String>,
    group: Option<String>,
    currency: Option<String>,
    kind: Option<String>,
    #[serde(default)]
    analytics_only: bool,
    exclude_categories: Option<String>,
    exclude: Option<String>,
    limit: Option<usize>,
}

impl FilterParams {
    pub(super) fn to_query(&self, limit: Option<usize>) -> Result<TransactionQuery, AppError> {
        Ok(TransactionQuery {
            from: parse_bound(self.from.as_deref(), Time::MIDNIGHT)?,
            to: parse_bound(self.to.as_deref(), END_OF_DAY)?,
            sources: parse_lines(self.source.as_deref(), |text| {
                Source::from_str(text).map_err(|error| error.to_string())
            })?,
            categories: lines(self.category.as_deref()),
            groups: lines(self.group.as_deref()),
            currencies: parse_lines(self.currency.as_deref(), |text| {
                Currency::new(text).map_err(|error| error.to_string())
            })?,
            kind: parse_optional(self.kind.as_deref(), |text| {
                TransactionKind::from_str(text).map_err(|error| error.to_string())
            })?,
            analytics_only: self.analytics_only,
            exclude_categories: lines(self.exclude_categories.as_deref()),
            exclude_descriptions: lines(self.exclude.as_deref()),
            limit: limit.map(|fallback| self.limit.unwrap_or(fallback)),
        })
    }

    pub(super) fn name(&self) -> String {
        let mut parts = Vec::new();
        if let Some(from) = &self.from {
            parts.push(from.clone());
        }
        if let Some(to) = &self.to {
            parts.push(to.clone());
        }
        if let Some(source) = &self.source {
            parts.push(source.clone());
        }
        if let Some(category) = &self.category {
            parts.push(category.clone());
        }
        if let Some(currency) = &self.currency {
            parts.push(currency.clone());
        }
        if let Some(kind) = &self.kind {
            parts.push(kind.clone());
        }
        if self.analytics_only {
            parts.push("analytics_only".to_owned());
        }
        if let Some(exclude) = &self.exclude {
            parts.push(format!("exclude={exclude}"));
        }
        if let Some(limit) = self.limit {
            parts.push(format!("limit={limit}"));
        }
        let joined = parts.join("_");
        squeeze(&joined[..cut(&joined, NAME)], |character| {
            character.is_alphanumeric() || matches!(character, ' ' | '-' | '_' | '.')
        })
    }
}

const NAME: usize = 80;

fn cut(text: &str, most: usize) -> usize {
    text.char_indices()
        .nth(most)
        .map_or(text.len(), |(at, _)| at)
}

fn squeeze(text: &str, keep: impl Fn(char) -> bool) -> String {
    let mut name = String::with_capacity(text.len());
    for character in text.chars() {
        if keep(character) {
            name.push(character);
        } else if !name.ends_with('-') {
            name.push('-');
        }
    }
    name.trim_matches(|character| matches!(character, '-' | '_' | ' ' | '.'))
        .to_owned()
}

pub(super) fn disposition(name: &str) -> String {
    if name.is_empty() {
        return "attachment; filename=\"bms.csv\"".to_owned();
    }
    let plain = squeeze(name, |character| {
        character.is_ascii_alphanumeric() || matches!(character, ' ' | '-' | '_' | '.')
    });
    let plain = if plain.is_empty() {
        "bms.csv".to_owned()
    } else {
        format!("bms-{plain}.csv")
    };
    format!(
        "attachment; filename=\"{plain}\"; filename*=UTF-8''{}",
        encoded(&format!("bms-{name}.csv"))
    )
}

fn encoded(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for byte in text.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'.' | b'_' | b'~') {
            out.push(char::from(byte));
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

fn lines(text: Option<&str>) -> Vec<String> {
    text.iter()
        .flat_map(|value| value.lines())
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .map(str::to_owned)
        .collect()
}

pub(super) fn filled(text: Option<&str>) -> Option<String> {
    text.map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_owned)
}

pub(super) fn parse_lines<T>(
    text: Option<&str>,
    parse: impl Fn(&str) -> Result<T, String>,
) -> Result<Vec<T>, AppError> {
    lines(text)
        .iter()
        .map(|value| parse(value).map_err(AppError::Request))
        .collect()
}

fn parse_optional<T>(
    text: Option<&str>,
    parse: impl Fn(&str) -> Result<T, String>,
) -> Result<Option<T>, AppError> {
    filled(text)
        .map(|value| parse(&value).map_err(AppError::Request))
        .transpose()
}

pub(super) fn parse_bound(
    text: Option<&str>,
    default_time: Time,
) -> Result<Option<PrimitiveDateTime>, AppError> {
    parse_optional(text, |value| {
        DATE_FORMS
            .iter()
            .find_map(|form| Date::parse(value, form).ok())
            .map(|date| PrimitiveDateTime::new(date, default_time))
            .ok_or_else(|| format!("`{value}` is not a date; expected dd/mm/yyyy"))
    })
}

const DIGIT_GROUP: char = '\u{a0}';

/// An amount, as a number to compute with and as text to show.
#[derive(Debug, Serialize)]
pub struct MoneyView {
    minor: i64,
    currency: String,
    text: String,
}

impl From<Money> for MoneyView {
    fn from(money: Money) -> Self {
        Self {
            minor: money.minor_units(),
            currency: money.currency().to_string(),
            text: group_digits(&format!("{money:#}")),
        }
    }
}

fn group_digits(amount: &str) -> String {
    let (whole, fraction) = amount.split_once('.').unwrap_or((amount, ""));
    let (sign, digits) = whole.split_at(usize::from(whole.starts_with('-')));

    let mut grouped = String::with_capacity(amount.len() + digits.len() / 3 + 1);
    grouped.push_str(sign);
    for (position, digit) in digits.chars().enumerate() {
        if position > 0 && (digits.len() - position) % 3 == 0 {
            grouped.push(DIGIT_GROUP);
        }
        grouped.push(digit);
    }
    if !fraction.is_empty() {
        grouped.push('.');
        grouped.push_str(fraction);
    }
    grouped
}

#[cfg(test)]
mod tests {
    use axum::http::HeaderValue;

    use super::*;

    #[test]
    fn amounts_are_grouped_for_a_reader_but_not_rounded() {
        let eur = Currency::new("EUR").expect("EUR is a code");
        let shown = |minor| MoneyView::from(Money::from_minor_units(minor, eur)).text;

        assert_eq!(shown(123_456_789), "1\u{a0}234\u{a0}567.89");
        assert_eq!(shown(-123_456_789), "-1\u{a0}234\u{a0}567.89");
        assert_eq!(shown(100_000), "1\u{a0}000.00");
        assert_eq!(shown(99_999), "999.99");
        assert_eq!(shown(0), "0.00");
        assert_eq!(shown(-5), "-0.05");
        assert_eq!(
            Money::parse(&shown(-123_456_789), eur).expect("a grouped figure is an amount"),
            Money::from_minor_units(-123_456_789, eur)
        );
    }

    #[test]
    fn a_download_is_named_for_its_filters_without_borrowing_their_punctuation() {
        let filters = FilterParams {
            from: Some("01/07/2026".to_owned()),
            to: Some("31/07/2026".to_owned()),
            category: Some("Кафе\nПродукты".to_owned()),
            ..FilterParams::default()
        };

        assert_eq!(filters.name(), "01-07-2026_31-07-2026_Кафе-Продукты");
        let disposition = disposition(&filters.name());
        assert!(
            HeaderValue::from_str(&disposition).is_ok(),
            "a name must be sendable: {disposition}"
        );
        assert!(
            disposition.starts_with("attachment; filename=\"bms-01-07-2026_31-07-2026.csv\";"),
            "{disposition}"
        );
        assert!(
            disposition.contains("filename*=UTF-8''bms-01-07-2026_31-07-2026_%D0%9A"),
            "{disposition}"
        );
    }

    #[test]
    fn a_name_is_still_a_name_when_the_filters_leave_nothing_of_it() {
        assert_eq!(FilterParams::default().name(), "");
        assert_eq!(
            disposition(""),
            "attachment; filename=\"bms.csv\"",
            "no filters is the whole ledger, and that is what it is called"
        );

        let filters = FilterParams {
            category: Some("///".to_owned()),
            ..FilterParams::default()
        };
        assert_eq!(filters.name(), "");
    }

    #[test]
    fn a_name_stops_before_it_stops_being_a_file_name() {
        let filters = FilterParams {
            category: Some("Продукты\n".repeat(40)),
            ..FilterParams::default()
        };

        let name = filters.name();
        assert!(name.chars().count() <= NAME, "{} characters", name.len());
        assert!(HeaderValue::from_str(&disposition(&name)).is_ok());
    }
}
