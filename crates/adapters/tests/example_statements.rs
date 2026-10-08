//! Parser tests against the real export samples in `data_examples/`.

use std::collections::HashSet;
use std::path::PathBuf;

use bms_adapters::{CardCsvParser, FileStatementReader, WalletCsvParser};
use bms_app::{StatementParser, StatementReader};
use bms_domain::{Mcc, Transaction, TransactionKind};
use time::macros::datetime;

/// Path of a sample export shipped with the repository.
fn example(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../data_examples")
        .join(name)
}

/// Read and parse a sample export with `parser`.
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

    // Rows are kept in file order: newest operation first in this export.
    let newest = &statement.transactions[0];
    assert_eq!(newest.occurred_at(), datetime!(2026-09-08 12:50:11));
    assert_eq!(newest.account(), Some("Копилка"));
    assert_eq!(newest.card(), Some("*5678"));
    assert_eq!(newest.amount().to_string(), "40000.00 RUB");
    assert_eq!(newest.description(), "Между своими счетами");
    assert_eq!(newest.category(), Some("Переводы"));
    // A transfer between the owner's own accounts: real money movement, but
    // not spending, and the export says so.
    assert!(!newest.include_in_analytics());

    let salary = &statement.transactions[2];
    assert_eq!(salary.amount().to_string(), "35000.00 RUB");
    assert_eq!(salary.kind(), TransactionKind::Income);
    // The quoted company name survives CSV escaping intact.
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

    // Row 6 is a transfer whose payment message names the real category.
    let transfer = &statement.transactions[5];
    assert_eq!(transfer.description(), "Ольга П. (Кафе)");
    assert_eq!(transfer.category(), Some("Кафе"));

    // Every row is in the account currency, so no original amount is kept.
    assert!(
        statement
            .transactions
            .iter()
            .all(|row| row.original_amount().is_none())
    );
}

#[test]
fn demo_sample_yields_every_row() {
    let statement = parse("card_initial.csv", &CardCsvParser::new());

    // A quarter of statement, every row of it. The scrambled PDF text this
    // used to be read from cost eight records to page breaks; a table costs
    // none, which is the whole reason the conversion moved out of here.
    assert_eq!(statement.transactions.len(), 150);
    assert!(statement.skipped.is_empty(), "{:?}", statement.skipped);

    // Records are kept in file order: oldest first in this export.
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
    // The export carries no category: the column headed `МСС категория` holds
    // a merchant code, and the bank's operation type is kept as a hint for the
    // learned map to answer later.
    assert_eq!(incoming.operation_type(), Some("Зачисление на счет"));
    assert_eq!(incoming.category(), None);
    assert_eq!(incoming.city(), Some("REGION NORTH"));
    assert_eq!(incoming.mcc().map(Mcc::get), Some(6012));

    // The Vietnamese payments were made in dong and settled in euro; both
    // amounts are kept, and both carry the statement's minus.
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

    // A row the bank had not settled when the statement was taken: no booking
    // date, and a city it writes the other way round from the rest.
    let pending = find(&statement, "Uber* A- 9QUTA8VWXDXGAV");
    assert_eq!(pending.booked_at(), None);
    assert_eq!(pending.amount().to_string(), "-0.67 EUR");
    assert_eq!(pending.city(), Some("SOME CITY, VNM"));

    // Two records differing only in their timestamps keep distinct
    // fingerprints, so a re-import stores neither of them twice.
    let fingerprints: HashSet<String> = statement
        .transactions
        .iter()
        .map(|row| row.fingerprint().to_hex())
        .collect();
    assert_eq!(fingerprints.len(), statement.transactions.len());
}

#[test]
fn a_later_demo_statement_settles_what_the_earlier_one_left_pending() {
    let first = parse("card_initial.csv", &CardCsvParser::new());
    let later = parse("card_followup.csv", &CardCsvParser::new());

    assert_eq!(later.transactions.len(), 135);
    assert!(later.skipped.is_empty(), "{:?}", later.skipped);

    // The two statements overlap by a month, and the overlap includes rows the
    // first reported as pending and the second reports as settled — with a
    // booking date, a different running balance and the city written the other
    // way round. None of that is in the fingerprint, so importing both stores
    // each payment once.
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

    // One of them in particular: the payment made at 17:48 on the 9th, which
    // the first statement caught before the bank had settled it.
    let pending = first
        .transactions
        .iter()
        .find(|row| row.occurred_at() == datetime!(2026-09-09 17:48:21))
        .expect("the first statement ends mid-week, with rows still pending");
    let settled = later
        .transactions
        .iter()
        .find(|row| row.fingerprint() == pending.fingerprint())
        .expect("the settled row is the same payment");
    assert_eq!(pending.booked_at(), None);
    assert!(settled.booked_at().is_some());
    assert_ne!(pending.city(), settled.city(), "even the city is rewritten");
}

/// The first transaction with this description, for a spot check.
fn find<'a>(statement: &'a bms_app::ParsedStatement, description: &str) -> &'a Transaction {
    statement
        .transactions
        .iter()
        .find(|row| row.description() == description)
        .unwrap_or_else(|| panic!("the sample has no {description}"))
}
