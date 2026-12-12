use std::collections::HashMap;
use std::path::{Path, PathBuf};

use bms_adapters::{FileStatementReader, SqliteStore, UniversalCsvParser};

use bms_app::{
    Binding, CategorizeTransactions, CategoryRuleRepository, CategoryVocabularyRepository, Field,
    ImportPlan, ImportStatements, ManageRules, QueryTransactions, Removal, Renaming,
    ReviewCategories, SilentProgress, SummaryDimension, SummaryQuery, TransactionQuery,
    TransactionRepository,
};
use bms_domain::{Matching, Source};

struct TempDatabase {
    path: PathBuf,
}

impl TempDatabase {
    fn new(name: &str) -> Self {
        let path = std::env::temp_dir().join(format!("bms-{}-{name}.db", std::process::id()));
        let _ = std::fs::remove_file(&path);
        Self { path }
    }

    fn statement(&self) -> PathBuf {
        let path = self.path.with_extension("csv");
        std::fs::write(&path, SMALL_BankA).expect("the statement is writable");
        path
    }
}

impl Drop for TempDatabase {
    fn drop(&mut self) {
        for suffix in ["", "-wal", "-shm"] {
            let _ = std::fs::remove_file(format!("{}{suffix}", self.path.display()));
        }
        let _ = std::fs::remove_file(self.path.with_extension("csv"));
    }
}

const SMALL_BankA: &str = "\
Дата и время отображения по счёту,Дата и время совершения,Тип операции,Описание,Сумма в валюте операции,Сумма в валюте счёта,Остаток после операции,Город,МСС категория
30.06.2026 09:21:45,30.06.2026 09:21:45,Капитализация по вкладу,-,0.00 EUR,0.00 EUR,0.00 EUR,-,-
20.07.2026 17:18:31,18.07.2026 09:52:26,Зачисление на счет,BANK P2P TRANSFER,50.00 EUR,50.00 EUR,50.00 EUR,REGION NORTH,6012
20.07.2026 17:18:31,18.07.2026 10:11:44,Зачисление на счет,BANK P2P TRANSFER,250.00 EUR,250.00 EUR,300.00 EUR,REGION NORTH,6012
22.07.2026 15:00:00,19.07.2026 10:15:00,Безналичная оплата,MARKETPAY*FRESH,- 600000.00 VND,- 20.00 EUR,280.00 EUR,SOME CITY,9399
23.07.2026 14:10:03,20.07.2026 11:20:00,Безналичная оплата,MARKETPAY*FRESH,- 600000.00 VND,- 20.00 EUR,263.33 EUR,SOME CITY,9399
";

fn example(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../data_examples")
        .join(name)
}

fn column(name: &str) -> Binding {
    Binding::Column(name.to_owned())
}

fn sample_plan() -> ImportPlan {
    ImportPlan::new(
        Some(Source::new("sample").expect("a labelled source")),
        HashMap::from([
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
        ]),
    )
}

fn demo_plan() -> ImportPlan {
    ImportPlan::new(
        Some(Source::new("demo").expect("a labelled source")),
        HashMap::from([
            (Field::OccurredAt, column("Дата и время совершения")),
            (Field::BookedAt, column("Дата и время отображения по счету")),
            (Field::Amount, column("Сумма в валюте счёта")),
            (Field::OriginalAmount, column("Сумма в валюте операции")),
            (Field::Description, column("Описание")),
            (Field::OperationType, column("Тип операции")),
            (Field::City, column("Город")),
            (Field::Mcc, column("МСС категория")),
        ]),
    )
}

fn import_samples(database: &Path) -> (usize, usize) {
    let repository = SqliteStore::open(database).expect("database opens");
    let reader = FileStatementReader::new();
    let parser = UniversalCsvParser::new();
    let import = ImportStatements::new(&reader, &parser, &repository, &SilentProgress);

    let sample = import
        .execute(&sample_plan(), &[example("sample_statement.csv")])
        .expect("the BankT sample imports");
    let demo = import
        .execute(&demo_plan(), &[example("card_initial.csv")])
        .expect("the BankA-Bank sample imports");

    assert!(sample.is_complete() && demo.is_complete());
    (
        sample.inserted + demo.inserted,
        sample.duplicates + demo.duplicates,
    )
}

#[test]
fn importing_the_samples_twice_stores_them_once() {
    let database = TempDatabase::new("twice");

    let first = import_samples(&database.path);
    let second = import_samples(&database.path);

    assert_eq!(first, (146, 0));
    assert_eq!(second, (0, 146));

    let repository = SqliteStore::open(&database.path).expect("database reopens");
    let stored = QueryTransactions::new(&repository)
        .list(&TransactionQuery::default())
        .expect("listing works");
    assert_eq!(stored.len(), 146);
    let newest = &stored[0];
    assert_eq!(
        newest.source(),
        &Source::new("demo").expect("a labelled source")
    );
    assert_eq!(newest.description(), "MARKETPAY FRESH-09");
    assert!(newest.booked_at().is_some(), "nothing pending was stored");
    let oldest = stored.last().expect("the samples are not empty");
    assert_eq!(oldest.amount().to_string(), "0.00 EUR");
    assert_eq!(oldest.description(), "-");
    assert_eq!(
        oldest.operation_type(),
        Some("Капитализация по вкладу"),
        "the bank's own name for the row"
    );
}

#[test]
fn summarising_the_samples_keeps_currencies_apart() {
    let database = TempDatabase::new("summary");
    import_samples(&database.path);

    let repository = SqliteStore::open(&database.path).expect("database reopens");
    let query = QueryTransactions::new(&repository);

    let everything = query
        .summarize(&SummaryQuery {
            filter: TransactionQuery::default(),
            group_by: SummaryDimension::Source,
        })
        .expect("summary works");
    assert_eq!(
        everything.totals.len(),
        2,
        "roubles and euro are never added together"
    );
    let roubles = everything
        .totals
        .iter()
        .find(|total| total.currency.as_str() == "RUB")
        .expect("a rouble total exists");
    assert_eq!(roubles.income_minor, 7_764_019);
    assert_eq!(roubles.expense_minor, 4_150_000);

    let spending = query
        .summarize(&SummaryQuery {
            filter: TransactionQuery::default(),
            group_by: SummaryDimension::Category,
        })
        .expect("summary works");
    let transfers = spending
        .rows
        .iter()
        .find(|row| row.group == "Переводы")
        .expect("the transfers are kept under their own label");
    assert_eq!(transfers.count, 3);
    assert!(
        !spending.rows.iter().any(|row| row.group == "Кафе"),
        "no category arrived that the statements did not carry"
    );
}

fn import_sample(database: &Path) -> bms_app::ImportReport {
    let repository = SqliteStore::open(database).expect("database opens");
    let reader = FileStatementReader::new();
    let parser = UniversalCsvParser::new();
    let categorize = CategorizeTransactions::new(&repository, &repository);
    ImportStatements::new(&reader, &parser, &repository, &SilentProgress)
        .with_categories(&categorize)
        .execute(&sample_plan(), &[example("sample_statement.csv")])
        .expect("the BankT sample imports")
}

fn import_demo(database: &TempDatabase) -> bms_app::ImportReport {
    let repository = SqliteStore::open(&database.path).expect("database opens");
    let reader = FileStatementReader::new();
    let parser = UniversalCsvParser::new();
    let categorize = CategorizeTransactions::new(&repository, &repository);
    ImportStatements::new(&reader, &parser, &repository, &SilentProgress)
        .with_categories(&categorize)
        .execute(&demo_plan(), &[database.statement()])
        .expect("the statement imports")
}

#[test]
fn rules_written_after_an_import_decide_it_on_the_next_one() {
    let database = TempDatabase::new("categories");
    let first = import_demo(&database);
    let categories = first.categories.expect("the categoriser ran");

    assert_eq!(first.inserted, 5);
    assert!(!categories.is_complete());
    assert_eq!(
        categories.unresolved.len(),
        3,
        "three descriptions nothing covers"
    );

    let repository = SqliteStore::open(&database.path).expect("database reopens");
    let manage = ManageRules::new(&repository, &repository, &repository);
    manage
        .set(
            "bank p2p transfer",
            "Переводы",
            Matching::Literal,
        )
        .expect("both sides are filled");
    manage
        .set(
            r#"description like "MARKETPAY\*.*""#,
            "Путешествия",
            Matching::Condition,
        )
        .expect("a condition that reads");
    manage
        .set("-", "Проценты", Matching::Literal)
        .expect("a rule may name the placeholder description");

    let second = import_demo(&database);
    let categories = second.categories.expect("the categoriser ran");
    assert_eq!(second.duplicates, 5);
    assert!(
        categories.is_complete(),
        "the rules cover every description"
    );
    assert!(
        categories.unreviewed.is_empty(),
        "and nothing came uncategorised"
    );

    let stored = QueryTransactions::new(&repository)
        .list(&TransactionQuery::default())
        .expect("listing works");
    let labels: Vec<Option<&str>> = stored
        .iter()
        .map(bms_domain::Transaction::category)
        .collect();
    assert_eq!(
        labels,
        [
            Some("Путешествия"),
            Some("Путешествия"),
            Some("Переводы"),
            Some("Переводы"),
            Some("Проценты"),
        ]
    );
}

#[test]
fn editing_a_rule_recategorises_history() {
    let database = TempDatabase::new("rules");
    import_demo(&database);

    let repository = SqliteStore::open(&database.path).expect("database reopens");
    let manage = ManageRules::new(&repository, &repository, &repository);

    let change = manage
        .set("marketpay*fresh", "перевод", Matching::Literal)
        .expect("both sides are filled");
    assert_eq!(change.rule.category(), "перевод");
    assert_eq!(
        change.updated, 2,
        "both Vietnamese payments were re-categorised"
    );

    let change = manage
        .set("MARKETPAY*FRESH", "Подписки", Matching::Literal)
        .expect("both sides are filled");
    assert_eq!(change.rule.category(), "Подписки");
    assert_eq!(change.updated, 2);

    let stored = repository
        .list(&TransactionQuery::default())
        .expect("listing works");
    assert_eq!(stored[0].category(), Some("Подписки"));
    assert_eq!(
        stored[2].category(),
        None,
        "the rows no rule names are left alone"
    );

    let rules = manage.list().expect("the map is readable");
    assert_eq!(rules.len(), 1, "one description, replaced twice");
    assert!(
        manage
            .remove("MARKETPAY*FRESH", Matching::Literal)
            .expect("the map is writable")
    );
    assert!(manage.list().expect("the map is readable").is_empty());
    assert_eq!(
        repository
            .list(&TransactionQuery::default())
            .expect("listing works")[0]
            .category(),
        Some("Подписки")
    );
}

#[test]
fn forgetting_a_rule_hands_its_rows_to_the_rule_that_remains() {
    let database = TempDatabase::new("redecide");
    import_demo(&database);
    let repository = SqliteStore::open(&database.path).expect("database reopens");
    let manage = ManageRules::new(&repository, &repository, &repository);

    manage
        .set(
            "BANK P2P TRANSFER",
            "Переводы",
            Matching::Literal,
        )
        .expect("both sides are filled");
    let change = manage
        .set(
            r#"description like "BANK P2P.*""#,
            "Поступления",
            Matching::Condition,
        )
        .expect("a condition that reads");
    assert_eq!(
        change.updated, 0,
        "the named description is the stronger decision"
    );

    assert!(
        manage
            .remove("BANK P2P TRANSFER", Matching::Literal)
            .expect("the map is writable")
    );

    let stored = repository
        .list(&TransactionQuery::default())
        .expect("listing works");
    let moved: Vec<Option<&str>> = stored
        .iter()
        .filter(|row| row.description() == "BANK P2P TRANSFER")
        .map(bms_domain::Transaction::category)
        .collect();
    assert_eq!(moved, [Some("Поступления"), Some("Поступления")]);
}

#[test]
fn an_unanswerable_import_reports_what_it_could_not_categorise() {
    let database = TempDatabase::new("unanswered");

    let report = import_demo(&database);
    let categories = report.categories.expect("the categoriser ran");

    assert_eq!(report.inserted, 5, "the transactions are stored either way");
    assert!(!categories.is_complete());
    assert_eq!(categories.unresolved.len(), 3);
    assert!(
        categories
            .unresolved
            .contains(&"MARKETPAY*FRESH".to_owned())
    );

    let repository = SqliteStore::open(&database.path).expect("database reopens");
    assert!(repository.all().expect("the map is readable").is_empty());
    assert!(
        CategoryVocabularyRepository::categories(&repository)
            .expect("readable")
            .is_empty()
    );
}

#[test]
fn the_report_lists_what_the_banks_left_undecided() {
    let database = TempDatabase::new("unreviewed");
    import_samples(&database.path);
    let store = SqliteStore::open(&database.path).expect("database reopens");

    let pending = ReviewCategories::new(&store, &store, &store, &store)
        .report()
        .expect("readable");
    let labels: Vec<(&str, u64)> = pending
        .unreviewed
        .iter()
        .map(|group| (group.label(), group.transactions))
        .collect();
    assert_eq!(
        labels,
        [
            ("Переводы", 3),
            ("Зарплата", 1),
            ("Проценты", 1),
            ("Супермаркеты", 1),
        ],
        "most used first"
    );

    let renamed = ReviewCategories::new(&store, &store, &store, &store)
        .rename("Супермаркеты", "Продукты")
        .expect("both sides are filled");
    let Renaming::Label(change) = renamed else {
        panic!("a bank label is pointed at a category, not renamed as one")
    };
    assert_eq!(change.updated, 1);

    let settled = ReviewCategories::new(&store, &store, &store, &store)
        .report()
        .expect("readable");
    assert_eq!(settled.unreviewed.len(), 3);
    assert_eq!(settled.categories.len(), 1);

    let repeat = import_sample(&database.path);
    let categories = repeat.categories.expect("the categoriser ran");
    assert_eq!(repeat.duplicates, 6, "nothing new was stored");
    assert_eq!(categories.unified, 1, "Супермаркеты arrived as Продукты");
    assert_eq!(categories.assigned, 0, "no rule covers anything yet");
    assert_eq!(
        categories.unreviewed.len(),
        3,
        "the other labels are still waiting"
    );
}

#[test]
fn a_merge_under_the_wrong_name_can_be_renamed_afterwards() {
    let database = TempDatabase::new("rename");
    import_samples(&database.path);
    let store = SqliteStore::open(&database.path).expect("database reopens");
    let review = ReviewCategories::new(&store, &store, &store, &store);
    let rules = ManageRules::new(&store, &store, &store);
    rules
        .set("Маркет", "Супермаркеты", Matching::Literal)
        .expect("a rule is settable");

    let renaming = review
        .rename("Зарплата", "Супермаркеты")
        .expect("both sides are filled");
    assert!(
        matches!(renaming, Renaming::Label(_)),
        "a label nobody approved is a label, not a category"
    );

    let renaming = review
        .rename("Супермаркеты", "Продукты")
        .expect("both sides are filled");

    let Renaming::Category(renamed) = renaming else {
        panic!("an approved category is renamed, not aliased")
    };
    assert!(!renamed.merged, "nothing was approved as Продукты before");
    assert_eq!(renamed.labels, 3, "both labels and the new name");
    assert_eq!(renamed.updated, 2, "the rows of both labels");
    assert_eq!(renamed.rules, 1, "the rule follows its category");
    assert_eq!(
        rules.list().expect("readable")[0].category(),
        "Продукты",
        "no rule is left writing a label nobody approved"
    );

    let settled = review.report().expect("readable");
    let approved: Vec<(&str, u64)> = settled
        .categories
        .iter()
        .map(|entry| (entry.category.name(), entry.transactions))
        .collect();
    assert_eq!(approved, [("Продукты", 2)]);
    let repeat = import_sample(&database.path);
    let categories = repeat.categories.expect("the categoriser ran");
    assert_eq!(
        categories.unified, 2,
        "Супермаркеты and Зарплата both folded onto Продукты"
    );

    let removal = review.remove("зарплата").expect("readable");
    assert!(matches!(removal, Removal::Alias(_)));

    let Removal::Category(removed) = review.remove("Продукты").expect("readable") else {
        panic!("an approved category is removed as a category")
    };
    assert_eq!(removed.transactions, 2);
    assert_eq!(removed.rules.len(), 1, "the rule would write it back");
    let reopened = review.report().expect("readable");
    assert!(reopened.categories.is_empty());
    assert_eq!(
        reopened
            .unreviewed
            .iter()
            .map(|group| (group.label(), group.transactions))
            .collect::<Vec<(&str, u64)>>(),
        [("Переводы", 3), ("Продукты", 2), ("Проценты", 1)],
        "the history is untouched; its labels simply stopped resolving"
    );
}
