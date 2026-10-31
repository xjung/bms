//! The JSON surface: what the page asks for, and what it gets back.
//!
//! The views here are the only place the domain is reshaped for the browser.
//! Amounts cross as both minor units and rendered text, so the page can sort
//! on the number without reimplementing how money is written.

use std::path::PathBuf;
use std::str::FromStr;

use axum::Json;
use axum::extract::{Multipart, Path, Query, State};
use axum::http::{HeaderValue, header};
use axum::response::IntoResponse;
use bms_adapters::{WorkbookXlsxParser, CardCsvParser, CurrencyApi, SheetXlsxParser, WalletCsvParser};
use bms_app::{
    AddTransaction, ApproximateRow, ApproximateTotal, Approximation, BUDGET_EXCLUDE,
    BackupDatabase, BudgetMonth, BudgetRepository, CategorizeTransactions, EditTransaction, Entry,
    EntryError, INCOME_GROUPS, ImportReport, ImportStatements, LoadRates, MAIN_CURRENCY,
    ManageBudget, ManageGroups, ManageRules, ParserRegistry, PinCategory, ProfitPoint,
    QueryTransactions, RateSource, ReadBudget, Removal, Renaming, ReviewCategories,
    SettingsRepository, SilentProgress, SummaryDimension, SummaryQuery, SummaryReport, SummaryRow,
    TransactionQuery, VocabularyReport,
};
use bms_domain::{
    CategoryRule, Currency, Matching, Mcc, Money, Month, Source, Transaction, TransactionKind,
    datetime, label_key, rate,
};
use serde::{Deserialize, Serialize};
use time::macros::format_description;
use time::{Date, PrimitiveDateTime, Time};

use crate::error::AppError;
use crate::state::AppState;
use crate::upload::UploadedStatements;

const SLASHED_DATE: &[time::format_description::BorrowedFormatItem<'static>] =
    format_description!("[day]/[month]/[year]");

const DOTTED_DATE: &[time::format_description::BorrowedFormatItem<'static>] =
    format_description!("[day].[month].[year]");

const ISO_DATE: &[time::format_description::BorrowedFormatItem<'static>] =
    format_description!("[year]-[month]-[day]");

const DATE_FORMS: [&[time::format_description::BorrowedFormatItem<'static>]; 3] =
    [SLASHED_DATE, DOTTED_DATE, ISO_DATE];

const END_OF_DAY: Time = match Time::from_hms(23, 59, 59) {
    Ok(time) => time,
    Err(_) => unreachable!(),
};

const PAGE: usize = 500;

/// The filters every read shares, as the query string carries them.
#[derive(Debug, Default, Deserialize)]
pub struct FilterParams {
    from: Option<String>,
    to: Option<String>,
    source: Option<String>,
    category: Option<String>,
    group: Option<String>,
    currency: Option<String>,
    kind: Option<String>,
    #[serde(default)]
    analytics_only: bool,
    exclude_categories: Option<String>,
    exclude: Option<String>,
    limit: Option<usize>,
}

impl FilterParams {
    fn to_query(&self, limit: Option<usize>) -> Result<TransactionQuery, AppError> {
        Ok(TransactionQuery {
            from: parse_bound(self.from.as_deref(), Time::MIDNIGHT)?,
            to: parse_bound(self.to.as_deref(), END_OF_DAY)?,
            sources: parse_lines(self.source.as_deref(), |text| {
                Source::from_str(text).map_err(|error| error.to_string())
            })?,
            categories: lines(self.category.as_deref()),
            groups: lines(self.group.as_deref()),
            currencies: parse_lines(self.currency.as_deref(), |text| {
                Currency::new(text).map_err(|error| error.to_string())
            })?,
            kind: parse_optional(self.kind.as_deref(), |text| {
                TransactionKind::from_str(text).map_err(|error| error.to_string())
            })?,
            analytics_only: self.analytics_only,
            exclude_categories: lines(self.exclude_categories.as_deref()),
            exclude_descriptions: lines(self.exclude.as_deref()),
            limit: limit.map(|fallback| self.limit.unwrap_or(fallback)),
        })
    }

    fn name(&self) -> String {
        let mut parts = Vec::new();
        if let Some(from) = &self.from {
            parts.push(from.clone());
        }
        if let Some(to) = &self.to {
            parts.push(to.clone());
        }
        if let Some(source) = &self.source {
            parts.push(source.clone());
        }
        if let Some(category) = &self.category {
            parts.push(category.clone());
        }
        if let Some(currency) = &self.currency {
            parts.push(currency.clone());
        }
        if let Some(kind) = &self.kind {
            parts.push(kind.clone());
        }
        if self.analytics_only {
            parts.push("analytics_only".to_owned());
        }
        if let Some(exclude) = &self.exclude {
            parts.push(format!("exclude={exclude}"));
        }
        if let Some(limit) = self.limit {
            parts.push(format!("limit={limit}"));
        }
        let joined = parts.join("_");
        squeeze(&joined[..cut(&joined, NAME)], |character| {
            character.is_alphanumeric() || matches!(character, ' ' | '-' | '_' | '.')
        })
    }
}

const NAME: usize = 80;

fn cut(text: &str, most: usize) -> usize {
    text.char_indices()
        .nth(most)
        .map_or(text.len(), |(at, _)| at)
}

fn squeeze(text: &str, keep: impl Fn(char) -> bool) -> String {
    let mut name = String::with_capacity(text.len());
    for character in text.chars() {
        if keep(character) {
            name.push(character);
        } else if !name.ends_with('-') {
            name.push('-');
        }
    }
    name.trim_matches(|character| matches!(character, '-' | '_' | ' ' | '.'))
        .to_owned()
}

fn disposition(name: &str) -> String {
    if name.is_empty() {
        return "attachment; filename=\"bms.csv\"".to_owned();
    }
    let plain = squeeze(name, |character| {
        character.is_ascii_alphanumeric() || matches!(character, ' ' | '-' | '_' | '.')
    });
    let plain = if plain.is_empty() {
        "bms.csv".to_owned()
    } else {
        format!("bms-{plain}.csv")
    };
    format!(
        "attachment; filename=\"{plain}\"; filename*=UTF-8''{}",
        encoded(&format!("bms-{name}.csv"))
    )
}

fn encoded(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for byte in text.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'.' | b'_' | b'~') {
            out.push(char::from(byte));
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

fn lines(text: Option<&str>) -> Vec<String> {
    text.iter()
        .flat_map(|value| value.lines())
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .map(str::to_owned)
        .collect()
}

fn filled(text: Option<&str>) -> Option<String> {
    text.map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_owned)
}

fn parse_lines<T>(
    text: Option<&str>,
    parse: impl Fn(&str) -> Result<T, String>,
) -> Result<Vec<T>, AppError> {
    lines(text)
        .iter()
        .map(|value| parse(value).map_err(AppError::Request))
        .collect()
}

fn parse_optional<T>(
    text: Option<&str>,
    parse: impl Fn(&str) -> Result<T, String>,
) -> Result<Option<T>, AppError> {
    filled(text)
        .map(|value| parse(&value).map_err(AppError::Request))
        .transpose()
}

fn parse_bound(
    text: Option<&str>,
    default_time: Time,
) -> Result<Option<PrimitiveDateTime>, AppError> {
    parse_optional(text, |value| {
        DATE_FORMS
            .iter()
            .find_map(|form| Date::parse(value, form).ok())
            .map(|date| PrimitiveDateTime::new(date, default_time))
            .ok_or_else(|| format!("`{value}` is not a date; expected dd/mm/yyyy"))
    })
}

const DIGIT_GROUP: char = '\u{a0}';

/// An amount, as a number to compute with and as text to show.
#[derive(Debug, Serialize)]
pub struct MoneyView {
    minor: i64,
    currency: String,
    text: String,
}

impl From<Money> for MoneyView {
    fn from(money: Money) -> Self {
        Self {
            minor: money.minor_units(),
            currency: money.currency().to_string(),
            text: group_digits(&format!("{money:#}")),
        }
    }
}

fn group_digits(amount: &str) -> String {
    let (whole, fraction) = amount.split_once('.').unwrap_or((amount, ""));
    let (sign, digits) = whole.split_at(usize::from(whole.starts_with('-')));

    let mut grouped = String::with_capacity(amount.len() + digits.len() / 3 + 1);
    grouped.push_str(sign);
    for (position, digit) in digits.chars().enumerate() {
        if position > 0 && (digits.len() - position) % 3 == 0 {
            grouped.push(DIGIT_GROUP);
        }
        grouped.push(digit);
    }
    if !fraction.is_empty() {
        grouped.push('.');
        grouped.push_str(fraction);
    }
    grouped
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn amounts_are_grouped_for_a_reader_but_not_rounded() {
        let eur = Currency::new("EUR").expect("EUR is a code");
        let shown = |minor| MoneyView::from(Money::from_minor_units(minor, eur)).text;

        assert_eq!(shown(123_456_789), "1\u{a0}234\u{a0}567.89");
        assert_eq!(shown(-123_456_789), "-1\u{a0}234\u{a0}567.89");
        assert_eq!(shown(100_000), "1\u{a0}000.00");
        assert_eq!(shown(99_999), "999.99");
        assert_eq!(shown(0), "0.00");
        assert_eq!(shown(-5), "-0.05");
        assert_eq!(
            Money::parse(&shown(-123_456_789), eur).expect("a grouped figure is an amount"),
            Money::from_minor_units(-123_456_789, eur)
        );
    }

    #[test]
    fn a_download_is_named_for_its_filters_without_borrowing_their_punctuation() {
        let filters = FilterParams {
            from: Some("01/07/2026".to_owned()),
            to: Some("31/07/2026".to_owned()),
            category: Some("Кафе\nПродукты".to_owned()),
            ..FilterParams::default()
        };

        assert_eq!(filters.name(), "01-07-2026_31-07-2026_Кафе-Продукты");
        let disposition = disposition(&filters.name());
        assert!(
            HeaderValue::from_str(&disposition).is_ok(),
            "a name must be sendable: {disposition}"
        );
        assert!(
            disposition.starts_with("attachment; filename=\"bms-01-07-2026_31-07-2026.csv\";"),
            "{disposition}"
        );
        assert!(
            disposition.contains("filename*=UTF-8''bms-01-07-2026_31-07-2026_%D0%9A"),
            "{disposition}"
        );
    }

    #[test]
    fn a_name_is_still_a_name_when_the_filters_leave_nothing_of_it() {
        assert_eq!(FilterParams::default().name(), "");
        assert_eq!(
            disposition(""),
            "attachment; filename=\"bms.csv\"",
            "no filters is the whole ledger, and that is what it is called"
        );

        let filters = FilterParams {
            category: Some("///".to_owned()),
            ..FilterParams::default()
        };
        assert_eq!(filters.name(), "");
    }

    #[test]
    fn a_name_stops_before_it_stops_being_a_file_name() {
        let filters = FilterParams {
            category: Some("Продукты\n".repeat(40)),
            ..FilterParams::default()
        };

        let name = filters.name();
        assert!(name.chars().count() <= NAME, "{} characters", name.len());
        assert!(HeaderValue::from_str(&disposition(&name)).is_ok());
    }
}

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

/// One aggregated group, or one per-currency total.
#[derive(Debug, Serialize)]
pub struct SummaryRowView {
    group: String,
    currency: String,
    income: MoneyView,
    expense: MoneyView,
    net: MoneyView,
    count: u64,
}

impl From<&SummaryRow> for SummaryRowView {
    fn from(row: &SummaryRow) -> Self {
        let money = |minor| MoneyView::from(Money::from_minor_units(minor, row.currency));
        Self {
            group: row.group.clone(),
            currency: row.currency.to_string(),
            income: money(row.income_minor),
            expense: money(row.expense_minor),
            net: money(row.net_minor()),
            count: row.count,
        }
    }
}

/// A summary and its totals.
#[derive(Debug, Serialize)]
pub struct SummaryView {
    group_by: String,
    rows: Vec<SummaryRowView>,
    totals: Vec<SummaryRowView>,
    approximate: Option<ApproximateView>,
    converted: Vec<ApproximateRowView>,
}

impl From<&SummaryReport> for SummaryView {
    fn from(report: &SummaryReport) -> Self {
        Self {
            group_by: report.group_by.as_str().to_owned(),
            rows: report.rows.iter().map(SummaryRowView::from).collect(),
            totals: report.totals.iter().map(SummaryRowView::from).collect(),
            approximate: None,
            converted: Vec::new(),
        }
    }
}

/// One group of a report in the main currency, across every currency it was
/// bought in.
///
/// Approximate, like everything converted: the page marks it so, and the
/// exact per-currency tables beside it are untouched.
#[derive(Debug, Serialize)]
pub struct ApproximateRowView {
    group: String,
    income: MoneyView,
    expense: MoneyView,
    net: MoneyView,
    count: u64,
    missing: Vec<String>,
}

impl From<&ApproximateRow> for ApproximateRowView {
    fn from(row: &ApproximateRow) -> Self {
        Self {
            group: row.group.clone(),
            income: MoneyView::from(row.income),
            expense: MoneyView::from(row.expense),
            net: MoneyView::from(row.net),
            count: row.count,
            missing: row.missing.iter().map(Currency::to_string).collect(),
        }
    }
}

/// What the whole report came to in one currency, as near as stored rates can
/// say.
///
/// Every figure here is approximate and the page marks it as such. `on` is the
/// day of the rates used and `exact` whether that is the period's own last
/// day, which is the difference between a figure and the nearest figure
/// available.
#[derive(Debug, Serialize)]
pub struct ApproximateView {
    currency: String,
    income: MoneyView,
    expense: MoneyView,
    net: MoneyView,
    on: String,
    exact: bool,
    missing: Vec<String>,
}

impl ApproximateView {
    fn of(approximation: &Approximation, period_ends: Date) -> Self {
        Self {
            currency: approximation.currency.to_string(),
            income: MoneyView::from(approximation.income),
            expense: MoneyView::from(approximation.expense),
            net: MoneyView::from(approximation.net),
            on: rate::format_day(approximation.on),
            exact: approximation.on == period_ends,
            missing: approximation
                .missing
                .iter()
                .map(Currency::to_string)
                .collect(),
        }
    }
}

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

/// What the filter controls can offer.
#[derive(Debug, Serialize)]
pub struct MetaView {
    sources: Vec<String>,
    currencies: Vec<String>,
    categories: Vec<String>,
    groups: Vec<String>,
    income_groups: Vec<String>,
    main_currency: Option<String>,
    rate_site: String,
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
            let mut sources: Vec<String> = report
                .rows
                .iter()
                .map(|row| row.group.clone())
                .chain(
                    Source::parsed()
                        .iter()
                        .map(|source| source.as_str().to_owned()),
                )
                .collect();
            sources.sort_unstable();
            sources.dedup();
            Ok(MetaView {
                sources,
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

/// How a summary is grouped, as the query string carries it.
#[derive(Debug, Deserialize)]
pub struct GroupParams {
    group_by: Option<String>,
}

/// A summary of the transactions matching the filters.
///
/// # Errors
///
/// Returns [`AppError`] if a filter or the grouping is malformed, or the
/// database cannot be read.
pub async fn summary(
    State(state): State<AppState>,
    Query(params): Query<FilterParams>,
    Query(grouping): Query<GroupParams>,
) -> Result<Json<SummaryView>, AppError> {
    let group_by = match grouping.group_by.as_deref() {
        None | Some("category") => SummaryDimension::Category,
        Some("group") => SummaryDimension::Group,
        Some("month") => SummaryDimension::Month,
        Some("source") => SummaryDimension::Source,
        Some(other) => {
            return Err(AppError::Request(format!(
                "`{other}` is not a grouping; expected category, group, month or source"
            )));
        }
    };
    let filter = params.to_query(None)?;
    let ends = filter
        .to
        .map_or_else(|| state.now().date(), PrimitiveDateTime::date);
    let query = SummaryQuery { filter, group_by };
    let view = state
        .query(move |store| {
            let report = QueryTransactions::new(store).summarize(&query)?;
            let mut view = SummaryView::from(&report);
            if let Some(currency) = ApproximateTotal::chosen(store)? {
                let totals = ApproximateTotal::new(store);
                view.approximate = totals
                    .of(&report.totals, currency, ends)?
                    .map(|approximation| ApproximateView::of(&approximation, ends));
                view.converted = totals
                    .rows(&report, currency, ends)?
                    .iter()
                    .map(ApproximateRowView::from)
                    .collect();
            }
            Ok(view)
        })
        .await?;
    Ok(Json(view))
}

/// The settings a person chooses about the program itself.
#[derive(Debug, Deserialize)]
pub struct SettingsBody {
    main_currency: Option<String>,
    income_groups: Option<String>,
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
    let income = body.income_groups.map(|groups| {
        groups
            .lines()
            .map(str::trim)
            .filter(|line| !line.is_empty())
            .collect::<Vec<_>>()
            .join("\n")
    });
    state
        .query(move |store| {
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
            Ok(())
        })
        .await?;
    meta(State(state)).await
}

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
    fn month(&self, today: Date) -> Result<Month, AppError> {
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
        .query(move |store| {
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
        .query(move |store| {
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
        .query(move |store| {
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
        .query(move |store| {
            let (moved, budgets) = ManageGroups::new(store, store).rename(&body.from, &body.to)?;
            Ok(GroupRenameView { moved, budgets })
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
        .query(move |store| {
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

/// Which months the profit chart covers.
#[derive(Debug, Deserialize)]
pub struct ProfitParams {
    month: Option<String>,
    months: Option<u32>,
}

const MOST_MONTHS: u32 = 60;

/// One month of the profit chart.
#[derive(Debug, Serialize)]
pub struct ProfitPointView {
    month: String,
    planned_income: MoneyView,
    planned_spend: MoneyView,
    planned_profit: MoneyView,
    planned: bool,
    actual_income: MoneyView,
    actual_spend: MoneyView,
    actual_profit: MoneyView,
}

impl From<&ProfitPoint> for ProfitPointView {
    fn from(point: &ProfitPoint) -> Self {
        Self {
            month: point.month.to_string(),
            planned_income: MoneyView::from(point.planned_income),
            planned_spend: MoneyView::from(point.planned_spend),
            planned_profit: MoneyView::from(point.planned_profit),
            planned: point.planned,
            actual_income: MoneyView::from(point.actual_income),
            actual_spend: MoneyView::from(point.actual_spend),
            actual_profit: MoneyView::from(point.actual_profit),
        }
    }
}

/// Profit over a run of months, planned beside actual.
#[derive(Debug, Serialize)]
pub struct ProfitView {
    currency: String,
    points: Vec<ProfitPointView>,
    planned_income: MoneyView,
    planned_spend: MoneyView,
    planned_profit: MoneyView,
    actual_income: MoneyView,
    actual_spend: MoneyView,
    actual_profit: MoneyView,
    converted: bool,
    income_groups: Vec<String>,
}

/// Profit month by month: what was planned to be left, beside what was.
///
/// # Errors
///
/// Returns [`AppError`] if no main currency has been chosen, if the month is
/// unreadable, or if storage fails.
pub async fn budget_profit(
    State(state): State<AppState>,
    Query(params): Query<ProfitParams>,
) -> Result<Json<ProfitView>, AppError> {
    let first = MonthParams {
        month: params.month.clone(),
    }
    .month(state.now().date())?;
    let months = params.months.unwrap_or(12).clamp(1, MOST_MONTHS);
    let mut last = first;
    for _ in 1..months {
        last = last.next();
    }
    let view = state
        .query(move |store| {
            let Some(currency) = ApproximateTotal::chosen(store)? else {
                return Err(AppError::Request(
                    "choose a main currency first; a budget is planned in one".to_owned(),
                ));
            };
            let report =
                ReadBudget::new(store, store, store, store, store).profit(first, last, currency)?;
            Ok(ProfitView {
                currency: report.currency.to_string(),
                points: report.points.iter().map(ProfitPointView::from).collect(),
                planned_income: MoneyView::from(report.planned_income),
                planned_spend: MoneyView::from(report.planned_spend),
                planned_profit: MoneyView::from(report.planned_profit),
                actual_income: MoneyView::from(report.actual_income),
                actual_spend: MoneyView::from(report.actual_spend),
                actual_profit: MoneyView::from(report.actual_profit),
                converted: report.converted,
                income_groups: store
                    .setting(INCOME_GROUPS)?
                    .unwrap_or_default()
                    .lines()
                    .map(str::trim)
                    .filter(|line| !line.is_empty())
                    .map(str::to_owned)
                    .collect(),
            })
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
        .query(move |store| {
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

/// Which days to read rates for, and between which currencies.
#[derive(Debug, Deserialize)]
pub struct RatesBody {
    from: Option<String>,
    to: Option<String>,
    currencies: Option<String>,
}

/// What one reading of the rates brought back.
#[derive(Debug, Serialize)]
pub struct RateLoadView {
    site: String,
    from: String,
    to: String,
    base: String,
    days: usize,
    stored: usize,
    skipped: usize,
}

/// Read exchange rates covering a period and keep them.
///
/// The only outbound request this program makes, and it is made because
/// somebody pressed a button: nothing here runs on a timer. What leaves the
/// machine is a currency code and a date, one request per day of the period.
///
/// This is slow by nature — a year is a few hundred requests — which is why
/// the route carries a timeout of its own. It does not hold the database
/// while it runs: `SqliteStore` takes its lock inside each call, so the rest
/// of the page keeps working, a day at a time, as the days are stored.
///
/// # Errors
///
/// Returns [`AppError`] if no currency has been chosen to total in, if fewer
/// than two currencies were named, if the period is backwards or too long, if
/// the site cannot be read, or if storage fails.
pub async fn load_rates(
    State(state): State<AppState>,
    Json(body): Json<RatesBody>,
) -> Result<Json<RateLoadView>, AppError> {
    let today = state.now().date();
    let from =
        parse_bound(body.from.as_deref(), Time::MIDNIGHT)?.map_or(today, PrimitiveDateTime::date);
    let to =
        parse_bound(body.to.as_deref(), Time::MIDNIGHT)?.map_or(today, PrimitiveDateTime::date);
    let quotes = parse_lines(body.currencies.as_deref(), |text| {
        Currency::new(text).map_err(|error| error.to_string())
    })?;
    let load = state
        .query(move |store| {
            let Some(base) = ApproximateTotal::chosen(store)? else {
                return Err(AppError::Request(
                    "choose a main currency first; rates are read against it".to_owned(),
                ));
            };
            Ok(LoadRates::new(&CurrencyApi::new(), store).run(base, &quotes, from, to)?)
        })
        .await?;
    Ok(Json(RateLoadView {
        site: load.site,
        from: rate::format_day(load.from),
        to: rate::format_day(load.to),
        base: load.base.to_string(),
        days: load.days,
        stored: load.stored,
        skipped: load.skipped,
    }))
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
        .query(move |store| {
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
        .query(move |store| {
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
        .query(move |store| {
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
        .query(move |store| {
            Ok(ManageRules::new(store, store, store)
                .remove(&body.description, matching(body.condition))?)
        })
        .await?;
    Ok(Json(RemovedView { removed }))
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
        .query(move |store| {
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

const fn matching(condition: bool) -> Matching {
    if condition {
        Matching::Condition
    } else {
        Matching::Literal
    }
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
        .query(move |store| {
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
        .query(move |store| {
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
        .query(move |store| {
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
        .query(move |store| {
            EditTransaction::new(store, store)
                .remove(&fingerprint)
                .map_err(entry_failed)
        })
        .await?;
    Ok(Json(TransactionView::from(&transaction)))
}
