//! Monetary values: a fixed-point amount paired with its currency.
//!
//! Bank statements are decimal by nature, so amounts are kept as *minor units*
//! (integer hundredths) rather than floating point: `f64` cannot represent
//! `0.10` exactly and summing thousands of rows accumulates error.

use std::fmt;
use std::str::FromStr;

use thiserror::Error;

/// Number of decimal digits every [`Money`] value is scaled by.
///
/// Every statement format handled by this system prints two decimal digits,
/// including zero-exponent currencies such as `VND` (`600000.00 VND`), so a
/// single scale keeps amounts comparable without per-currency tables.
pub const SCALE: u32 = 2;

/// Minor units contained in one major unit (100 for `SCALE == 2`).
const MINOR_PER_MAJOR: i64 = 10_i64.pow(SCALE);

/// Characters banks use as digit-group separators, all of which are ignored.
const GROUP_SEPARATORS: [char; 5] = [' ', '\u{a0}', '\u{202f}', '\u{2009}', '\''];

/// Errors produced while parsing money or currency text.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum MoneyError {
    /// The input held no characters once trimmed.
    #[error("empty amount")]
    EmptyAmount,
    /// The input held a character that is neither a digit nor a separator.
    #[error("invalid amount `{0}`")]
    InvalidAmount(String),
    /// The fractional part had more digits than [`SCALE`] can represent.
    #[error("amount `{0}` has more than {SCALE} decimal digits")]
    TooPrecise(String),
    /// The value does not fit in `i64` minor units.
    #[error("amount `{0}` overflows the supported range")]
    Overflow(String),
    /// A currency code was not three ASCII letters.
    #[error("invalid currency code `{0}`")]
    InvalidCurrency(String),
}

/// An ISO-4217 alphabetic currency code, e.g. `EUR`.
///
/// Stored inline as three bytes so the type is `Copy` and allocation free;
/// unlike a `String` field this makes currency comparisons a single 4-byte load.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Currency([u8; 3]);

impl Currency {
    /// Build a currency from three ASCII letters, upper-casing as needed.
    ///
    /// # Errors
    ///
    /// Returns [`MoneyError::InvalidCurrency`] unless `code` is exactly three
    /// ASCII alphabetic characters.
    ///
    /// # Examples
    ///
    /// ```
    /// use bms_domain::Currency;
    /// assert_eq!(Currency::new("eur")?.as_str(), "EUR");
    /// # Ok::<(), bms_domain::MoneyError>(())
    /// ```
    pub fn new(code: &str) -> Result<Self, MoneyError> {
        let bytes = code.as_bytes();
        if bytes.len() != 3 || !bytes.iter().all(u8::is_ascii_alphabetic) {
            return Err(MoneyError::InvalidCurrency(code.to_owned()));
        }
        Ok(Self([
            bytes[0].to_ascii_uppercase(),
            bytes[1].to_ascii_uppercase(),
            bytes[2].to_ascii_uppercase(),
        ]))
    }

    /// The upper-case three letter code.
    #[must_use]
    pub fn as_str(&self) -> &str {
        // SAFETY-free alternative to `from_utf8_unchecked`: the constructor only
        // ever stores ASCII, so this conversion cannot fail.
        std::str::from_utf8(&self.0).expect("currency codes are validated ASCII")
    }
}

impl fmt::Display for Currency {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for Currency {
    type Err = MoneyError;

    fn from_str(code: &str) -> Result<Self, Self::Err> {
        Self::new(code)
    }
}

/// A signed monetary amount in a single currency.
///
/// The sign carries the direction of the flow: negative is money leaving the
/// account (an expense), positive is money arriving (income).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Money {
    minor_units: i64,
    currency: Currency,
}

impl Money {
    /// Wrap an already-scaled integer amount.
    #[must_use]
    pub const fn from_minor_units(minor_units: i64, currency: Currency) -> Self {
        Self {
            minor_units,
            currency,
        }
    }

    /// Parse a bank-formatted amount, e.g. `-40 000,00` or `600000.00`.
    ///
    /// Both `,` and `.` are accepted as the decimal separator: the last one is
    /// treated as decimal when followed by one or two digits, and as a
    /// digit-group separator when followed by three.
    ///
    /// # Arguments
    ///
    /// * `amount` - the amount text as it appears in the statement
    /// * `currency` - the currency the amount is denominated in
    ///
    /// # Errors
    ///
    /// Returns [`MoneyError`] if `amount` is empty, contains unexpected
    /// characters, carries more than [`SCALE`] decimals, or overflows `i64`.
    ///
    /// # Examples
    ///
    /// ```
    /// use bms_domain::{Currency, Money};
    /// let eur = Currency::new("EUR")?;
    /// assert_eq!(Money::parse("- 20.00", eur)?, Money::from_minor_units(-2000, eur));
    /// assert_eq!(Money::parse("1 234,5", eur)?, Money::from_minor_units(123_450, eur));
    /// # Ok::<(), bms_domain::MoneyError>(())
    /// ```
    pub fn parse(amount: &str, currency: Currency) -> Result<Self, MoneyError> {
        parse_minor_units(amount).map(|minor_units| Self {
            minor_units,
            currency,
        })
    }

    /// The amount in integer hundredths, signed.
    ///
    /// Takes `self` by value: [`Money`] is `Copy`, so this also works as a
    /// function reference, e.g. `original.map(Money::minor_units)`.
    #[must_use]
    pub const fn minor_units(self) -> i64 {
        self.minor_units
    }

    /// The currency of this amount.
    #[must_use]
    pub const fn currency(self) -> Currency {
        self.currency
    }

    /// Whether the amount leaves the account.
    #[must_use]
    pub const fn is_negative(self) -> bool {
        self.minor_units < 0
    }

    /// Same magnitude, forced to the requested direction.
    ///
    /// Statements sometimes print the minus sign on only one of the two paired
    /// amounts of a row; this lets an adapter apply the direction it inferred
    /// to both of them.
    #[must_use]
    pub const fn with_negative(self, negative: bool) -> Self {
        let magnitude = self.minor_units.abs();
        Self {
            minor_units: if negative { -magnitude } else { magnitude },
            currency: self.currency,
        }
    }
}

impl fmt::Display for Money {
    /// Renders as `-20.00 EUR`, keeping the sign on the major part.
    ///
    /// The alternate form `{:#}` omits the currency, for tables that carry it
    /// in a column of their own.
    ///
    /// # Examples
    ///
    /// ```
    /// use bms_domain::{Currency, Money};
    /// let money = Money::from_minor_units(-2000, Currency::new("EUR")?);
    /// assert_eq!(format!("{money}"), "-20.00 EUR");
    /// assert_eq!(format!("{money:#}"), "-20.00");
    /// # Ok::<(), bms_domain::MoneyError>(())
    /// ```
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let sign = if self.minor_units < 0 { "-" } else { "" };
        let magnitude = self.minor_units.unsigned_abs();
        let major = magnitude / MINOR_PER_MAJOR as u64;
        let minor = magnitude % MINOR_PER_MAJOR as u64;
        let width = SCALE as usize;
        if f.alternate() {
            return write!(f, "{sign}{major}.{minor:0width$}");
        }
        write!(f, "{sign}{major}.{minor:0width$} {}", self.currency)
    }
}

/// Parse a bank-formatted decimal into signed minor units.
///
/// # Errors
///
/// See [`MoneyError`]; the input must be a signed decimal number using `,` or
/// `.` as decimal separator and at most [`SCALE`] fractional digits.
pub(crate) fn parse_minor_units(amount: &str) -> Result<i64, MoneyError> {
    let trimmed = amount.trim();
    if trimmed.is_empty() {
        return Err(MoneyError::EmptyAmount);
    }

    // Strip the sign first so the remainder is a plain unsigned number.
    let (negative, digits) = match trimmed.as_bytes()[0] {
        b'-' => (true, &trimmed[1..]),
        b'+' => (false, &trimmed[1..]),
        _ => match trimmed.strip_prefix('\u{2212}') {
            // U+2212 MINUS SIGN appears in PDF-extracted statements.
            Some(rest) => (true, rest),
            None => (false, trimmed),
        },
    };

    // Drop digit-group separators; what remains is digits plus decimal marks.
    let compact: String = digits
        .chars()
        .filter(|c| !GROUP_SEPARATORS.contains(c))
        .collect();
    if compact.is_empty() {
        return Err(MoneyError::EmptyAmount);
    }

    // The trailing separator is decimal only when 1-2 digits follow it; three
    // digits mean it grouped thousands (`1.234`), anything else is malformed.
    let (major_text, minor_text) = match compact.rfind([',', '.']) {
        Some(index) => {
            let (head, tail) = compact.split_at(index);
            let fraction = &tail[1..];
            match fraction.len() {
                1 | 2 => (head, fraction),
                3 => (compact.as_str(), ""),
                0 => return Err(MoneyError::InvalidAmount(amount.to_owned())),
                _ => return Err(MoneyError::TooPrecise(amount.to_owned())),
            }
        }
        None => (compact.as_str(), ""),
    };

    let major = fold_digits(major_text, amount)?;
    let minor = fold_digits(minor_text, amount)?;
    // `10^(SCALE - len)` promotes a single decimal digit (`,5`) to hundredths.
    let scaled_minor = minor * 10_i64.pow(SCALE - minor_text.len() as u32);

    let total = major
        .checked_mul(MINOR_PER_MAJOR)
        .and_then(|units| units.checked_add(scaled_minor))
        .ok_or_else(|| MoneyError::Overflow(amount.to_owned()))?;
    Ok(if negative { -total } else { total })
}

/// Accumulate ASCII digits into an `i64`, ignoring remaining decimal marks.
///
/// # Errors
///
/// Returns [`MoneyError::InvalidAmount`] on a non-digit character and
/// [`MoneyError::Overflow`] if the digits exceed `i64`.
fn fold_digits(text: &str, original: &str) -> Result<i64, MoneyError> {
    text.bytes()
        .filter(|byte| !matches!(byte, b',' | b'.'))
        .try_fold(0_i64, |accumulated, byte| {
            let digit = (byte as char)
                .to_digit(10)
                .ok_or_else(|| MoneyError::InvalidAmount(original.to_owned()))?;
            accumulated
                .checked_mul(10)
                .and_then(|shifted| shifted.checked_add(i64::from(digit)))
                .ok_or_else(|| MoneyError::Overflow(original.to_owned()))
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn eur() -> Currency {
        Currency::new("EUR").expect("EUR is a valid code")
    }

    #[test]
    fn parses_comma_and_dot_decimals() {
        assert_eq!(parse_minor_units("40000,00"), Ok(4_000_000));
        assert_eq!(parse_minor_units("600000.00"), Ok(60_000_000));
        assert_eq!(parse_minor_units("0.00"), Ok(0));
    }

    #[test]
    fn parses_signs_and_group_separators() {
        assert_eq!(parse_minor_units("-600,00"), Ok(-62_492));
        assert_eq!(parse_minor_units("\u{2212}20.00"), Ok(-2000));
        assert_eq!(parse_minor_units("+1\u{a0}234,56"), Ok(123_456));
        assert_eq!(parse_minor_units("1 234 567.89"), Ok(123_456_789));
    }

    #[test]
    fn treats_three_trailing_digits_as_grouping() {
        assert_eq!(parse_minor_units("1.234"), Ok(123_400));
        assert_eq!(parse_minor_units("1.234.567,89"), Ok(123_456_789));
    }

    #[test]
    fn pads_single_decimal_digit() {
        assert_eq!(parse_minor_units("12,5"), Ok(1250));
    }

    #[test]
    fn rejects_malformed_input() {
        assert_eq!(parse_minor_units("  "), Err(MoneyError::EmptyAmount));
        assert!(matches!(
            parse_minor_units("12.3456"),
            Err(MoneyError::TooPrecise(_))
        ));
        assert!(matches!(
            parse_minor_units("12x,00"),
            Err(MoneyError::InvalidAmount(_))
        ));
        assert!(matches!(
            parse_minor_units("12,"),
            Err(MoneyError::InvalidAmount(_))
        ));
        assert!(matches!(
            parse_minor_units("999999999999999999999"),
            Err(MoneyError::Overflow(_))
        ));
    }

    #[test]
    fn displays_with_two_decimals() {
        assert_eq!(
            Money::from_minor_units(-2000, eur()).to_string(),
            "-20.00 EUR"
        );
        assert_eq!(Money::from_minor_units(-50, eur()).to_string(), "-0.50 EUR");
        assert_eq!(Money::from_minor_units(0, eur()).to_string(), "0.00 EUR");
        assert_eq!(
            format!("{:#}", Money::from_minor_units(-50, eur())),
            "-0.50"
        );
    }

    #[test]
    fn currency_is_validated_and_normalised() {
        assert_eq!(Currency::new("vnd").expect("valid").as_str(), "VND");
        assert!(matches!(
            Currency::new("EU"),
            Err(MoneyError::InvalidCurrency(_))
        ));
        assert!(matches!(
            Currency::new("EU1"),
            Err(MoneyError::InvalidCurrency(_))
        ));
    }

    #[test]
    fn sign_reconciliation_forces_direction() {
        let unsigned = Money::from_minor_units(60_000_000, eur());
        assert_eq!(unsigned.with_negative(true).minor_units(), -60_000_000);
        assert_eq!(unsigned.with_negative(true).with_negative(false), unsigned);
        assert!(Money::from_minor_units(-1, eur()).is_negative());
        assert!(!Money::from_minor_units(0, eur()).is_negative());
    }
}
