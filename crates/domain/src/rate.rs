//! Exchange rates: enough of them to say roughly what a history kept in
//! several currencies came to in one, and no more than that.
//!
//! Everything here is deliberately approximate, and the types say so. A rate
//! is a `f64` rather than a [`Money`]-style integer because it is not an
//! amount of money anybody holds; converting with it rounds to the two
//! decimals [`Money`] keeps and loses whatever the rounding loses. The figure
//! this produces is for reading, never for arithmetic that has to balance —
//! which is why the page writes it behind an `approximately` sign and the
//! per-currency totals beside it stay exact.
//!
//! A rate is read on a *day*, because that is the finest grain anybody
//! publishes one at and the finest grain a report needs.

use thiserror::Error;
use time::Date;
use time::format_description::BorrowedFormatItem;
use time::macros::format_description;

use crate::money::{Currency, Money};

/// The format a rate's day is written in: ISO 8601, which sorts as text in the
/// same order it sorts as a date.
pub const DAY: &[BorrowedFormatItem<'static>] = format_description!("[year]-[month]-[day]");

/// Why a rate could not be taken at its word.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum RateError {
    /// A rate that is not a positive, finite number.
    #[error("`{0}` is not a usable rate: a rate is a positive number")]
    NotPositive(String),
    /// A day that is not written as this module writes one.
    #[error("`{0}` is not a `YYYY-MM-DD` day")]
    NotADay(String),
}

/// Render a rate's day.
///
/// # Examples
///
/// ```
/// use bms_domain::rate;
/// use time::macros::date;
/// assert_eq!(rate::format_day(date!(2026 - 09 - 30)), "2026-09-30");
/// ```
#[must_use]
pub fn format_day(day: Date) -> String {
    day.format(DAY)
        .expect("the day format has no unsupported components")
}

/// Read a day written by [`format_day`].
///
/// # Errors
///
/// Returns [`RateError::NotADay`] when `value` is not a `YYYY-MM-DD` day.
pub fn parse_day(value: &str) -> Result<Date, RateError> {
    Date::parse(value, DAY).map_err(|_| RateError::NotADay(value.to_owned()))
}

/// What one currency was worth in another on one day.
///
/// Held in the direction the sources publish: `units` of `quote` to one of
/// `base`, so a EUR/VND rate is a number in the tens of thousands rather than
/// a number with four leading zeros, which is both easier to read in the
/// database and more precise in a `f64`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ExchangeRate {
    base: Currency,
    quote: Currency,
    units: f64,
}

impl ExchangeRate {
    /// A rate of `units` of `quote` to one `base`.
    ///
    /// # Errors
    ///
    /// Returns [`RateError::NotPositive`] unless `units` is finite and above
    /// zero. A zero or negative rate is not a rate anybody could have
    /// published, and dividing by it later would quietly produce an infinity.
    ///
    /// # Examples
    ///
    /// ```
    /// use bms_domain::{Currency, ExchangeRate};
    /// let eur = Currency::new("EUR")?;
    /// let vnd = Currency::new("VND")?;
    /// let rate = ExchangeRate::new(eur, vnd, 29_389.64)?;
    /// assert_eq!(rate.units(), 29_389.64);
    /// # Ok::<(), Box<dyn std::error::Error>>(())
    /// ```
    pub fn new(base: Currency, quote: Currency, units: f64) -> Result<Self, RateError> {
        if !units.is_finite() || units <= 0.0 {
            return Err(RateError::NotPositive(units.to_string()));
        }
        Ok(Self { base, quote, units })
    }

    /// The currency one unit of which the rate is quoted for.
    #[must_use]
    pub const fn base(&self) -> Currency {
        self.base
    }

    /// The currency the rate is quoted in.
    #[must_use]
    pub const fn quote(&self) -> Currency {
        self.quote
    }

    /// Units of [`Self::quote`] to one [`Self::base`].
    #[must_use]
    pub const fn units(&self) -> f64 {
        self.units
    }

    /// Convert `amount` to the other side of this rate.
    ///
    /// Works in whichever direction the amount arrives in: an amount in the
    /// base currency is multiplied, one in the quote currency divided.
    /// Returns `None` when `amount` is in neither currency, and when the
    /// result is too large for a [`Money`] — reporting that nothing can be
    /// said rather than saying something untrue.
    ///
    /// # Examples
    ///
    /// ```
    /// use bms_domain::{Currency, ExchangeRate, Money};
    /// let eur = Currency::new("EUR")?;
    /// let vnd = Currency::new("VND")?;
    /// let rate = ExchangeRate::new(eur, vnd, 29_389.64)?;
    ///
    /// // 250000.00 VND is about 8.51 EUR.
    /// let fare = Money::from_minor_units(-25_000_000, vnd);
    /// assert_eq!(rate.convert(fare), Some(Money::from_minor_units(-851, eur)));
    /// # Ok::<(), Box<dyn std::error::Error>>(())
    /// ```
    #[must_use]
    pub fn convert(&self, amount: Money) -> Option<Money> {
        let currency = amount.currency();
        let (into, factor) = if currency == self.quote {
            (self.base, 1.0 / self.units)
        } else if currency == self.base {
            (self.quote, self.units)
        } else {
            return None;
        };
        scale(amount.minor_units(), factor).map(|minor| Money::from_minor_units(minor, into))
    }
}

/// Multiply minor units by `factor`, or report that the answer will not fit.
///
/// Both currencies are scaled by the same number of decimals, so the whole
/// conversion is this one multiplication. The cast back is checked rather than
/// saturating: a rate and an amount that between them overflow an `i64` mean
/// something is wrong with the inputs, and a clamped total would be a lie
/// presented as a figure.
fn scale(minor: i64, factor: f64) -> Option<i64> {
    // `i64::MAX` is not exactly representable as a `f64`, so the comparison is
    // against the next power of two down, which is.
    const LIMIT: f64 = 9.223_372_036_854_775e18;
    #[expect(
        clippy::cast_precision_loss,
        reason = "a rate is approximate by nature; the figure is for reading"
    )]
    let scaled = (minor as f64) * factor;
    if !scaled.is_finite() || scaled.abs() >= LIMIT {
        return None;
    }
    #[expect(
        clippy::cast_possible_truncation,
        reason = "checked against LIMIT just above, and rounded first"
    )]
    Some(scaled.round() as i64)
}

/// Every rate one reading brought back: one day, one base currency.
///
/// A source publishes a whole table at once and charges nothing extra for the
/// currencies nobody asked about, so the whole table is kept. Which of them a
/// report needs depends on what the filters leave in, and that is not known
/// when the rates are read.
#[derive(Debug, Clone, PartialEq)]
pub struct RateTable {
    on: Date,
    base: Currency,
    quotes: Vec<(Currency, f64)>,
}

impl RateTable {
    /// An empty table for `base` on `on`.
    #[must_use]
    pub const fn new(on: Date, base: Currency) -> Self {
        Self {
            on,
            base,
            quotes: Vec::new(),
        }
    }

    /// Add a rate, ignoring the base's rate against itself.
    ///
    /// Sources include it, it is always one, and storing it would mean every
    /// lookup had to decide whether a currency converted to itself.
    ///
    /// # Errors
    ///
    /// Returns [`RateError`] if `units` is not a usable rate.
    pub fn insert(&mut self, quote: Currency, units: f64) -> Result<(), RateError> {
        let rate = ExchangeRate::new(self.base, quote, units)?;
        if quote != self.base {
            self.quotes.push((rate.quote(), rate.units()));
        }
        Ok(())
    }

    /// The day these rates were read for.
    #[must_use]
    pub const fn on(&self) -> Date {
        self.on
    }

    /// The currency every rate is quoted against.
    #[must_use]
    pub const fn base(&self) -> Currency {
        self.base
    }

    /// Every rate held, as rates.
    pub fn rates(&self) -> impl Iterator<Item = ExchangeRate> + '_ {
        self.quotes.iter().map(|&(quote, units)| ExchangeRate {
            base: self.base,
            quote,
            units,
        })
    }

    /// How many rates the table holds.
    #[must_use]
    pub fn len(&self) -> usize {
        self.quotes.len()
    }

    /// Whether the table holds no rates at all.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.quotes.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use time::macros::date;

    use super::*;

    /// The three currencies this database actually holds.
    fn currency(code: &str) -> Currency {
        Currency::new(code).expect("fixture currency is valid")
    }

    #[test]
    fn a_rate_converts_in_both_directions() {
        let eur = currency("EUR");
        let vnd = currency("VND");
        let rate = ExchangeRate::new(eur, vnd, 29_389.64).expect("a positive rate");

        // 250000.00 VND at 29389.64 to the euro is 8.5147... euros.
        let fare = Money::from_minor_units(-25_000_000, vnd);
        assert_eq!(
            rate.convert(fare),
            Some(Money::from_minor_units(-851, eur))
        );
        // And the other way, which is the multiplication rather than the
        // division.
        assert_eq!(
            rate.convert(Money::from_minor_units(100, eur)),
            Some(Money::from_minor_units(2_938_964, vnd))
        );
    }

    #[test]
    fn a_rate_says_nothing_about_a_currency_it_does_not_name() {
        let rate = ExchangeRate::new(currency("EUR"), currency("VND"), 29_389.64)
            .expect("a positive rate");

        assert_eq!(
            rate.convert(Money::from_minor_units(-62_492, currency("RUB"))),
            None,
            "neither side of this rate is the rouble"
        );
    }

    #[test]
    fn a_rate_nobody_could_have_published_is_refused() {
        let eur = currency("EUR");
        let vnd = currency("VND");

        assert!(matches!(
            ExchangeRate::new(eur, vnd, 0.0),
            Err(RateError::NotPositive(_))
        ));
        assert!(matches!(
            ExchangeRate::new(eur, vnd, -1.5),
            Err(RateError::NotPositive(_))
        ));
        assert!(matches!(
            ExchangeRate::new(eur, vnd, f64::NAN),
            Err(RateError::NotPositive(_))
        ));
        assert!(matches!(
            ExchangeRate::new(eur, vnd, f64::INFINITY),
            Err(RateError::NotPositive(_))
        ));
    }

    #[test]
    fn an_amount_too_large_to_convert_is_reported_rather_than_clamped() {
        let rate = ExchangeRate::new(currency("EUR"), currency("VND"), 29_389.64)
            .expect("a positive rate");

        assert_eq!(
            rate.convert(Money::from_minor_units(i64::MAX, rate.base())),
            None
        );
    }

    #[test]
    fn a_table_keeps_what_it_was_given_except_the_base_itself() {
        let eur = currency("EUR");
        let mut table = RateTable::new(date!(2026 - 09 - 30), eur);
        table.insert(currency("VND"), 29_389.64).expect("positive");
        table.insert(currency("RUB"), 94.897_569).expect("positive");
        // Every source quotes the base against itself; it is always one.
        table.insert(eur, 1.0).expect("positive");

        assert_eq!(table.len(), 2);
        assert!(!table.is_empty());
        assert_eq!(table.on(), date!(2026 - 09 - 30));
        assert!(table.rates().all(|rate| rate.base() == eur));
        assert!(table.rates().any(|rate| rate.quote() == currency("VND")));
        assert!(table.rates().all(|rate| rate.quote() != eur));
    }

    #[test]
    fn a_day_survives_being_written_and_read_back() {
        let day = date!(2026 - 09 - 30);

        assert_eq!(format_day(day), "2026-09-30");
        assert_eq!(parse_day("2026-09-30"), Ok(day));
        assert!(matches!(
            parse_day("30/09/2026"),
            Err(RateError::NotADay(_))
        ));
    }
}
