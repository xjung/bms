use axum::Json;
use axum::extract::{Query, State};
use bms_app::{
    ApproximateRow, ApproximateTotal, Approximation, QueryTransactions, SummaryDimension,
    SummaryQuery, SummaryReport, SummaryRow,
};
use bms_domain::{Currency, Money, rate};
use serde::{Deserialize, Serialize};
use time::{Date, PrimitiveDateTime};

use super::common::{FilterParams, MoneyView};
use crate::error::AppError;
use crate::state::AppState;

/// One aggregated group, or one per-currency total.
#[derive(Debug, Serialize)]
pub struct SummaryRowView {
    group: String,
    currency: String,
    income: MoneyView,
    expense: MoneyView,
    net: MoneyView,
    count: u64,
}

impl From<&SummaryRow> for SummaryRowView {
    fn from(row: &SummaryRow) -> Self {
        let money = |minor| MoneyView::from(Money::from_minor_units(minor, row.currency));
        Self {
            group: row.group.clone(),
            currency: row.currency.to_string(),
            income: money(row.income_minor),
            expense: money(row.expense_minor),
            net: money(row.net_minor()),
            count: row.count,
        }
    }
}

/// A summary and its totals.
#[derive(Debug, Serialize)]
pub struct SummaryView {
    group_by: String,
    rows: Vec<SummaryRowView>,
    totals: Vec<SummaryRowView>,
    approximate: Option<ApproximateView>,
    converted: Vec<ApproximateRowView>,
}

impl From<&SummaryReport> for SummaryView {
    fn from(report: &SummaryReport) -> Self {
        Self {
            group_by: report.group_by.as_str().to_owned(),
            rows: report.rows.iter().map(SummaryRowView::from).collect(),
            totals: report.totals.iter().map(SummaryRowView::from).collect(),
            approximate: None,
            converted: Vec::new(),
        }
    }
}

/// One group of a report in the main currency, across every currency it was
/// bought in.
///
/// Approximate, like everything converted: the page marks it so, and the
/// exact per-currency tables beside it are untouched.
#[derive(Debug, Serialize)]
pub struct ApproximateRowView {
    group: String,
    income: MoneyView,
    expense: MoneyView,
    net: MoneyView,
    count: u64,
    missing: Vec<String>,
}

impl From<&ApproximateRow> for ApproximateRowView {
    fn from(row: &ApproximateRow) -> Self {
        Self {
            group: row.group.clone(),
            income: MoneyView::from(row.income),
            expense: MoneyView::from(row.expense),
            net: MoneyView::from(row.net),
            count: row.count,
            missing: row.missing.iter().map(Currency::to_string).collect(),
        }
    }
}

/// What the whole report came to in one currency, as near as stored rates can
/// say.
///
/// Every figure here is approximate and the page marks it as such. `on` is the
/// day of the rates used and `exact` whether that is the period's own last
/// day, which is the difference between a figure and the nearest figure
/// available.
#[derive(Debug, Serialize)]
pub struct ApproximateView {
    currency: String,
    income: MoneyView,
    expense: MoneyView,
    net: MoneyView,
    on: String,
    exact: bool,
    missing: Vec<String>,
}

impl ApproximateView {
    fn of(approximation: &Approximation, period_ends: Date) -> Self {
        Self {
            currency: approximation.currency.to_string(),
            income: MoneyView::from(approximation.income),
            expense: MoneyView::from(approximation.expense),
            net: MoneyView::from(approximation.net),
            on: rate::format_day(approximation.on),
            exact: approximation.on == period_ends,
            missing: approximation
                .missing
                .iter()
                .map(Currency::to_string)
                .collect(),
        }
    }
}

/// How a summary is grouped, as the query string carries it.
#[derive(Debug, Deserialize)]
pub struct GroupParams {
    group_by: Option<String>,
}

/// A summary of the transactions matching the filters.
///
/// # Errors
///
/// Returns [`AppError`] if a filter or the grouping is malformed, or the
/// database cannot be read.
pub async fn summary(
    State(state): State<AppState>,
    Query(params): Query<FilterParams>,
    Query(grouping): Query<GroupParams>,
) -> Result<Json<SummaryView>, AppError> {
    let group_by = match grouping.group_by.as_deref() {
        None | Some("category") => SummaryDimension::Category,
        Some("group") => SummaryDimension::Group,
        Some("month") => SummaryDimension::Month,
        Some("source") => SummaryDimension::Source,
        Some(other) => {
            return Err(AppError::Request(format!(
                "`{other}` is not a grouping; expected category, group, month or source"
            )));
        }
    };
    let filter = params.to_query(None)?;
    let ends = filter
        .to
        .map_or_else(|| state.now().date(), PrimitiveDateTime::date);
    let query = SummaryQuery { filter, group_by };
    let view = state
        .query(move |store| {
            let report = QueryTransactions::new(store).summarize(&query)?;
            let mut view = SummaryView::from(&report);
            if let Some(currency) = ApproximateTotal::chosen(store)? {
                let totals = ApproximateTotal::new(store);
                view.approximate = totals
                    .of(&report.totals, currency, ends)?
                    .map(|approximation| ApproximateView::of(&approximation, ends));
                view.converted = totals
                    .rows(&report, currency, ends)?
                    .iter()
                    .map(ApproximateRowView::from)
                    .collect();
            }
            Ok(view)
        })
        .await?;
    Ok(Json(view))
}
