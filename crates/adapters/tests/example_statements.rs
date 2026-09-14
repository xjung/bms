//! Parser tests against the real export samples in `data_examples/`.

use std::collections::HashSet;
use std::path::PathBuf;

use bms_adapters::{CardTextParser, FileStatementReader, WalletCsvParser};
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
fn demo_sample_survives_the_page_breaks() {
    let statement = parse("BankA-Bank.txt", &CardTextParser::new());

    // A quarter of statement over eight pages. Every record the page breaks
    // did not scatter beyond recovery is read; the rest are reported, never
    // guessed at.
    assert_eq!(statement.transactions.len(), 142);
    assert_eq!(statement.skipped.len(), 8);
    assert_eq!(
        statement
            .skipped
            .iter()
            .filter(|record| record.reason.contains("still processing"))
            .count(),
        3,
        "operations the bank has not settled carry no account amount"
    );

    // Records are kept in file order: oldest first in this export.
    let capitalisation = &statement.transactions[0];
    assert_eq!(capitalisation.occurred_at(), datetime!(2026-06-30 9:21:45));
    assert_eq!(capitalisation.description(), "Капитализация по вкладу");
    assert_eq!(capitalisation.amount().to_string(), "0.00 EUR");
    assert_eq!(capitalisation.city(), None);
    assert_eq!(capitalisation.mcc(), None);

    let incoming = &statement.transactions[1];
    assert_eq!(incoming.occurred_at(), datetime!(2026-07-18 9:52:26));
    assert_eq!(incoming.booked_at(), Some(datetime!(2026-07-20 17:18:31)));
    assert_eq!(incoming.amount().to_string(), "50.00 EUR");
    assert_eq!(incoming.kind(), TransactionKind::Income);
    assert_eq!(incoming.description(), "BANK P2P TRANSFER");
    // BankA exports have no category column: the bank's operation type is kept
    // as a hint and the category is assigned later, from the learned map.
    assert_eq!(incoming.operation_type(), Some("Зачисление на счет"));
    assert_eq!(incoming.category(), None);
    assert_eq!(incoming.city(), Some("REGION NORTH"));
    assert_eq!(incoming.mcc().map(Mcc::get), Some(6012));

    // The Vietnamese payments were made in dong and settled in euro; both
    // amounts are kept, and both carry the sign the statement printed once.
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

    // The first record of the second page: its leading cells were printed
    // before the reprinted column titles, and its two amounts shared a line.
    let after_break = find(&statement, "Uber* HELP-7734");
    assert_eq!(after_break.occurred_at(), datetime!(2026-08-16 0:05:07));
    assert_eq!(
        after_break.booked_at(),
        Some(datetime!(2026-08-18 14:09:11))
    );
    assert_eq!(after_break.amount().to_string(), "-2.66 EUR");
    assert_eq!(
        after_break.original_amount().map(|money| money.to_string()),
        Some("-80080.00 VND".to_owned())
    );

    // A record whose account amount was left at the foot of its page: the
    // running balance is what says which stray amount is its.
    let displaced = find(&statement, "NIKE AEM THANH KHE DNA");
    assert_eq!(displaced.amount().to_string(), "-47.53 EUR");
    assert_eq!(
        displaced.original_amount().map(|money| money.to_string()),
        Some("-1435934.00 VND".to_owned())
    );

    // Two records differing only in their timestamps keep distinct
    // fingerprints, so a re-import stores neither of them twice.
    let fingerprints: HashSet<String> = statement
        .transactions
        .iter()
        .map(|row| row.fingerprint().to_hex())
        .collect();
    assert_eq!(fingerprints.len(), statement.transactions.len());
}

/// The first transaction with this description, for a spot check.
fn find<'a>(statement: &'a bms_app::ParsedStatement, description: &str) -> &'a Transaction {
    statement
        .transactions
        .iter()
        .find(|row| row.description() == description)
        .unwrap_or_else(|| panic!("the sample has no {description}"))
}
