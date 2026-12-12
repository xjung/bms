//! The universal parser against the real sample exports: each bank's own
//! columns, mapped by hand the way the matching table would map them.

use std::collections::HashMap;
use std::path::PathBuf;

use bms_adapters::{FileStatementReader, UniversalCsvParser};
use bms_app::{Binding, Field, ImportPlan, StatementParser, StatementReader};
use bms_domain::{Mcc, Source, TransactionKind};
use time::macros::datetime;

fn example(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../data_examples")
        .join(name)
}

fn column(name: &str) -> Binding {
    Binding::Column(name.to_owned())
}

fn plan(source: Source, bindings: &[(Field, Binding)]) -> ImportPlan {
    ImportPlan::new(Some(source), HashMap::from_iter(bindings.to_vec()))
}

fn sample_plan() -> ImportPlan {
    plan(
        Source::new("sample").expect("a labelled source"),
        &[
            (Field::OccurredAt, column("Дата операции")),
            (Field::Amount, column("Сумма в валюте счёта")),
            (Field::Currency, column("Валюта счёта")),
            (Field::OriginalAmount, column("Сумма операции")),
            (Field::OriginalCurrency, column("Валюта операции")),
            (Field::Status, column("Статус")),
            (Field::Account, column("Имя счёта")),
            (Field::Card, column("Номер карты")),
            (Field::Category, column("Категория по-умолчанию")),
            (Field::Mcc, column("MCC")),
            (Field::Description, column("Описание")),
        ],
    )
}

fn demo_plan() -> ImportPlan {
    plan(
        Source::new("demo").expect("a labelled source"),
        &[
            (Field::OccurredAt, column("Дата и время совершения")),
            (Field::BookedAt, column("Дата и время отображения по счету")),
            (Field::Amount, column("Сумма в валюте счёта")),
            (Field::OriginalAmount, column("Сумма в валюте операции")),
            (Field::Description, column("Описание")),
            (Field::OperationType, column("Тип операции")),
            (Field::City, column("Город")),
            (Field::Mcc, column("МСС категория")),
        ],
    )
}

fn parse(name: &str, plan: &ImportPlan) -> bms_app::ParsedStatement {
    let bytes = FileStatementReader::new()
        .read(&example(name))
        .expect("sample file is readable");
    UniversalCsvParser::new()
        .parse(plan, &bytes)
        .expect("sample file is parseable")
}

#[test]
fn the_sample_sample_maps_onto_the_universal_format() {
    let statement = parse("sample_statement.csv", &sample_plan());

    assert!(
        statement.skipped.is_empty(),
        "unexpected skips: {:?}",
        statement.skipped
    );
    assert_eq!(statement.transactions.len(), 6);

    let newest = &statement.transactions[0];
    assert_eq!(newest.occurred_at(), datetime!(2026-09-08 12:50:11));
    assert_eq!(newest.account(), Some("Копилка"));
    assert_eq!(newest.card(), Some("*5678"));
    assert_eq!(newest.amount().to_string(), "40000.00 RUB");
    assert_eq!(newest.description(), "Между своими счетами");
    assert_eq!(newest.category(), Some("Переводы"));
    assert!(newest.include_in_analytics());

    let salary = &statement.transactions[2];
    assert_eq!(salary.amount().to_string(), "35000.00 RUB");
    assert_eq!(salary.kind(), TransactionKind::Income);
    assert_eq!(
        salary.description(),
        "Пополнение. Зарплата. ООО \"ПРИМЕР СОФТ\""
    );

    let groceries = &statement.transactions[4];
    assert_eq!(groceries.amount().to_string(), "-600.00 RUB");
    assert_eq!(groceries.mcc().map(Mcc::get), Some(5411));
    assert_eq!(groceries.category(), Some("Супермаркеты"));
    assert_eq!(
        groceries.operation_type(),
        None,
        "BankT reports no operation type"
    );

    let transfer = &statement.transactions[5];
    assert_eq!(transfer.description(), "Ольга П.");
    assert_eq!(transfer.category(), Some("Переводы"));

    assert!(
        statement
            .transactions
            .iter()
            .all(|row| row.original_amount().is_none()),
        "every row was in roubles"
    );
}

#[test]
fn the_demo_sample_yields_every_settled_row() {
    let statement = parse("card_initial.csv", &demo_plan());

    assert_eq!(statement.transactions.len(), 140);
    assert_eq!(statement.skipped.len(), 10);
    assert!(
        statement
            .skipped
            .iter()
            .all(|record| record.reason.contains("still processing")),
        "{:?}",
        statement.skipped
    );

    let capitalisation = &statement.transactions[0];
    assert_eq!(capitalisation.occurred_at(), datetime!(2026-06-30 9:21:45));
    assert_eq!(
        capitalisation.description(),
        "-",
        "the bank's `-` is no description; the type carries the name"
    );
    assert_eq!(
        capitalisation.operation_type(),
        Some("Капитализация по вкладу")
    );
    assert_eq!(capitalisation.amount().to_string(), "0.00 EUR");
    assert_eq!(capitalisation.booked_at(), None, "booked as it happened");
    assert_eq!(capitalisation.city(), None);
    assert_eq!(capitalisation.mcc(), None);

    let incoming = &statement.transactions[1];
    assert_eq!(incoming.occurred_at(), datetime!(2026-07-18 9:52:26));
    assert_eq!(incoming.booked_at(), Some(datetime!(2026-07-20 17:18:31)));
    assert_eq!(incoming.amount().to_string(), "50.00 EUR");
    assert_eq!(incoming.kind(), TransactionKind::Income);
    assert_eq!(incoming.description(), "BANK P2P TRANSFER");
    assert_eq!(incoming.operation_type(), Some("Зачисление на счет"));
    assert_eq!(incoming.category(), None);
    assert_eq!(incoming.city(), Some("REGION NORTH"));
    assert_eq!(incoming.mcc().map(Mcc::get), Some(6012));

    let foreign = find(&statement, "MARKETPAY*FRESH");
    assert_eq!(foreign.occurred_at(), datetime!(2026-07-19 10:15:00));
    assert_eq!(foreign.amount().to_string(), "-20.00 EUR");
    assert_eq!(
        foreign.original_amount().map(|money| money.to_string()),
        Some("-600000.00 VND".to_owned())
    );
    assert_eq!(foreign.kind(), TransactionKind::Expense);
    assert_eq!(foreign.city(), Some("SOME CITY"));
    assert_eq!(foreign.mcc().map(Mcc::get), Some(9399));

    let fingerprints: std::collections::HashSet<String> = statement
        .transactions
        .iter()
        .map(|row| row.fingerprint().to_hex())
        .collect();
    assert_eq!(fingerprints.len(), statement.transactions.len());
}

#[test]
fn a_pending_row_arrives_with_the_statement_that_settles_it() {
    let first = parse("card_initial.csv", &demo_plan());
    let later = parse("card_followup.csv", &demo_plan());

    assert_eq!(later.transactions.len(), 131);
    assert_eq!(later.skipped.len(), 4, "this one ends mid-week too");

    let earlier: std::collections::HashSet<String> = first
        .transactions
        .iter()
        .map(|row| row.fingerprint().to_hex())
        .collect();
    let shared = later
        .transactions
        .iter()
        .filter(|row| earlier.contains(&row.fingerprint().to_hex()))
        .count();
    assert!(
        shared > 30,
        "the statements overlap by a month; only {shared} rows matched"
    );

    let settled = later
        .transactions
        .iter()
        .find(|row| row.occurred_at() == datetime!(2026-09-11 9:30:00))
        .expect("the later statement books it");
    assert_eq!(settled.description(), "Uber* TRIP-3355");
    assert_eq!(settled.amount().to_string(), "-15.00 EUR");
    assert!(
        !first
            .transactions
            .iter()
            .any(|row| row.description() == settled.description()),
        "the first statement knew of it only as pending"
    );
}

fn find<'a>(
    statement: &'a bms_app::ParsedStatement,
    description: &str,
) -> &'a bms_domain::Transaction {
    statement
        .transactions
        .iter()
        .find(|row| row.description() == description)
        .unwrap_or_else(|| panic!("the sample has no {description}"))
}
