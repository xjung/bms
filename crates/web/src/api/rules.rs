use axum::Json;
use axum::extract::State;
use bms_app::ManageRules;
use bms_domain::{CategoryRule, Matching};
use serde::{Deserialize, Serialize};

use super::transactions::TransactionView;
use crate::error::AppError;
use crate::state::AppState;

/// One rule of the category map.
#[derive(Debug, Serialize)]
pub struct RuleView {
    description: String,
    category: String,
    matching: String,
}

impl From<&CategoryRule> for RuleView {
    fn from(rule: &CategoryRule) -> Self {
        Self {
            description: rule.description().to_owned(),
            category: rule.category().to_owned(),
            matching: rule.matches_by().as_str().to_owned(),
        }
    }
}

/// The category map.
///
/// # Errors
///
/// Returns [`AppError`] if the database cannot be read.
pub async fn rules(State(state): State<AppState>) -> Result<Json<Vec<RuleView>>, AppError> {
    let rules = state
        .query(|store| Ok(ManageRules::new(store, store, store).list()?))
        .await?;
    Ok(Json(rules.iter().map(RuleView::from).collect()))
}

/// A rule the page wants written.
#[derive(Debug, Deserialize)]
pub struct SetRuleBody {
    description: String,
    category: String,
    #[serde(default)]
    condition: bool,
}

/// What writing a rule did.
#[derive(Debug, Serialize)]
pub struct RuleChangeView {
    rule: RuleView,
    updated: usize,
}

/// Map a description, or a condition, to a category.
///
/// # Errors
///
/// Returns [`AppError`] if either side is blank, a condition does not read, or
/// the rule cannot be stored.
pub async fn set_rule(
    State(state): State<AppState>,
    Json(body): Json<SetRuleBody>,
) -> Result<Json<RuleChangeView>, AppError> {
    let view = state
        .transact(move |store| {
            let change = ManageRules::new(store, store, store).set(
                &body.description,
                &body.category,
                matching(body.condition),
            )?;
            Ok(RuleChangeView {
                rule: RuleView::from(&change.rule),
                updated: change.updated,
            })
        })
        .await?;
    Ok(Json(view))
}

const PREVIEW_ROWS: usize = 100;

/// One row a rule would match, with what the rule would make of it.
#[derive(Debug, Serialize)]
pub struct RuleMatchView {
    transaction: TransactionView,
    would_move: bool,
}

/// What saving a rule would do, asked before deciding to.
#[derive(Debug, Serialize)]
pub struct RulePreviewView {
    rule: RuleView,
    rows: Vec<RuleMatchView>,
    matched: usize,
    moving: usize,
    truncated: bool,
    meant_a_condition: bool,
}

/// Try a rule against the stored history without writing anything.
///
/// The same body `set_rule` takes, so what is tested is what would be saved,
/// and the same refusal for a sentence that does not read — which is most of
/// the point of asking first.
///
/// # Errors
///
/// Returns [`AppError`] if either side is blank, a condition does not read,
/// or the database cannot be read.
pub async fn preview_rule(
    State(state): State<AppState>,
    Json(body): Json<SetRuleBody>,
) -> Result<Json<RulePreviewView>, AppError> {
    let view = state
        .query(move |store| {
            let preview = ManageRules::new(store, store, store).preview(
                &body.description,
                &body.category,
                matching(body.condition),
                PREVIEW_ROWS,
            )?;
            Ok(RulePreviewView {
                rule: RuleView::from(&preview.rule),
                rows: preview
                    .rows
                    .iter()
                    .map(|row| RuleMatchView {
                        transaction: TransactionView::from(&row.transaction),
                        would_move: row.would_move,
                    })
                    .collect(),
                truncated: preview.rows.len() < preview.matched,
                matched: preview.matched,
                moving: preview.moving,
                meant_a_condition: preview.meant_a_condition,
            })
        })
        .await?;
    Ok(Json(view))
}

/// A rule the page wants forgotten.
#[derive(Debug, Deserialize)]
pub struct RemoveRuleBody {
    description: String,
    #[serde(default)]
    condition: bool,
}

/// Whether a rule was there to forget.
#[derive(Debug, Serialize)]
pub struct RemovedView {
    removed: bool,
}

/// Forget a rule, leaving the transactions it categorised alone.
///
/// # Errors
///
/// Returns [`AppError`] if the rules cannot be written.
pub async fn remove_rule(
    State(state): State<AppState>,
    Json(body): Json<RemoveRuleBody>,
) -> Result<Json<RemovedView>, AppError> {
    let removed = state
        .transact(move |store| {
            Ok(ManageRules::new(store, store, store)
                .remove(&body.description, matching(body.condition))?)
        })
        .await?;
    Ok(Json(RemovedView { removed }))
}

const fn matching(condition: bool) -> Matching {
    if condition {
        Matching::Condition
    } else {
        Matching::Literal
    }
}
