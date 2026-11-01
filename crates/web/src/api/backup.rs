use axum::Json;
use axum::extract::State;
use bms_app::BackupDatabase;
use serde::Serialize;

use crate::error::AppError;
use crate::state::AppState;

/// Where a backup went.
#[derive(Debug, Serialize)]
pub struct BackupView {
    path: String,
    name: String,
}

/// Copy the database beside itself, named for the minute it was taken.
///
/// # Errors
///
/// Returns [`AppError`] if the copy cannot be written, which includes a backup
/// of that minute already being there.
pub async fn backup(State(state): State<AppState>) -> Result<Json<BackupView>, AppError> {
    let directory = state.directory();
    let now = state.now();
    let written = state
        .query(move |store| Ok(BackupDatabase::new(store).write(&directory, now)?))
        .await?;
    Ok(Json(BackupView {
        name: written
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_default(),
        path: written.display().to_string(),
    }))
}
