use axum::Json;
use axum::extract::{Query, State};
use bms_adapters::CurrencyApi;
use bms_app::{ApproximateTotal, ExchangeRateRepository, LoadRates};
use bms_domain::{Currency, rate};
use serde::{Deserialize, Serialize};
use time::{PrimitiveDateTime, Time};

use super::common::{END_OF_DAY, parse_bound, parse_lines};
use crate::error::AppError;
use crate::state::AppState;

/// Which days to read rates for, and between which currencies.
#[derive(Debug, Deserialize)]
pub struct RatesBody {
    from: Option<String>,
    to: Option<String>,
    currencies: Option<String>,
}

/// What one reading of the rates brought back.
#[derive(Debug, Serialize)]
pub struct RateLoadView {
    site: String,
    from: String,
    to: String,
    base: String,
    days: usize,
    stored: usize,
    skipped: usize,
}

/// Read exchange rates covering a period and keep them.
///
/// The only outbound request this program makes, and it is made because
/// somebody pressed a button: nothing here runs on a timer. What leaves the
/// machine is a currency code and a date, one request per day of the period.
///
/// This is slow by nature — a year is a few hundred requests — which is why
/// the route carries a timeout of its own. It does not hold the database
/// while it runs: `SqliteStore` takes its lock inside each call, so the rest
/// of the page keeps working, a day at a time, as the days are stored.
///
/// # Errors
///
/// Returns [`AppError`] if no currency has been chosen to total in, if fewer
/// than two currencies were named, if the period is backwards or too long, if
/// the site cannot be read, or if storage fails.
pub async fn load_rates(
    State(state): State<AppState>,
    Json(body): Json<RatesBody>,
) -> Result<Json<RateLoadView>, AppError> {
    let today = state.now().date();
    let from =
        parse_bound(body.from.as_deref(), Time::MIDNIGHT)?.map_or(today, PrimitiveDateTime::date);
    let to =
        parse_bound(body.to.as_deref(), Time::MIDNIGHT)?.map_or(today, PrimitiveDateTime::date);
    let quotes = parse_lines(body.currencies.as_deref(), |text| {
        Currency::new(text).map_err(|error| error.to_string())
    })?;
    let load = state
        .query(move |store| {
            let Some(base) = ApproximateTotal::chosen(store)? else {
                return Err(AppError::Request(
                    "choose a main currency first; rates are read against it".to_owned(),
                ));
            };
            Ok(LoadRates::new(&CurrencyApi::new(), store).run(base, &quotes, from, to)?)
        })
        .await?;
    Ok(Json(RateLoadView {
        site: load.site,
        from: rate::format_day(load.from),
        to: rate::format_day(load.to),
        base: load.base.to_string(),
        days: load.days,
        stored: load.stored,
        skipped: load.skipped,
    }))
}

/// Which stored rates to list.
#[derive(Debug, Deserialize)]
pub struct StoredRatesParams {
    from: Option<String>,
    to: Option<String>,
    currencies: Option<String>,
}

/// One stored rate, as the page lists them.
#[derive(Debug, Serialize)]
pub struct StoredRateView {
    on: String,
    quote: String,
    units: f64,
}

/// The rates already in the database, over a period, into the chosen
/// currencies.
///
/// # Errors
///
/// Returns [`AppError`] if no main currency has been chosen or the store
/// cannot be read.
pub async fn stored_rates(
    State(state): State<AppState>,
    Query(params): Query<StoredRatesParams>,
) -> Result<Json<Vec<StoredRateView>>, AppError> {
    let today = state.now().date();
    let from =
        parse_bound(params.from.as_deref(), Time::MIDNIGHT)?.map_or(today, PrimitiveDateTime::date);
    let to = parse_bound(params.to.as_deref(), END_OF_DAY)?.map_or(today, PrimitiveDateTime::date);
    let quotes = parse_lines(params.currencies.as_deref(), |text| {
        Currency::new(text).map_err(|error| error.to_string())
    })?;
    let rows = state
        .query(move |store| {
            let Some(base) = ApproximateTotal::chosen(store)? else {
                return Err(AppError::Request(
                    "choose a main currency first; rates are read against it".to_owned(),
                ));
            };
            Ok(store.rates_between(base, &quotes, from, to)?)
        })
        .await?;
    Ok(Json(
        rows.into_iter()
            .map(|(day, held)| StoredRateView {
                on: rate::format_day(day),
                quote: held.quote().to_string(),
                units: held.units(),
            })
            .collect(),
    ))
}
