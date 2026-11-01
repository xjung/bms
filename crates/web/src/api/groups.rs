use axum::Json;
use axum::extract::State;
use bms_app::ManageGroups;
use serde::{Deserialize, Serialize};

use crate::error::AppError;
use crate::state::AppState;

/// One group and what is in it.
#[derive(Debug, Serialize)]
pub struct GroupView {
    group: String,
    categories: Vec<String>,
}

/// Every group, with its categories.
///
/// # Errors
///
/// Returns [`AppError`] if storage fails.
pub async fn groups(State(state): State<AppState>) -> Result<Json<Vec<GroupView>>, AppError> {
    let view = state
        .query(|store| {
            Ok(ManageGroups::new(store, store)
                .report()?
                .into_iter()
                .map(|entry| GroupView {
                    group: entry.group,
                    categories: entry.categories,
                })
                .collect::<Vec<_>>())
        })
        .await?;
    Ok(Json(view))
}

/// Which category goes in which group.
#[derive(Debug, Deserialize)]
pub struct GroupBody {
    group: Option<String>,
    category: String,
}

/// Put a category in a group, or take it out of the one it is in.
///
/// # Errors
///
/// Returns [`AppError`] if either side is blank where it is needed, or
/// storage fails.
pub async fn set_group(
    State(state): State<AppState>,
    Json(body): Json<GroupBody>,
) -> Result<Json<Vec<GroupView>>, AppError> {
    let group = body
        .group
        .as_deref()
        .map(str::trim)
        .filter(|group| !group.is_empty())
        .map(str::to_owned);
    state
        .transact(move |store| {
            let manage = ManageGroups::new(store, store);
            match group {
                Some(group) => {
                    manage.assign(&group, &body.category)?;
                }
                None => {
                    manage.unassign(&body.category)?;
                }
            }
            Ok(())
        })
        .await?;
    groups(State(state)).await
}

/// A group being renamed.
#[derive(Debug, Deserialize)]
pub struct RenameGroupBody {
    from: String,
    to: String,
}

/// What renaming a group did.
#[derive(Debug, Serialize)]
pub struct GroupRenameView {
    moved: usize,
    budgets: usize,
}

/// Rename a group, taking its categories and its plans with it.
///
/// # Errors
///
/// Returns [`AppError`] if either name is blank, if two plans for one month
/// are in different currencies, or if storage fails.
pub async fn rename_group(
    State(state): State<AppState>,
    Json(body): Json<RenameGroupBody>,
) -> Result<Json<GroupRenameView>, AppError> {
    let view = state
        .transact(move |store| {
            let (moved, budgets) = ManageGroups::new(store, store).rename(&body.from, &body.to)?;
            Ok(GroupRenameView { moved, budgets })
        })
        .await?;
    Ok(Json(view))
}
