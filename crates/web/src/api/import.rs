use std::path::PathBuf;
use std::str::FromStr;

use axum::Json;
use axum::extract::{Multipart, State};
use bms_adapters::{WorkbookXlsxParser, CardCsvParser, SheetXlsxParser, WalletCsvParser};
use bms_app::{
    CategorizeTransactions, ImportReport, ImportStatements, ParserRegistry, SilentProgress,
};
use bms_domain::Source;
use serde::Serialize;

use crate::error::AppError;
use crate::state::AppState;
use crate::upload::UploadedStatements;

/// What one uploaded statement did.
#[derive(Debug, Serialize)]
pub struct FileReportView {
    name: String,
    parsed: Option<usize>,
    skipped: Vec<String>,
    error: Option<String>,
}

/// What an import did.
#[derive(Debug, Serialize)]
pub struct ImportView {
    files: Vec<FileReportView>,
    inserted: usize,
    duplicates: usize,
    assigned: usize,
    unresolved: Vec<String>,
    unreviewed: Vec<String>,
    message: String,
}

/// Import the statements in a `multipart/form-data` body.
///
/// The browser cannot be asked what an unknown description means — there is
/// nobody at a terminal — so this runs the way `bms import --no-prompt` does:
/// everything a rule covers is categorised, and the rest is reported for the
/// ledger or `bms categories normalize` to settle.
///
/// # Errors
///
/// Returns [`AppError::Request`] if the bank is missing or unknown, if no file
/// was sent, or if the upload cannot be read; [`AppError`] if storing fails.
pub async fn import(
    State(state): State<AppState>,
    mut form: Multipart,
) -> Result<Json<ImportView>, AppError> {
    let mut source: Option<Source> = None;
    let mut uploaded = UploadedStatements::default();

    while let Some(field) = form
        .next_field()
        .await
        .map_err(|error| AppError::Request(error.to_string()))?
    {
        match field.name() {
            Some("source") => {
                let text = field
                    .text()
                    .await
                    .map_err(|error| AppError::Request(error.to_string()))?;
                source = Some(Source::from_str(text.trim()).map_err(|error| {
                    AppError::Request(format!("`{text}` is not a bank: {error}"))
                })?);
            }
            Some("files") => {
                let name = field
                    .file_name()
                    .filter(|name| !name.is_empty())
                    .unwrap_or("statement")
                    .to_owned();
                let bytes = field
                    .bytes()
                    .await
                    .map_err(|error| AppError::Request(error.to_string()))?;
                uploaded.add(PathBuf::from(name), bytes.to_vec());
            }
            _ => {}
        }
    }

    let source = source.ok_or_else(|| AppError::Request("no bank was chosen".to_owned()))?;
    if uploaded.is_empty() {
        return Err(AppError::Request("no statement file was sent".to_owned()));
    }

    let view = state
        .transact(move |store| {
            let parsers = ParserRegistry::new()
                .with(Box::new(WalletCsvParser::new()))
                .with(Box::new(CardCsvParser::new()))
                .with(Box::new(SheetXlsxParser::new()))
                .with(Box::new(WorkbookXlsxParser::new()));
            let categorize = CategorizeTransactions::new(store, store);
            let report = ImportStatements::new(&uploaded, &parsers, store, &SilentProgress)
                .with_categories(&categorize)
                .execute(source, &uploaded.names())
                .map_err(|error| AppError::Request(error.to_string()))?;
            Ok(ImportView::from(&report))
        })
        .await?;
    Ok(Json(view))
}

impl From<&ImportReport> for ImportView {
    fn from(report: &ImportReport) -> Self {
        let files: Vec<FileReportView> = report
            .files
            .iter()
            .map(|file| match &file.outcome {
                Ok(summary) => FileReportView {
                    name: file.path.display().to_string(),
                    parsed: Some(summary.parsed),
                    skipped: summary
                        .skipped
                        .iter()
                        .map(|record| format!("{}: {}", record.reason, record.raw))
                        .collect(),
                    error: None,
                },
                Err(error) => FileReportView {
                    name: file.path.display().to_string(),
                    parsed: None,
                    skipped: Vec::new(),
                    error: Some(error.to_string()),
                },
            })
            .collect();
        let categories = report.categories.as_ref();
        Self {
            message: format!(
                "imported {} new transaction(s), {} already stored",
                report.inserted, report.duplicates
            ),
            files,
            inserted: report.inserted,
            duplicates: report.duplicates,
            assigned: categories.map_or(0, |outcome| outcome.assigned),
            unresolved: categories
                .map(|outcome| outcome.unresolved.clone())
                .unwrap_or_default(),
            unreviewed: categories
                .map(|outcome| {
                    outcome
                        .unreviewed
                        .iter()
                        .map(|label| format!("{} ({})", label.label, label.transactions))
                        .collect()
                })
                .unwrap_or_default(),
        }
    }
}
