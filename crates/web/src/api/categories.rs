use axum::Json;
use axum::extract::State;
use bms_app::{Removal, Renaming, ReviewCategories, VocabularyReport};
use serde::{Deserialize, Serialize};

use super::rules::RuleView;
use crate::error::AppError;
use crate::state::AppState;

/// An approved category and how much it is used.
#[derive(Debug, Serialize)]
pub struct CategoryView {
    name: String,
    transactions: u64,
    labels: usize,
}

/// A bank label nobody has decided about yet.
#[derive(Debug, Serialize)]
pub struct UnreviewedView {
    label: String,
    spellings: Vec<String>,
    transactions: u64,
}

/// The state of the vocabulary.
#[derive(Debug, Serialize)]
pub struct VocabularyView {
    categories: Vec<CategoryView>,
    unreviewed: Vec<UnreviewedView>,
}

impl From<&VocabularyReport> for VocabularyView {
    fn from(report: &VocabularyReport) -> Self {
        Self {
            categories: report
                .categories
                .iter()
                .map(|entry| CategoryView {
                    name: entry.category.name().to_owned(),
                    transactions: entry.transactions,
                    labels: entry.labels,
                })
                .collect(),
            unreviewed: report
                .unreviewed
                .iter()
                .map(|group| UnreviewedView {
                    label: group.label().to_owned(),
                    spellings: group.spellings.clone(),
                    transactions: group.transactions,
                })
                .collect(),
        }
    }
}

/// The approved vocabulary and what still needs reviewing.
///
/// # Errors
///
/// Returns [`AppError`] if the database cannot be read.
pub async fn categories(State(state): State<AppState>) -> Result<Json<VocabularyView>, AppError> {
    let report = state
        .query(|store| Ok(ReviewCategories::new(store, store, store, store).report()?))
        .await?;
    Ok(Json(VocabularyView::from(&report)))
}

/// A rename asked for by the page.
#[derive(Debug, Deserialize)]
pub struct RenameBody {
    from: String,
    to: String,
}

/// What a rename did.
///
/// The parts are given as well as the sentence: a page that speaks another
/// language has to be able to write its own.
#[derive(Debug, Serialize)]
pub struct RenamingView {
    kind: &'static str,
    from: String,
    to: String,
    merged: bool,
    labels: usize,
    rules: usize,
    updated: usize,
    message: String,
}

/// Rename an approved category, or map a bank label onto one.
///
/// # Errors
///
/// Returns [`AppError`] if either side is blank or the change cannot be
/// stored.
pub async fn rename_category(
    State(state): State<AppState>,
    Json(body): Json<RenameBody>,
) -> Result<Json<RenamingView>, AppError> {
    let view = state
        .transact(move |store| {
            let renaming =
                ReviewCategories::new(store, store, store, store).rename(&body.from, &body.to)?;
            Ok(match renaming {
                Renaming::Category(renamed) => RenamingView {
                    kind: "category",
                    message: format!(
                        "{} \"{}\" {} {} ({} label(s), {} rule(s))",
                        if renamed.merged { "merged" } else { "renamed" },
                        renamed.from.name(),
                        if renamed.merged { "into" } else { "to" },
                        renamed.to.name(),
                        renamed.labels,
                        renamed.rules
                    ),
                    from: renamed.from.name().to_owned(),
                    to: renamed.to.name().to_owned(),
                    merged: renamed.merged,
                    labels: renamed.labels,
                    rules: renamed.rules,
                    updated: renamed.updated,
                },
                Renaming::Label(change) => RenamingView {
                    kind: "label",
                    message: format!(
                        "\"{}\" counts as {}",
                        change.alias.label(),
                        change.alias.category()
                    ),
                    from: change.alias.label().to_owned(),
                    to: change.alias.category().to_owned(),
                    merged: false,
                    labels: 1,
                    rules: 0,
                    updated: change.updated,
                },
            })
        })
        .await?;
    Ok(Json(view))
}

/// A removal asked for by the page.
#[derive(Debug, Deserialize)]
pub struct RemoveCategoryBody {
    name: String,
}

/// What a removal forgot.
#[derive(Debug, Serialize)]
pub struct RemovalView {
    kind: &'static str,
    name: String,
    target: Option<String>,
    labels: usize,
    transactions: u64,
    rules: Vec<RuleView>,
    message: String,
}

/// Forget an approved category and its labels, or forget one label.
///
/// # Errors
///
/// Returns [`AppError`] if the change cannot be stored.
pub async fn remove_category(
    State(state): State<AppState>,
    Json(body): Json<RemoveCategoryBody>,
) -> Result<Json<RemovalView>, AppError> {
    let view = state
        .transact(move |store| {
            let removal = ReviewCategories::new(store, store, store, store).remove(&body.name)?;
            Ok(match removal {
                Removal::Category(removed) => RemovalView {
                    kind: "category",
                    message: format!(
                        "removed {}; {} label(s) stop resolving, {} transaction(s) need \
                         reviewing again",
                        removed.category.name(),
                        removed.labels.len(),
                        removed.transactions
                    ),
                    name: removed.category.name().to_owned(),
                    target: None,
                    labels: removed.labels.len(),
                    transactions: removed.transactions,
                    rules: removed.rules.iter().map(RuleView::from).collect(),
                },
                Removal::Alias(alias) => RemovalView {
                    kind: "alias",
                    message: format!(
                        "forgot that \"{}\" counts as {}",
                        alias.label(),
                        alias.category()
                    ),
                    name: alias.label().to_owned(),
                    target: Some(alias.category().to_owned()),
                    labels: 1,
                    transactions: 0,
                    rules: Vec::new(),
                },
                Removal::Unknown => RemovalView {
                    kind: "unknown",
                    message: format!("no category or label known as \"{}\"", body.name),
                    name: body.name.clone(),
                    target: None,
                    labels: 0,
                    transactions: 0,
                    rules: Vec::new(),
                },
            })
        })
        .await?;
    Ok(Json(view))
}
