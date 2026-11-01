use axum::Json;
use axum::extract::{Query, State};
use bms_app::{ApproximateTotal, INCOME_GROUPS, ProfitPoint, ReadBudget, SettingsRepository};
use serde::{Deserialize, Serialize};

use super::budget::MonthParams;
use super::common::MoneyView;
use crate::error::AppError;
use crate::state::AppState;

/// Which months the profit chart covers.
#[derive(Debug, Deserialize)]
pub struct ProfitParams {
    month: Option<String>,
    months: Option<u32>,
}

const MOST_MONTHS: u32 = 60;

/// One month of the profit chart.
#[derive(Debug, Serialize)]
pub struct ProfitPointView {
    month: String,
    planned_income: MoneyView,
    planned_spend: MoneyView,
    planned_profit: MoneyView,
    planned: bool,
    actual_income: MoneyView,
    actual_spend: MoneyView,
    actual_profit: MoneyView,
}

impl From<&ProfitPoint> for ProfitPointView {
    fn from(point: &ProfitPoint) -> Self {
        Self {
            month: point.month.to_string(),
            planned_income: MoneyView::from(point.planned_income),
            planned_spend: MoneyView::from(point.planned_spend),
            planned_profit: MoneyView::from(point.planned_profit),
            planned: point.planned,
            actual_income: MoneyView::from(point.actual_income),
            actual_spend: MoneyView::from(point.actual_spend),
            actual_profit: MoneyView::from(point.actual_profit),
        }
    }
}

/// Profit over a run of months, planned beside actual.
#[derive(Debug, Serialize)]
pub struct ProfitView {
    currency: String,
    points: Vec<ProfitPointView>,
    planned_income: MoneyView,
    planned_spend: MoneyView,
    planned_profit: MoneyView,
    actual_income: MoneyView,
    actual_spend: MoneyView,
    actual_profit: MoneyView,
    converted: bool,
    income_groups: Vec<String>,
}

/// Profit month by month: what was planned to be left, beside what was.
///
/// # Errors
///
/// Returns [`AppError`] if no main currency has been chosen, if the month is
/// unreadable, or if storage fails.
pub async fn budget_profit(
    State(state): State<AppState>,
    Query(params): Query<ProfitParams>,
) -> Result<Json<ProfitView>, AppError> {
    let first = MonthParams::of(params.month.clone()).month(state.now().date())?;
    let months = params.months.unwrap_or(12).clamp(1, MOST_MONTHS);
    let mut last = first;
    for _ in 1..months {
        last = last.next();
    }
    let view = state
        .query(move |store| {
            let Some(currency) = ApproximateTotal::chosen(store)? else {
                return Err(AppError::Request(
                    "choose a main currency first; a budget is planned in one".to_owned(),
                ));
            };
            let report =
                ReadBudget::new(store, store, store, store, store).profit(first, last, currency)?;
            Ok(ProfitView {
                currency: report.currency.to_string(),
                points: report.points.iter().map(ProfitPointView::from).collect(),
                planned_income: MoneyView::from(report.planned_income),
                planned_spend: MoneyView::from(report.planned_spend),
                planned_profit: MoneyView::from(report.planned_profit),
                actual_income: MoneyView::from(report.actual_income),
                actual_spend: MoneyView::from(report.actual_spend),
                actual_profit: MoneyView::from(report.actual_profit),
                converted: report.converted,
                income_groups: store
                    .setting(INCOME_GROUPS)?
                    .unwrap_or_default()
                    .lines()
                    .map(str::trim)
                    .filter(|line| !line.is_empty())
                    .map(str::to_owned)
                    .collect(),
            })
        })
        .await?;
    Ok(Json(view))
}
