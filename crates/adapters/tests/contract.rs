//! The transaction port's contract, run against both implementations: the
//! in-memory fake the use case tests use, and SQLite itself. The two answering
//! differently is the bug this file exists to catch.

use bms_adapters::SqliteStore;
use bms_app::testing::{FakeTransactionRepository, dated_transaction, transaction};
use bms_app::{RepositoryError, TransactionQuery, TransactionRepository};
use bms_domain::{CategoryRule, Matching};
use time::macros::datetime;

fn sqlite() -> SqliteStore {
    SqliteStore::in_memory().expect("in-memory database opens")
}

fn fake() -> FakeTransactionRepository {
    FakeTransactionRepository::new()
}

fn condition(sentence: &str, category: &str) -> CategoryRule {
    CategoryRule::matching(sentence, category, Matching::Condition).expect("the sentence reads")
}

fn save_all<S: TransactionRepository>(store: &S, rows: &[bms_domain::Transaction]) {
    let outcome = store.save_all(rows).expect("the batch is storable");
    assert_eq!(outcome.inserted, rows.len());
}

fn save_all_counts_new_rows_and_duplicates_against<S: TransactionRepository>(store: &S) {
    let rows = vec![transaction("Ольга П.", None), transaction("Магазин 21", None)];

    save_all(store, &rows);
    let again = store.save_all(&rows).expect("the batch is storable");

    assert_eq!(again.inserted, 0);
    assert_eq!(again.duplicates, rows.len());
}

fn a_rule_moves_every_row_but_a_pinned_one<S: TransactionRepository>(store: &S) {
    let pinned = dated_transaction(datetime!(2026-07-19 10:15:00), "Ольга П.", None);
    let free = dated_transaction(datetime!(2026-07-20 11:20:00), "Ольга П.", None);
    save_all(store, &[pinned.clone(), free.clone()]);
    assert!(
        store
            .pin_category(pinned.fingerprint(), "Услуги")
            .expect("pinnable")
    );

    let updated = store
        .recategorize(
            &CategoryRule::new("Ольга П.", "Долг").expect("a valid rule"),
            &[],
        )
        .expect("updatable");

    assert_eq!(updated, 1);
    let stored = store.list(&TransactionQuery::default()).expect("readable");
    let by_fingerprint = |f: &_| {
        stored
            .iter()
            .find(|row| row.fingerprint() == f)
            .expect("the row is stored")
    };
    assert_eq!(
        by_fingerprint(pinned.fingerprint()).category(),
        Some("Услуги")
    );
    assert_eq!(by_fingerprint(free.fingerprint()).category(), Some("Долг"));
}

fn a_stricter_condition_keeps_the_rows_it_covers<S: TransactionRepository>(store: &S) {
    let fare = dated_transaction(datetime!(2026-07-19 10:15:00), "Uber* TRI", None);
    save_all(store, std::slice::from_ref(&fare));

    let fallback = condition("description like \"Uber\\*.*\"", "Такси");
    let tip = condition("amount > 15 and description like \"Uber\\*.*\"", "Крупное");
    let map = bms_domain::RuleMap::new(vec![fallback.clone(), tip.clone()]);

    let moved = store
        .recategorize(&tip, &map.outranking(&tip))
        .expect("updatable");
    assert_eq!(moved, 1);
    let kept = store
        .recategorize(&fallback, &map.outranking(&fallback))
        .expect("updatable");

    assert_eq!(kept, 0, "the stricter rule decided the row first");
    assert_eq!(
        store.list(&TransactionQuery::default()).expect("readable")[0].category(),
        Some("Крупное")
    );
}

fn matching_counts_matched_apart_from_moving<S: TransactionRepository>(store: &S) {
    let already = dated_transaction(datetime!(2026-07-18 10:15:00), "Uber* AA", Some("Такси"));
    let pinned = dated_transaction(datetime!(2026-07-19 10:15:00), "Uber* AB", None);
    let fresh = dated_transaction(datetime!(2026-07-20 10:16:00), "Uber* AC", None);
    save_all(store, &[already.clone(), pinned.clone(), fresh.clone()]);
    assert!(
        store
            .pin_category(pinned.fingerprint(), "Услуги")
            .expect("pinnable")
    );

    let rule = condition("description like \"Uber\\*.*\"", "Такси");
    let matches = store.matching(&rule, &[], 10).expect("readable");

    assert_eq!(matches.matched, 3);
    assert_eq!(matches.moving, 1);
    assert!(
        matches
            .rows
            .iter()
            .find(|row| row.transaction.fingerprint() == fresh.fingerprint())
            .expect("the fresh row is returned")
            .would_move
    );
}

fn release_and_set_category_answer_to_the_pin<S: TransactionRepository>(store: &S) {
    let row = transaction("Ольга П.", None);
    save_all(store, std::slice::from_ref(&row));
    let fingerprint = row.fingerprint();
    assert!(store.pin_category(fingerprint, "Услуги").expect("pinnable"));

    assert!(
        !store.set_category(fingerprint, "Долг").expect("writable"),
        "a pinned row is not the rules' to write"
    );
    assert!(store.release_category(fingerprint).expect("releasable"));
    assert!(
        !store.release_category(fingerprint).expect("releasable"),
        "releasing twice releases nothing"
    );
    assert!(store.set_category(fingerprint, "Долг").expect("writable"));
    assert_eq!(
        store.list(&TransactionQuery::default()).expect("readable")[0].category(),
        Some("Долг")
    );
}

fn replace_takes_a_new_identity_and_refuses_a_taken_one<S: TransactionRepository>(store: &S) {
    let first = dated_transaction(datetime!(2026-07-19 10:15:00), "Ольга П.", None);
    let second = dated_transaction(datetime!(2026-07-20 11:20:00), "Ольга П.", None);
    save_all(store, &[first.clone(), second.clone()]);

    let corrected = dated_transaction(datetime!(2026-07-19 10:15:00), "Ольга П.", Some("Долг"));
    assert!(
        store
            .replace(first.fingerprint(), &corrected)
            .expect("replaceable")
    );

    let refused = store.replace(second.fingerprint(), &corrected);
    assert!(
        matches!(refused, Err(RepositoryError::Backend(_))),
        "the corrected identity is already taken"
    );
    assert_eq!(
        store
            .list(&TransactionQuery::default())
            .expect("readable")
            .len(),
        2
    );
}

#[test]
fn save_all_counts_new_rows_and_duplicates_against_sqlite() {
    save_all_counts_new_rows_and_duplicates_against(&sqlite());
}

#[test]
fn save_all_counts_new_rows_and_duplicates_against_the_fake() {
    save_all_counts_new_rows_and_duplicates_against(&fake());
}

#[test]
fn a_rule_moves_every_row_but_a_pinned_one_against_sqlite() {
    a_rule_moves_every_row_but_a_pinned_one(&sqlite());
}

#[test]
fn a_rule_moves_every_row_but_a_pinned_one_against_the_fake() {
    a_rule_moves_every_row_but_a_pinned_one(&fake());
}

#[test]
fn a_stricter_condition_keeps_its_rows_against_sqlite() {
    a_stricter_condition_keeps_the_rows_it_covers(&sqlite());
}

#[test]
fn a_stricter_condition_keeps_its_rows_against_the_fake() {
    a_stricter_condition_keeps_the_rows_it_covers(&fake());
}

#[test]
fn matching_counts_matched_apart_from_moving_against_sqlite() {
    matching_counts_matched_apart_from_moving(&sqlite());
}

#[test]
fn matching_counts_matched_apart_from_moving_against_the_fake() {
    matching_counts_matched_apart_from_moving(&fake());
}

#[test]
fn release_and_set_category_answer_to_the_pin_against_sqlite() {
    release_and_set_category_answer_to_the_pin(&sqlite());
}

#[test]
fn release_and_set_category_answer_to_the_pin_against_the_fake() {
    release_and_set_category_answer_to_the_pin(&fake());
}

#[test]
fn replace_takes_a_new_identity_and_refuses_a_taken_one_against_sqlite() {
    replace_takes_a_new_identity_and_refuses_a_taken_one(&sqlite());
}

#[test]
fn replace_takes_a_new_identity_and_refuses_a_taken_one_against_the_fake() {
    replace_takes_a_new_identity_and_refuses_a_taken_one(&fake());
}
