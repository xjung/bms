use std::str::FromStr;

use axum::Json;
use axum::extract::{Path, Query, State};
use axum::http::{HeaderValue, header};
use axum::response::IntoResponse;
use bms_app::{AddTransaction, EditTransaction, Entry, EntryError, PinCategory, QueryTransactions};
use bms_domain::{Mcc, Transaction, TransactionKind, datetime};
use serde::{Deserialize, Serialize};
use time::Time;

use super::common::{FilterParams, MoneyView, disposition, filled, parse_bound};
use crate::error::AppError;
use crate::state::AppState;

const PAGE: usize = 500;

/// One stored transaction.
#[derive(Debug, Serialize)]
pub struct TransactionView {
    fingerprint: String,
    pinned: bool,
    manual: bool,
    occurred_at: String,
    booked_at: Option<String>,
    source: String,
    account: Option<String>,
    card: Option<String>,
    description: String,
    operation_type: Option<String>,
    category: Option<String>,
    amount: MoneyView,
    original: Option<MoneyView>,
    city: Option<String>,
    mcc: Option<u16>,
    kind: String,
    analytics: bool,
}

impl From<&Transaction> for TransactionView {
    fn from(transaction: &Transaction) -> Self {
        Self {
            fingerprint: transaction.fingerprint().to_hex(),
            pinned: transaction.is_pinned(),
            manual: transaction.is_manual(),
            occurred_at: datetime::format(transaction.occurred_at()),
            booked_at: transaction.booked_at().map(datetime::format),
            source: transaction.source().as_str().to_owned(),
            account: transaction.account().map(str::to_owned),
            card: transaction.card().map(str::to_owned),
            description: transaction.description().to_owned(),
            operation_type: transaction.operation_type().map(str::to_owned),
            category: transaction.category().map(str::to_owned),
            amount: transaction.amount().into(),
            original: transaction.original_amount().map(MoneyView::from),
            city: transaction.city().map(str::to_owned),
            mcc: transaction.mcc().map(Mcc::get),
            kind: transaction.kind().as_str().to_owned(),
            analytics: transaction.include_in_analytics(),
        }
    }
}

/// Stored transactions matching the filters, newest first.
///
/// # Errors
///
/// Returns [`AppError`] if a filter is malformed or the database cannot be
/// read.
pub async fn transactions(
    State(state): State<AppState>,
    Query(params): Query<FilterParams>,
) -> Result<Json<Vec<TransactionView>>, AppError> {
    let query = params.to_query(Some(PAGE))?;
    let rows = state
        .query(move |store| Ok(QueryTransactions::new(store).list(&query)?))
        .await?;
    Ok(Json(rows.iter().map(TransactionView::from).collect()))
}

/// A category the page wants set on one row.
#[derive(Debug, Deserialize)]
pub struct PinBody {
    fingerprint: String,
    category: Option<String>,
}

/// What pinning one row did.
#[derive(Debug, Serialize)]
pub struct PinView {
    pinned: bool,
    category: Option<String>,
    found: bool,
}

/// Set the category of one transaction by hand, or release it to the rules.
///
/// This is the only place a category belongs to a row rather than to a
/// merchant. It exists for the transfer that means something different from
/// every other transfer with the same wording. Releasing hands the row back
/// to the rules, which decide it again at once.
///
/// # Errors
///
/// Returns [`AppError::Request`] if the fingerprint is not one or the category
/// is blank, and [`AppError`] if storage fails.
pub async fn pin_category(
    State(state): State<AppState>,
    Json(body): Json<PinBody>,
) -> Result<Json<PinView>, AppError> {
    let view = state
        .transact(move |store| {
            let pin = PinCategory::new(store, store, store);
            match filled(body.category.as_deref()) {
                Some(category) => {
                    let change = pin.pin(&body.fingerprint, &category)?;
                    Ok(PinView {
                        pinned: change.found,
                        category: Some(change.category.name().to_owned()),
                        found: change.found,
                    })
                }
                None => {
                    let released = pin.release(&body.fingerprint)?;
                    Ok(PinView {
                        pinned: false,
                        category: released.category,
                        found: released.found,
                    })
                }
            }
        })
        .await?;
    Ok(Json(view))
}

const BOM: &str = "\u{feff}";

const DELIMITER: u8 = b';';

const COLUMNS: [&str; 15] = [
    "occurred_at",
    "booked_at",
    "source",
    "account",
    "card",
    "description",
    "operation_type",
    "category",
    "amount",
    "currency",
    "original_amount",
    "original_currency",
    "city",
    "mcc",
    "in_analytics",
];

/// Every transaction the filters select, as a CSV file to download.
///
/// The rows are the ones the ledger is showing, not the whole database: an
/// export of "what did I spend on groceries in July" is the useful one, and
/// clearing the filters exports everything.
///
/// # Errors
///
/// Returns [`AppError`] if a filter is malformed, the database cannot be read,
/// or the rows cannot be written as CSV.
pub async fn export(
    State(state): State<AppState>,
    Query(params): Query<FilterParams>,
) -> Result<impl IntoResponse, AppError> {
    let query = params.to_query(None)?;
    let csv = state
        .query(move |store| {
            let rows = QueryTransactions::new(store).list(&query)?;
            write_csv(&rows)
        })
        .await?;

    let disposition = HeaderValue::from_str(&disposition(&params.name()))
        .map_err(|error| AppError::Request(error.to_string()))?;
    Ok((
        [
            (
                header::CONTENT_TYPE,
                HeaderValue::from_static("text/csv; charset=utf-8"),
            ),
            (header::CONTENT_DISPOSITION, disposition),
        ],
        format!("{BOM}{csv}"),
    ))
}

fn write_csv(transactions: &[Transaction]) -> Result<String, AppError> {
    let mut writer = csv::WriterBuilder::new()
        .delimiter(DELIMITER)
        .from_writer(Vec::new());
    writer.write_record(COLUMNS).map_err(export_failed)?;
    for transaction in transactions {
        let amount = transaction.amount();
        let original = transaction.original_amount();
        writer
            .write_record([
                datetime::format(transaction.occurred_at()),
                transaction
                    .booked_at()
                    .map(datetime::format)
                    .unwrap_or_default(),
                transaction.source().as_str().to_owned(),
                transaction.account().unwrap_or_default().to_owned(),
                transaction.card().unwrap_or_default().to_owned(),
                transaction.description().to_owned(),
                transaction.operation_type().unwrap_or_default().to_owned(),
                transaction.category().unwrap_or_default().to_owned(),
                format!("{amount:#}"),
                amount.currency().to_string(),
                original
                    .map(|money| format!("{money:#}"))
                    .unwrap_or_default(),
                original
                    .map(|money| money.currency().to_string())
                    .unwrap_or_default(),
                transaction.city().unwrap_or_default().to_owned(),
                transaction
                    .mcc()
                    .map(|mcc| Mcc::get(mcc).to_string())
                    .unwrap_or_default(),
                transaction.include_in_analytics().to_string(),
            ])
            .map_err(export_failed)?;
    }
    let bytes = writer.into_inner().map_err(export_failed)?;
    String::from_utf8(bytes).map_err(export_failed)
}

fn export_failed(error: impl std::fmt::Display) -> AppError {
    AppError::Export(error.to_string())
}

/// A transaction the page wants written by hand.
#[derive(Debug, Deserialize)]
pub struct EntryBody {
    date: String,
    source: String,
    description: String,
    category: Option<String>,
    kind: String,
    amount: String,
    currency: String,
}

impl EntryBody {
    fn into_entry(self) -> Result<Entry, AppError> {
        Ok(Entry {
            occurred_at: parse_bound(Some(&self.date), Time::MIDNIGHT)?
                .ok_or_else(|| AppError::Request("a transaction needs a date".to_owned()))?,
            kind: TransactionKind::from_str(self.kind.trim())
                .map_err(|error| AppError::Request(error.to_string()))?,
            source: self.source,
            description: self.description,
            category: self.category,
            amount: self.amount,
            currency: self.currency,
        })
    }
}

fn entry_failed(error: EntryError) -> AppError {
    match error {
        EntryError::Repository(failure) => AppError::Repository(failure),
        unknown @ EntryError::Unknown(_) => AppError::Missing(unknown.to_string()),
        other => AppError::Request(other.to_string()),
    }
}

/// Add a transaction no statement carries: cash, or a bank with no export.
///
/// # Errors
///
/// Returns [`AppError::Request`] if a field is blank or malformed, or if the
/// same transaction is already stored.
pub async fn add_transaction(
    State(state): State<AppState>,
    Json(body): Json<EntryBody>,
) -> Result<Json<TransactionView>, AppError> {
    let entry = body.into_entry()?;
    let transaction = state
        .transact(move |store| {
            AddTransaction::new(store, store)
                .add(&entry)
                .map_err(entry_failed)
        })
        .await?;
    Ok(Json(TransactionView::from(&transaction)))
}

/// Correct a transaction that was added by hand.
///
/// Only those: a row from a statement is the bank's record of it, and the
/// answer says so rather than quietly rewriting history the next import would
/// undo. Every field can change, so the row's fingerprint changes with it —
/// what comes back is the row as it is now, and the page must use the new
/// fingerprint from then on.
///
/// # Errors
///
/// Returns [`AppError::Missing`] if nothing is stored under that fingerprint,
/// [`AppError::Request`] if the row came from a statement, if a field is
/// unusable, or if the correction would collide with another stored row.
pub async fn edit_transaction(
    State(state): State<AppState>,
    Path(fingerprint): Path<String>,
    Json(body): Json<EntryBody>,
) -> Result<Json<TransactionView>, AppError> {
    let entry = body.into_entry()?;
    let transaction = state
        .transact(move |store| {
            EditTransaction::new(store, store)
                .change(&fingerprint, &entry)
                .map_err(entry_failed)
        })
        .await?;
    Ok(Json(TransactionView::from(&transaction)))
}

/// Take a transaction that was added by hand out of the ledger.
///
/// Answers with the row that is gone, so the page can name it.
///
/// # Errors
///
/// Returns [`AppError::Missing`] if nothing is stored under that fingerprint
/// and [`AppError::Request`] if the row came from a statement.
pub async fn remove_transaction(
    State(state): State<AppState>,
    Path(fingerprint): Path<String>,
) -> Result<Json<TransactionView>, AppError> {
    let transaction = state
        .transact(move |store| {
            EditTransaction::new(store, store)
                .remove(&fingerprint)
                .map_err(entry_failed)
        })
        .await?;
    Ok(Json(TransactionView::from(&transaction)))
}
