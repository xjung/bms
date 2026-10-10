//! The one adapter that reaches the internet: exchange rates, read from
//! Fawaz Ahmed's currency-api as jsDelivr serves it.
//!
//! The site was chosen for three reasons. It needs no key, so there is no
//! secret to keep in a program whose whole point is that it keeps a person's
//! finances on their own machine. It serves a *dated* file, so "the rate at
//! the end of the period" can be exactly that rather than the nearest thing
//! to hand. And it covers the currencies a statement in this part of the
//! world actually arrives in — the dong and the rouble as well as the euro —
//! which the European Central Bank's own feed does not.
//!
//! What leaves the machine is a currency code and a date in a URL. No amount,
//! no description and no category is sent anywhere, which is the point worth
//! knowing about the only outbound request this program makes.

use std::time::Duration;

use bms_app::{RateSource, RateSourceError};
use bms_domain::{Currency, RateTable, rate};
use time::Date;

/// The host rates are read from.
const SITE: &str = "cdn.jsdelivr.net";

/// How long to wait for the whole exchange before giving up.
///
/// A person pressed a button and is watching; a request still hoping after
/// this long has failed in every way that matters.
const TIMEOUT: Duration = Duration::from_secs(20);

/// Largest answer worth reading.
///
/// The real file is about eight kilobytes. This is not a tuning knob but a
/// refusal to read an unbounded body into memory because a URL said so.
const LIMIT: u64 = 2 * 1024 * 1024;

/// Rates as currency-api publishes them.
#[derive(Debug, Clone, Copy, Default)]
pub struct CurrencyApi;

impl CurrencyApi {
    /// The reader, which holds nothing: a request carries everything.
    #[must_use]
    pub const fn new() -> Self {
        Self
    }

    /// Where one day's rates for one base currency live.
    ///
    /// The day is the package version, which is how this dataset publishes
    /// history and what makes a past day askable at all. `v1` after it is the
    /// layout [`parse`] reads, named rather than left to float, so that a
    /// later shape of the file cannot change what this program thinks it is
    /// looking at.
    fn url(base: Currency, on: Date) -> String {
        format!(
            "https://{SITE}/npm/@fawazahmed0/currency-api@{day}/v1/currencies/{base}.json",
            day = rate::format_day(on),
            base = base.as_str().to_lowercase()
        )
    }
}

impl RateSource for CurrencyApi {
    fn site(&self) -> &str {
        SITE
    }

    fn rates_on(
        &self,
        base: Currency,
        quotes: &[Currency],
        on: Date,
    ) -> Result<RateTable, RateSourceError> {
        let url = Self::url(base, on);
        let unreachable = |detail: String| RateSourceError::Unreachable {
            site: SITE.to_owned(),
            detail,
        };
        let unreadable = |detail: String| RateSourceError::Unreadable {
            site: SITE.to_owned(),
            detail,
        };

        let response = ureq::get(&url)
            .config()
            .timeout_global(Some(TIMEOUT))
            .build()
            .call();
        let body = match response {
            Ok(mut response) => response
                .body_mut()
                .with_config()
                .limit(LIMIT)
                .read_to_string()
                .map_err(|error| unreachable(error.to_string()))?,
            // A day the dataset has no file for answers 404, and that is a
            // fact about the day rather than a failure of the network.
            Err(ureq::Error::StatusCode(404)) => {
                return Err(RateSourceError::NoSuchDay {
                    site: SITE.to_owned(),
                    day: rate::format_day(on),
                });
            }
            Err(error) => return Err(unreachable(error.to_string())),
        };
        parse(&body, base, quotes, on).map_err(unreadable)
    }
}

/// Read the answer into a table, keeping only the currencies asked for.
///
/// The file is `{"date": "…", "<base>": {"<quote>": <units>, …}}` and holds
/// several hundred quotes — every currency, and crypto and metals besides —
/// almost none of which any one person holds. Only `quotes` are kept, so a
/// day's reading is two or three rows rather than three hundred. A currency
/// the file does not mention is simply absent from the table: the day is
/// still a day, and the report will say which currency it could not cover.
///
/// The date the file names is preferred over the date that was asked for.
/// They are normally the same; when the dataset has rolled a day forward, the
/// stored rates should say which day they are really from.
fn parse(body: &str, base: Currency, quotes: &[Currency], on: Date) -> Result<RateTable, String> {
    let document: serde_json::Value =
        serde_json::from_str(body).map_err(|error| error.to_string())?;
    let quoted = document
        .get(base.as_str().to_lowercase())
        .and_then(serde_json::Value::as_object)
        .ok_or_else(|| format!("no rates against {base} in the answer"))?;
    let day = document
        .get("date")
        .and_then(serde_json::Value::as_str)
        .and_then(|date| rate::parse_day(date).ok())
        .unwrap_or(on);

    let mut table = RateTable::new(day, base);
    for quote in quotes {
        let Some(units) = quoted
            .get(&quote.as_str().to_lowercase())
            .and_then(serde_json::Value::as_f64)
        else {
            continue;
        };
        // A rate of zero is how the dataset says it has no number for
        // something, and a table is better one row short than one lie long.
        let _ = table.insert(*quote, units);
    }
    Ok(table)
}

#[cfg(test)]
mod tests {
    use time::macros::date;

    use super::*;

    /// A currency for fixtures.
    fn currency(code: &str) -> Currency {
        Currency::new(code).expect("fixture currency is valid")
    }

    /// An answer shaped like the real one, including the parts to skip.
    const ANSWER: &str = r#"{
        "date": "2026-09-30",
        "eur": {
            "1inch": 11.17459982,
            "btc": 0.0000094,
            "eur": 1,
            "rub": 94.897569,
            "usd": 1.1332297,
            "vnd": 29389.64863864,
            "xag": 0.02,
            "zwl": 0
        }
    }"#;

    /// The currencies this database actually holds.
    fn wanted() -> Vec<Currency> {
        vec![currency("RUB"), currency("VND")]
    }

    #[test]
    fn only_the_currencies_asked_for_are_kept() {
        let table =
            parse(ANSWER, currency("EUR"), &wanted(), date!(2026 - 09 - 30)).expect("readable");

        assert_eq!(table.on(), date!(2026 - 09 - 30));
        assert_eq!(table.base(), currency("EUR"));
        let vnd = table
            .rates()
            .find(|rate| rate.quote() == currency("VND"))
            .expect("the dong was asked for");
        assert!((vnd.units() - 29_389.648_638_64).abs() < 1e-9);
        // The dollar, bitcoin, silver and the rest of the file are in the
        // answer and nobody wanted them, so they are not stored.
        assert_eq!(table.len(), 2, "the rouble and the dong, and nothing else");
        assert!(table.rates().all(|rate| rate.quote() != currency("USD")));
    }

    #[test]
    fn a_currency_the_answer_does_not_mention_is_simply_absent() {
        let asked = [currency("RUB"), currency("GBP"), currency("ZWL")];
        let table =
            parse(ANSWER, currency("EUR"), &asked, date!(2026 - 09 - 30)).expect("readable");

        // The pound is not in this answer, and the Zimbabwe dollar is in it as
        // a zero, which is how the dataset says it has no number. Neither is
        // an error: the day still has a rouble in it, and a report will name
        // whichever currency it could not cover.
        assert_eq!(table.len(), 1);
        assert_eq!(
            table.rates().next().expect("the rouble").quote(),
            currency("RUB")
        );
    }

    #[test]
    fn the_base_is_never_quoted_against_itself() {
        let asked = [currency("EUR"), currency("RUB")];
        let table =
            parse(ANSWER, currency("EUR"), &asked, date!(2026 - 09 - 30)).expect("readable");

        assert_eq!(table.len(), 1, "a euro is one euro and always was");
    }

    #[test]
    fn the_day_the_answer_names_wins_over_the_day_that_was_asked_for() {
        let table =
            parse(ANSWER, currency("EUR"), &wanted(), date!(2026 - 10 - 01)).expect("readable");

        assert_eq!(
            table.on(),
            date!(2026 - 09 - 30),
            "stored rates say which day they are really from"
        );
    }

    #[test]
    fn an_answer_about_another_currency_is_reported_rather_than_read() {
        let error = parse(ANSWER, currency("RUB"), &wanted(), date!(2026 - 09 - 30))
            .expect_err("these are the euro's rates");

        assert!(error.contains("RUB"), "{error}");
    }

    #[test]
    fn something_that_is_not_the_expected_answer_is_reported() {
        assert!(
            parse(
                "not json at all",
                currency("EUR"),
                &wanted(),
                date!(2026 - 09 - 30)
            )
            .is_err()
        );
        // A file with the base in it but nothing wanted inside is a day with
        // no rates, not a failure: the site answered, it simply had none.
        let empty = parse(
            r#"{"eur":{}}"#,
            currency("EUR"),
            &wanted(),
            date!(2026 - 09 - 30),
        )
        .expect("the site answered");
        assert!(empty.is_empty());
    }

    #[test]
    fn the_url_names_the_day_and_the_base_in_lower_case() {
        assert_eq!(
            CurrencyApi::url(currency("EUR"), date!(2026 - 09 - 30)),
            "https://cdn.jsdelivr.net/npm/@fawazahmed0/currency-api@2026-09-30\
             /v1/currencies/eur.json"
        );
    }
}
