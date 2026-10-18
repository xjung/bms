//! Exchange rates: reading them from wherever they are published, and using
//! them to say roughly what a mixed-currency report came to in one currency.
//!
//! Two use cases, kept apart because they answer to different people.
//! [`LoadRates`] runs when somebody asks for it and is the only thing in this
//! program that reaches the internet; [`ApproximateTotal`] runs on every
//! report and reads nothing but the database.

use std::collections::HashMap;

use bms_domain::{Currency, ExchangeRate, Money, RateError};
use thiserror::Error;
use time::{Date, Weekday};

use crate::ports::{
    ExchangeRateRepository, RateSource, RateSourceError, RepositoryError, SettingsRepository,
    SummaryDimension, SummaryRow,
};
use crate::query::SummaryReport;

/// The setting naming the currency the accounts are kept in.
///
/// Reports are totalled in it and budgets are compared in it, which is why it
/// is not called the report's any more. Named here because this is where it
/// is read: the web layer only passes it through, and the key is not a detail
/// of any one front door.
pub const MAIN_CURRENCY: &str = "main_currency";

/// Failure to read rates in.
#[derive(Debug, Error)]
pub enum RatesError {
    /// The site could not be read.
    #[error(transparent)]
    Source(#[from] RateSourceError),
    /// The rates could not be stored.
    #[error(transparent)]
    Storage(#[from] RepositoryError),
    /// The currency to read rates against is not a currency.
    #[error(transparent)]
    Currency(#[from] RateError),
    /// The period ends before it starts.
    #[error("a period ends after it starts")]
    Backwards,
    /// The period is longer than one reading should try to cover.
    #[error("a period of {weeks} weeks is more than the {most} readings one go will make")]
    TooLong {
        /// How many weeks the period spans.
        weeks: i64,
        /// How many readings are allowed.
        most: usize,
    },
    /// Fewer currencies were named than a rate can relate.
    #[error("name at least {fewest} currencies to read rates between; {named} was not enough")]
    TooFewCurrencies {
        /// How many were named.
        named: usize,
        /// How many are needed.
        fewest: usize,
    },
}

/// Most days one reading will ask the site about.
///
/// A week apart, this is a little under six years, which is longer than any
/// history this program is likely to hold. It is a bound on the waiting and
/// on how hard a free service is leaned on, not a tuning knob.
pub const MOST_READINGS: usize = 300;

/// Fewest currencies a reading is worth doing for.
///
/// A rate is a relation between two currencies. Asked for one, there is
/// nothing to relate it to.
pub const FEWEST_CURRENCIES: usize = 2;

/// What one reading of the rates brought back.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RateLoad {
    /// The site they were read from.
    pub site: String,
    /// The first day read for.
    pub from: Date,
    /// The last day read for.
    pub to: Date,
    /// The currency they are quoted against.
    pub base: Currency,
    /// How many days the site had rates for.
    pub days: usize,
    /// How many rates were stored across those days.
    pub stored: usize,
    /// Days in the period the site published nothing for.
    ///
    /// Counted rather than fatal: one gap in a year is a fact about the
    /// dataset, and abandoning the other 364 days over it would help nobody.
    pub skipped: usize,
}

/// Read the rates covering a period and keep them.
pub struct LoadRates<'a> {
    source: &'a dyn RateSource,
    rates: &'a dyn ExchangeRateRepository,
}

impl<'a> LoadRates<'a> {
    /// Wire the use case to its ports.
    #[must_use]
    pub const fn new(source: &'a dyn RateSource, rates: &'a dyn ExchangeRateRepository) -> Self {
        Self { source, rates }
    }

    /// The site this would read from, for the question asked before it runs.
    #[must_use]
    pub fn site(&self) -> &str {
        self.source.site()
    }

    /// Read the rates between `base` and `quotes` across a period, and store
    /// them.
    ///
    /// One reading a week, at each week's end, plus the period's own last
    /// day. The site publishes a day at a time, so reading every day of a
    /// year would be three hundred and sixty-five requests to somebody else's
    /// free service for a figure this program already marks approximate; a
    /// week apart, a year is fifty-three, and no report inside the period
    /// converts at a rate more than a few days off its own date. The last day
    /// is always read because that is the day a report of this very period
    /// will ask for.
    ///
    /// Reading a day twice is harmless: a rate replaces the one held for that
    /// day, base and quote, so a day re-read is a day corrected rather than a
    /// day stored twice.
    ///
    /// # Errors
    ///
    /// Returns [`RatesError::Backwards`] if `to` is before `from`,
    /// [`RatesError::TooLong`] if the period needs more than
    /// [`MOST_READINGS`] of them, [`RatesError::TooFewCurrencies`] if fewer
    /// than [`FEWEST_CURRENCIES`] were named, and otherwise whatever the site
    /// or the store failed with. A day the site simply has no rates for is
    /// counted in [`RateLoad::skipped`], not returned as an error.
    pub fn run(
        &self,
        base: Currency,
        quotes: &[Currency],
        from: Date,
        to: Date,
    ) -> Result<RateLoad, RatesError> {
        if to < from {
            return Err(RatesError::Backwards);
        }
        // The base is not a quote of itself, so a reading against one other
        // currency is still a reading; it is the *choice* that must name two.
        if quotes.len() < FEWEST_CURRENCIES {
            return Err(RatesError::TooFewCurrencies {
                named: quotes.len(),
                fewest: FEWEST_CURRENCIES,
            });
        }
        let days = readings(from, to)?;
        let wanted: Vec<Currency> = quotes
            .iter()
            .copied()
            .filter(|quote| *quote != base)
            .collect();

        let mut load = RateLoad {
            site: self.source.site().to_owned(),
            from,
            to,
            base,
            days: 0,
            stored: 0,
            skipped: 0,
        };
        for day in days {
            match self.source.rates_on(base, &wanted, day) {
                Ok(table) => {
                    load.stored += self.rates.save_rates(&table)?;
                    load.days += 1;
                }
                Err(RateSourceError::NoSuchDay { .. }) => load.skipped += 1,
                // A site that cannot be reached will not be reachable for the
                // next fifty weeks either, and the days already read are
                // stored and kept.
                Err(other) => return Err(other.into()),
            }
        }
        Ok(load)
    }
}

/// The days of `from..=to` worth asking about: each week's end, and the last
/// day of the period.
///
/// Sunday, because the calendar this program draws starts its weeks on
/// Monday. A period's final day is read whatever weekday it falls on, and is
/// not read twice when it is itself a Sunday.
///
/// # Errors
///
/// Returns [`RatesError::TooLong`] once the period needs more readings than
/// [`MOST_READINGS`], which also bounds the walking this does.
fn readings(from: Date, to: Date) -> Result<Vec<Date>, RatesError> {
    let mut days = Vec::new();
    let mut day = from;
    while day < to {
        if day.weekday() == Weekday::Sunday {
            days.push(day);
            if days.len() >= MOST_READINGS {
                return Err(RatesError::TooLong {
                    weeks: (to - from).whole_days() / 7 + 1,
                    most: MOST_READINGS,
                });
            }
        }
        // A date that cannot be stepped past is the end of the calendar, and
        // `to` is behind us by then.
        day = day.next_day().ok_or(RatesError::Backwards)?;
    }
    days.push(to);
    Ok(days)
}

/// What a report comes to in one currency, as near as the stored rates can
/// say.
///
/// Every field is approximate, and the three that describe the rates used are
/// there so that a reader can see how approximate. `on` against a period's
/// own end date is the difference between "this is what it was" and "this is
/// the nearest I have".
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Approximation {
    /// The currency everything was converted into.
    pub currency: Currency,
    /// Converted income.
    pub income: Money,
    /// Converted expenses, as a positive magnitude.
    pub expense: Money,
    /// Income less expenses.
    pub net: Money,
    /// The day the rates used were read for.
    pub on: Date,
    /// Currencies no stored rate covered, which are therefore missing from
    /// the figures above.
    ///
    /// Reported rather than silently dropped: a total short of a currency is
    /// not the total, and a reader who cannot see that it is short has been
    /// misled.
    pub missing: Vec<Currency>,
}

/// One of a report's groups, converted into the main currency.
///
/// A report is one report per currency, so a category bought in two of them
/// is two rows a reader cannot add up or rank against each other. This is
/// that row once, in one currency — approximate, like everything else
/// converted here, and kept well away from the exact figures it is derived
/// from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ApproximateRow {
    /// The group, exactly as the exact rows spell it.
    pub group: String,
    /// Converted income.
    pub income: Money,
    /// Converted expenses, as a positive magnitude.
    pub expense: Money,
    /// Income less expenses.
    pub net: Money,
    /// Transactions behind it, across every currency.
    pub count: u64,
    /// Currencies of this group that no stored rate covered, and which are
    /// therefore not in the figures above.
    pub missing: Vec<Currency>,
}

/// Total a report's currencies into one, at the rates of a given day.
pub struct ApproximateTotal<'a> {
    rates: &'a dyn ExchangeRateRepository,
}

impl<'a> ApproximateTotal<'a> {
    /// Wire the use case to the rate store.
    #[must_use]
    pub const fn new(rates: &'a dyn ExchangeRateRepository) -> Self {
        Self { rates }
    }

    /// The currency reports are totalled in, as chosen in the settings.
    ///
    /// `None` when nobody has chosen one, which is the state every database
    /// starts in: a program that guessed a currency here would be answering a
    /// question nobody asked.
    ///
    /// # Errors
    ///
    /// Returns [`RepositoryError`] on backend failure.
    pub fn chosen(settings: &dyn SettingsRepository) -> Result<Option<Currency>, RepositoryError> {
        let Some(code) = settings.setting(MAIN_CURRENCY)? else {
            return Ok(None);
        };
        // A code stored by an older build, or edited by hand, is not worth an
        // error on every report: it is a setting, and the remedy is to choose
        // again.
        Ok(Currency::new(&code).ok())
    }

    /// Convert `totals` into `currency` at the rates nearest `on`.
    ///
    /// `None` when there is nothing to say: no rate for any currency present
    /// is stored at all. A total that covers some currencies and not others
    /// is returned, with the rest named in [`Approximation::missing`].
    ///
    /// # Errors
    ///
    /// Returns [`RepositoryError`] on backend failure or a corrupt rate.
    pub fn of(
        &self,
        totals: &[SummaryRow],
        currency: Currency,
        on: Date,
    ) -> Result<Option<Approximation>, RepositoryError> {
        let mut income = 0_i64;
        let mut expense = 0_i64;
        let mut missing = Vec::new();
        // The day of the rate actually used, which is the furthest from `on`
        // of the ones used: a total is only as current as its stalest part.
        let mut used: Option<Date> = None;
        let mut converted = false;

        for total in totals {
            let rate = if total.currency == currency {
                // The report currency needs no rate, and asking for one would
                // find none: a rate against itself is not stored.
                None
            } else {
                match self.rates.rate_near(currency, total.currency, on)? {
                    Some((rate, day)) => {
                        if used.is_none_or(|held| distance(day, on) > distance(held, on)) {
                            used = Some(day);
                        }
                        Some(rate)
                    }
                    None => {
                        missing.push(total.currency);
                        continue;
                    }
                }
            };
            let Some((in_income, in_expense)) = convert_both(total, rate, currency) else {
                missing.push(total.currency);
                continue;
            };
            income += in_income.minor_units();
            expense += in_expense.minor_units();
            converted = true;
        }

        if !converted {
            return Ok(None);
        }
        Ok(Some(Approximation {
            currency,
            income: Money::from_minor_units(income, currency),
            expense: Money::from_minor_units(expense, currency),
            net: Money::from_minor_units(income - expense, currency),
            // Every converted row had a rate, so `used` is set unless the only
            // rows were in the report currency itself, where `on` is exact.
            on: used.unwrap_or(on),
            missing,
        }))
    }

    /// Every group of `report`, converted into `currency` at the rates
    /// nearest `on`, with the groups of each currency added together.
    ///
    /// The exact tables stay one per currency; this is the one place a
    /// category bought in euros and in dong becomes a single figure, which is
    /// the only way to rank the two against each other. Groups keep the order
    /// the dimension implies — chronological for months, dearest first
    /// otherwise — because the combined order is a question the per-currency
    /// tables never had to answer.
    ///
    /// A group no rate covers at all is still listed, at whatever it came to
    /// in the currencies that did convert, with the rest named in
    /// [`ApproximateRow::missing`]. An empty result means nothing could be
    /// converted at all.
    ///
    /// # Errors
    ///
    /// Returns [`RepositoryError`] on backend failure or a corrupt rate.
    pub fn rows(
        &self,
        report: &SummaryReport,
        currency: Currency,
        on: Date,
    ) -> Result<Vec<ApproximateRow>, RepositoryError> {
        // One lookup per currency rather than one per row: a report of two
        // hundred categories in three currencies asks three questions.
        let mut rates: HashMap<Currency, Conversion> = HashMap::new();
        let mut combined: Vec<ApproximateRow> = Vec::new();

        for row in &report.rows {
            let conversion = match rates.get(&row.currency) {
                Some(held) => *held,
                None => {
                    let found = if row.currency == currency {
                        // A rate against itself is not stored, and not needed.
                        Conversion::Direct
                    } else {
                        match self.rates.rate_near(currency, row.currency, on)? {
                            Some((rate, _)) => Conversion::At(rate),
                            None => Conversion::Impossible,
                        }
                    };
                    rates.insert(row.currency, found);
                    found
                }
            };
            if matches!(conversion, Conversion::Impossible) {
                missing_in(&mut combined, row, currency);
                continue;
            }
            let Some((income, expense)) = convert_both(row, conversion.rate(), currency) else {
                missing_in(&mut combined, row, currency);
                continue;
            };
            let at = find_or_push(&mut combined, &row.group, currency);
            combined[at].income = Money::from_minor_units(
                combined[at].income.minor_units() + income.minor_units(),
                currency,
            );
            combined[at].expense = Money::from_minor_units(
                combined[at].expense.minor_units() + expense.minor_units(),
                currency,
            );
            combined[at].count += row.count;
        }

        for row in &mut combined {
            row.net = Money::from_minor_units(
                row.income.minor_units() - row.expense.minor_units(),
                currency,
            );
        }
        // A group nothing converted carries no figure worth ranking, so it
        // sorts on its name alone wherever the others put it.
        match report.group_by {
            SummaryDimension::Month => combined.sort_by(|a, b| a.group.cmp(&b.group)),
            SummaryDimension::Category | SummaryDimension::Group | SummaryDimension::Source => {
                combined.sort_by(|a, b| {
                    b.expense
                        .minor_units()
                        .cmp(&a.expense.minor_units())
                        .then_with(|| a.group.cmp(&b.group))
                });
            }
        }
        Ok(combined)
    }
}

/// What turning one of a report's currencies into the main one takes.
///
/// Three outcomes, not two: "it is already the main currency" and "no stored
/// rate relates the two" both have no rate to show, and treating them alike
/// would silently total a currency nothing could convert.
#[derive(Debug, Clone, Copy)]
enum Conversion {
    /// The row is already in the main currency.
    Direct,
    /// Multiply by this.
    At(ExchangeRate),
    /// Nothing stored relates the two currencies.
    Impossible,
}

impl Conversion {
    /// The rate to multiply by, in the form [`convert_both`] takes it.
    const fn rate(self) -> Option<ExchangeRate> {
        match self {
            Self::At(rate) => Some(rate),
            Self::Direct | Self::Impossible => None,
        }
    }
}

/// Note that `row`'s currency could not be converted, against its group.
///
/// The group still appears: a reader looking for "eating out" must find it,
/// and finding it short of a currency it names is the honest answer. The
/// figures stay in `into`, because they are what the group came to in the
/// currencies that *did* convert.
fn missing_in(combined: &mut Vec<ApproximateRow>, row: &SummaryRow, into: Currency) {
    let at = find_or_push(combined, &row.group, into);
    if !combined[at].missing.contains(&row.currency) {
        combined[at].missing.push(row.currency);
    }
}

/// Where `group` sits in `combined`, appending an empty one if it is new.
fn find_or_push(combined: &mut Vec<ApproximateRow>, group: &str, currency: Currency) -> usize {
    if let Some(at) = combined.iter().position(|row| row.group == group) {
        return at;
    }
    combined.push(ApproximateRow {
        group: group.to_owned(),
        income: Money::from_minor_units(0, currency),
        expense: Money::from_minor_units(0, currency),
        net: Money::from_minor_units(0, currency),
        count: 0,
        missing: Vec::new(),
    });
    combined.len() - 1
}

/// Convert both halves of a total, or report that neither can be.
///
/// Both or neither: half a group converted would be an income without its
/// expenses, which reads as a profit.
fn convert_both(
    total: &SummaryRow,
    rate: Option<ExchangeRate>,
    into: Currency,
) -> Option<(Money, Money)> {
    let income = Money::from_minor_units(total.income_minor, total.currency);
    let expense = Money::from_minor_units(total.expense_minor, total.currency);
    match rate {
        None => Some((income, expense)),
        Some(rate) => Some((rate.convert(income)?, rate.convert(expense)?)),
    }
    .filter(|(income, expense)| income.currency() == into && expense.currency() == into)
}

/// How many days apart two days are, in either direction.
fn distance(left: Date, right: Date) -> i64 {
    (left - right).whole_days().abs()
}

#[cfg(test)]
mod tests {
    use bms_domain::RateTable;
    use time::macros::date;

    use super::*;
    use crate::testing::{FakeRateSource, FakeRates, FakeSettings};

    /// A currency for fixtures.
    fn currency(code: &str) -> Currency {
        Currency::new(code).expect("fixture currency is valid")
    }

    /// A per-currency total, as `summarize` produces one.
    fn total(code: &str, income_minor: i64, expense_minor: i64) -> SummaryRow {
        SummaryRow {
            group: "total".to_owned(),
            currency: currency(code),
            income_minor,
            expense_minor,
            count: 1,
        }
    }

    /// A rate store holding the euro rates of one day.
    fn stored(day: Date) -> FakeRates {
        let store = FakeRates::default();
        let mut table = RateTable::new(day, currency("EUR"));
        table.insert(currency("VND"), 29_389.64).expect("positive");
        table.insert(currency("RUB"), 94.897_569).expect("positive");
        store.save_rates(&table).expect("storable");
        store
    }

    /// The three currencies a reading is asked for in these tests.
    fn three() -> Vec<Currency> {
        vec![currency("EUR"), currency("RUB"), currency("VND")]
    }

    /// Every day from `from` to `to`, which is what a source has rates for.
    fn every_day(from: Date, to: Date) -> Vec<Date> {
        let mut days = Vec::new();
        let mut day = from;
        while day <= to {
            days.push(day);
            day = day.next_day().expect("the fixture stays in this century");
        }
        days
    }

    #[test]
    fn a_period_is_read_once_a_week_and_again_on_its_last_day() {
        let rates = FakeRates::default();
        // 1 September 2026 is a Tuesday; the Sundays are the 6th, 13th, 20th
        // and 27th, and the period ends on a Wednesday.
        let days = every_day(date!(2026 - 09 - 01), date!(2026 - 09 - 30));
        let source = FakeRateSource::new("example.test", days);
        let load = LoadRates::new(&source, &rates);

        assert_eq!(load.site(), "example.test");
        let report = load
            .run(
                currency("EUR"),
                &three(),
                date!(2026 - 09 - 01),
                date!(2026 - 09 - 30),
            )
            .expect("the fake answers");

        assert_eq!(
            source.asked(),
            vec![
                date!(2026 - 09 - 06),
                date!(2026 - 09 - 13),
                date!(2026 - 09 - 20),
                date!(2026 - 09 - 27),
                date!(2026 - 09 - 30),
            ],
            "each week's end, and the day the period itself ends on"
        );
        assert_eq!(report.days, 5);
        assert_eq!(report.skipped, 0);
        assert_eq!(report.from, date!(2026 - 09 - 01));
        assert_eq!(report.to, date!(2026 - 09 - 30));
        // Two rates a reading: the base is not a quote of itself.
        assert_eq!(report.stored, 10);
        assert_eq!(
            source.wanted(),
            vec![currency("RUB"), currency("VND")],
            "the euro is the base, so it is not asked for as a quote"
        );
    }

    #[test]
    fn a_period_ending_on_a_week_end_does_not_read_that_day_twice() {
        let rates = FakeRates::default();
        let days = every_day(date!(2026 - 09 - 21), date!(2026 - 09 - 27));
        let source = FakeRateSource::new("example.test", days);

        LoadRates::new(&source, &rates)
            .run(
                currency("EUR"),
                &three(),
                date!(2026 - 09 - 21),
                date!(2026 - 09 - 27),
            )
            .expect("the fake answers");

        assert_eq!(
            source.asked(),
            vec![date!(2026 - 09 - 27)],
            "the Sunday it ends on is the week's end and the period's"
        );
    }

    #[test]
    fn one_day_is_a_period_of_one_reading() {
        let rates = FakeRates::default();
        let source = FakeRateSource::new("example.test", [date!(2026 - 09 - 30)]);

        LoadRates::new(&source, &rates)
            .run(
                currency("EUR"),
                &three(),
                date!(2026 - 09 - 30),
                date!(2026 - 09 - 30),
            )
            .expect("the fake answers");

        assert_eq!(source.asked(), vec![date!(2026 - 09 - 30)]);
    }

    #[test]
    fn a_year_is_fifty_odd_readings_rather_than_three_hundred_odd() {
        let rates = FakeRates::default();
        let days = every_day(date!(2026 - 01 - 01), date!(2026 - 12 - 31));
        let source = FakeRateSource::new("example.test", days);

        let report = LoadRates::new(&source, &rates)
            .run(
                currency("EUR"),
                &three(),
                date!(2026 - 01 - 01),
                date!(2026 - 12 - 31),
            )
            .expect("the fake answers");

        assert_eq!(report.days, 53, "fifty-two Sundays and the last day");
        assert!(
            source
                .asked()
                .iter()
                .all(|day| *day >= date!(2026 - 01 - 01))
        );
    }

    #[test]
    fn a_day_the_site_has_nothing_for_is_counted_rather_than_fatal() {
        let rates = FakeRates::default();
        // The site is missing the middle Sunday of the three weeks read.
        let source = FakeRateSource::new(
            "example.test",
            [date!(2026 - 09 - 06), date!(2026 - 09 - 20)],
        );

        let report = LoadRates::new(&source, &rates)
            .run(
                currency("EUR"),
                &three(),
                date!(2026 - 09 - 01),
                date!(2026 - 09 - 20),
            )
            .expect("one gap does not abandon the rest");

        assert_eq!(report.days, 2, "the 6th and the 20th");
        assert_eq!(report.skipped, 1, "the 13th");
        assert_eq!(report.stored, 4);
    }

    #[test]
    fn reading_a_day_twice_corrects_it_rather_than_storing_it_twice() {
        let rates = FakeRates::default();
        let source = FakeRateSource::new("example.test", [date!(2026 - 09 - 30)]);
        let load = LoadRates::new(&source, &rates);
        let one_day = |from, to| load.run(currency("EUR"), &three(), from, to);

        one_day(date!(2026 - 09 - 30), date!(2026 - 09 - 30)).expect("the fake answers");
        one_day(date!(2026 - 09 - 30), date!(2026 - 09 - 30)).expect("the fake answers");

        assert_eq!(rates.len(), 2);
    }

    #[test]
    fn a_period_nobody_could_sit_through_is_refused_before_it_starts() {
        let rates = FakeRates::default();
        let source = FakeRateSource::new("example.test", []);
        let load = LoadRates::new(&source, &rates);

        // Six years is over three hundred weeks, and so over three hundred
        // requests to somebody else's free service.
        let error = load
            .run(
                currency("EUR"),
                &three(),
                date!(2020 - 01 - 01),
                date!(2026 - 09 - 30),
            )
            .expect_err("that is years of requests");

        assert!(matches!(error, RatesError::TooLong { .. }), "{error}");
        assert!(source.asked().is_empty(), "nothing was asked at all");
    }

    #[test]
    fn a_reading_needs_two_currencies_to_relate() {
        let rates = FakeRates::default();
        let source = FakeRateSource::new("example.test", [date!(2026 - 09 - 30)]);

        let error = LoadRates::new(&source, &rates)
            .run(
                currency("EUR"),
                &[currency("EUR")],
                date!(2026 - 09 - 30),
                date!(2026 - 09 - 30),
            )
            .expect_err("one currency relates to nothing");

        assert!(
            matches!(error, RatesError::TooFewCurrencies { .. }),
            "{error}"
        );
        assert!(source.asked().is_empty());
    }

    #[test]
    fn a_period_that_ends_before_it_starts_is_refused() {
        let rates = FakeRates::default();
        let source = FakeRateSource::new("example.test", []);

        let error = LoadRates::new(&source, &rates)
            .run(
                currency("EUR"),
                &three(),
                date!(2026 - 09 - 30),
                date!(2026 - 09 - 01),
            )
            .expect_err("that is not a period");

        assert!(matches!(error, RatesError::Backwards), "{error}");
    }

    #[test]
    fn a_report_in_several_currencies_comes_to_one_figure() {
        let rates = stored(date!(2026 - 09 - 30));
        let totals = [
            total("EUR", 146_909, 68_123),
            total("VND", 0, 25_000_000),
            total("RUB", 350_000, 62_492),
        ];

        let approximate = ApproximateTotal::new(&rates)
            .of(&totals, currency("EUR"), date!(2026 - 09 - 30))
            .expect("readable")
            .expect("rates for every currency are stored");

        assert_eq!(approximate.currency, currency("EUR"));
        assert!(approximate.missing.is_empty());
        assert_eq!(approximate.on, date!(2026 - 09 - 30));
        // 1469.09 EUR + 0 VND + 3728.51 RUB at 94.897569 = 1469.09 + 39.29.
        assert_eq!(approximate.income.minor_units(), 146_909 + 3688);
        // 681.23 EUR + 250000.00 VND at 29389.64 + 600.00 RUB.
        assert_eq!(approximate.expense.minor_units(), 68_123 + 851 + 659);
        assert_eq!(
            approximate.net.minor_units(),
            approximate.income.minor_units() - approximate.expense.minor_units()
        );
    }

    #[test]
    fn a_currency_no_rate_covers_is_named_rather_than_dropped_silently() {
        let rates = stored(date!(2026 - 09 - 30));
        let totals = [total("EUR", 100_000, 0), total("GBP", 50_000, 0)];

        let approximate = ApproximateTotal::new(&rates)
            .of(&totals, currency("EUR"), date!(2026 - 09 - 30))
            .expect("readable")
            .expect("the euro total alone is still a figure");

        assert_eq!(approximate.missing, vec![currency("GBP")]);
        assert_eq!(
            approximate.income.minor_units(),
            100_000,
            "the pounds are not in it, which is what `missing` says"
        );
    }

    #[test]
    fn with_no_rates_at_all_there_is_nothing_to_say() {
        let rates = FakeRates::default();
        let totals = [total("VND", 0, 25_000_000)];

        assert_eq!(
            ApproximateTotal::new(&rates)
                .of(&totals, currency("EUR"), date!(2026 - 09 - 30))
                .expect("readable"),
            None
        );
    }

    #[test]
    fn the_nearest_day_is_used_and_reported_as_the_day_it_is() {
        // Rates read a week before the period ends, and none since.
        let rates = stored(date!(2026 - 09 - 23));
        let totals = [total("VND", 0, 25_000_000)];

        let approximate = ApproximateTotal::new(&rates)
            .of(&totals, currency("EUR"), date!(2026 - 09 - 30))
            .expect("readable")
            .expect("the nearest day answers");

        assert_eq!(
            approximate.on,
            date!(2026 - 09 - 23),
            "the figure names the day it is really from"
        );
    }

    #[test]
    fn the_stalest_rate_used_is_the_one_the_total_is_dated_by() {
        // Two days stored, and a currency only the older one covers.
        let rates = stored(date!(2026 - 09 - 23));
        let mut later = RateTable::new(date!(2026 - 09 - 30), currency("EUR"));
        later.insert(currency("VND"), 29_000.0).expect("positive");
        rates.save_rates(&later).expect("storable");
        let totals = [total("VND", 0, 100_000), total("RUB", 0, 100_000)];

        let approximate = ApproximateTotal::new(&rates)
            .of(&totals, currency("EUR"), date!(2026 - 09 - 30))
            .expect("readable")
            .expect("both currencies are covered, if not by the same day");

        assert_eq!(
            approximate.on,
            date!(2026 - 09 - 23),
            "a total is only as current as its stalest part"
        );
    }

    #[test]
    fn a_currency_nobody_has_chosen_is_not_guessed_at() {
        let settings = FakeSettings::default();

        assert_eq!(ApproximateTotal::chosen(&settings).expect("readable"), None);
        settings
            .set_setting(MAIN_CURRENCY, Some("eur"))
            .expect("storable");
        assert_eq!(
            ApproximateTotal::chosen(&settings).expect("readable"),
            Some(currency("EUR")),
            "a code is a code whatever case it was typed in"
        );
        // Nonsense in the setting is not worth failing every report over.
        settings
            .set_setting(MAIN_CURRENCY, Some("not a currency"))
            .expect("storable");
        assert_eq!(ApproximateTotal::chosen(&settings).expect("readable"), None);
    }

    /// One of a report's rows, which is a group in one currency.
    fn row(group: &str, code: &str, income_minor: i64, expense_minor: i64) -> SummaryRow {
        SummaryRow {
            group: group.to_owned(),
            currency: currency(code),
            income_minor,
            expense_minor,
            count: 1,
        }
    }

    /// A report of `rows`, grouped by `group_by`, with no totals: `rows` is
    /// all these tests read.
    fn report(group_by: SummaryDimension, rows: Vec<SummaryRow>) -> SummaryReport {
        SummaryReport {
            group_by,
            rows,
            totals: Vec::new(),
        }
    }

    /// The whole point of the converted table: a category bought in two
    /// currencies is two rows nobody can add up, and one row here.
    #[test]
    fn a_groups_currencies_are_added_together_in_the_one_table_that_can() {
        let day = date!(2026 - 09 - 30);
        let rates = stored(day);
        let report = report(
            SummaryDimension::Category,
            vec![
                row("Кафе", "EUR", 0, 1_000),
                row("Кафе", "VND", 0, 2_938_964),
                row("Такси", "EUR", 0, 500),
            ],
        );

        let converted = ApproximateTotal::new(&rates)
            .rows(&report, currency("EUR"), day)
            .expect("convertible");

        assert_eq!(converted.len(), 2, "one row per group, not per currency");
        assert_eq!(converted[0].group, "Кафе");
        assert_eq!(
            converted[0].expense.minor_units(),
            1_100,
            "ten euros, plus 2 938 964 dong which is one of them"
        );
        assert_eq!(converted[0].count, 2, "both rows' transactions");
        assert!(converted[0].missing.is_empty());
        assert_eq!(converted[1].group, "Такси");
        assert_eq!(
            converted[1].expense.minor_units(),
            500,
            "the main currency needs no rate"
        );
    }

    /// Dearest first, because a reader of a report wants to know where the
    /// money went; the per-currency tables order that way and the combined
    /// one must not disagree with them.
    #[test]
    fn the_converted_table_leads_with_the_dearest_group() {
        let day = date!(2026 - 09 - 30);
        let rates = stored(day);
        let report = report(
            SummaryDimension::Category,
            vec![
                row("Мелочи", "EUR", 0, 100),
                row("Квартира", "RUB", 0, 9_489_756),
                row("Еда", "EUR", 0, 5_000),
            ],
        );

        let converted = ApproximateTotal::new(&rates)
            .rows(&report, currency("EUR"), day)
            .expect("convertible");

        let order: Vec<&str> = converted.iter().map(|row| row.group.as_str()).collect();
        assert_eq!(order, ["Квартира", "Еда", "Мелочи"]);
    }

    /// Months read as months, whatever they cost.
    #[test]
    fn a_report_by_month_stays_chronological_when_converted() {
        let day = date!(2026 - 09 - 30);
        let rates = stored(day);
        let report = report(
            SummaryDimension::Month,
            vec![
                row("2026-09", "EUR", 0, 100),
                row("2026-07", "EUR", 0, 9_000),
                row("2026-08", "EUR", 0, 400),
            ],
        );

        let converted = ApproximateTotal::new(&rates)
            .rows(&report, currency("EUR"), day)
            .expect("convertible");

        let order: Vec<&str> = converted.iter().map(|row| row.group.as_str()).collect();
        assert_eq!(order, ["2026-07", "2026-08", "2026-09"]);
    }

    /// A group short of a currency is still a group. Dropping it would hide
    /// spending; totalling it as though the rate were one would invent it.
    #[test]
    fn a_group_no_rate_covers_is_listed_with_the_currency_it_is_short_of() {
        let day = date!(2026 - 09 - 30);
        let rates = stored(day);
        let report = report(
            SummaryDimension::Category,
            vec![
                row("Кафе", "EUR", 0, 1_000),
                // Nothing relates the Swiss franc to the euro here.
                row("Кафе", "CHF", 0, 7_000),
                row("Такси", "CHF", 0, 9_000),
            ],
        );

        let converted = ApproximateTotal::new(&rates)
            .rows(&report, currency("EUR"), day)
            .expect("convertible");

        assert_eq!(converted.len(), 2);
        let cafe = &converted[0];
        assert_eq!(cafe.group, "Кафе");
        assert_eq!(cafe.expense.minor_units(), 1_000, "the euros still count");
        assert_eq!(cafe.missing, vec![currency("CHF")]);
        let taxi = &converted[1];
        assert_eq!(taxi.group, "Такси");
        assert_eq!(taxi.expense.minor_units(), 0);
        assert_eq!(
            taxi.expense.currency(),
            currency("EUR"),
            "a figure of nothing is still a figure in the main currency"
        );
        assert_eq!(taxi.missing, vec![currency("CHF")]);
    }

    /// Net is income less expenses, computed once both are in.
    #[test]
    fn a_converted_groups_net_is_what_it_kept() {
        let day = date!(2026 - 09 - 30);
        let rates = stored(day);
        let report = report(
            SummaryDimension::Category,
            vec![
                row("Переводы", "EUR", 3_000, 1_000),
                // 29 389.64 dong is one euro, so this is a hundred minor
                // units of income on top of the thirty euros above.
                row("Переводы", "VND", 2_938_964, 0),
            ],
        );

        let converted = ApproximateTotal::new(&rates)
            .rows(&report, currency("EUR"), day)
            .expect("convertible");

        assert_eq!(converted[0].income.minor_units(), 3_100);
        assert_eq!(converted[0].expense.minor_units(), 1_000);
        assert_eq!(converted[0].net.minor_units(), 2_100);
    }

    /// No rates at all is nothing to show, not a table of zeroes.
    #[test]
    fn a_report_nothing_can_convert_produces_no_rows() {
        let day = date!(2026 - 09 - 30);
        let report = report(
            SummaryDimension::Category,
            vec![row("Кафе", "VND", 0, 1_000)],
        );

        let converted = ApproximateTotal::new(&FakeRates::default())
            .rows(&report, currency("EUR"), day)
            .expect("readable");

        assert_eq!(converted.len(), 1, "the group is named");
        assert_eq!(converted[0].missing, vec![currency("VND")]);
        assert_eq!(converted[0].count, 0, "nothing of it was counted");
    }
}
