//! Tests for the SQLite store: transactions and the category map.

use bms_adapters::SqliteStore;
use bms_app::{
    BackupRepository, BudgetRepository, CategoryGroupRepository, CategoryRuleRepository,
    CategoryVocabularyRepository, ExchangeRateRepository, SettingsRepository, SummaryDimension,
    SummaryQuery, TransactionQuery, TransactionRepository,
};
use bms_domain::{
    Budget, Category, CategoryAlias, CategoryGroup, CategoryRule, Currency, Grouping, Matching,
    Mcc, Money, Month, RateTable, Source, Transaction, TransactionKind,
};
use time::PrimitiveDateTime;
use time::macros::{date, datetime};

/// Currency helper for fixtures.
fn currency(code: &str) -> Currency {
    Currency::new(code).expect("fixture currency is valid")
}

/// A minimal transaction with the given timestamp, amount and category.
fn transaction(
    occurred_at: PrimitiveDateTime,
    minor_units: i64,
    code: &str,
    category: &str,
) -> Transaction {
    Transaction::builder(
        Source::sample(),
        occurred_at,
        Money::from_minor_units(minor_units, currency(code)),
        format!("row {minor_units} {category}"),
    )
    .category(Some(category.to_owned()))
    .build()
}

/// An approved category for fixtures.
fn category(name: &str) -> Category {
    Category::new(name).expect("fixture category is valid")
}

/// A category alias for fixtures.
fn alias(label: &str, name: &str) -> CategoryAlias {
    CategoryAlias::new(label, name).expect("fixture alias is valid")
}

/// A category rule for fixtures.
fn rule(description: &str, category: &str) -> CategoryRule {
    CategoryRule::new(description, category).expect("fixture rule is valid")
}

/// A transaction with the given description and category.
fn described(
    occurred_at: PrimitiveDateTime,
    description: &str,
    category: Option<&str>,
) -> Transaction {
    Transaction::builder(
        Source::demo(),
        occurred_at,
        Money::from_minor_units(-2000, currency("EUR")),
        description,
    )
    .category(category.map(str::to_owned))
    .build()
}

/// A repository pre-loaded with a small mixed-currency history.
fn populated() -> SqliteStore {
    let repository = SqliteStore::in_memory().expect("in-memory database opens");
    let transactions = [
        transaction(
            datetime!(2026-07-05 10:00:00),
            -62_492,
            "RUB",
            "Супермаркеты",
        ),
        transaction(datetime!(2026-07-20 10:00:00), 3_500_000, "RUB", "Зарплата"),
        transaction(
            datetime!(2026-08-02 10:00:00),
            -90_000,
            "RUB",
            "Супермаркеты",
        ),
        Transaction::builder(
            Source::demo(),
            datetime!(2026-08-15 10:00:00),
            Money::from_minor_units(-2000, currency("EUR")),
            "MARKETPAY*FRESH",
        )
        .original_amount(Some(Money::from_minor_units(-60_000_000, currency("VND"))))
        .category(Some("Безналичная оплата".to_owned()))
        .include_in_analytics(false)
        .build(),
    ];
    let outcome = repository
        .save_all(&transactions)
        .expect("batch is storable");
    assert_eq!(outcome.inserted, 4);
    repository
}

#[test]
fn stores_and_restores_every_field() {
    let repository = SqliteStore::in_memory().expect("in-memory database opens");
    let original = Transaction::builder(
        Source::demo(),
        datetime!(2026-07-19 10:15:00),
        Money::from_minor_units(-2000, currency("EUR")),
        "MARKETPAY*FRESH",
    )
    .account(Some("Копилка".to_owned()))
    .card(Some("*1234".to_owned()))
    .booked_at(Some(datetime!(2026-07-22 15:00:00)))
    .original_amount(Some(Money::from_minor_units(-60_000_000, currency("VND"))))
    .category(Some("Безналичная оплата".to_owned()))
    .mcc(Some(Mcc::parse("9399").expect("valid code")))
    .city(Some("SOME CITY".to_owned()))
    .include_in_analytics(false)
    .build();

    repository
        .save_all(std::slice::from_ref(&original))
        .expect("transaction is storable");
    let restored = repository
        .list(&TransactionQuery::default())
        .expect("listing works");

    assert_eq!(restored, vec![original]);
}

#[test]
fn re_importing_the_same_transactions_inserts_nothing() {
    let repository = populated();
    let same = [transaction(
        datetime!(2026-07-05 10:00:00),
        -62_492,
        "RUB",
        "Супермаркеты",
    )];

    let outcome = repository.save_all(&same).expect("re-import is accepted");

    assert_eq!((outcome.inserted, outcome.duplicates), (0, 1));
    assert_eq!(
        repository
            .list(&TransactionQuery::default())
            .expect("listing works")
            .len(),
        4
    );
}

#[test]
fn lists_newest_first_and_honours_the_limit() {
    let repository = populated();

    let rows = repository
        .list(&TransactionQuery {
            limit: Some(2),
            ..TransactionQuery::default()
        })
        .expect("listing works");

    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0].occurred_at(), datetime!(2026-08-15 10:00:00));
    assert_eq!(rows[1].occurred_at(), datetime!(2026-08-02 10:00:00));
}

#[test]
fn filters_by_period_source_kind_and_analytics() {
    let repository = populated();

    let july = repository
        .list(&TransactionQuery {
            from: Some(datetime!(2026-07-01 0:00:00)),
            to: Some(datetime!(2026-07-31 23:59:59)),
            ..TransactionQuery::default()
        })
        .expect("listing works");
    assert_eq!(july.len(), 2);

    let demo = repository
        .list(&TransactionQuery {
            sources: vec![Source::demo()],
            ..TransactionQuery::default()
        })
        .expect("listing works");
    assert_eq!(demo.len(), 1);

    let income = repository
        .list(&TransactionQuery {
            kind: Some(TransactionKind::Income),
            ..TransactionQuery::default()
        })
        .expect("listing works");
    assert_eq!(income.len(), 1);
    assert_eq!(income[0].amount().minor_units(), 3_500_000);

    let analytics = repository
        .list(&TransactionQuery {
            analytics_only: true,
            ..TransactionQuery::default()
        })
        .expect("listing works");
    assert_eq!(analytics.len(), 3);
}

#[test]
fn filters_by_category_ignoring_cyrillic_case() {
    let repository = populated();

    let rows = repository
        .list(&TransactionQuery {
            categories: vec!["СУПЕРМАРКЕТЫ".to_owned()],
            ..TransactionQuery::default()
        })
        .expect("listing works");

    assert_eq!(rows.len(), 2);
}

/// Filtering by group asks about a membership, not about a word on the row,
/// which is what makes one chip stand for every category in the group.
#[test]
fn filters_by_group_through_the_memberships() {
    let repository = populated();
    for (group, category) in [("Дом", "Супермаркеты"), ("Доход", "Зарплата")]
    {
        repository
            .assign(&CategoryGroup::new(group, category).expect("a membership"))
            .expect("storable");
    }

    let home = repository
        .list(&TransactionQuery {
            groups: vec!["дом".to_owned()],
            ..TransactionQuery::default()
        })
        .expect("listing works");
    assert_eq!(home.len(), 2, "both supermarket rows, and nothing else");

    // Two groups read as "any of these", like every other list in a filter.
    let either = repository
        .list(&TransactionQuery {
            groups: vec!["Дом".to_owned(), "Доход".to_owned()],
            ..TransactionQuery::default()
        })
        .expect("listing works");
    assert_eq!(either.len(), 3);

    // A category in no group is in no group: asking for one leaves it out,
    // the same way asking for a category leaves out the uncategorised.
    let unknown = repository
        .list(&TransactionQuery {
            groups: vec!["Нет такой".to_owned()],
            ..TransactionQuery::default()
        })
        .expect("listing works");
    assert!(unknown.is_empty());
}

/// The filter has to narrow a summary as well as a listing, or the report
/// would answer a different question from the ledger beside it.
#[test]
fn a_group_filter_narrows_a_summary_too() {
    let repository = populated();
    repository
        .assign(&CategoryGroup::new("Дом", "Супермаркеты").expect("a membership"))
        .expect("storable");

    let rows = repository
        .summarize(&SummaryQuery {
            filter: TransactionQuery {
                groups: vec!["Дом".to_owned()],
                ..TransactionQuery::default()
            },
            group_by: SummaryDimension::Category,
        })
        .expect("summary works");

    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].group, "Супермаркеты");
    assert_eq!(rows[0].expense_minor, 150_000);
}

/// The preview and the update are two statements built from one set of
/// fragments, and this is the assertion that keeps them that way: whatever
/// the preview promises, applying the rule has to do.
#[test]
fn a_preview_promises_exactly_what_recategorising_does() {
    let repository = SqliteStore::in_memory().expect("in-memory database opens");
    // A condition's `amount` is written the way money is, so `> 20000` is
    // twenty thousand: 2 000 000 minor units.
    let rows = [
        transaction(datetime!(2026-09-11 10:00:00), -2_500_000, "VND", "Такси"),
        transaction(datetime!(2026-09-12 10:00:00), -500_000, "VND", "Еда"),
        transaction(datetime!(2026-09-13 10:00:00), -700_000, "VND", "Доставка"),
    ];
    repository.save_all(&rows).expect("storable");
    let stricter = CategoryRule::matching(
        "description like \".*row.*\" and amount > 20000",
        "Такси",
        Matching::Condition,
    )
    .expect("a stricter sentence");
    repository.save(&stricter).expect("storable");
    let rule = CategoryRule::matching(
        "description like \".*row.*\"",
        "Доставка",
        Matching::Condition,
    )
    .expect("a looser sentence");
    let outranking = vec![stricter];

    let preview = repository
        .matching(&rule, &outranking, 10)
        .expect("previewable");

    assert_eq!(preview.matched, 3, "the sentence is true of all three");
    assert_eq!(
        preview.moving, 1,
        "one is the stricter rule's, one is already in the category"
    );
    assert_eq!(preview.rows.len(), 3, "every match is listed");
    // Newest first, as the ledger reads.
    assert_eq!(
        preview.rows[0].transaction.occurred_at(),
        datetime!(2026-09-13 10:00:00)
    );
    let moving: Vec<i64> = preview
        .rows
        .iter()
        .filter(|row| row.would_move)
        .map(|row| row.transaction.amount().minor_units())
        .collect();
    assert_eq!(moving, [-500_000]);

    let updated = repository
        .recategorize(&rule, &outranking)
        .expect("applicable");
    assert_eq!(updated, preview.moving, "the promise and the deed agree");
}

/// A rule naming one description has nothing above it, so the only questions
/// left are the category the row already has and the pin.
#[test]
fn a_preview_of_a_literal_rule_counts_the_rows_it_names() {
    let repository = populated();
    let rule = CategoryRule::new("row -62492 Супермаркеты", "Продукты").expect("a rule");

    let preview = repository.matching(&rule, &[], 10).expect("previewable");

    assert_eq!(preview.matched, 1);
    assert_eq!(preview.moving, 1);
    assert_eq!(
        preview.rows[0].transaction.category(),
        Some("Супермаркеты"),
        "the row is listed as it stands, not as it would be"
    );
    assert_eq!(
        repository.recategorize(&rule, &[]).expect("applicable"),
        preview.moving
    );
}

/// A pinned row answers to nobody, and the preview has to say so rather than
/// counting it among the rows that would move.
#[test]
fn a_preview_leaves_a_pinned_row_where_it_is() {
    let repository = populated();
    let pinned = repository
        .list(&TransactionQuery::default())
        .expect("listing works")
        .into_iter()
        .find(|row| row.category() == Some("Супермаркеты"))
        .expect("a supermarket row");
    repository
        .pin_category(pinned.fingerprint(), "Продукты")
        .expect("pinnable");
    let rule = CategoryRule::matching("category = \"Продукты\"", "Еда", Matching::Condition)
        .expect("a sentence");

    let preview = repository.matching(&rule, &[], 10).expect("previewable");

    assert_eq!(preview.matched, 1, "the sentence is true of the pinned row");
    assert_eq!(preview.moving, 0, "but nothing would move it");
    assert!(!preview.rows[0].would_move);
    assert_eq!(repository.recategorize(&rule, &[]).expect("applicable"), 0);
}

/// The limit bounds the table, never the counts: a sentence catching
/// thousands still has to report how many.
#[test]
fn a_previews_limit_does_not_change_what_it_counts() {
    let repository = populated();
    let rule = CategoryRule::matching("description like \".*\"", "Разное", Matching::Condition)
        .expect("a sentence");

    let preview = repository.matching(&rule, &[], 2).expect("previewable");

    assert_eq!(preview.rows.len(), 2, "only two rows asked for");
    assert_eq!(preview.matched, 4, "but all four counted");
    assert_eq!(preview.moving, 4);
}

#[test]
fn several_values_in_one_filter_read_as_any_of_them() {
    let repository = populated();

    let either = repository
        .list(&TransactionQuery {
            categories: vec!["супермаркеты".to_owned(), "Безналичная оплата".to_owned()],
            ..TransactionQuery::default()
        })
        .expect("listing works");
    assert_eq!(
        either.len(),
        3,
        "two categories, and every spelling of them"
    );

    // The lists are combined with "and": any of these categories, in any of
    // these currencies.
    let narrowed = repository
        .list(&TransactionQuery {
            categories: vec!["супермаркеты".to_owned(), "Безналичная оплата".to_owned()],
            currencies: vec![currency("EUR")],
            ..TransactionQuery::default()
        })
        .expect("listing works");
    assert!(narrowed.len() < either.len());
    assert_eq!(narrowed.len(), 1);
    assert_eq!(narrowed[0].amount().currency(), currency("EUR"));

    // An empty list is no filter at all, not an impossible one.
    assert_eq!(
        repository
            .list(&TransactionQuery::default())
            .expect("listing works")
            .len(),
        4
    );
}

#[test]
fn summarises_by_category_keeping_currencies_apart() {
    let repository = populated();

    let rows = repository
        .summarize(&SummaryQuery {
            filter: TransactionQuery::default(),
            group_by: SummaryDimension::Category,
        })
        .expect("summary works");

    // One currency at a time, and within it the largest expense first: the
    // euro rows come before the rouble ones, and nothing is ever compared
    // across the two.
    let codes: Vec<&str> = rows.iter().map(|row| row.currency.as_str()).collect();
    assert_eq!(codes, ["EUR", "RUB", "RUB"]);
    assert_eq!(rows[0].group, "Безналичная оплата");
    assert_eq!(rows[0].expense_minor, 2000);

    assert_eq!(rows[1].group, "Супермаркеты");
    assert_eq!(rows[1].expense_minor, 150_000);
    assert_eq!(rows[1].income_minor, 0);
    assert_eq!(rows[1].count, 2);

    let salary = rows
        .iter()
        .find(|row| row.group == "Зарплата")
        .expect("salary row exists");
    assert_eq!(salary.income_minor, 3_500_000);
    assert_eq!(salary.net_minor(), 3_500_000);
}

/// The report by group has to resolve the same membership the Budget page
/// plans against, through the same folded key the rest of the schema compares
/// labels with — and must not lose the rows that belong to no group.
#[test]
fn summarises_by_group_putting_everything_ungrouped_in_one_bucket() {
    let repository = populated();
    for (group, category) in [("Дом", "Супермаркеты"), ("Доход", "Зарплата")]
    {
        repository
            .assign(&CategoryGroup::new(group, category).expect("a membership"))
            .expect("storable");
    }

    let rows = repository
        .summarize(&SummaryQuery {
            filter: TransactionQuery::default(),
            group_by: SummaryDimension::Group,
        })
        .expect("summary works");

    // Still one currency at a time: grouping changes what a row is, never
    // the rule that currencies are not added together.
    let codes: Vec<&str> = rows.iter().map(|row| row.currency.as_str()).collect();
    assert_eq!(codes, ["EUR", "RUB", "RUB"]);

    let euro = &rows[0];
    assert_eq!(
        euro.group, "(no group)",
        "the one euro row's category is in no group"
    );
    assert_eq!(euro.expense_minor, 2000);

    let home = rows
        .iter()
        .find(|row| row.group == "Дом")
        .expect("the grouped supermarkets");
    assert_eq!(home.expense_minor, 150_000, "both supermarket rows, added");
    assert_eq!(home.count, 2);

    let income = rows
        .iter()
        .find(|row| row.group == "Доход")
        .expect("the grouped salary");
    assert_eq!(income.income_minor, 3_500_000);
}

/// The membership is stored folded, so a group named in another case still
/// catches its category — the same promise `label_key` makes everywhere else.
#[test]
fn a_report_by_group_matches_a_category_however_it_is_cased() {
    let repository = populated();
    repository
        .assign(&CategoryGroup::new("Дом", "СУПЕРМАРКЕТЫ").expect("a membership"))
        .expect("storable");

    let rows = repository
        .summarize(&SummaryQuery {
            filter: TransactionQuery::default(),
            group_by: SummaryDimension::Group,
        })
        .expect("summary works");

    let home = rows
        .iter()
        .find(|row| row.group == "Дом")
        .expect("shouting is the same category");
    assert_eq!(home.expense_minor, 150_000);
}

#[test]
fn summarises_by_month_and_source() {
    let repository = populated();

    let months = repository
        .summarize(&SummaryQuery {
            filter: TransactionQuery {
                analytics_only: true,
                ..TransactionQuery::default()
            },
            group_by: SummaryDimension::Month,
        })
        .expect("summary works");
    let labels: Vec<&str> = months.iter().map(|row| row.group.as_str()).collect();
    assert_eq!(labels, ["2026-07", "2026-08"]);
    assert_eq!(months[0].net_minor(), 3_440_000);
    assert_eq!(months[1].expense_minor, 90_000);

    let sources = repository
        .summarize(&SummaryQuery {
            filter: TransactionQuery::default(),
            group_by: SummaryDimension::Source,
        })
        .expect("summary works");
    // Currencies first, so the lone euro row leads whatever it was spent on.
    let labels: Vec<&str> = sources.iter().map(|row| row.group.as_str()).collect();
    assert_eq!(labels, ["demo", "sample"]);
    assert_eq!(sources[0].currency.as_str(), "EUR");
}

#[test]
fn labels_uncategorised_transactions() {
    let repository = SqliteStore::in_memory().expect("in-memory database opens");
    let bare = Transaction::builder(
        Source::sample(),
        datetime!(2026-07-05 10:00:00),
        Money::from_minor_units(-100, currency("RUB")),
        "no category",
    )
    .build();
    repository
        .save_all(&[bare])
        .expect("transaction is storable");

    let rows = repository
        .summarize(&SummaryQuery {
            filter: TransactionQuery::default(),
            group_by: SummaryDimension::Category,
        })
        .expect("summary works");

    assert_eq!(rows[0].group, "(uncategorised)");
}

#[test]
fn an_empty_store_summarises_to_nothing() {
    let repository = SqliteStore::in_memory().expect("in-memory database opens");

    let rows = repository
        .summarize(&SummaryQuery {
            filter: TransactionQuery::default(),
            group_by: SummaryDimension::Month,
        })
        .expect("summary works");

    assert!(rows.is_empty());
    assert!(
        repository
            .list(&TransactionQuery::default())
            .expect("listing works")
            .is_empty()
    );
}

#[test]
fn reports_how_much_each_label_is_used() {
    let repository = populated();

    let usage = repository.category_usage().expect("usage is readable");

    // One entry per spelling, most used first, nulls excluded.
    let labels: Vec<(&str, u64)> = usage
        .iter()
        .map(|entry| (entry.label.as_str(), entry.transactions))
        .collect();
    assert_eq!(
        labels,
        [
            ("Супермаркеты", 2),
            ("Безналичная оплата", 1),
            ("Зарплата", 1)
        ]
    );
}

#[test]
fn reports_the_descriptions_behind_one_label() {
    let repository = SqliteStore::in_memory().expect("in-memory database opens");
    let transactions = [
        described(datetime!(2026-07-19 10:15:00), "Ольга П.", Some("Переводы")),
        // Same counterparty, re-spelled, so it folds into one entry.
        described(datetime!(2026-07-20 11:20:00), "ольга п.", Some("переводы")),
        described(
            datetime!(2026-07-21 11:20:00),
            "Между своими счетами",
            Some("Переводы"),
        ),
        described(
            datetime!(2026-08-11 18:45:00),
            "Магазин 21",
            Some("Супермаркеты"),
        ),
    ];
    repository
        .save_all(&transactions)
        .expect("the batch is storable");

    let usage = repository
        .description_usage("ПЕРЕВОДЫ")
        .expect("usage is readable");

    assert_eq!(usage.len(), 2, "only the descriptions carrying that label");
    assert_eq!(usage[0].transactions, 2);
    assert_eq!(usage[0].totals.len(), 1);
    assert_eq!(usage[0].totals[0].to_string(), "-45.16 EUR");
    assert_eq!(usage[1].description, "Между своими счетами");
    assert_eq!(usage[1].totals[0].to_string(), "-20.00 EUR");

    // Money in and money out are summed apart, so an offsetting pair of
    // transfers does not read as nothing.
    let rubles = currency("RUB");
    let transfers = [
        Transaction::builder(
            Source::sample(),
            datetime!(2026-09-08 12:50:11),
            Money::from_minor_units(4_000_000, rubles),
            "Между своими счетами",
        )
        .category(Some("Переводы".to_owned()))
        .build(),
        Transaction::builder(
            Source::sample(),
            datetime!(2026-09-08 12:40:10),
            Money::from_minor_units(-4_000_000, rubles),
            "Между своими счетами",
        )
        .category(Some("Переводы".to_owned()))
        .build(),
    ];
    repository
        .save_all(&transfers)
        .expect("the pair is storable");

    let usage = repository
        .description_usage("Переводы")
        .expect("usage is readable");
    let pair = usage
        .iter()
        .find(|entry| entry.description == "Между своими счетами")
        .expect("the transfers are there");
    let amounts: Vec<String> = pair.totals.iter().map(ToString::to_string).collect();
    assert_eq!(pair.transactions, 3);
    assert_eq!(amounts, ["40000.00 RUB", "-40000.00 RUB", "-20.00 EUR"]);
}

#[test]
fn approving_a_category_records_its_own_label() {
    let repository = SqliteStore::in_memory().expect("in-memory database opens");
    let products = category("Продукты");

    repository
        .approve(&products)
        .expect("a category is approvable");
    // Approving twice is not an error, and keeps the first spelling.
    repository
        .approve(&category("ПРОДУКТЫ"))
        .expect("approving again is harmless");

    assert_eq!(repository.categories().expect("readable"), vec![products]);
    assert_eq!(
        repository.aliases().expect("readable"),
        vec![alias("Продукты", "Продукты")],
        "an approved category answers to its own name"
    );
}

#[test]
fn aliases_point_labels_at_approved_categories() {
    let repository = SqliteStore::in_memory().expect("in-memory database opens");
    repository
        .approve(&category("Продукты"))
        .expect("approvable");
    repository.approve(&category("Кафе")).expect("approvable");

    repository
        .save_alias(&alias("Супермаркеты", "Продукты"))
        .expect("storable");
    // Deciding again about the same label moves it.
    repository
        .save_alias(&alias("супермаркеты", "Кафе"))
        .expect("storable");

    let aliases = repository.aliases().expect("readable");
    assert_eq!(
        aliases.len(),
        3,
        "two categories plus the one decided label"
    );
    let moved = aliases
        .iter()
        .find(|candidate| candidate.key() == "супермаркеты")
        .expect("the label is there");
    assert_eq!(moved.category(), "Кафе");
    assert_eq!(moved.label(), "супермаркеты", "the latest spelling is kept");
}

#[test]
fn relabelling_rewrites_every_spelling_of_a_label() {
    let repository = SqliteStore::in_memory().expect("in-memory database opens");
    let transactions = [
        described(
            datetime!(2026-07-19 10:15:00),
            "Магазин 21",
            Some("Супермаркеты"),
        ),
        described(
            datetime!(2026-07-20 11:20:00),
            "Евроопт",
            Some("супермаркеты"),
        ),
        // Already carries the target category.
        described(datetime!(2026-07-21 11:20:00), "Соседи", Some("Продукты")),
        described(datetime!(2026-08-11 18:45:00), "Ольга П.", Some("Переводы")),
    ];
    repository
        .save_all(&transactions)
        .expect("the batch is storable");
    repository
        .approve(&category("Продукты"))
        .expect("approvable");

    let updated = repository
        .relabel(&alias("СУПЕРМАРКЕТЫ", "Продукты"))
        .expect("relabelling works");

    assert_eq!(
        updated, 2,
        "rows already carrying the category are left alone"
    );
    let stored = repository
        .list(&TransactionQuery::default())
        .expect("listing works");
    let labels: Vec<Option<&str>> = stored.iter().map(Transaction::category).collect();
    assert_eq!(
        labels,
        [
            Some("Переводы"),
            Some("Продукты"),
            Some("Продукты"),
            Some("Продукты")
        ]
    );
}

#[test]
fn stores_reads_and_forgets_category_rules() {
    let repository = SqliteStore::in_memory().expect("in-memory database opens");
    let visas = rule("MARKETPAY*FRESH", "Подписки");
    let cafe = rule("Ольга П.", "Кафе");

    repository.save(&visas).expect("a rule is storable");
    repository.save(&cafe).expect("a rule is storable");
    // Ordered by description, in SQLite's byte order: Latin before Cyrillic.
    assert_eq!(
        repository.all().expect("rules are readable"),
        vec![visas.clone(), cafe.clone()]
    );

    // Saving the same description again replaces the rule rather than adding.
    repository
        .save(&rule("marketpay*fresh", "Путешествия"))
        .expect("a rule is replaceable");
    let stored = repository.all().expect("rules are readable");
    assert_eq!(stored.len(), 2);
    let replaced = stored
        .iter()
        .find(|candidate| candidate.key() == visas.key())
        .expect("the rule is still there");
    assert_eq!(replaced.category(), "Путешествия");
    assert_eq!(
        replaced.description(),
        "marketpay*fresh",
        "the latest spelling is kept"
    );

    assert!(
        repository
            .remove("MARKETPAY*FRESH", Matching::Literal)
            .expect("a rule is removable")
    );
    assert!(
        !repository
            .remove("MARKETPAY*FRESH", Matching::Literal)
            .expect("removing twice is not an error")
    );
    assert_eq!(repository.all().expect("rules are readable"), vec![cafe]);
}

#[test]
fn recategorizing_matches_descriptions_by_their_key() {
    let repository = SqliteStore::in_memory().expect("in-memory database opens");
    let transactions = [
        described(datetime!(2026-07-19 10:15:00), "MARKETPAY*FRESH", None),
        // Same merchant, re-spelled by a later export.
        described(datetime!(2026-07-20 11:20:00), "marketpay*fresh", None),
        // Already carries the category the rule assigns.
        described(
            datetime!(2026-07-21 11:20:00),
            "MARKETPAY*FRESH",
            Some("Подписки"),
        ),
        described(
            datetime!(2026-08-11 18:45:00),
            "Магазин 21",
            Some("Супермаркеты"),
        ),
    ];
    repository
        .save_all(&transactions)
        .expect("the batch is storable");

    let updated = repository
        .recategorize(&rule("MARKETPAY*FRESH", "Подписки"), &[])
        .expect("updatable");

    assert_eq!(updated, 2, "rows that already match are left alone");
    let stored = repository
        .list(&TransactionQuery::default())
        .expect("listing works");
    let labels: Vec<Option<&str>> = stored.iter().map(Transaction::category).collect();
    assert_eq!(
        labels,
        [
            Some("Супермаркеты"),
            Some("Подписки"),
            Some("Подписки"),
            Some("Подписки")
        ]
    );
}

#[test]
fn renaming_a_category_moves_its_labels_and_keeps_the_old_name_resolving() {
    let repository = SqliteStore::in_memory().expect("in-memory database opens");
    repository.approve(&category("В долг")).expect("approvable");
    // The name that is wanted, folded into the unwanted one by an earlier
    // merge: it is an alias, not a category of its own.
    repository
        .save_alias(&alias("Долг", "В долг"))
        .expect("storable");

    repository
        .rename(&category("В долг"), &category("Долг"))
        .expect("a category is renamable");

    assert_eq!(
        repository.categories().expect("readable"),
        vec![category("Долг")],
        "the old category is gone, not shadowed"
    );
    let aliases = repository.aliases().expect("readable");
    assert!(
        aliases.iter().all(|resolved| resolved.category() == "Долг"),
        "every label follows the category"
    );
    let labels: Vec<&str> = aliases.iter().map(CategoryAlias::label).collect();
    assert_eq!(
        labels,
        ["В долг", "Долг"],
        "the old name keeps resolving, so a later statement still lands right"
    );
}

#[test]
fn renaming_onto_an_existing_category_merges_the_two() {
    let repository = SqliteStore::in_memory().expect("in-memory database opens");
    repository
        .approve(&category("Супермаркеты"))
        .expect("approvable");
    repository
        .approve(&category("Продукты"))
        .expect("approvable");
    repository
        .save_alias(&alias("Магазины", "Супермаркеты"))
        .expect("storable");

    repository
        .rename(&category("Супермаркеты"), &category("Продукты"))
        .expect("a category is merged by renaming it onto another");

    assert_eq!(
        repository.categories().expect("readable"),
        vec![category("Продукты")]
    );
    let mut labels: Vec<String> = repository
        .aliases()
        .expect("readable")
        .iter()
        .map(|resolved| resolved.label().to_owned())
        .collect();
    labels.sort();
    assert_eq!(labels, ["Магазины", "Продукты", "Супермаркеты"]);
}

#[test]
fn re_spelling_a_category_keeps_it() {
    let repository = SqliteStore::in_memory().expect("in-memory database opens");
    repository.approve(&category("еда")).expect("approvable");

    repository
        .rename(&category("еда"), &category("Еда"))
        .expect("a category is re-spellable");

    assert_eq!(
        repository.categories().expect("readable"),
        vec![category("Еда")]
    );
    assert_eq!(
        repository.aliases().expect("readable"),
        vec![alias("Еда", "Еда")],
        "the label answering for it is re-spelled too"
    );
}

#[test]
fn removing_a_category_takes_its_aliases_with_it() {
    let repository = SqliteStore::in_memory().expect("in-memory database opens");
    repository
        .approve(&category("Продукты"))
        .expect("approvable");
    repository.approve(&category("Кафе")).expect("approvable");
    repository
        .save_alias(&alias("Супермаркеты", "Продукты"))
        .expect("storable");

    assert!(
        repository
            .remove_category(&category("продукты"))
            .expect("a category is removable"),
        "the spelling given does not have to be the one stored"
    );
    assert!(
        !repository
            .remove_category(&category("Продукты"))
            .expect("removing twice is not an error")
    );

    assert_eq!(
        repository.categories().expect("readable"),
        vec![category("Кафе")]
    );
    assert_eq!(
        repository.aliases().expect("readable"),
        vec![alias("Кафе", "Кафе")],
        "the labels onto it go with it"
    );
}

#[test]
fn removing_an_alias_leaves_the_category_alone() {
    let repository = SqliteStore::in_memory().expect("in-memory database opens");
    repository
        .approve(&category("Продукты"))
        .expect("approvable");
    repository
        .save_alias(&alias("Супермаркеты", "Продукты"))
        .expect("storable");

    assert!(
        repository
            .remove_alias("СУПЕРМАРКЕТЫ")
            .expect("an alias is removable")
    );
    assert!(
        !repository
            .remove_alias("Супермаркеты")
            .expect("removing twice is not an error")
    );

    assert_eq!(
        repository.categories().expect("readable"),
        vec![category("Продукты")]
    );
    assert_eq!(
        repository.aliases().expect("readable"),
        vec![alias("Продукты", "Продукты")]
    );
}

#[test]
fn rules_follow_the_category_they_assign() {
    let repository = SqliteStore::in_memory().expect("in-memory database opens");
    repository
        .save(&rule("Ольга П.", "в долг"))
        .expect("a rule is storable");
    repository
        .save(&rule("MARKETPAY*FRESH", "Подписки"))
        .expect("a rule is storable");

    let updated = repository
        .reassign(&alias("В ДОЛГ", "Долг"))
        .expect("rules are repointable");

    assert_eq!(updated, 1, "only the rules naming that category move");
    let stored = repository.all().expect("readable");
    let categories: Vec<&str> = stored.iter().map(CategoryRule::category).collect();
    // Ordered by description: Latin before Cyrillic.
    assert_eq!(categories, ["Подписки", "Долг"]);
    assert_eq!(
        repository
            .reassign(&alias("Долг", "Долг"))
            .expect("repointable"),
        0,
        "rules that already assign it are left alone"
    );
}

#[test]
fn stores_and_matches_rules_written_as_conditions() {
    let repository = SqliteStore::in_memory().expect("in-memory database opens");
    let written = r#"description like "Uber\*""#;
    let taxi = CategoryRule::condition(written, "Такси").expect("a condition that reads");
    let literal = rule(written, "Подарки");

    repository.save(&taxi).expect("a condition is storable");
    repository
        .save(&literal)
        .expect("a description spelled like a condition is a rule of its own");

    let stored = repository.all().expect("rules are readable");
    assert_eq!(stored, vec![literal, taxi.clone()], "descriptions first");
    // Saving the same condition again replaces it rather than adding a second.
    repository
        .save(&CategoryRule::condition(written, "Аренда").expect("reads"))
        .expect("a condition is replaceable");
    assert_eq!(repository.all().expect("readable").len(), 2);

    assert!(
        repository
            .remove(written, Matching::Condition)
            .expect("a condition is removable")
    );
    assert!(
        !repository
            .remove(written, Matching::Condition)
            .expect("removing twice is not an error")
    );
    let left = repository.all().expect("readable");
    assert_eq!(left.len(), 1, "the description is untouched");
    assert!(!left[0].is_condition());
}

#[test]
fn recategorizing_by_condition_matches_inside_the_database() {
    let repository = SqliteStore::in_memory().expect("in-memory database opens");
    let transactions = [
        described(datetime!(2026-07-19 10:15:00), "Uber* TRIP-4821", None),
        // The same merchant in another case, and one already categorised.
        described(datetime!(2026-07-20 11:20:00), "UBER* TRIP-1096", None),
        described(
            datetime!(2026-07-21 11:20:00),
            "Uber* HELP-7734",
            Some("Такси"),
        ),
        described(datetime!(2026-08-11 18:45:00), "Grub Street", None),
    ];
    repository
        .save_all(&transactions)
        .expect("the batch is storable");

    let updated = repository
        .recategorize(
            // `like` describes the whole description, so a merchant with a
            // reference after it needs the `.*` saying so.
            &CategoryRule::condition(r#"description like "Uber\*.*""#, "Такси").expect("reads"),
            &[],
        )
        .expect("updatable");

    assert_eq!(updated, 2, "rows that already match are left alone");
    let stored = repository
        .list(&TransactionQuery::default())
        .expect("listing works");
    let labels: Vec<Option<&str>> = stored.iter().map(Transaction::category).collect();
    assert_eq!(
        labels,
        [None, Some("Такси"), Some("Такси"), Some("Такси")],
        "the merchant that only looks alike keeps its category"
    );
}

#[test]
fn a_condition_sees_every_field_of_a_stored_row() {
    let repository = SqliteStore::in_memory().expect("in-memory database opens");
    // A ride and a tip, charged in dong and settled in euro, plus income in
    // the account's own currency.
    let ride = Transaction::builder(
        Source::demo(),
        datetime!(2026-09-11 9:30:00),
        Money::from_minor_units(-1565, currency("EUR")),
        "Uber* TRIP-3355",
    )
    .original_amount(Some(Money::from_minor_units(-25_000_000, currency("VND"))))
    .mcc(Some(Mcc::parse("4121").expect("valid code")))
    .build();
    let tip = Transaction::builder(
        Source::demo(),
        datetime!(2026-09-11 9:31:00),
        Money::from_minor_units(-17, currency("EUR")),
        "Uber* TRIP-3355",
    )
    .original_amount(Some(Money::from_minor_units(-500_000, currency("VND"))))
    .mcc(Some(Mcc::parse("4121").expect("valid code")))
    .build();
    let wages = Transaction::builder(
        Source::sample(),
        datetime!(2026-09-12 0:00:00),
        Money::from_minor_units(300_000, currency("RUB")),
        "Зарплата",
    )
    .build();
    repository
        .save_all(&[ride.clone(), tip.clone(), wages.clone()])
        .expect("the batch is storable");

    // The amount the merchant charged, in the currency they charged it in —
    // which inside SQLite means the original columns, not the account ones.
    let updated = repository
        .recategorize(
            &CategoryRule::condition(
                r#"description like "Uber\*.*" and amount in (5000, 10000, 20000)"#,
                "Чаевые",
            )
            .expect("reads"),
            &[],
        )
        .expect("updatable");
    assert_eq!(updated, 1, "the 5000 dong tip, not the 250000 dong ride");

    let updated = repository
        .recategorize(
            &CategoryRule::condition("amount > 200000 and currency = VND", "Такси").expect("reads"),
            &[],
        )
        .expect("updatable");
    assert_eq!(updated, 1, "the ride");

    // Fields that are not the description answer too, and `direction` tells
    // the sign of a row whose amount is a magnitude.
    let updated = repository
        .recategorize(
            &CategoryRule::condition("direction = income and bank = sample", "Доход")
                .expect("reads"),
            &[],
        )
        .expect("updatable");
    assert_eq!(updated, 1, "the wages");

    let category = |fingerprint| {
        repository
            .find(fingerprint)
            .expect("readable")
            .expect("stored")
            .category()
            .map(str::to_owned)
    };
    assert_eq!(category(tip.fingerprint()).as_deref(), Some("Чаевые"));
    assert_eq!(category(ride.fingerprint()).as_deref(), Some("Такси"));
    assert_eq!(category(wages.fingerprint()).as_deref(), Some("Доход"));

    // A row the condition cannot be true of is left exactly as it was: the
    // mcc nobody set here matches nothing, not everything.
    let untouched = repository
        .recategorize(
            &CategoryRule::condition("mcc = 5411", "Продукты").expect("reads"),
            &[],
        )
        .expect("updatable");
    assert_eq!(untouched, 0);
}

/// A Uber payment of `minor` dong, charged against a euro account.
fn uber_payment(occurred_at: PrimitiveDateTime, description: &str, minor: i64) -> Transaction {
    Transaction::builder(
        Source::demo(),
        occurred_at,
        Money::from_minor_units(-minor / 3000, currency("EUR")),
        description,
    )
    .original_amount(Some(Money::from_minor_units(-minor, currency("VND"))))
    .build()
}

#[test]
fn a_rule_a_stricter_one_outranks_leaves_that_rule_its_transactions() {
    let repository = SqliteStore::in_memory().expect("in-memory database opens");
    let transactions = [
        uber_payment(
            datetime!(2026-09-11 9:30:00),
            "Uber* TRIP-4821",
            25_000_000,
        ),
        uber_payment(
            datetime!(2026-09-11 9:31:00),
            "Uber* TRIP-1096",
            500_000,
        ),
        uber_payment(
            datetime!(2026-09-12 9:31:00),
            "Uber* HELP-7734",
            10_000_000,
        ),
        uber_payment(
            datetime!(2026-09-13 0:05:48),
            "Uber* EATS-2210",
            10_000_000,
        ),
    ];
    repository
        .save_all(&transactions)
        .expect("the batch is storable");

    // A rule naming one of them in full, which outranks every condition, and
    // which the statement finds through the table rather than the argument.
    let named = rule("Uber* EATS-2210", "Подарки");
    repository.save(&named).expect("a description is storable");
    repository.recategorize(&named, &[]).expect("updatable");

    // A stricter condition, applied while nothing outranked it.
    let fare = CategoryRule::condition(
        r#"description like "Uber\*.*" and amount > 200000"#,
        "Доставка еды",
    )
    .expect("reads");
    repository.save(&fare).expect("a condition is storable");
    assert_eq!(
        repository.recategorize(&fare, &[]).expect("updatable"),
        1,
        "the only payment above the bound"
    );

    // And now the fallback, which both of those outrank.
    let fallback =
        CategoryRule::condition(r#"description like "Uber\*.*""#, "Такси").expect("reads");
    repository.save(&fallback).expect("a condition is storable");
    let updated = repository
        .recategorize(&fallback, &[named.clone(), fare.clone()])
        .expect("updatable");

    assert_eq!(updated, 2, "the two neither of them claimed");
    let category = |fingerprint| {
        repository
            .find(fingerprint)
            .expect("readable")
            .expect("stored")
            .category()
            .map(str::to_owned)
    };
    assert_eq!(
        category(transactions[0].fingerprint()).as_deref(),
        Some("Доставка еды"),
        "the stricter condition keeps the fare"
    );
    assert_eq!(
        category(transactions[3].fingerprint()).as_deref(),
        Some("Подарки"),
        "the description named in full keeps its row"
    );
    assert_eq!(
        category(transactions[1].fingerprint()).as_deref(),
        Some("Такси")
    );
    assert_eq!(
        category(transactions[2].fingerprint()).as_deref(),
        Some("Такси")
    );
}

#[test]
fn filters_by_currency_and_leaves_out_named_descriptions() {
    let repository = SqliteStore::in_memory().expect("in-memory database opens");
    let transactions = [
        described(datetime!(2026-07-19 10:15:00), "Магазин 21", Some("Продукты")),
        described(
            datetime!(2026-07-20 11:20:00),
            "Между своими счетами",
            Some("Переводы"),
        ),
        described(datetime!(2026-07-21 11:20:00), "ПЕРЕВОД Анне", Some("Кафе")),
        transaction(datetime!(2026-07-22 10:00:00), -62_492, "RUB", "Продукты"),
    ];
    repository
        .save_all(&transactions)
        .expect("the batch is storable");

    let euro = TransactionQuery {
        currencies: vec![currency("EUR")],
        ..TransactionQuery::default()
    };
    assert_eq!(
        repository.list(&euro).expect("listing works").len(),
        3,
        "the rouble row is left out"
    );

    let spending = TransactionQuery {
        exclude_descriptions: vec![
            "между своими счетами".to_owned(),
            "перевод".to_owned(),
            // A blank entry must not exclude everything.
            "  ".to_owned(),
        ],
        ..TransactionQuery::default()
    };
    let kept = repository.list(&spending).expect("listing works");
    let descriptions: Vec<&str> = kept.iter().map(Transaction::description).collect();
    assert_eq!(
        descriptions,
        ["row -62492 Продукты", "Магазин 21"],
        "newest first, with case and spelling folded on both sides"
    );

    // The same filter narrows a summary.
    let summary = repository
        .summarize(&SummaryQuery {
            filter: spending,
            group_by: SummaryDimension::Category,
        })
        .expect("summary works");
    assert_eq!(summary.len(), 2);
}

#[test]
fn a_pinned_row_is_the_rules_exception_but_follows_a_rename() {
    let repository = SqliteStore::in_memory().expect("in-memory database opens");
    let transactions = [
        described(datetime!(2026-07-19 10:15:00), "Ольга П.", None),
        described(datetime!(2026-07-20 11:20:00), "Ольга П.", None),
    ];
    repository
        .save_all(&transactions)
        .expect("the batch is storable");
    let service = transactions[1].fingerprint();

    assert!(
        repository
            .pin_category(service, "Услуги")
            .expect("a stored row is pinnable")
    );

    // A rule about that description moves everything except the pinned row.
    let updated = repository
        .recategorize(&rule("Ольга П.", "Долг"), &[])
        .expect("updatable");
    assert_eq!(updated, 1);
    let stored = repository
        .list(&TransactionQuery::default())
        .expect("listing works");
    assert_eq!(stored[0].category(), Some("Услуги"), "newest first");
    assert!(stored[0].is_pinned());
    assert_eq!(stored[1].category(), Some("Долг"));
    assert!(!stored[1].is_pinned());

    // Renaming the category it holds still moves it: that is the same
    // category under another name, not a new decision about the row.
    let moved = repository
        .relabel(&alias("Услуги", "Сервисы"))
        .expect("relabelling works");
    assert_eq!(moved, 1);
    let stored = repository
        .list(&TransactionQuery::default())
        .expect("listing works");
    assert_eq!(stored[0].category(), Some("Сервисы"));
    assert!(stored[0].is_pinned(), "still the row's own decision");

    // Released, it is the rules' again.
    assert!(
        repository
            .release_category(service)
            .expect("a pinned row is releasable")
    );
    assert!(
        !repository
            .release_category(service)
            .expect("releasing twice releases nothing")
    );
    assert_eq!(
        repository
            .recategorize(&rule("Ольга П.", "Долг"), &[])
            .expect("updatable"),
        1
    );
}

#[test]
fn a_row_written_by_hand_is_found_replaced_and_removed() {
    let repository = SqliteStore::in_memory().expect("in-memory database opens");
    let imported = described(datetime!(2026-07-19 10:15:00), "Магазин 21", Some("Продукты"));
    let by_hand = Transaction::builder(
        Source::new("наличные").expect("a filled name"),
        datetime!(2026-10-03 0:00:00),
        Money::from_minor_units(-1250, currency("EUR")),
        "Рынок",
    )
    .category(Some("Продукты".to_owned()))
    .manual(true)
    .build();
    repository
        .save_all(&[imported.clone(), by_hand.clone()])
        .expect("the batch is storable");

    // Both flags survive the round trip, which is what tells the page which
    // rows it may offer to change.
    let found = repository
        .find(by_hand.fingerprint())
        .expect("readable")
        .expect("it was just stored");
    assert!(found.is_manual());
    assert!(
        !repository
            .find(imported.fingerprint())
            .expect("readable")
            .expect("it was just stored")
            .is_manual()
    );

    // A correction is a new identity in the old row's place.
    let corrected = Transaction::builder(
        Source::new("наличные").expect("a filled name"),
        datetime!(2026-10-03 0:00:00),
        Money::from_minor_units(-12_500, currency("EUR")),
        "Рынок",
    )
    .category(Some("Продукты".to_owned()))
    .pinned(true)
    .manual(true)
    .build();
    assert!(
        repository
            .replace(by_hand.fingerprint(), &corrected)
            .expect("the row is there to replace")
    );
    let stored = repository
        .list(&TransactionQuery::default())
        .expect("listing works");
    assert_eq!(stored.len(), 2, "replaced, not added");
    assert_eq!(stored[0], corrected, "pinned and manual both came back");
    assert!(
        repository
            .find(by_hand.fingerprint())
            .expect("readable")
            .is_none()
    );

    // A correction onto a row that already exists is refused, and refusing it
    // leaves the row it was asked to replace exactly where it was.
    let collision = repository
        .replace(corrected.fingerprint(), &imported)
        .expect_err("that identity belongs to the imported row");
    assert!(collision.to_string().contains("already stored"));
    assert_eq!(
        repository
            .list(&TransactionQuery::default())
            .expect("listing works"),
        stored
    );

    assert!(
        repository
            .remove_transaction(corrected.fingerprint())
            .expect("the row is there to remove")
    );
    assert!(
        !repository
            .remove_transaction(corrected.fingerprint())
            .expect("removing it twice removes nothing")
    );
    assert_eq!(
        repository
            .list(&TransactionQuery::default())
            .expect("listing works"),
        vec![imported]
    );
}

#[test]
fn a_category_can_be_left_out_of_a_listing() {
    let repository = SqliteStore::in_memory().expect("in-memory database opens");
    let transactions = [
        described(datetime!(2026-07-19 10:15:00), "Магазин 21", Some("Продукты")),
        described(datetime!(2026-07-20 11:20:00), "Ольга П.", Some("Переводы")),
        // An uncategorised row carries no category, so no exclusion names it.
        described(datetime!(2026-07-21 11:20:00), "MARKETPAY", None),
    ];
    repository
        .save_all(&transactions)
        .expect("the batch is storable");

    let query = TransactionQuery {
        exclude_categories: vec!["переводы".to_owned(), "  ".to_owned()],
        ..TransactionQuery::default()
    };
    let kept = repository.list(&query).expect("listing works");
    let descriptions: Vec<&str> = kept.iter().map(Transaction::description).collect();

    assert_eq!(
        descriptions,
        ["MARKETPAY", "Магазин 21"],
        "folded on both sides, and an uncategorised row is not excluded"
    );
}

#[test]
fn a_setting_is_stored_read_back_and_forgotten() {
    let repository = SqliteStore::in_memory().expect("in-memory database opens");

    assert_eq!(
        repository.setting("report_currency").expect("readable"),
        None,
        "a database nobody has chosen anything in"
    );
    repository
        .set_setting("report_currency", Some("EUR"))
        .expect("storable");
    assert_eq!(
        repository.setting("report_currency").expect("readable"),
        Some("EUR".to_owned())
    );
    // Setting it again replaces it rather than failing on the key.
    repository
        .set_setting("report_currency", Some("RUB"))
        .expect("storable");
    assert_eq!(
        repository.setting("report_currency").expect("readable"),
        Some("RUB".to_owned())
    );
    repository
        .set_setting("report_currency", None)
        .expect("storable");
    assert_eq!(
        repository.setting("report_currency").expect("readable"),
        None
    );
}

#[test]
fn rates_are_stored_by_day_and_found_from_either_direction() {
    let repository = SqliteStore::in_memory().expect("in-memory database opens");
    let eur = currency("EUR");
    let vnd = currency("VND");
    let mut table = RateTable::new(date!(2026 - 09 - 30), eur);
    table.insert(vnd, 29_389.64).expect("a positive rate");
    table.insert(currency("RUB"), 94.897_569).expect("positive");

    assert_eq!(repository.save_rates(&table).expect("storable"), 2);

    // Asked for in the direction it was stored.
    let (rate, day) = repository
        .rate_near(eur, vnd, date!(2026 - 09 - 30))
        .expect("readable")
        .expect("that day is stored");
    assert_eq!(day, date!(2026 - 09 - 30));
    assert_eq!(rate.base(), eur);
    assert!((rate.units() - 29_389.64).abs() < 1e-9);

    // And in the other, which is the same rate read backwards: the row says
    // which way round it runs, so the conversion still goes the right way.
    let (backwards, _) = repository
        .rate_near(vnd, eur, date!(2026 - 09 - 30))
        .expect("readable")
        .expect("the same row answers");
    assert_eq!(backwards.base(), eur, "stored against the euro either way");
    assert_eq!(
        backwards.convert(Money::from_minor_units(-25_000_000, vnd)),
        Some(Money::from_minor_units(-851, eur))
    );

    // A pair nothing covers is nothing, not a guess.
    assert_eq!(
        repository
            .rate_near(eur, currency("GBP"), date!(2026 - 09 - 30))
            .expect("readable"),
        None
    );
}

#[test]
fn the_nearest_day_answers_and_a_tie_goes_to_the_earlier_one() {
    let repository = SqliteStore::in_memory().expect("in-memory database opens");
    let eur = currency("EUR");
    let vnd = currency("VND");
    for (day, units) in [
        (date!(2026 - 09 - 20), 29_000.0),
        (date!(2026 - 09 - 30), 29_389.64),
        (date!(2026 - 10 - 10), 29_500.0),
    ] {
        let mut table = RateTable::new(day, eur);
        table.insert(vnd, units).expect("a positive rate");
        repository.save_rates(&table).expect("storable");
    }

    // Exactly on a stored day.
    let (_, exact) = repository
        .rate_near(eur, vnd, date!(2026 - 09 - 30))
        .expect("readable")
        .expect("stored");
    assert_eq!(exact, date!(2026 - 09 - 30));

    // Between two, nearer the later one.
    let (_, nearer) = repository
        .rate_near(eur, vnd, date!(2026 - 10 - 08))
        .expect("readable")
        .expect("stored");
    assert_eq!(nearer, date!(2026 - 10 - 10));

    // Exactly between 30 September and 10 October: the earlier wins, being
    // the rate that existed at the time rather than one from after the fact.
    let (_, tie) = repository
        .rate_near(eur, vnd, date!(2026 - 10 - 05))
        .expect("readable")
        .expect("stored");
    assert_eq!(tie, date!(2026 - 09 - 30));

    // Reading a day again corrects it rather than storing a second opinion.
    let mut again = RateTable::new(date!(2026 - 09 - 30), eur);
    again.insert(vnd, 29_111.0).expect("a positive rate");
    repository.save_rates(&again).expect("storable");
    let (corrected, _) = repository
        .rate_near(eur, vnd, date!(2026 - 09 - 30))
        .expect("readable")
        .expect("stored");
    assert!((corrected.units() - 29_111.0).abs() < 1e-9);
}

#[test]
fn a_budget_is_stored_by_month_and_group() {
    let repository = SqliteStore::in_memory().expect("in-memory database opens");
    let march = Month::parse("2026-03").expect("a month");
    let rub = currency("RUB");
    let plan = |month, group, minor| {
        Budget::new(month, group, Money::from_minor_units(minor, rub)).expect("a budget")
    };

    repository
        .set_budget(&plan(march, "Еда вне дома", 1_800_000))
        .expect("storable");
    repository
        .set_budget(&plan(march.next(), "Еда вне дома", 2_000_000))
        .expect("storable");

    let planned = repository.budgets(march).expect("readable");
    assert_eq!(planned.len(), 1, "only March's");
    assert_eq!(planned[0].group(), "Еда вне дома");
    assert_eq!(planned[0].amount().minor_units(), 1_800_000);
    assert_eq!(planned[0].amount().currency(), rub);

    // Planning the same month and group again changes the plan.
    repository
        .set_budget(&plan(march, "еда вне дома", 1_000_000))
        .expect("storable");
    let planned = repository.budgets(march).expect("readable");
    assert_eq!(planned.len(), 1, "the key is folded, as every label is");
    assert_eq!(planned[0].amount().minor_units(), 1_000_000);

    assert!(
        repository
            .remove_budget(march, "ЕДА ВНЕ ДОМА")
            .expect("removable")
    );
    assert!(
        !repository
            .remove_budget(march, "Еда вне дома")
            .expect("gone")
    );
    assert!(repository.budgets(march).expect("readable").is_empty());
    assert_eq!(
        repository.budgets(march.next()).expect("readable").len(),
        1,
        "April was never touched"
    );
}

#[test]
fn a_budget_keeps_the_currency_it_was_planned_in() {
    let repository = SqliteStore::in_memory().expect("in-memory database opens");
    let march = Month::parse("2026-03").expect("a month");

    repository
        .set_budget(
            &Budget::new(
                march,
                "Еда вне дома",
                Money::from_minor_units(1_000_000, currency("RUB")),
            )
            .expect("a budget"),
        )
        .expect("storable");

    // Reading it back says roubles however the accounts are read now: a plan
    // is a decision somebody made, not a figure to be restated.
    let planned = repository.budgets(march).expect("readable");
    assert_eq!(planned[0].amount().currency(), currency("RUB"));
}

#[test]
fn a_budget_may_be_negative_because_a_group_may_cost_less_than_nothing() {
    let repository = SqliteStore::in_memory().expect("in-memory database opens");
    let march = Month::parse("2026-03").expect("a month");

    repository
        .set_budget(
            &Budget::new(
                march,
                "Общие расходы",
                Money::from_minor_units(-50_000, currency("RUB")),
            )
            .expect("a plan can run either way"),
        )
        .expect("storable");

    assert_eq!(
        repository.budgets(march).expect("readable")[0]
            .amount()
            .minor_units(),
        -50_000
    );
}

#[test]
fn a_category_belongs_to_one_group_and_follows_its_rename() {
    let repository = SqliteStore::in_memory().expect("in-memory database opens");
    let member = |group, category| CategoryGroup::new(group, category).expect("a membership");
    repository
        .assign(&member("Еда вне дома", "Кафе"))
        .expect("storable");
    repository
        .assign(&member("Еда вне дома", "Рестораны"))
        .expect("storable");

    // Assigning it again moves it rather than putting it in both.
    repository
        .assign(&member("Развлечения", "кафе"))
        .expect("storable");
    let grouping = Grouping::new(repository.groups().expect("readable"));
    assert_eq!(grouping.len(), 2);
    assert_eq!(grouping.group_of("Кафе"), Some("Развлечения"));

    // A renamed category keeps its place in whatever group it was in.
    assert_eq!(
        repository
            .regroup(&alias("Рестораны", "Рестораны и бары"))
            .expect("movable"),
        1
    );
    let grouping = Grouping::new(repository.groups().expect("readable"));
    assert_eq!(grouping.group_of("Рестораны и бары"), Some("Еда вне дома"));
    assert_eq!(grouping.group_of("Рестораны"), None);

    assert!(repository.unassign("КАФЕ").expect("removable"));
    assert!(!repository.unassign("Кафе").expect("already out"));
    assert_eq!(repository.groups().expect("readable").len(), 1);
}

#[test]
fn merging_two_categories_leaves_one_membership() {
    let repository = SqliteStore::in_memory().expect("in-memory database opens");
    let member = |group, category| CategoryGroup::new(group, category).expect("a membership");
    repository
        .assign(&member("Еда вне дома", "Кафе"))
        .expect("storable");
    repository
        .assign(&member("Еда вне дома", "Кофейни"))
        .expect("storable");

    repository
        .regroup(&alias("Кофейни", "Кафе"))
        .expect("movable");

    // The primary key is what holds "one category, one group", so a merge
    // cannot leave two rows claiming the same category.
    let grouping = Grouping::new(repository.groups().expect("readable"));
    assert_eq!(grouping.len(), 1);
    assert_eq!(grouping.group_of("Кафе"), Some("Еда вне дома"));
}

#[test]
fn renaming_a_group_carries_its_plans_and_adds_them_on_a_merge() {
    let repository = SqliteStore::in_memory().expect("in-memory database opens");
    let march = Month::parse("2026-03").expect("a month");
    let rub = currency("RUB");
    let plan = |month, group, minor| {
        Budget::new(month, group, Money::from_minor_units(minor, rub)).expect("a budget")
    };
    repository
        .set_budget(&plan(march, "Кафе и бары", 1_000_000))
        .expect("storable");
    repository
        .set_budget(&plan(march, "Еда вне дома", 1_500_000))
        .expect("storable");
    // April has the old name only, so there is nothing to add it to.
    repository
        .set_budget(&plan(march.next(), "Кафе и бары", 800_000))
        .expect("storable");

    let moved = repository
        .rebudget("Кафе и бары", "Еда вне дома")
        .expect("movable");

    assert_eq!(moved, 2, "both months moved");
    let march_plans = repository.budgets(march).expect("readable");
    assert_eq!(march_plans.len(), 1, "two groups are now one");
    assert_eq!(
        march_plans[0].amount().minor_units(),
        2_500_000,
        "and what was planned for each is planned for the result"
    );
    let april_plans = repository.budgets(march.next()).expect("readable");
    assert_eq!(april_plans[0].group(), "Еда вне дома");
    assert_eq!(april_plans[0].amount().minor_units(), 800_000);
}

#[test]
fn two_budgets_in_two_currencies_are_not_merged_behind_a_rate() {
    let repository = SqliteStore::in_memory().expect("in-memory database opens");
    let march = Month::parse("2026-03").expect("a month");
    repository
        .set_budget(
            &Budget::new(
                march,
                "Кафе и бары",
                Money::from_minor_units(1_000_000, currency("RUB")),
            )
            .expect("a budget"),
        )
        .expect("storable");
    repository
        .set_budget(
            &Budget::new(
                march,
                "Еда вне дома",
                Money::from_minor_units(10_000, currency("EUR")),
            )
            .expect("a budget"),
        )
        .expect("storable");

    let error = repository
        .rebudget("Кафе и бары", "Еда вне дома")
        .expect_err("these cannot be added");

    assert!(error.to_string().contains("two currencies"), "{error}");
    // And nothing moved: the transaction rolled back, so both plans stand.
    assert_eq!(repository.budgets(march).expect("readable").len(), 2);
}
#[test]
fn the_currency_setting_is_carried_over_under_its_new_name() {
    let path = std::env::temp_dir().join(format!("bms-v8-{}.sqlite", std::process::id()));
    let _ = std::fs::remove_file(&path);
    {
        // A database as version 8 left it: the setting under its old key.
        let store = SqliteStore::open(&path).expect("a database");
        store.set_setting("main_currency", None).expect("storable");
        let connection = rusqlite::Connection::open(&path).expect("openable");
        // Wound back to what v8 really looked like: the setting under its old
        // key and no budgets table at all, so migration 9 has work to do.
        connection
            .execute_batch(
                "DROP TABLE budgets;
                 DROP TABLE category_groups;
                 DROP TABLE monthly_income;
                 DELETE FROM settings;
                 INSERT INTO settings (key, value, updated_at)
                 VALUES ('report_currency', 'EUR', datetime('now'));
                 PRAGMA user_version = 8;",
            )
            .expect("the old shape is writable");
    }

    let store = SqliteStore::open(&path).expect("it migrates on open");

    assert_eq!(
        store.setting("main_currency").expect("readable"),
        Some("EUR".to_owned()),
        "the choice survives the rename of the key"
    );
    assert_eq!(store.setting("report_currency").expect("readable"), None);
    for suffix in ["", "-wal", "-shm"] {
        let _ = std::fs::remove_file(format!("{}{suffix}", path.display()));
    }
}

#[test]
fn a_backup_is_a_database_of_its_own() {
    let repository = populated();
    let path = std::env::temp_dir().join(format!("bms-backup-{}.sqlite", std::process::id()));
    let _ = std::fs::remove_file(&path);

    repository.backup(&path).expect("the copy is writable");

    // Openable on its own, holding what the original held.
    let copy = SqliteStore::open(&path).expect("the copy is a database");
    assert_eq!(
        copy.list(&TransactionQuery::default())
            .expect("listing works")
            .len(),
        4
    );
    // A second backup of the same name is refused rather than overwriting one.
    let error = repository
        .backup(&path)
        .expect_err("a backup never replaces a backup");
    assert!(error.to_string().contains("exists"), "{error}");

    drop(copy);
    for suffix in ["", "-wal", "-shm"] {
        let _ = std::fs::remove_file(format!("{}{suffix}", path.display()));
    }
}
