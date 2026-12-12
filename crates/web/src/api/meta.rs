use axum::Json;
use axum::extract::State;
use bms_adapters::CurrencyApi;
use bms_app::{
    ApproximateTotal, INCOME_GROUPS, MAIN_CURRENCY, ManageGroups, QueryTransactions, RateSource,
    ReviewCategories, SOURCES, SettingsRepository, SummaryDimension, SummaryQuery,
    TransactionQuery,
};
use bms_domain::{Currency, Source};
use serde::{Deserialize, Serialize};

use crate::error::AppError;
use crate::state::AppState;

/// What the filter controls can offer.
#[derive(Debug, Serialize)]
pub struct MetaView {
    sources: Vec<String>,
    import_sources: Vec<String>,
    currencies: Vec<String>,
    categories: Vec<String>,
    groups: Vec<String>,
    income_groups: Vec<String>,
    main_currency: Option<String>,
    rate_site: String,
}

/// The sources a person has configured, one per line of the setting.
fn configured(store: &bms_adapters::SqliteStore) -> Result<Vec<String>, bms_app::RepositoryError> {
    Ok(store
        .setting(SOURCES)?
        .unwrap_or_default()
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .map(str::to_owned)
        .collect())
}

/// What the filter controls should offer, read from what is stored.
///
/// # Errors
///
/// Returns [`AppError`] if the database cannot be read.
pub async fn meta(State(state): State<AppState>) -> Result<Json<MetaView>, AppError> {
    let view = state
        .query(|store| {
            let report = QueryTransactions::new(store).summarize(&SummaryQuery {
                filter: TransactionQuery::default(),
                group_by: SummaryDimension::Source,
            })?;
            let vocabulary = ReviewCategories::new(store, store, store, store).report()?;
            let mut categories: Vec<String> = vocabulary
                .categories
                .iter()
                .map(|entry| entry.category.name().to_owned())
                .chain(
                    vocabulary
                        .unreviewed
                        .iter()
                        .map(|group| group.label().to_owned()),
                )
                .collect();
            categories.sort_unstable();
            categories.dedup();
            let configured = configured(store)?;
            let mut sources: Vec<String> = report
                .rows
                .iter()
                .map(|row| row.group.clone())
                .chain(configured.iter().cloned())
                .collect();
            sources.sort_unstable();
            sources.dedup();
            Ok(MetaView {
                sources,
                import_sources: configured,
                currencies: report
                    .totals
                    .iter()
                    .map(|row| row.currency.to_string())
                    .collect(),
                categories,
                groups: ManageGroups::new(store, store)
                    .report()?
                    .into_iter()
                    .map(|entry| entry.group)
                    .collect(),
                income_groups: store
                    .setting(INCOME_GROUPS)?
                    .unwrap_or_default()
                    .lines()
                    .map(str::trim)
                    .filter(|line| !line.is_empty())
                    .map(str::to_owned)
                    .collect(),
                main_currency: ApproximateTotal::chosen(store)?
                    .map(|currency| currency.to_string()),
                rate_site: CurrencyApi::new().site().to_owned(),
            })
        })
        .await?;
    Ok(Json(view))
}

/// The settings a person chooses about the program itself.
#[derive(Debug, Deserialize)]
pub struct SettingsBody {
    main_currency: Option<String>,
    income_groups: Option<String>,
    sources: Option<String>,
}

/// Choose the currency the accounts are kept in.
///
/// Reports are totalled in it and budgets are compared in it. Budgets already
/// planned are not touched: each holds the currency it was typed in, so
/// changing this converts nothing and loses nothing.
///
/// # Errors
///
/// Returns [`AppError`] if the code is not a currency, or storage fails.
pub async fn set_settings(
    State(state): State<AppState>,
    Json(body): Json<SettingsBody>,
) -> Result<Json<MetaView>, AppError> {
    let chosen = body
        .main_currency
        .as_deref()
        .map(str::trim)
        .filter(|code| !code.is_empty())
        .map(Currency::new)
        .transpose()
        .map_err(|error| AppError::Request(error.to_string()))?;
    let list = |lines: String| {
        lines
            .lines()
            .map(str::trim)
            .filter(|line| !line.is_empty())
            .collect::<Vec<_>>()
            .join("\n")
    };
    let income = body.income_groups.map(list);
    // Sources fold the way every label folds, so a chip and the rows it names
    // are the same source however either was spelled.
    let sources = body
        .sources
        .map(|lines: String| {
            lines
                .lines()
                .map(str::trim)
                .filter(|line| !line.is_empty())
                .map(Source::new)
                .collect::<Result<Vec<_>, _>>()
        })
        .transpose()
        .map_err(|error| AppError::Request(error.to_string()))?
        .map(|folded| {
            folded
                .iter()
                .map(Source::as_str)
                .collect::<Vec<_>>()
                .join("\n")
        });
    state
        .transact(move |store| {
            store.set_setting(
                MAIN_CURRENCY,
                chosen.as_ref().map(|currency| currency.as_str()),
            )?;
            if let Some(groups) = income {
                store.set_setting(
                    INCOME_GROUPS,
                    Some(groups.as_str()).filter(|text| !text.is_empty()),
                )?;
            }
            if let Some(sources) = sources {
                store.set_setting(
                    SOURCES,
                    Some(sources.as_str()).filter(|text| !text.is_empty()),
                )?;
            }
            Ok(())
        })
        .await?;
    meta(State(state)).await
}
