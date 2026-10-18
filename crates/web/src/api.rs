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
    BackupDatabase, BudgetMonth, BudgetRepository, CategorizeTransactions, DescriptionUsage,
    EditTransaction, Entry, EntryError, INCOME_GROUPS, ImportReport, ImportStatements, LoadRates,
    MAIN_CURRENCY, ManageBudget, ManageGroups, ManageRules, ParserRegistry, PinCategory,
    ProfitPoint, QueryTransactions, RateSource, ReadBudget, Removal, Renaming, ReviewCategories,
    SettingsRepository, SilentProgress, SilentPrompt, SummaryDimension, SummaryQuery,
    SummaryReport, SummaryRow, TransactionQuery, VocabularyReport,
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

/// `DD/MM/YYYY`, which is what the period boxes on the page ask for.
const SLASHED_DATE: &[time::format_description::BorrowedFormatItem<'static>] =
    format_description!("[day]/[month]/[year]");

/// `DD.MM.YYYY`, accepted because it is how the statements themselves read.
const DOTTED_DATE: &[time::format_description::BorrowedFormatItem<'static>] =
    format_description!("[day].[month].[year]");

/// `YYYY-MM-DD`, accepted because a script or a date picker writes that.
const ISO_DATE: &[time::format_description::BorrowedFormatItem<'static>] =
    format_description!("[year]-[month]-[day]");

/// Every way a period bound may be written, tried in order.
const DATE_FORMS: [&[time::format_description::BorrowedFormatItem<'static>]; 3] =
    [SLASHED_DATE, DOTTED_DATE, ISO_DATE];

/// Last second of a day, so a `to` date covers the whole of it.
const END_OF_DAY: Time = match Time::from_hms(23, 59, 59) {
    Ok(time) => time,
    Err(_) => unreachable!(),
};

/// Rows one listing returns before the page starts asking for less.
const PAGE: usize = 500;

/// The filters every read shares, as the query string carries them.
#[derive(Debug, Default, Deserialize)]
pub struct FilterParams {
    /// Earliest operation date, `DD/MM/YYYY`.
    from: Option<String>,
    /// Latest operation date, inclusive of the whole day.
    to: Option<String>,
    /// Banks to keep, one per line; `sample`, `demo`, or one named by hand.
    ///
    /// One field of lines rather than a repeated parameter, because that is
    /// what the exclusions already are and what the chips on the page hold.
    /// A single value with no line break is still one value, so a request
    /// written by hand reads the same as it always did.
    source: Option<String>,
    /// Approved categories or bank labels to keep, one per line.
    category: Option<String>,
    /// Budget groups to keep, one per line: every category in any of them.
    group: Option<String>,
    /// Three letter currency codes of the account amount, one per line.
    currency: Option<String>,
    /// `income` or `expense`.
    kind: Option<String>,
    /// Leave out what the bank excludes from its own analytics.
    #[serde(default)]
    analytics_only: bool,
    /// Categories to leave out, one per line.
    exclude_categories: Option<String>,
    /// Descriptions to leave out, one per line.
    ///
    /// A repeated query parameter would need a form encoding of its own; one
    /// field of lines is what the textarea on the page already holds.
    exclude: Option<String>,
    /// Maximum rows to return.
    limit: Option<usize>,
}

impl FilterParams {
    /// Map the parameters onto a repository query.
    ///
    /// # Errors
    ///
    /// Returns [`AppError::Request`] if a date, currency, bank or direction is
    /// not one this program knows.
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

    /// What a file of the rows these filters select is called, without the
    /// `bms-` in front or the `.csv` behind.
    ///
    /// The filters themselves, so that a folder of exports says what each one
    /// holds. They are a person's own typing, though, and a file name is not:
    /// a period is written with slashes, and a filter holding two categories
    /// holds the line break between them — which a header value may not carry
    /// at all. So the parts are joined and then tidied, and nothing of what a
    /// person chose reaches the header as they typed it.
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
        // A reader who picked twenty categories wants a file, not a sentence,
        // and a path component stops being one somewhere past this.
        squeeze(&joined[..cut(&joined, NAME)], |character| {
            character.is_alphanumeric() || matches!(character, ' ' | '-' | '_' | '.')
        })
    }
}

/// Longest a download's name may be before the filters in it are cut short.
const NAME: usize = 80;

/// Where to cut `text` so it is no longer than `most` characters and still
/// text.
fn cut(text: &str, most: usize) -> usize {
    text.char_indices()
        .nth(most)
        .map_or(text.len(), |(at, _)| at)
}

/// `text` with every character `keep` rejects turned into a single hyphen.
///
/// Runs collapse, and the ends are cleared of what a name should not begin or
/// end with — Windows refuses a file whose name ends in a dot or a space, and
/// a hyphen or an underscore at either end is only the mark of something taken
/// out: the plain form of a Russian name is all separator and no word.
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

/// How a download tells the browser what to call it.
///
/// Twice, as RFC 6266 asks. The plain form carries what a reader that knows
/// nothing else can use, which is the ASCII of it; the encoded form carries
/// the whole name, which for these filters is mostly Russian. A browser that
/// understands both prefers the second, so the Cyrillic survives rather than
/// arriving as whatever the reader guessed the bytes meant.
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

/// `text` as the `value-chars` of RFC 5987: the unreserved characters as they
/// are, and every other byte written out.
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

/// The filled lines of a field, trimmed.
fn lines(text: Option<&str>) -> Vec<String> {
    text.iter()
        .flat_map(|value| value.lines())
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .map(str::to_owned)
        .collect()
}

/// The value of a filled field, or nothing.
fn filled(text: Option<&str>) -> Option<String> {
    text.map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_owned)
}

/// Parse every filled line of a field with `parse`.
///
/// # Errors
///
/// Returns [`AppError::Request`] with whatever `parse` objected to, naming the
/// line it objected to.
fn parse_lines<T>(
    text: Option<&str>,
    parse: impl Fn(&str) -> Result<T, String>,
) -> Result<Vec<T>, AppError> {
    lines(text)
        .iter()
        .map(|value| parse(value).map_err(AppError::Request))
        .collect()
}

/// Parse a filled field with `parse`, treating a blank one as absent.
///
/// # Errors
///
/// Returns [`AppError::Request`] with whatever `parse` objected to.
fn parse_optional<T>(
    text: Option<&str>,
    parse: impl Fn(&str) -> Result<T, String>,
) -> Result<Option<T>, AppError> {
    filled(text)
        .map(|value| parse(&value).map_err(AppError::Request))
        .transpose()
}

/// Parse one end of a period, which is a bare date taking `default_time`.
///
/// A date input of its own would be rendered in whatever order the reader's
/// browser prefers, which for a European statement is the wrong one and not
/// something a page can decide. So the boxes are ordinary text, and every
/// form a person here would plausibly type is accepted.
///
/// # Errors
///
/// Returns [`AppError::Request`] if the text is not a date in any of
/// [`DATE_FORMS`].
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

/// What separates one group of three digits from the next.
///
/// A no-break space, so a figure never wraps across two lines, and one of the
/// separators [`Money::parse`] already drops — which is what lets a page send
/// a grouped figure straight back, as the entry form does when it fills itself
/// in from a row.
const DIGIT_GROUP: char = '\u{a0}';

/// An amount, as a number to compute with and as text to show.
#[derive(Debug, Serialize)]
pub struct MoneyView {
    /// Minor units, for sorting and charting.
    minor: i64,
    /// Three letter code.
    currency: String,
    /// The amount as a person reads it: `-1 234 567.89`.
    ///
    /// Grouped here rather than in [`Money`]'s own `Display`, which the CSV
    /// export uses: a spreadsheet reading a column of figures wants digits and
    /// nothing else.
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

/// Put [`DIGIT_GROUP`] between every three digits of the whole part.
///
/// Works on the rendered amount rather than on the number, so there is one
/// place that decides how money is written and this only decides how it is
/// read.
fn group_digits(amount: &str) -> String {
    let (whole, fraction) = amount.split_once('.').unwrap_or((amount, ""));
    let (sign, digits) = whole.split_at(usize::from(whole.starts_with('-')));

    let mut grouped = String::with_capacity(amount.len() + digits.len() / 3 + 1);
    grouped.push_str(sign);
    for (position, digit) in digits.chars().enumerate() {
        // Counted from the left, a separator goes wherever the digits still to
        // come are a multiple of three.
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
        // A separator belongs between groups, never at either end.
        assert_eq!(shown(100_000), "1\u{a0}000.00");
        assert_eq!(shown(99_999), "999.99");
        assert_eq!(shown(0), "0.00");
        assert_eq!(shown(-5), "-0.05");
        // And what is written must read back, since the entry form sends it
        // straight back when it fills itself in from a row.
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
            // Two chosen categories cross as two lines, which is the one a
            // header value may not carry at all.
            category: Some("Кафе\nПродукты".to_owned()),
            ..FilterParams::default()
        };

        assert_eq!(filters.name(), "01-07-2026_31-07-2026_Кафе-Продукты");
        let disposition = disposition(&filters.name());
        assert!(
            HeaderValue::from_str(&disposition).is_ok(),
            "a name must be sendable: {disposition}"
        );
        // The plain form is what a reader that knows only ASCII can use; the
        // encoded one carries the Russian.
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

        // A filter written in nothing but punctuation leaves no name behind,
        // and a file called `bms-.csv` is not an improvement on `bms.csv`.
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
    /// What names this row when the page asks to pin its category.
    fingerprint: String,
    /// Whether its category was set on the row by hand.
    pinned: bool,
    /// Whether a person typed the row rather than a bank exporting it, which
    /// is what decides whether the page may offer to change or remove it.
    manual: bool,
    /// When the operation was performed.
    occurred_at: String,
    /// When it reached the account, when that differs.
    booked_at: Option<String>,
    /// Which bank it came from.
    source: String,
    /// Account name, where the export names one.
    account: Option<String>,
    /// Card, where the export names one.
    card: Option<String>,
    /// What the statement called it.
    description: String,
    /// The bank's own kind of operation.
    operation_type: Option<String>,
    /// The category it counts as, if it has one yet.
    category: Option<String>,
    /// Amount in the account currency.
    amount: MoneyView,
    /// Amount in the currency it was made in, when that differs.
    original: Option<MoneyView>,
    /// Where it happened.
    city: Option<String>,
    /// Merchant category code.
    mcc: Option<u16>,
    /// `income` or `expense`.
    kind: String,
    /// Whether the bank counts it as spending.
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
    /// Category, month or bank, depending on the grouping.
    group: String,
    /// Currency the figures are in.
    currency: String,
    /// Money in.
    income: MoneyView,
    /// Money out, as a positive figure.
    expense: MoneyView,
    /// Income less expenses.
    net: MoneyView,
    /// Transactions behind the group.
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
    /// What the rows are grouped by.
    group_by: String,
    /// The groups, most used first.
    rows: Vec<SummaryRowView>,
    /// One total per currency.
    totals: Vec<SummaryRowView>,
    /// All of them together in one currency, when one has been chosen and
    /// there are rates to do it with.
    approximate: Option<ApproximateView>,
    /// Every row converted into that currency, the currencies of a group
    /// added together. Empty when nothing could be converted.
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
    /// The group, spelled as the exact rows spell it.
    group: String,
    /// Converted income.
    income: MoneyView,
    /// Converted expenses, as a positive magnitude.
    expense: MoneyView,
    /// Income less expenses.
    net: MoneyView,
    /// Transactions behind it, across every currency.
    count: u64,
    /// Currencies of this group no stored rate covered, so the figures above
    /// are short of them.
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
    /// The currency everything was converted into.
    currency: String,
    /// Converted income.
    income: MoneyView,
    /// Converted expenses, as a positive magnitude.
    expense: MoneyView,
    /// Income less expenses.
    net: MoneyView,
    /// The day the rates were read for, `YYYY-MM-DD`.
    on: String,
    /// Whether `on` is the last day of the period being reported.
    exact: bool,
    /// Currencies no stored rate covered, and which are therefore not in the
    /// figures above.
    missing: Vec<String>,
}

impl ApproximateView {
    /// Render an approximation, saying whether its rates are of the right day.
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
    /// The approved spelling.
    name: String,
    /// Transactions resolving to it.
    transactions: u64,
    /// Labels that resolve to it, its own name included.
    labels: usize,
}

/// A bank label nobody has decided about yet.
#[derive(Debug, Serialize)]
pub struct UnreviewedView {
    /// The most common spelling.
    label: String,
    /// Every spelling in use.
    spellings: Vec<String>,
    /// Transactions carrying any of them.
    transactions: u64,
}

/// The state of the vocabulary.
#[derive(Debug, Serialize)]
pub struct VocabularyView {
    /// Approved categories, most used first.
    categories: Vec<CategoryView>,
    /// Labels still waiting for a decision.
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
    /// The description as first seen, or the condition as written.
    description: String,
    /// The category it assigns.
    category: String,
    /// `literal` or `condition`.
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
    /// Banks present in the database, and the ones this build can read.
    sources: Vec<String>,
    /// Currencies present in the database.
    currencies: Vec<String>,
    /// Every label a filter could name: approved categories and the labels
    /// still waiting for review.
    categories: Vec<String>,
    /// Every budget group there is, so a filter and the group form can both
    /// offer them without asking twice.
    groups: Vec<String>,
    /// The groups counted as income rather than spending, as the setting
    /// holds them.
    income_groups: Vec<String>,
    /// The currency the accounts are kept in: what reports are totalled in
    /// and what budgets are compared in, if one has been chosen.
    main_currency: Option<String>,
    /// The site rates would be read from, so the page can name it in the
    /// question it asks before reading them.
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
            let vocabulary =
                ReviewCategories::new(store, store, store, store, &SilentPrompt).report()?;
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
            // Grouping by bank names every source that is stored, which is
            // how one typed by hand on a manual row reaches the filters.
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
    /// `category`, `group`, `month` or `source`.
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
    // Rates are a fact about a day, so the period's last day is the one to
    // convert at. A period with no end is running up to now, and now is
    // today.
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
    /// Currency to keep the accounts in, or `null` to keep them in none.
    main_currency: Option<String>,
    /// Groups money arrives through, one per line; absent leaves the setting
    /// alone, blank clears it.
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
    // Blank and absent both mean "no total", which is what the empty option in
    // the picker sends.
    let chosen = body
        .main_currency
        .as_deref()
        .map(str::trim)
        .filter(|code| !code.is_empty())
        .map(Currency::new)
        .transpose()
        .map_err(|error| AppError::Request(error.to_string()))?;
    // Absent leaves the setting alone; present and blank clears it. A form
    // that only changes the currency must not quietly forget the groups.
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
    /// The group, in its approved spelling.
    group: String,
    /// What was planned, in the currency it was planned in. `null` for a
    /// group that was spent in without a plan.
    planned: Option<MoneyView>,
    /// That figure in the main currency, which is what the bar is drawn
    /// against. `null` when no stored rate covers the two.
    planned_converted: Option<MoneyView>,
    /// What the group cost: spending less income, in the main currency.
    spent: MoneyView,
    /// Whether more was spent than planned.
    over: bool,
    /// Currencies this group was spent in that no rate covered.
    missing: Vec<String>,
}

/// A month, planned against what happened.
#[derive(Debug, Serialize)]
pub struct BudgetView {
    /// The month, `YYYY-MM`.
    month: String,
    /// The currency everything is compared in.
    currency: String,
    /// The groups, planned ones first and most overspent at the top.
    lines: Vec<BudgetLineView>,
    /// Everything planned, in the main currency.
    planned: MoneyView,
    /// Everything the groups cost, in the main currency.
    spent: MoneyView,
    /// What was spent in categories belonging to no group at all.
    ungrouped: MoneyView,
    /// What this month is expected to bring in, in the currency it was
    /// typed in, or `null` if nobody has said.
    income: Option<MoneyView>,
    /// What the income groups actually brought in, in the main currency.
    /// Those groups are not among `lines`.
    received: MoneyView,
    /// The categories the budget page leaves out, as the setting holds them.
    excluded: Vec<String>,
    /// Every group there is, so the form can offer them.
    groups: Vec<String>,
    /// The day of the rates used, `YYYY-MM-DD`, if any were needed.
    on: Option<String>,
    /// Whether the month's last day is the day those rates are from.
    exact: bool,
    /// Whether anything here had to be converted to be compared.
    converted: bool,
}

impl BudgetView {
    /// Render a month, with what the form around it needs.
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

/// A month rendered with everything the page draws around it.
///
/// The groups and the exclusions are read beside the figures rather than from
/// a route of their own: the page needs all three to draw one screen, and
/// three requests to show one month is three chances to show a mismatched
/// one.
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
    // The form offers only groups there is a cost to plan: a group money
    // arrives through is not in the table, so offering it would be offering
    // a plan nothing would ever show.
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
    /// The month, `YYYY-MM`. This one when absent.
    month: Option<String>,
}

impl MonthParams {
    /// The month asked for, or the one we are in.
    ///
    /// # Errors
    ///
    /// Returns [`AppError::Request`] if the month is not a month.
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
    /// The month, `YYYY-MM`.
    month: Option<String>,
    /// The group it is planned for.
    group: String,
    /// How much. Negative for a group a person expects to be paid through.
    /// Blank or absent forgets the plan.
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
    // Owned, because the closure below outlives this body: a blank figure and
    // no figure at all both mean "forget what was planned", which is what the
    // page sends when the box is cleared.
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
    /// The month to copy into, `YYYY-MM`.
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
    /// The group, in its approved spelling.
    group: String,
    /// The categories in it, sorted.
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
    /// The group. Blank or absent takes the category out of its group.
    group: Option<String>,
    /// The category being placed.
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
    /// The group as it is named now.
    from: String,
    /// What to call it. An existing group merges the two.
    to: String,
}

/// What renaming a group did.
#[derive(Debug, Serialize)]
pub struct GroupRenameView {
    /// Memberships rewritten to the new name.
    moved: usize,
    /// Budgets carried over, added together where both months were planned.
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
    /// The month, `YYYY-MM`. This one when absent.
    month: Option<String>,
    /// How much. Blank or absent forgets the expectation.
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
    /// First month of the run, `YYYY-MM`. This one when absent.
    month: Option<String>,
    /// How many months to cover, that one included. Twelve when absent.
    ///
    /// Counted as months *shown*, not as months added: twelve from January
    /// ends in December, not the January after. The chart's own labels say
    /// "12 months", and showing thirteen would make a liar of them.
    months: Option<u32>,
}

/// Longest run the chart will draw, in months.
///
/// Ten years of dots is not a chart anybody reads, and each month is a query.
const MOST_MONTHS: u32 = 60;

/// One month of the profit chart.
#[derive(Debug, Serialize)]
pub struct ProfitPointView {
    /// The month, `YYYY-MM`.
    month: String,
    /// What was expected to come in.
    planned_income: MoneyView,
    /// What the groups that are not income groups were planned to cost.
    planned_spend: MoneyView,
    /// The first less the second.
    planned_profit: MoneyView,
    /// Whether anything was planned for this month at all, so the page can
    /// leave a gap rather than draw a prediction of breaking even.
    planned: bool,
    /// What the income groups brought in.
    actual_income: MoneyView,
    /// What every other group cost.
    actual_spend: MoneyView,
    /// The first less the second.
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
    /// The currency every figure is in.
    currency: String,
    /// The months, in order.
    points: Vec<ProfitPointView>,
    /// Everything expected across the run.
    planned_income: MoneyView,
    /// Everything planned to be spent across it.
    planned_spend: MoneyView,
    /// The first less the second.
    planned_profit: MoneyView,
    /// Everything that actually came in.
    actual_income: MoneyView,
    /// Everything that actually went out.
    actual_spend: MoneyView,
    /// The first less the second.
    actual_profit: MoneyView,
    /// Whether any figure here had to be converted to be compared.
    converted: bool,
    /// The groups counted as income, as the setting holds them.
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
    // The month on show is where the run *starts*, so the chart reads
    // forward from it: a budget is about what is coming, and a plan for next
    // March is worth seeing beside the one for this one.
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
    /// The month to read back afterwards, `YYYY-MM`.
    month: Option<String>,
    /// Categories to leave out, one per line.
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
    /// First day, in any of the forms a filter date takes. Today when absent.
    from: Option<String>,
    /// Last day. Today when absent.
    to: Option<String>,
    /// The currencies to read rates between, one per line, as the chips on
    /// the form hold them. At least two.
    currencies: Option<String>,
}

/// What one reading of the rates brought back.
#[derive(Debug, Serialize)]
pub struct RateLoadView {
    /// The site they were read from.
    site: String,
    /// First day read for, `YYYY-MM-DD`.
    from: String,
    /// Last day read for, `YYYY-MM-DD`.
    to: String,
    /// The currency they are quoted against.
    base: String,
    /// How many days the site had rates for.
    days: usize,
    /// How many rates were stored across those days.
    stored: usize,
    /// How many days in the period the site published nothing for.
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
        .query(|store| {
            Ok(ReviewCategories::new(store, store, store, store, &SilentPrompt).report()?)
        })
        .await?;
    Ok(Json(VocabularyView::from(&report)))
}

/// One description carrying a label, and what it adds up to.
#[derive(Debug, Serialize)]
pub struct DescriptionView {
    /// The description as stored.
    description: String,
    /// Transactions carrying it.
    transactions: u64,
    /// Money in and money out, per currency, kept apart so a pair of
    /// offsetting transfers does not read as nothing.
    totals: Vec<MoneyView>,
}

impl From<&DescriptionUsage> for DescriptionView {
    fn from(usage: &DescriptionUsage) -> Self {
        Self {
            description: usage.description.clone(),
            transactions: usage.transactions,
            totals: usage.totals.iter().copied().map(MoneyView::from).collect(),
        }
    }
}

/// Which label's descriptions are wanted.
#[derive(Debug, Deserialize)]
pub struct LabelParams {
    /// The bank label, as `UnreviewedView::label` gave it.
    label: String,
}

/// The descriptions behind one label, most used first.
///
/// This is the question `bms categories normalize` asks when a label means
/// several things, and the only thing the review walk needs that listing a
/// vocabulary does not already give it: show these, and each answer becomes a
/// rule through `POST /api/rules`.
///
/// # Errors
///
/// Returns [`AppError::Request`] if no label was named, and [`AppError`] if
/// the database cannot be read.
pub async fn descriptions(
    State(state): State<AppState>,
    Query(params): Query<LabelParams>,
) -> Result<Json<Vec<DescriptionView>>, AppError> {
    let label = filled(Some(&params.label))
        .ok_or_else(|| AppError::Request("no label was named".to_owned()))?;
    let usage = state
        .query(move |store| {
            Ok(
                ReviewCategories::new(store, store, store, store, &SilentPrompt)
                    .descriptions(&label)?,
            )
        })
        .await?;
    Ok(Json(usage.iter().map(DescriptionView::from).collect()))
}

/// A rename asked for by the page.
#[derive(Debug, Deserialize)]
pub struct RenameBody {
    /// Approved category to rename, or bank label to map.
    from: String,
    /// The name it should have.
    to: String,
}

/// What a rename did.
///
/// The parts are given as well as the sentence: a page that speaks another
/// language has to be able to write its own.
#[derive(Debug, Serialize)]
pub struct RenamingView {
    /// `category` when a category was renamed or merged, `label` when a bank
    /// label was pointed at one.
    kind: &'static str,
    /// What was named.
    from: String,
    /// What it is called now.
    to: String,
    /// Whether the target already existed, making this a merge.
    merged: bool,
    /// Labels resolving to the target afterwards.
    labels: usize,
    /// Rules that followed the rename.
    rules: usize,
    /// Stored transactions whose category changed.
    updated: usize,
    /// One sentence saying what happened, for a reader of the API.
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
            let renaming = ReviewCategories::new(store, store, store, store, &SilentPrompt)
                .rename(&body.from, &body.to)?;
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
    /// Approved category, or one bank label.
    name: String,
}

/// What a removal forgot.
#[derive(Debug, Serialize)]
pub struct RemovalView {
    /// `category`, `alias` or `unknown`.
    kind: &'static str,
    /// What was named.
    name: String,
    /// The category a forgotten label used to resolve to.
    target: Option<String>,
    /// Labels that stop resolving.
    labels: usize,
    /// Transactions whose label needs reviewing again.
    transactions: u64,
    /// Rules that still name what was removed.
    rules: Vec<RuleView>,
    /// One sentence saying what happened, for a reader of the API.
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
            let removal = ReviewCategories::new(store, store, store, store, &SilentPrompt)
                .remove(&body.name)?;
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
    /// Description to match, or the condition when `condition` is set.
    description: String,
    /// Category to assign.
    category: String,
    /// Whether the text is a condition rather than one description.
    #[serde(default)]
    condition: bool,
}

/// What writing a rule did.
#[derive(Debug, Serialize)]
pub struct RuleChangeView {
    /// The rule as stored.
    rule: RuleView,
    /// Stored transactions it re-categorised.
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

/// How many rows a preview lists. The counts cover every match regardless.
const PREVIEW_ROWS: usize = 100;

/// One row a rule would match, with what the rule would make of it.
#[derive(Debug, Serialize)]
pub struct RuleMatchView {
    /// The row as it stands.
    transaction: TransactionView,
    /// Whether saving the rule would actually change its category.
    would_move: bool,
}

/// What saving a rule would do, asked before deciding to.
#[derive(Debug, Serialize)]
pub struct RulePreviewView {
    /// The rule as it would be stored.
    rule: RuleView,
    /// The first matching rows, newest first.
    rows: Vec<RuleMatchView>,
    /// How many rows the rule's sentence is true of.
    matched: usize,
    /// How many of those saving it would move.
    moving: usize,
    /// Whether `rows` is short of `matched` because of the row limit.
    truncated: bool,
    /// Whether this was tried as a description, found nothing, and reads as
    /// a condition — so the page can point at the box that says so.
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
    /// Description, or condition when `condition` is set.
    description: String,
    /// Whether the condition spelled this way is the one to forget.
    #[serde(default)]
    condition: bool,
}

/// Whether a rule was there to forget.
#[derive(Debug, Serialize)]
pub struct RemovedView {
    /// `true` when a rule was removed.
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
    /// The row, as `TransactionView::fingerprint` gave it.
    fingerprint: String,
    /// The category it should carry, or nothing to let the rules decide it
    /// again.
    category: Option<String>,
}

/// What pinning one row did.
#[derive(Debug, Serialize)]
pub struct PinView {
    /// Whether the row is pinned now.
    pinned: bool,
    /// The approved category it carries, when it is pinned.
    category: Option<String>,
    /// Whether a transaction with that fingerprint was stored at all.
    found: bool,
}

/// Set the category of one transaction by hand, or release it to the rules.
///
/// This is the only place a category belongs to a row rather than to a
/// merchant. It exists for the transfer that means something different from
/// every other transfer with the same wording.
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
            let pin = PinCategory::new(store, store);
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
                        category: None,
                        found: released,
                    })
                }
            }
        })
        .await?;
    Ok(Json(view))
}

/// How a rule the page just described matches.
const fn matching(condition: bool) -> Matching {
    if condition {
        Matching::Condition
    } else {
        Matching::Literal
    }
}

/// Byte order mark, so a spreadsheet opens Cyrillic as UTF-8 rather than
/// guessing a single byte encoding.
const BOM: &str = "\u{feff}";

/// Separator the export is written with.
///
/// A semicolon, because that is what the banks themselves export and what a
/// spreadsheet in a comma-decimal locale expects; a comma would put the whole
/// row in one column there.
const DELIMITER: u8 = b';';

/// Columns of the export, in order.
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

    // Every character of this is one a header value may hold, which is the
    // whole job of `disposition`; the question is asked anyway, because a
    // header that cannot be built is not worth a panic in a handler.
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

/// Render transactions as CSV.
///
/// # Errors
///
/// Returns [`AppError::Export`] if the writer fails, which for a `Vec` means
/// the rows held something that is not text.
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

/// Report a failure to write the export.
fn export_failed(error: impl std::fmt::Display) -> AppError {
    AppError::Export(error.to_string())
}

/// What one uploaded statement did.
#[derive(Debug, Serialize)]
pub struct FileReportView {
    /// The name the browser gave the file.
    name: String,
    /// Transactions the parser produced, when it could read the file.
    parsed: Option<usize>,
    /// Records it recognised but could not use, with the reason.
    skipped: Vec<String>,
    /// Why the whole file failed, when it did.
    error: Option<String>,
}

/// What an import did.
#[derive(Debug, Serialize)]
pub struct ImportView {
    /// One entry per uploaded file.
    files: Vec<FileReportView>,
    /// Transactions newly written.
    inserted: usize,
    /// Transactions already stored, recognised by their fingerprint.
    duplicates: usize,
    /// Transactions a rule categorised on the way in.
    assigned: usize,
    /// Descriptions no rule covers, which the page cannot ask about.
    unresolved: Vec<String>,
    /// Bank labels nobody has reviewed yet.
    unreviewed: Vec<String>,
    /// One sentence saying how it went.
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
            let categorize = CategorizeTransactions::new(store, store, store, &SilentPrompt);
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
    /// The file that was written.
    path: String,
    /// Its name on its own, which is what the page shows.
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
    /// Date it happened, in any form a period bound may be written.
    date: String,
    /// Where it came from: a bank, a wallet, a cash box.
    source: String,
    /// What it was.
    description: String,
    /// The category it counts as, if one was named.
    category: Option<String>,
    /// `income` or `expense`.
    kind: String,
    /// How much, as a positive figure.
    amount: String,
    /// Currency of that figure.
    currency: String,
}

impl EntryBody {
    /// The entry this body describes.
    ///
    /// # Errors
    ///
    /// Returns [`AppError::Request`] if the date is not a date or the
    /// direction is neither income nor expense. Everything else a field can be
    /// wrong about belongs to the use case, which says so in its own words.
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

/// How a failure to write a row by hand reaches the browser.
///
/// A fingerprint the page offered and the database no longer holds is a stale
/// listing rather than a bad request, so it answers 404; everything else is
/// either the typist's doing or the database's.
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
