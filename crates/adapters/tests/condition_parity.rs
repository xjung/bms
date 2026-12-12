//! The two condition evaluators must agree: `Facts::of` in Rust, which an
//! import asks, and `rust_condition` in SQL, which `recategorize` and
//! `matching` ask. Generated transactions and a corpus of sentences pin that
//! the two never answer differently, and that the history the SQL passes
//! rewrite ends where the Rust map says an import would put it.

use bms_adapters::SqliteStore;
use bms_app::TransactionQuery;
use bms_app::{CategoryRuleRepository, TransactionRepository};
use bms_domain::{CategoryRule, Currency, Facts, Matching, Money, RuleMap, Source, Transaction};
use time::Duration;
use time::PrimitiveDateTime;
use time::macros::datetime;

struct Lcg(u64);

impl Lcg {
    fn next(&mut self) -> u64 {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        self.0 >> 33
    }

    fn below(&mut self, top: u64) -> u64 {
        self.next() % top
    }
}

const DESCRIPTIONS: [&str; 7] = [
    "Uber* TRIP-482",
    "uber* trip-109",
    "MARKETPAY*FRESH",
    "Магазин 5",
    "ЁЛКИ-ПАЛКИ",
    "ёлки-палки",
    "Перевод на карту",
];

const CURRENCIES: [&str; 3] = ["EUR", "RUB", "VND"];

fn currency(code: &str) -> Currency {
    Currency::new(code).expect("the fixture currencies are valid")
}

fn generated(seed: u64, count: u64) -> Vec<Transaction> {
    let mut random = Lcg(seed);
    let base: PrimitiveDateTime = datetime!(2026-01-01 0:00:00);
    (0..count)
        .map(|k| {
            let description = DESCRIPTIONS[random.below(DESCRIPTIONS.len() as u64) as usize];
            let source = match random.below(3) {
                0 => Source::new("sample").expect("a labelled source"),
                1 => Source::new("demo").expect("a labelled source"),
                _ => Source::new("наличные").expect("a filled name"),
            };
            let code = CURRENCIES[random.below(CURRENCIES.len() as u64) as usize];
            let minor = match random.below(10) {
                0 => 0,
                1 => -(random.below(500_000) as i64),
                _ => random.below(5_000_000) as i64,
            };
            let occurred_at = base + Duration::hours((k * 7 + random.below(6)) as i64);
            let mut builder = Transaction::builder(
                source,
                occurred_at,
                Money::from_minor_units(minor, currency(code)),
                description,
            );
            if random.below(2) == 0 {
                builder = builder.original_amount(Some(Money::from_minor_units(
                    minor - random.below(1_000) as i64,
                    currency("VND"),
                )));
            }
            if random.below(2) == 0 {
                builder = builder.operation_type(Some("Безналичная оплата".to_owned()));
            }
            if random.below(3) == 0 {
                builder = builder.category(Some("Переводы".to_owned()));
            }
            builder.build()
        })
        .collect()
}

const CORPUS: [&str; 20] = [
    "description = \"Магазин 5\"",
    "description = \"магазин 5\"",
    "description like \"Uber\\*.*\"",
    "description like \".*карту\"",
    "description like \".*ЁЛКИ.*\"",
    "amount > 1000",
    "amount <= 5000",
    "amount in (0, 2000)",
    "amount not in (0, 2000)",
    "currency = EUR",
    "currency in (EUR, RUB)",
    "bank = sample",
    "bank != sample",
    "category = Переводы",
    "type = \"Безналичная оплата\"",
    "direction = income",
    "direction = expense",
    "description like \"Uber\\*.*\" and amount > 1000",
    "currency = RUB or bank = demo",
    "amount > 4000000 and currency = VND",
];

fn rules() -> Vec<CategoryRule> {
    CORPUS
        .iter()
        .enumerate()
        .map(|(at, sentence)| {
            CategoryRule::matching(sentence, &format!("Правило {at}"), Matching::Condition)
                .expect("every corpus sentence reads")
        })
        .collect()
}

fn sqlite_with_generated() -> (SqliteStore, Vec<Transaction>) {
    let rows = generated(20_261_031, 120);
    let store = SqliteStore::in_memory().expect("in-memory database opens");
    store.save_all(&rows).expect("the batch is storable");
    (store, rows)
}

#[test]
fn both_evaluators_agree_on_every_sentence_of_the_corpus() {
    let (store, rows) = sqlite_with_generated();

    for rule in rules() {
        let by_sql: Vec<String> = store
            .matching(&rule, &[], rows.len() + 1)
            .expect("readable")
            .rows
            .iter()
            .map(|hit| hit.transaction.fingerprint().to_hex())
            .collect();
        let map = RuleMap::new([rule.clone()]);
        let by_rust: Vec<String> = rows
            .iter()
            .filter(|row| map.category_for(&Facts::of(row)).is_some())
            .map(|row| row.fingerprint().to_hex())
            .collect();

        let (mut sql, mut rust) = (by_sql, by_rust);
        sql.sort();
        rust.sort();
        assert_eq!(sql, rust, "the two disagree about `{}`", rule.description());
    }
}

#[test]
fn a_rule_change_re_decides_the_history_exactly_where_an_import_would_put_it() {
    let (store, rows) = sqlite_with_generated();
    for rule in rules() {
        store.save(&rule).expect("the rules are storable");
    }
    let map = RuleMap::new(rules());

    bms_app::ManageRules::new(&store, &store, &store)
        .set(CORPUS[5], "Правило 5", Matching::Condition)
        .expect("re-saving a stored rule re-decides the history");

    let stored = store.list(&TransactionQuery::default()).expect("readable");
    for row in &rows {
        let written = stored
            .iter()
            .find(|kept| kept.fingerprint() == row.fingerprint())
            .expect("the row is stored")
            .category();
        let decided = match map.category_for(&Facts::of(row)) {
            Some(category) => Some(category.to_owned()),
            None => row.category().map(str::to_owned),
        };
        assert_eq!(
            written,
            decided.as_deref(),
            "the rewritten history and a fresh import of `{}` disagree",
            row.description()
        );
    }
}
