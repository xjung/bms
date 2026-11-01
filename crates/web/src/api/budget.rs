use axum::Json;
use axum::extract::{Query, State};
use bms_app::{
    ApproximateTotal, BUDGET_EXCLUDE, BudgetMonth, BudgetRepository, ManageBudget, ManageGroups,
    ReadBudget, SettingsRepository,
};
use bms_domain::{Currency, Money, Month, label_key, rate};
use serde::{Deserialize, Serialize};
use time::Date;

use super::common::MoneyView;
use crate::error::AppError;
use crate::state::AppState;

/// One category's month: what was planned, and what it came to.
#[derive(Debug, Serialize)]
pub struct BudgetLineView {
    group: String,
    planned: Option<MoneyView>,
    planned_converted: Option<MoneyView>,
    spent: MoneyView,
    over: bool,
    missing: Vec<String>,
}

/// A month, planned against what happened.
#[derive(Debug, Serialize)]
pub struct BudgetView {
    month: String,
    currency: String,
    lines: Vec<BudgetLineView>,
    planned: MoneyView,
    spent: MoneyView,
    ungrouped: MoneyView,
    income: Option<MoneyView>,
    received: MoneyView,
    excluded: Vec<String>,
    groups: Vec<String>,
    on: Option<String>,
    exact: bool,
    converted: bool,
}

impl BudgetView {
    fn of(
        month: &BudgetMonth,
        excluded: Vec<String>,
        groups: Vec<String>,
        income: Option<Money>,
    ) -> Self {
        Self {
            income: income.map(MoneyView::from),
            received: MoneyView::from(month.income),
            month: month.month.to_string(),
            currency: month.currency.to_string(),
            lines: month
                .lines
                .iter()
                .map(|line| BudgetLineView {
                    group: line.group.clone(),
                    planned: line.planned.map(MoneyView::from),
                    planned_converted: line.planned_converted.map(MoneyView::from),
                    spent: MoneyView::from(line.spent),
                    over: line.is_over(),
                    missing: line.missing.iter().map(Currency::to_string).collect(),
                })
                .collect(),
            planned: MoneyView::from(month.planned),
            spent: MoneyView::from(month.spent),
            ungrouped: MoneyView::from(month.ungrouped),
            excluded,
            groups,
            on: month.on.map(rate::format_day),
            exact: month.on.is_none_or(|on| on == month.month.last_day()),
            converted: month.converted,
        }
    }
}

fn budget_view(
    store: &bms_adapters::SqliteStore,
    month: Month,
    currency: Currency,
) -> Result<BudgetView, AppError> {
    let read = ReadBudget::new(store, store, store, store, store);
    let reported = read.of(month, currency)?;
    let excluded = store
        .setting(BUDGET_EXCLUDE)?
        .unwrap_or_default()
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .map(str::to_owned)
        .collect();
    let income_groups = ReadBudget::income_groups(store)?;
    let groups = ManageGroups::new(store, store)
        .report()?
        .into_iter()
        .map(|entry| entry.group)
        .filter(|group| !income_groups.contains(&label_key(group)))
        .collect();
    let income = store.income(month)?;
    Ok(BudgetView::of(&reported, excluded, groups, income))
}

/// Which month to read.
#[derive(Debug, Deserialize)]
pub struct MonthParams {
    month: Option<String>,
}

impl MonthParams {
    pub(super) fn of(month: Option<String>) -> Self {
        Self { month }
    }

    pub(super) fn month(&self, today: Date) -> Result<Month, AppError> {
        match self.month.as_deref() {
            Some(text) => Month::parse(text).map_err(|error| AppError::Request(error.to_string())),
            None => Ok(Month::of(today)),
        }
    }
}

/// What a month was planned to cost, against what it cost.
///
/// # Errors
///
/// Returns [`AppError`] if no main currency has been chosen, if the month is
/// not a month, or if storage fails.
pub async fn budget(
    State(state): State<AppState>,
    Query(params): Query<MonthParams>,
) -> Result<Json<BudgetView>, AppError> {
    let month = params.month(state.now().date())?;
    let view = state
        .query(move |store| {
            let Some(currency) = ApproximateTotal::chosen(store)? else {
                return Err(AppError::Request(
                    "choose a main currency first; a budget is planned in one".to_owned(),
                ));
            };
            budget_view(store, month, currency)
        })
        .await?;
    Ok(Json(view))
}

/// A figure planned for one category.
#[derive(Debug, Deserialize)]
pub struct BudgetBody {
    month: Option<String>,
    group: String,
    amount: Option<String>,
}

/// Plan a figure for one group, or forget what was planned.
///
/// The figure is taken in the main currency and kept in it, whatever that is
/// changed to later.
///
/// # Errors
///
/// Returns [`AppError`] if no main currency has been chosen, if the month or
/// the amount is unreadable, or if storage fails.
pub async fn set_budget(
    State(state): State<AppState>,
    Json(body): Json<BudgetBody>,
) -> Result<Json<BudgetView>, AppError> {
    let today = state.now().date();
    let month = MonthParams {
        month: body.month.clone(),
    }
    .month(today)?;
    let typed = body
        .amount
        .as_deref()
        .map(str::trim)
        .filter(|amount| !amount.is_empty())
        .map(str::to_owned);
    let view = state
        .transact(move |store| {
            let Some(currency) = ApproximateTotal::chosen(store)? else {
                return Err(AppError::Request(
                    "choose a main currency first; a budget is planned in one".to_owned(),
                ));
            };
            let manage = ManageBudget::new(store);
            match typed {
                Some(amount) => {
                    let amount = Money::parse(&amount, currency)
                        .map_err(|error| AppError::Request(error.to_string()))?;
                    manage.set(month, &body.group, amount)?;
                }
                None => {
                    manage.remove(month, &body.group)?;
                }
            }
            budget_view(store, month, currency)
        })
        .await?;
    Ok(Json(view))
}

/// Which month to copy a plan from.
#[derive(Debug, Deserialize)]
pub struct CopyBudgetBody {
    month: Option<String>,
}

/// Copy the previous month's plan into this one, filling gaps only.
///
/// # Errors
///
/// Returns [`AppError`] if no main currency has been chosen, if the month is
/// not a month, or if storage fails.
pub async fn copy_budget(
    State(state): State<AppState>,
    Json(body): Json<CopyBudgetBody>,
) -> Result<Json<BudgetView>, AppError> {
    let month = MonthParams { month: body.month }.month(state.now().date())?;
    let view = state
        .transact(move |store| {
            let Some(currency) = ApproximateTotal::chosen(store)? else {
                return Err(AppError::Request(
                    "choose a main currency first; a budget is planned in one".to_owned(),
                ));
            };
            ManageBudget::new(store).copy(month.previous(), month)?;
            budget_view(store, month, currency)
        })
        .await?;
    Ok(Json(view))
}

/// What a month is expected to bring in.
#[derive(Debug, Deserialize)]
pub struct IncomeBody {
    month: Option<String>,
    amount: Option<String>,
}

/// Say what a month is expected to bring in.
///
/// One figure for the month, kept in the main currency it was typed in. The
/// profit chart measures the month's actual income against it.
///
/// # Errors
///
/// Returns [`AppError`] if no main currency has been chosen, if the month or
/// the amount is unreadable, or if storage fails.
pub async fn set_budget_income(
    State(state): State<AppState>,
    Json(body): Json<IncomeBody>,
) -> Result<Json<BudgetView>, AppError> {
    let month = MonthParams {
        month: body.month.clone(),
    }
    .month(state.now().date())?;
    let typed = body
        .amount
        .as_deref()
        .map(str::trim)
        .filter(|amount| !amount.is_empty())
        .map(str::to_owned);
    let view = state
        .transact(move |store| {
            let Some(currency) = ApproximateTotal::chosen(store)? else {
                return Err(AppError::Request(
                    "choose a main currency first; a budget is planned in one".to_owned(),
                ));
            };
            let amount = typed
                .map(|amount| {
                    Money::parse(&amount, currency)
                        .map_err(|error| AppError::Request(error.to_string()))
                })
                .transpose()?;
            ManageBudget::new(store).expect_income(month, amount)?;
            budget_view(store, month, currency)
        })
        .await?;
    Ok(Json(view))
}

/// The categories the budget page leaves out.
#[derive(Debug, Deserialize)]
pub struct ExcludeBody {
    month: Option<String>,
    categories: Option<String>,
}

/// Choose which categories the budget page ignores.
///
/// A transfer between your own accounts is spending to the ledger and noise
/// to a plan; this is where the two are told apart. It is kept beside the
/// main currency rather than in the browser, so it is the same wherever the
/// page is opened.
///
/// # Errors
///
/// Returns [`AppError`] if no main currency has been chosen, or storage
/// fails.
pub async fn set_budget_exclude(
    State(state): State<AppState>,
    Json(body): Json<ExcludeBody>,
) -> Result<Json<BudgetView>, AppError> {
    let month = MonthParams {
        month: body.month.clone(),
    }
    .month(state.now().date())?;
    let categories = body
        .categories
        .as_deref()
        .map(str::trim)
        .filter(|lines| !lines.is_empty())
        .map(str::to_owned);
    let view = state
        .transact(move |store| {
            store.set_setting(BUDGET_EXCLUDE, categories.as_deref())?;
            let Some(currency) = ApproximateTotal::chosen(store)? else {
                return Err(AppError::Request(
                    "choose a main currency first; a budget is planned in one".to_owned(),
                ));
            };
            budget_view(store, month, currency)
        })
        .await?;
    Ok(Json(view))
}
