//! One error type for every handler, and how it reaches the browser.

use axum::Json;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use bms_app::{BudgetsError, CategorizationError, RatesError, RepositoryError};
use serde::Serialize;
use thiserror::Error;

/// Anything a handler can fail with.
#[derive(Debug, Error)]
pub enum AppError {
    /// The request itself does not make sense.
    #[error("{0}")]
    Request(String),
    /// The request named something that is not stored.
    #[error("{0}")]
    Missing(String),
    /// Storage failed, or holds a row the domain cannot read.
    #[error(transparent)]
    Repository(#[from] RepositoryError),
    /// A rule or a category could not be written.
    #[error(transparent)]
    Categorization(#[from] CategorizationError),
    /// Exchange rates could not be read in.
    #[error(transparent)]
    Rates(#[from] RatesError),
    /// A month could not be planned, or read back.
    #[error(transparent)]
    Budget(#[from] BudgetsError),
    /// The rows could not be written as a file to download.
    #[error("cannot write the export: {0}")]
    Export(String),
    /// The blocking task carrying the work panicked or was cancelled.
    #[error("the database task did not finish: {0}")]
    Task(#[from] tokio::task::JoinError),
}

impl AppError {
    /// The status a failure deserves.
    ///
    /// A blank category, a condition that does not read, a fingerprint that
    /// is not one, a period too long or too few currencies to read rates
    /// between are the browser's fault, not the database's, and are answered
    /// as such so the page can show the message beside the field. A row the
    /// page offered to edit and the database no longer holds is neither: the
    /// page is simply looking at a stale listing.
    ///
    /// A site that will not answer is a third case again, and gets the status
    /// that says so: it is nobody here's fault, and nothing about this
    /// program will fix it.
    const fn status(&self) -> StatusCode {
        match self {
            Self::Missing(_) => StatusCode::NOT_FOUND,
            Self::Request(_)
            | Self::Categorization(
                CategorizationError::Invalid(_) | CategorizationError::Transaction(_),
            )
            | Self::Rates(
                RatesError::Currency(_)
                | RatesError::Backwards
                | RatesError::TooLong { .. }
                | RatesError::TooFewCurrencies { .. },
            )
            | Self::Budget(BudgetsError::Invalid(_) | BudgetsError::NoCurrency) => {
                StatusCode::BAD_REQUEST
            }
            Self::Rates(RatesError::Source(_)) => StatusCode::BAD_GATEWAY,
            _ => StatusCode::INTERNAL_SERVER_ERROR,
        }
    }
}

/// The body of a failed request.
#[derive(Debug, Serialize)]
struct ErrorBody {
    /// What went wrong, in one sentence.
    error: String,
}

impl IntoResponse for AppError {
    fn into_response(self) -> Response {
        let status = self.status();
        if status.is_server_error() {
            tracing::error!("{self}");
        }
        let body = ErrorBody {
            error: self.to_string(),
        };
        (status, Json(body)).into_response()
    }
}
