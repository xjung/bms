use std::collections::HashSet;
use std::path::PathBuf;

use bms_adapters::{
    WorkbookXlsxParser, CardCsvParser, FileStatementReader, SheetXlsxParser, WalletCsvParser,
};
use bms_app::{StatementParser, StatementReader};
use bms_domain::{Mcc, Transaction, TransactionKind};
use time::macros::datetime;

fn example(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../data_examples")
        .join(name)
}

fn parse(name: &str, parser: &dyn StatementParser) -> bms_app::ParsedStatement {
    let bytes = FileStatementReader::new()
        .read(&example(name))
        .expect("sample file is readable");
    parser.parse(&bytes).expect("sample file is parseable")
}

#[test]
fn sample_sample_yields_every_row() {
    let statement = parse("sample_statement.csv", &WalletCsvParser::new());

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
    assert!(!newest.include_in_analytics());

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
    assert_eq!(transfer.description(), "Ольга П. (Кафе)");
    assert_eq!(transfer.category(), Some("Кафе"));

    assert!(
        statement
            .transactions
            .iter()
            .all(|row| row.original_amount().is_none())
    );
}

#[test]
fn demo_sample_yields_every_settled_row() {
    let statement = parse("card_initial.csv", &CardCsvParser::new());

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
    assert_eq!(capitalisation.description(), "Капитализация по вкладу");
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

    assert!(
        statement
            .transactions
            .iter()
            .filter(|row| row.occurred_at() > datetime!(2026-09-08 0:00:00))
            .all(|row| row.booked_at().is_some() || row.description() == "Капитализация по вкладу")
    );

    let fingerprints: HashSet<String> = statement
        .transactions
        .iter()
        .map(|row| row.fingerprint().to_hex())
        .collect();
    assert_eq!(fingerprints.len(), statement.transactions.len());
}

#[test]
fn a_pending_row_arrives_with_the_statement_that_settles_it() {
    let first = parse("card_initial.csv", &CardCsvParser::new());
    let later = parse("card_followup.csv", &CardCsvParser::new());

    assert_eq!(later.transactions.len(), 131);
    assert_eq!(later.skipped.len(), 4, "this one ends mid-week too");

    let earlier: HashSet<String> = first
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

#[test]
fn bank-s_workbooks_take_their_sign_from_the_operation_type() {
    let income = parse("workbook.xlsx", &SheetXlsxParser::new());
    let outcome = parse("workbook2.xlsx", &SheetXlsxParser::new());

    assert!(income.skipped.is_empty(), "{:?}", income.skipped);
    assert!(outcome.skipped.is_empty(), "{:?}", outcome.skipped);
    assert_eq!(income.transactions.len(), 11);
    assert_eq!(outcome.transactions.len(), 10);

    assert!(
        income
            .transactions
            .iter()
            .all(|row| row.kind() == TransactionKind::Income)
    );
    assert!(
        outcome
            .transactions
            .iter()
            .all(|row| row.kind() == TransactionKind::Expense)
    );

    let first = &income.transactions[0];
    assert_eq!(first.occurred_at(), datetime!(2026-03-30 13:39:00));
    assert_eq!(first.amount().to_string(), "3000.00 RUB");
    assert_eq!(first.description(), "Светлана Михайловна К.");
    assert_eq!(first.category(), Some("Переводы от людей"));
    assert_eq!(first.card(), Some("**** 1620"));
    assert_eq!(first.original_amount(), None, "roubles twice is once");

    let may = &income.transactions[1];
    assert_eq!(may.occurred_at(), datetime!(2026-05-04 13:00:00));
    let september = outcome
        .transactions
        .iter()
        .find(|row| row.occurred_at() == datetime!(2026-09-13 11:38:00))
        .expect("the workbook has a September payment");
    assert_eq!(september.amount().to_string(), "-40250.00 RUB");

    assert_eq!(first.source(), &bms_domain::Source::bank-s());
    assert_eq!(september.source(), &bms_domain::Source::bank-s());
}

#[test]
fn the_demo-bank_statement_yields_every_numbered_row() {
    let statement = parse("workbook_unencrypted.xlsx", &WorkbookXlsxParser::new());

    assert!(statement.skipped.is_empty(), "{:?}", statement.skipped);
    assert_eq!(statement.transactions.len(), 52);

    let (debit, credit): (i64, i64) = statement
        .transactions
        .iter()
        .map(|row| row.amount().minor_units())
        .fold((0, 0), |(out, into), minor| {
            if minor < 0 {
                (out - minor, into)
            } else {
                (out, into + minor)
            }
        });
    assert_eq!(debit, 69_714_918 * 100, "the sheet's own Total Amount");
    assert_eq!(credit, 84_479_721 * 100);

    assert!(
        statement
            .transactions
            .iter()
            .all(|row| row.amount().currency().as_str() == "VND")
    );
    assert!(
        statement
            .transactions
            .iter()
            .all(|row| row.source() == &bms_domain::Source::demo-bank())
    );
    assert!(
        statement
            .transactions
            .iter()
            .all(|row| row.category().is_none())
    );

    let first = &statement.transactions[0];
    assert_eq!(first.occurred_at(), datetime!(2026-08-21 15:33:23));
    assert_eq!(first.booked_at(), Some(datetime!(2026-08-21 0:00:00)));
    assert_eq!(first.amount().to_string(), "100000.00 VND");
    assert_eq!(first.description(), "IVANOV IVAN");
    assert_eq!(first.operation_type(), Some("DD"));

    assert_eq!(
        statement
            .transactions
            .iter()
            .filter(|row| row.description() == "DOE KIM")
            .count(),
        5
    );

    let card = find(
        &statement,
        "Retail-000001******6076-510002-2026-08-30 22:24:37-ANTHROPIC* CLAUDE SUB",
    );
    assert_eq!(card.amount().to_string(), "-500000.00 VND");
    assert_eq!(card.kind(), TransactionKind::Expense);

    assert!(
        !statement
            .transactions
            .iter()
            .any(|row| row.description().contains("balance")
                || row.description().contains("Cộng phát sinh"))
    );
}

#[test]
fn a_demo-bank_statement_still_under_its_password_says_so() {
    let bytes = FileStatementReader::new()
        .read(&example("workbook_encrypted.xlsx"))
        .expect("sample file is readable");

    let error = WorkbookXlsxParser::new()
        .parse(&bytes)
        .expect_err("the bank ships these encrypted");

    assert!(error.to_string().contains("password protected"), "{error}");
}

fn find<'a>(statement: &'a bms_app::ParsedStatement, description: &str) -> &'a Transaction {
    statement
        .transactions
        .iter()
        .find(|row| row.description() == description)
        .unwrap_or_else(|| panic!("the sample has no {description}"))
}
