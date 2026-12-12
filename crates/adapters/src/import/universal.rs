//! The universal CSV parser: one statement format for every bank.
//!
//! A file is matched onto the format by an [`ImportPlan`]: each field names the
//! file column — or the constant — that fills it, and columns are found by
//! folded header text rather than position, so extra columns are ignored and
//! the order does not matter. A file that already spells the universal headers
//! needs no matching at all.
//!
//! Amount cells may carry their currency at the end (`- 15.53 EUR`, the way
//! BankA-Bank prints them); the code fills that amount's currency when the plan
//! does not name one. Rows the bank has not settled yet are skipped rather
//! than recorded twice: because a matched `status` column says so, or because
//! the booked date is still `В обработке`.

use bms_app::{Field, ImportPlan, ParseError, ParsedStatement, SkippedRecord, StatementParser};
use bms_domain::{Currency, Mcc, Money, MoneyError, Source, Transaction, label_key};
use csv::StringRecord;
use thiserror::Error;

use crate::text::{self, DateTimeError};

const NO_DESCRIPTION: &str = "-";

const PENDING: &str = "в обработке";

#[derive(Debug, Error)]
enum RowError {
    #[error("status is `{0}`, not settled")]
    UnsettledStatus(String),
    #[error(
        "the bank is still processing this operation; it will import once settled, with the \
         execution time the bank finally gives it"
    )]
    Pending,
    #[error("operation date is empty")]
    MissingDate,
    #[error("amount is empty")]
    MissingAmount,
    #[error("the row names no source")]
    MissingSource,
    #[error("the {0} has no currency: match its currency column or set a constant")]
    NoCurrency(&'static str),
    #[error(transparent)]
    DateTime(#[from] DateTimeError),
    #[error(transparent)]
    Money(#[from] MoneyError),
}

/// Parser for the universal CSV format, under whatever plan maps the file.
#[derive(Debug, Clone, Copy, Default)]
pub struct UniversalCsvParser;

impl UniversalCsvParser {
    /// A ready to use parser.
    #[must_use]
    pub const fn new() -> Self {
        Self
    }
}

impl StatementParser for UniversalCsvParser {
    fn parse(&self, plan: &ImportPlan, bytes: &[u8]) -> Result<ParsedStatement, ParseError> {
        let text = text::decode(bytes)?;
        let constants = Constants::resolve(plan)?;
        let mut reader = csv::ReaderBuilder::new()
            .delimiter(sniff_delimiter(&text))
            .flexible(true)
            .trim(csv::Trim::All)
            .from_reader(text.as_bytes());

        let headers = reader
            .headers()
            .map_err(|error| ParseError::Malformed(error.to_string()))?
            .clone();
        let columns = Columns::resolve(plan, &headers)?;

        let mut statement = ParsedStatement::default();
        for result in reader.records() {
            match result {
                Ok(record) => match columns.transaction(plan, &constants, &record) {
                    Ok(transaction) => statement.transactions.push(transaction),
                    Err(error) => statement
                        .skipped
                        .push(SkippedRecord::new(join(&record), error.to_string())),
                },
                Err(error) => {
                    statement
                        .skipped
                        .push(SkippedRecord::new("", error.to_string()));
                }
            }
        }

        if statement.transactions.is_empty() && statement.skipped.is_empty() {
            return Err(ParseError::Empty);
        }
        Ok(statement)
    }
}

/// The plan's constants, parsed once because two of them are not text.
#[derive(Debug, Default)]
struct Constants {
    source: Option<Source>,
    currency: Option<Currency>,
    original_currency: Option<Currency>,
}

impl Constants {
    fn resolve(plan: &ImportPlan) -> Result<Self, ParseError> {
        let currency = |field: Field| {
            plan.constant(field)
                .map(str::trim)
                .filter(|code| !code.is_empty())
                .map(|code| {
                    Currency::new(code)
                        .map_err(|_| ParseError::Malformed(format!("`{code}` is not a currency")))
                })
                .transpose()
        };
        Ok(Self {
            source: plan.source().cloned(),
            currency: currency(Field::Currency)?,
            original_currency: currency(Field::OriginalCurrency)?,
        })
    }
}

#[derive(Debug)]
struct Columns {
    occurred_at: usize,
    amount: usize,
    source: Option<usize>,
    booked_at: Option<usize>,
    account: Option<usize>,
    card: Option<usize>,
    description: Option<usize>,
    operation_type: Option<usize>,
    category: Option<usize>,
    currency: Option<usize>,
    original_amount: Option<usize>,
    original_currency: Option<usize>,
    city: Option<usize>,
    mcc: Option<usize>,
    status: Option<usize>,
}

impl Columns {
    fn resolve(plan: &ImportPlan, headers: &StringRecord) -> Result<Self, ParseError> {
        let normalised: Vec<String> = headers.iter().map(label_key).collect();
        let index = |name: &str| {
            normalised
                .iter()
                .position(|header| header == &label_key(name))
        };

        let required = |field: Field| -> Result<usize, ParseError> {
            let name = plan.column(field).ok_or_else(|| {
                ParseError::Malformed(format!("the plan matches no `{}` column", field.as_str()))
            })?;
            index(name).ok_or_else(|| ParseError::MissingColumn(name.to_owned()))
        };
        let optional = |field: Field| plan.column(field).and_then(index);

        Ok(Self {
            occurred_at: required(Field::OccurredAt)?,
            amount: required(Field::Amount)?,
            source: optional(Field::Source),
            booked_at: optional(Field::BookedAt),
            account: optional(Field::Account),
            card: optional(Field::Card),
            description: optional(Field::Description),
            operation_type: optional(Field::OperationType),
            category: optional(Field::Category),
            currency: optional(Field::Currency),
            original_amount: optional(Field::OriginalAmount),
            original_currency: optional(Field::OriginalCurrency),
            city: optional(Field::City),
            mcc: optional(Field::Mcc),
            status: optional(Field::Status),
        })
    }

    fn transaction(
        &self,
        plan: &ImportPlan,
        constants: &Constants,
        record: &StringRecord,
    ) -> Result<Transaction, RowError> {
        if let Some(status) = self.status.and_then(|index| cell(record, index))
            && !is_settled(status)
        {
            return Err(RowError::UnsettledStatus(status.to_owned()));
        }

        let source = match &constants.source {
            Some(source) => source.clone(),
            None => Source::new(
                self.source
                    .and_then(|index| cell(record, index))
                    .ok_or(RowError::MissingSource)?,
            )
            .expect("a non-empty label names a source"),
        };

        let date = cell(record, self.occurred_at).ok_or(RowError::MissingDate)?;
        let occurred_at = text::parse_datetime(date)?;

        let booked = match self.booked_at.and_then(|index| cell(record, index)) {
            None => None,
            Some(cell) if is_pending(cell) => return Err(RowError::Pending),
            Some(cell) => {
                let booked = text::parse_datetime(cell)?;
                (booked != occurred_at).then_some(booked)
            }
        };

        let amount = self.amount(record, constants)?;
        let original = self.original(record, constants)?;
        let negative = amount.is_negative() || original.is_some_and(Money::is_negative);
        let amount = amount.with_negative(negative);
        let original = original
            .map(|original| original.with_negative(negative))
            .filter(|original| original.currency() != amount.currency());

        Ok(Transaction::builder(
            source,
            occurred_at,
            amount,
            self.optional(plan, Field::Description, self.description, record)
                .unwrap_or_else(|| NO_DESCRIPTION.to_owned()),
        )
        .booked_at(booked)
        .original_amount(original)
        .account(self.optional(plan, Field::Account, self.account, record))
        .card(self.optional(plan, Field::Card, self.card, record))
        .operation_type(self.optional(plan, Field::OperationType, self.operation_type, record))
        .category(self.optional(plan, Field::Category, self.category, record))
        .city(self.optional(plan, Field::City, self.city, record))
        .mcc(self.mcc(plan, record))
        .build())
    }

    fn amount(&self, record: &StringRecord, constants: &Constants) -> Result<Money, RowError> {
        let cell = cell(record, self.amount).ok_or(RowError::MissingAmount)?;
        let (figure, embedded) = split_currency(cell);
        let currency = self
            .currency_of(record, self.currency, constants.currency, embedded)
            .ok_or(RowError::NoCurrency("amount"))?;
        Ok(Money::parse(figure, currency)?)
    }

    fn original(
        &self,
        record: &StringRecord,
        constants: &Constants,
    ) -> Result<Option<Money>, RowError> {
        let Some(cell) = self.original_amount.and_then(|index| cell(record, index)) else {
            return Ok(None);
        };
        let (figure, embedded) = split_currency(cell);
        let currency = self
            .currency_of(
                record,
                self.original_currency,
                constants.original_currency,
                embedded,
            )
            .ok_or(RowError::NoCurrency("original amount"))?;
        Ok(Some(Money::parse(figure, currency)?))
    }

    fn currency_of(
        &self,
        record: &StringRecord,
        column: Option<usize>,
        constant: Option<Currency>,
        embedded: Option<Currency>,
    ) -> Option<Currency> {
        if let Some(code) = column.and_then(|index| cell(record, index)) {
            return Currency::new(code).ok().or(constant).or(embedded);
        }
        constant.or(embedded)
    }

    fn optional(
        &self,
        plan: &ImportPlan,
        field: Field,
        index: Option<usize>,
        record: &StringRecord,
    ) -> Option<String> {
        owned(record, index).or_else(|| {
            plan.constant(field)
                .map(str::trim)
                .filter(|value| !value.is_empty())
                .map(str::to_owned)
        })
    }

    fn mcc(&self, plan: &ImportPlan, record: &StringRecord) -> Option<Mcc> {
        let code = owned(record, self.mcc).or_else(|| {
            plan.constant(Field::Mcc)
                .map(str::trim)
                .filter(|code| !code.is_empty())
                .map(str::to_owned)
        })?;
        Mcc::parse(&code).ok()
    }
}

/// What one file's header looks like to a matching table.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ColumnPreview {
    /// The header as spelled in the file.
    pub name: String,
    /// The first few values below the header.
    pub sample: Vec<String>,
}

/// A file opened for matching: its delimiter and its columns with samples.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FilePreview {
    /// The delimiter the file itself appears to use.
    pub delimiter: u8,
    /// The header columns, in file order.
    pub columns: Vec<ColumnPreview>,
}

/// Read a file's header and first rows, without a plan.
///
/// This is what the matching table is built from: the person importing sees
/// the columns their file actually has before deciding what fills what.
///
/// # Errors
///
/// Returns [`ParseError::Decode`] when the bytes hold no text, and
/// [`ParseError::Malformed`] when no header row can be read.
pub fn preview(bytes: &[u8]) -> Result<FilePreview, ParseError> {
    let text = text::decode(bytes)?;
    let delimiter = sniff_delimiter(&text);
    let mut reader = csv::ReaderBuilder::new()
        .delimiter(delimiter)
        .flexible(true)
        .trim(csv::Trim::All)
        .from_reader(text.as_bytes());

    let headers = reader
        .headers()
        .map_err(|error| ParseError::Malformed(error.to_string()))?
        .clone();
    let mut rows = Vec::new();
    for result in reader.records().take(5) {
        match result {
            Ok(record) => rows.push(record),
            Err(error) => {
                return Err(ParseError::Malformed(error.to_string()));
            }
        }
    }

    let columns = headers
        .iter()
        .enumerate()
        .map(|(index, name)| ColumnPreview {
            name: name.trim().to_owned(),
            sample: rows
                .iter()
                .filter_map(|row| row.get(index))
                .map(str::trim)
                .filter(|value| !value.is_empty())
                .map(str::to_owned)
                .collect(),
        })
        .collect();
    Ok(FilePreview { delimiter, columns })
}

/// The delimiter a file itself appears to use, counted outside quotes on its
/// first line. When nothing separates the header there is nothing to separate.
fn sniff_delimiter(text: &str) -> u8 {
    let first_line = text.lines().next().unwrap_or_default();
    let mut semicolons = 0_usize;
    let mut commas = 0_usize;
    let mut tabs = 0_usize;
    let mut quoted = false;
    for byte in first_line.bytes() {
        match byte {
            b'"' => quoted = !quoted,
            b';' if !quoted => semicolons += 1,
            b',' if !quoted => commas += 1,
            b'\t' if !quoted => tabs += 1,
            _ => {}
        }
    }
    [(b';', semicolons), (b',', commas), (b'\t', tabs)]
        .into_iter()
        .filter(|&(_, count)| count > 0)
        .max_by_key(|&(_, count)| count)
        .map_or(b',', |(delimiter, _)| delimiter)
}

/// Split a currency code off the end of an amount cell, e.g. `- 15.53 EUR`.
///
/// Anything that is not three ASCII letters — a digit group separated by a
/// space, say — is not a code, and the cell stays whole.
fn split_currency(cell: &str) -> (&str, Option<Currency>) {
    match cell.rsplit_once(' ') {
        Some((figure, code)) => match Currency::new(code) {
            Ok(currency) => (figure, Some(currency)),
            Err(_) => (cell, None),
        },
        None => (cell, None),
    }
}

fn cell(record: &StringRecord, index: usize) -> Option<&str> {
    record
        .get(index)
        .map(str::trim)
        .filter(|value| !value.is_empty() && *value != "-")
}

fn owned(record: &StringRecord, index: Option<usize>) -> Option<String> {
    index
        .and_then(|index| cell(record, index))
        .map(str::to_owned)
}

fn join(record: &StringRecord) -> String {
    record.iter().collect::<Vec<_>>().join(";")
}

fn is_settled(status: &str) -> bool {
    let folded: String = status
        .to_lowercase()
        .chars()
        .map(|character| match character {
            '\u{43e}' => 'o',
            '\u{43a}' => 'k',
            other => other,
        })
        .collect();
    folded == "ok"
}

fn is_pending(cell: &str) -> bool {
    matches!(label_key(cell).as_str(), PENDING | "pending")
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use bms_app::{Binding, ImportPlan};
    use bms_domain::TransactionKind;
    use time::macros::datetime;

    use super::*;

    const UNIVERSAL: &str = "occurred_at,booked_at,source,account,card,description,\
                              operation_type,category,amount,currency,original_amount,\
                              original_currency,city,mcc";

    fn plan(source: Option<&str>, bindings: &[(Field, Binding)]) -> ImportPlan {
        ImportPlan::new(
            source.map(|label| Source::new(label).expect("test sources are labelled")),
            HashMap::from_iter(bindings.to_vec()),
        )
    }

    fn parse(source: Option<&str>, bindings: &[(Field, Binding)], body: &str) -> ParsedStatement {
        UniversalCsvParser::new()
            .parse(&plan(source, bindings), body.as_bytes())
            .expect("the statement is parseable")
    }

    fn column(name: &str) -> Binding {
        Binding::Column(name.to_owned())
    }

    #[test]
    fn a_file_already_in_the_universal_format_needs_no_matching() {
        let statement = UniversalCsvParser::new()
            .parse(
                &ImportPlan::identity(),
                format!(
                    "{UNIVERSAL}\n\
                     2026-08-11 18:45:00,,sample,Black,*1234,Магазин 21,,Супермаркеты,-600.00,RUB,\
                     ,,-,5411"
                )
                .as_bytes(),
            )
            .expect("the universal format is its own plan");

        let [row] = statement.transactions.as_slice() else {
            panic!("expected exactly one transaction");
        };
        assert_eq!(row.occurred_at(), datetime!(2026-08-11 18:45:00));
        assert_eq!(
            row.source(),
            &Source::new("sample").expect("a labelled source")
        );
        assert_eq!(row.account(), Some("Black"));
        assert_eq!(row.card(), Some("*1234"));
        assert_eq!(row.description(), "Магазин 21");
        assert_eq!(row.category(), Some("Супермаркеты"));
        assert_eq!(row.amount().to_string(), "-600.00 RUB");
        assert_eq!(row.kind(), TransactionKind::Expense);
        assert_eq!(row.mcc().map(Mcc::get), Some(5411));
        assert_eq!(row.city(), None);
        assert_eq!(row.original_amount(), None);
        assert!(statement.skipped.is_empty());
    }

    #[test]
    fn a_row_the_plan_fills_from_constants() {
        let statement = parse(
            Some("demo-bank"),
            &[
                (Field::OccurredAt, column("date")),
                (Field::Amount, column("sum")),
                (Field::Description, column("note")),
                (Field::Currency, Binding::Constant("VND".to_owned())),
                (Field::City, Binding::Constant("SOME CITY".to_owned())),
            ],
            "date,sum,note\n11/09/2026 15:03,100000.00,IVANOV IVAN",
        );

        let [row] = statement.transactions.as_slice() else {
            panic!("expected exactly one transaction");
        };
        assert_eq!(
            row.source(),
            &Source::new("demo-bank").expect("a labelled source")
        );
        assert_eq!(row.amount().to_string(), "100000.00 VND");
        assert_eq!(row.city(), Some("SOME CITY"));
        assert_eq!(row.description(), "IVANOV IVAN");
    }

    #[test]
    fn an_amount_cell_may_carry_its_own_currency() {
        let statement = parse(
            Some("demo"),
            &[
                (Field::OccurredAt, column("executed")),
                (Field::BookedAt, column("booked")),
                (Field::Amount, column("account amount")),
                (Field::OriginalAmount, column("operation amount")),
                (Field::Description, column("note")),
            ],
            "booked,executed,operation amount,account amount,note\n\
             22.07.2026 15:00:00,19.07.2026 10:15:00,- 600000.00 VND,- 20.00 EUR,MARKETPAY*FRESH",
        );

        let [row] = statement.transactions.as_slice() else {
            panic!("expected exactly one transaction");
        };
        assert_eq!(row.amount().to_string(), "-20.00 EUR");
        assert_eq!(
            row.original_amount().map(|money| money.to_string()),
            Some("-600000.00 VND".to_owned())
        );
        assert_eq!(
            row.booked_at(),
            Some(datetime!(2026-07-22 15:00:00)),
            "a booked date that differs is kept"
        );
    }

    #[test]
    fn an_original_amount_without_its_currency_skips_the_row() {
        let statement = parse(
            Some("demo"),
            &[
                (Field::OccurredAt, column("executed")),
                (Field::Amount, column("account amount")),
                (Field::OriginalAmount, column("operation amount")),
            ],
            "executed,operation amount,account amount\n\
             19.07.2026 10:15:00,600000.00,20.00 EUR",
        );

        assert!(statement.transactions.is_empty());
        assert!(statement.skipped[0].reason.contains("original amount"));
    }

    #[test]
    fn an_amount_without_any_currency_skips_the_row() {
        let statement = parse(
            Some("sample"),
            &[
                (Field::OccurredAt, column("date")),
                (Field::Amount, column("sum")),
            ],
            "date,sum\n08.09.2026 12:50:11,40000,00",
        );

        assert!(statement.transactions.is_empty());
        assert!(statement.skipped[0].reason.contains("amount"));
    }

    #[test]
    fn a_currency_column_wins_over_the_code_in_the_cell() {
        let statement = parse(
            Some("demo"),
            &[
                (Field::OccurredAt, column("executed")),
                (Field::Amount, column("account amount")),
                (Field::Currency, column("account currency")),
            ],
            "executed,account amount,account currency\n\
             19.07.2026 10:15:00,50.00 USD,EUR",
        );

        assert_eq!(statement.transactions[0].amount().to_string(), "50.00 EUR");
    }

    #[test]
    fn a_row_neither_settled_nor_pending_yet_is_skipped() {
        let statement = parse(
            Some("sample"),
            &[
                (Field::OccurredAt, column("date")),
                (Field::Amount, column("sum")),
                (Field::Currency, column("cur")),
                (Field::Status, column("status")),
            ],
            "date,sum,cur,status\n\
             08.09.2026 12:50:11,1.00,RUB,Ок\n\
             08.09.2026 12:40:12,2.00,RUB,FAILED\n\
             08.09.2026 12:40:13,3.00,RUB,HOLD",
        );

        assert_eq!(statement.transactions.len(), 1);
        let reasons: Vec<&str> = statement
            .skipped
            .iter()
            .map(|record| record.reason.as_str())
            .collect();
        assert_eq!(
            reasons,
            vec![
                "status is `FAILED`, not settled",
                "status is `HOLD`, not settled"
            ]
        );
    }

    #[test]
    fn a_row_still_being_processed_waits_for_the_statement_that_settles_it() {
        let statement = parse(
            Some("demo"),
            &[
                (Field::OccurredAt, column("executed")),
                (Field::BookedAt, column("booked")),
                (Field::Amount, column("account amount")),
            ],
            "booked,executed,account amount\n\
             В обработке,11.09.2026 12:04:50,- 15.00 EUR",
        );

        assert!(statement.transactions.is_empty());
        assert!(statement.skipped[0].reason.contains("still processing"));
    }

    #[test]
    fn a_row_without_a_source_is_skipped_rather_than_recorded_anonymously() {
        let statement = parse(
            None,
            &[
                (Field::OccurredAt, column("date")),
                (Field::Amount, column("sum")),
                (Field::Currency, Binding::Constant("EUR".to_owned())),
                (Field::Source, column("bank")),
            ],
            "date,sum,bank\n08.09.2026 12:50:11,1.00,",
        );

        assert!(statement.transactions.is_empty());
        assert!(statement.skipped[0].reason.contains("source"));
    }

    #[test]
    fn a_semicolon_file_with_comma_decimals_is_read_by_its_own_delimiter() {
        let statement = parse(
            Some("sample"),
            &[
                (Field::OccurredAt, column("дата")),
                (Field::Amount, column("сумма")),
                (Field::Currency, column("валюта")),
            ],
            "\"дата\";\"сумма\";\"валюта\"\n\"08.09.2026 12:50:11\";\"-600,00\";\"RUB\"",
        );

        assert_eq!(
            statement.transactions[0].amount().to_string(),
            "-600.00 RUB"
        );
    }

    #[test]
    fn a_missing_optional_column_is_simply_absent() {
        let statement = parse(
            Some("sample"),
            &[
                (Field::OccurredAt, column("date")),
                (Field::Amount, column("sum")),
                (Field::Currency, Binding::Constant("RUB".to_owned())),
                (Field::City, column("city")),
            ],
            "date,sum\n08.09.2026 12:50:11,1.00",
        );

        let [row] = statement.transactions.as_slice() else {
            panic!("expected exactly one transaction");
        };
        assert_eq!(row.city(), None);
        assert_eq!(row.description(), "-", "a description nobody gave");
    }

    #[test]
    fn a_missing_mandatory_column_refuses_the_whole_file() {
        let error = UniversalCsvParser::new()
            .parse(
                &plan(
                    Some("sample"),
                    &[
                        (Field::OccurredAt, column("date")),
                        (Field::Amount, column("sum")),
                        (Field::Currency, Binding::Constant("RUB".to_owned())),
                    ],
                ),
                b"date,cur\n08.09.2026 12:50:11,RUB",
            )
            .expect_err("the amount column is mandatory");

        assert!(matches!(error, ParseError::MissingColumn(column) if column == "sum"));
    }

    #[test]
    fn a_constant_that_is_not_a_currency_refuses_the_whole_file() {
        let error = UniversalCsvParser::new()
            .parse(
                &plan(
                    Some("sample"),
                    &[
                        (Field::OccurredAt, column("date")),
                        (Field::Amount, column("sum")),
                        (Field::Currency, Binding::Constant("roubles".to_owned())),
                    ],
                ),
                b"date,sum\n08.09.2026 12:50:11,1.00",
            )
            .expect_err("the constant is not a currency");

        assert!(error.to_string().contains("roubles"));
    }

    #[test]
    fn an_invalid_mcc_is_ignored_rather_than_dropping_the_row() {
        let statement = parse(
            Some("sample"),
            &[
                (Field::OccurredAt, column("date")),
                (Field::Amount, column("sum")),
                (Field::Currency, Binding::Constant("RUB".to_owned())),
                (Field::Mcc, column("mcc")),
            ],
            "date,sum,mcc\n08.09.2026 12:50:11,1.00,кафе",
        );

        assert_eq!(statement.transactions[0].mcc(), None);
        assert!(statement.skipped.is_empty());
    }

    #[test]
    fn windows_1251_files_are_decoded() {
        let csv = "\"Дата\";\"Сумма\";\"Валюта\"\n\"08.09.2026 12:50:11\";\"1,00\";\"RUB\"";
        let (encoded, _, had_errors) = encoding_rs::WINDOWS_1251.encode(csv);
        assert!(!had_errors, "the fixture must be representable");

        let statement = UniversalCsvParser::new()
            .parse(
                &plan(
                    Some("sample"),
                    &[
                        (Field::OccurredAt, column("дата")),
                        (Field::Amount, column("сумма")),
                        (Field::Currency, column("валюта")),
                    ],
                ),
                &encoded,
            )
            .expect("cp1251 statement is parseable");
        assert_eq!(statement.transactions.len(), 1);
        assert_eq!(statement.transactions[0].amount().to_string(), "1.00 RUB");
    }

    #[test]
    fn the_delimiter_is_sniffed_outside_quotes() {
        let text = "\"a,b\";c;d\n\"1,2\";3;4";
        assert_eq!(sniff_delimiter(text), b';');
        assert_eq!(sniff_delimiter("a,b,c\n1,2,3"), b',');
        assert_eq!(sniff_delimiter("a\tb\n1\t2"), b'\t');
        assert_eq!(sniff_delimiter("no delimiter"), b',');
    }

    #[test]
    fn preview_shows_the_header_and_the_first_rows() {
        let file = preview(b"date;sum\n08.09.2026;1,00\n07.09.2026;2,00").expect("readable");

        assert_eq!(file.delimiter, b';');
        assert_eq!(
            file.columns,
            vec![
                ColumnPreview {
                    name: "date".to_owned(),
                    sample: vec!["08.09.2026".to_owned(), "07.09.2026".to_owned()],
                },
                ColumnPreview {
                    name: "sum".to_owned(),
                    sample: vec!["1,00".to_owned(), "2,00".to_owned()],
                },
            ]
        );
    }
}
