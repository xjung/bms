use std::collections::HashMap;
use std::path::PathBuf;

use axum::Json;
use axum::extract::{Multipart, State};
use bms_adapters::{UniversalCsvParser, preview as read_preview};
use bms_app::{
    Binding, CategorizeTransactions, Field, ImportPlan, ImportReport, ImportStatements, SOURCES,
    SettingsRepository, SilentProgress,
};
use bms_domain::Source;
use serde::{Deserialize, Serialize};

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

/// The mapping the matching table sends: the chosen source, each field's file
/// column, and the constants.
#[derive(Debug, Default, Deserialize)]
struct MappingBody {
    source: Option<String>,
    #[serde(default)]
    columns: HashMap<String, String>,
    #[serde(default)]
    constants: HashMap<String, String>,
}

impl MappingBody {
    fn plan(self) -> Result<ImportPlan, AppError> {
        let field = |name: String| name.parse::<Field>().map_err(AppError::Request);
        let mut source = None;
        let mut bindings = HashMap::new();
        for (name, value) in self.constants {
            let value = value.trim();
            if value.is_empty() {
                continue;
            }
            // The source is the whole run's, not one cell's, so its "constant"
            // is the run-wide source rather than a per-field binding the
            // parser would never read.
            if name == "source" {
                source = Some(value.to_owned());
            } else {
                bindings.insert(field(name)?, Binding::Constant(value.to_owned()));
            }
        }
        for (name, header) in self.columns {
            let header = header.trim();
            if !header.is_empty() {
                bindings.insert(field(name)?, Binding::Column(header.to_owned()));
            }
        }
        let source = source
            .or(self.source)
            .map(|label| label.trim().to_owned())
            .filter(|label| !label.is_empty())
            .map(|label| Source::new(&label))
            .transpose()
            .map_err(|error| AppError::Request(error.to_string()))?;
        Ok(ImportPlan::new(source, bindings))
    }
}

/// The columns one uploaded file offered the matching table.
#[derive(Debug, Serialize)]
struct PreviewColumnView {
    name: String,
    sample: Vec<String>,
}

/// What one uploaded file looked like: its columns, or why it could not be.
#[derive(Debug, Serialize)]
struct PreviewFileView {
    name: String,
    delimiter: Option<String>,
    columns: Vec<PreviewColumnView>,
    error: Option<String>,
}

/// What a preview found in the upload.
#[derive(Debug, Serialize)]
pub struct PreviewView {
    files: Vec<PreviewFileView>,
}

/// Read the header and first rows of each uploaded file, for the matching
/// table to offer as choices.
///
/// No plan is involved and nothing is stored: this is a look, not an import.
///
/// # Errors
///
/// Returns [`AppError::Request`] if no file was sent or the upload cannot be
/// read.
pub async fn preview(
    State(_state): State<AppState>,
    mut form: Multipart,
) -> Result<Json<PreviewView>, AppError> {
    let mut files: Vec<(String, Vec<u8>)> = Vec::new();
    while let Some(field) = form
        .next_field()
        .await
        .map_err(|error| AppError::Request(error.to_string()))?
    {
        if field.name() == Some("files") {
            let name = field
                .file_name()
                .filter(|name| !name.is_empty())
                .unwrap_or("statement")
                .to_owned();
            let bytes = field
                .bytes()
                .await
                .map_err(|error| AppError::Request(error.to_string()))?;
            files.push((name, bytes.to_vec()));
        }
    }
    if files.is_empty() {
        return Err(AppError::Request("no statement file was sent".to_owned()));
    }

    let files = files
        .into_iter()
        .map(|(name, bytes)| match why_unreadable(&name, &bytes) {
            Some(reason) => unreadable(name, reason),
            None => match read_preview(&bytes) {
                Ok(file) => PreviewFileView {
                    name,
                    delimiter: Some((file.delimiter as char).to_string()),
                    columns: file
                        .columns
                        .into_iter()
                        .map(|column| PreviewColumnView {
                            name: column.name,
                            sample: column.sample,
                        })
                        .collect(),
                    error: None,
                },
                Err(error) => unreadable(name, error.to_string()),
            },
        })
        .collect();
    Ok(Json(PreviewView { files }))
}

fn unreadable(name: String, reason: String) -> PreviewFileView {
    PreviewFileView {
        name,
        delimiter: None,
        columns: Vec::new(),
        error: Some(reason),
    }
}

/// Why bytes that are not a text statement cannot be matched.
///
/// Windows-1251 decodes anything, so a binary file would otherwise arrive at
/// the matching table as mojibake columns rather than as the instruction to
/// convert it first.
fn why_unreadable(name: &str, bytes: &[u8]) -> Option<String> {
    if bytes.starts_with(b"PK") || bytes.starts_with(&[0xd0, 0xcf, 0x11, 0xe0]) {
        return Some(format!(
            "`{name}` is a spreadsheet, not text; convert it to the universal CSV with a \
             script in scripts/ first"
        ));
    }
    if bytes.starts_with(b"%PDF") {
        return Some(format!(
            "`{name}` is a PDF; scripts/pdf_converter.py turns it into a CSV first"
        ));
    }
    None
}

/// Import the statements in a `multipart/form-data` body.
///
/// The browser cannot be asked what an unknown description means — there is
/// nobody at a terminal — so everything a rule covers is categorised, and the
/// rest is reported for the ledger or `bms categories normalize` to settle.
///
/// # Errors
///
/// Returns [`AppError::Request`] if the mapping does not read, a chosen
/// source is not one configured in Settings, no source was matched at all, or
/// no file was sent; [`AppError`] if storing fails.
pub async fn import(
    State(state): State<AppState>,
    mut form: Multipart,
) -> Result<Json<ImportView>, AppError> {
    let mut mapping: Option<MappingBody> = None;
    let mut uploaded = UploadedStatements::default();

    while let Some(field) = form
        .next_field()
        .await
        .map_err(|error| AppError::Request(error.to_string()))?
    {
        match field.name() {
            Some("mapping") => {
                let text = field
                    .text()
                    .await
                    .map_err(|error| AppError::Request(error.to_string()))?;
                mapping = Some(serde_json::from_str(&text).map_err(|error| {
                    AppError::Request(format!("the mapping does not read: {error}"))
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

    let mapping = mapping.ok_or_else(|| AppError::Request("no mapping was sent".to_owned()))?;
    if uploaded.is_empty() {
        return Err(AppError::Request("no statement file was sent".to_owned()));
    }
    let plan = mapping.plan()?;

    let view = state
        .transact(move |store| {
            ensure_configured(store, plan.source())?;
            let parser = UniversalCsvParser::new();
            let categorize = CategorizeTransactions::new(store, store);
            let report = ImportStatements::new(&uploaded, &parser, store, &SilentProgress)
                .with_categories(&categorize)
                .execute(&plan, &uploaded.names())
                .map_err(|error| AppError::Request(error.to_string()))?;
            Ok(ImportView::from(&report))
        })
        .await?;
    Ok(Json(view))
}

/// Whether a chosen source is one of the sources configured in Settings.
///
/// The matching table offers exactly this list, so an answer outside it means
/// the request did not come from the table. A plan without a run-wide source
/// reads each row's own `source` column instead, and the file's labels are
/// whatever they are — Settings does not vouch for them.
fn ensure_configured(
    store: &dyn SettingsRepository,
    source: Option<&Source>,
) -> Result<(), AppError> {
    let Some(source) = source else {
        return Ok(());
    };
    let configured: Vec<Source> = store
        .setting(SOURCES)?
        .unwrap_or_default()
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .map(Source::new)
        .collect::<Result<_, _>>()
        .map_err(|error| AppError::Request(error.to_string()))?;
    if configured.is_empty() {
        return Err(AppError::Request(
            "no sources are configured yet; add them in Settings first".to_owned(),
        ));
    }
    if !configured.contains(source) {
        return Err(AppError::Request(format!(
            "`{source}` is not one of the sources configured in Settings"
        )));
    }
    Ok(())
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
