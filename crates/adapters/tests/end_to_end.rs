//! End-to-end test of the import use case with the real adapters: file system
//! reader, both statement parsers and a SQLite database on disk.

use std::path::{Path, PathBuf};

use bms_adapters::{CardCsvParser, FileStatementReader, SqliteStore, WalletCsvParser};
use std::collections::VecDeque;
use std::sync::Mutex;

use bms_app::{
    CategorizeTransactions, CategoryAnswer, CategoryPrompt, CategoryRequest,
    CategoryRuleRepository, CategoryVocabularyRepository, ImportStatements, LabelDecision,
    LabelReview, ManageRules, ParserRegistry, PromptError, QueryTransactions, Removal, Renaming,
    ReviewCategories, SilentProgress, SilentPrompt, SummaryDimension, SummaryQuery,
    TransactionQuery, TransactionRepository,
};
use bms_domain::{Matching, Source};

/// A database path of its own for each test, removed when the guard drops.
struct TempDatabase {
    path: PathBuf,
}

impl TempDatabase {
    /// Reserve a unique path in the system temporary directory.
    fn new(name: &str) -> Self {
        let path = std::env::temp_dir().join(format!("bms-{}-{name}.db", std::process::id()));
        let _ = std::fs::remove_file(&path);
        Self { path }
    }

    /// Write [`SMALL_BankA`] beside the database and return its path.
    fn statement(&self) -> PathBuf {
        let path = self.path.with_extension("csv");
        std::fs::write(&path, SMALL_BankA).expect("the statement is writable");
        path
    }
}

impl Drop for TempDatabase {
    fn drop(&mut self) {
        // Write-ahead logging leaves two side files next to the database.
        for suffix in ["", "-wal", "-shm"] {
            let _ = std::fs::remove_file(format!("{}{suffix}", self.path.display()));
        }
        let _ = std::fs::remove_file(self.path.with_extension("csv"));
    }
}

/// A five record BankA-Bank statement, written next to the test database.
///
/// The sample export in `data_examples/` is a whole quarter: the parser is
/// held to it in `example_statements.rs`, while the use cases here want a
/// statement small enough to answer every question about by hand. These are
/// its first five rows, header and all.
const SMALL_BankA: &str = "\
Дата и время отображения по счёту,Дата и время совершения,Тип операции,Описание,Сумма в валюте операции,Сумма в валюте счёта,Остаток после операции,Город,МСС категория
30.06.2026 09:21:45,30.06.2026 09:21:45,Капитализация по вкладу,-,0.00 EUR,0.00 EUR,0.00 EUR,-,-
20.07.2026 17:18:31,18.07.2026 09:52:26,Зачисление на счет,BANK P2P TRANSFER,50.00 EUR,50.00 EUR,50.00 EUR,REGION NORTH,6012
20.07.2026 17:18:31,18.07.2026 10:11:44,Зачисление на счет,BANK P2P TRANSFER,250.00 EUR,250.00 EUR,300.00 EUR,REGION NORTH,6012
22.07.2026 15:00:00,19.07.2026 10:15:00,Безналичная оплата,MARKETPAY*FRESH,- 600000.00 VND,- 20.00 EUR,280.00 EUR,SOME CITY,9399
23.07.2026 14:10:03,20.07.2026 11:20:00,Безналичная оплата,MARKETPAY*FRESH,- 600000.00 VND,- 20.00 EUR,263.33 EUR,SOME CITY,9399
";

/// Path of a sample export shipped with the repository.
fn example(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../data_examples")
        .join(name)
}

/// Import both sample statements into `database`, returning the totals.
fn import_samples(database: &Path) -> (usize, usize) {
    let repository = SqliteStore::open(database).expect("database opens");
    let reader = FileStatementReader::new();
    let parsers = ParserRegistry::new()
        .with(Box::new(WalletCsvParser::new()))
        .with(Box::new(CardCsvParser::new()));
    let import = ImportStatements::new(&reader, &parsers, &repository, &SilentProgress);

    let sample = import
        .execute(Source::sample(), &[example("sample_statement.csv")])
        .expect("the BankT sample imports");
    let demo = import
        .execute(Source::demo(), &[example("card_initial.csv")])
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

    // Six BankT rows, and the BankA quarter but for the ten operations the
    // bank had not settled when the statement was taken.
    assert_eq!(first, (146, 0));
    assert_eq!(second, (0, 146));

    let repository = SqliteStore::open(&database.path).expect("database reopens");
    let stored = QueryTransactions::new(&repository)
        .list(&TransactionQuery::default())
        .expect("listing works");
    assert_eq!(stored.len(), 146);
    // Newest first, across both banks. The newest of all is the last payment
    // the bank had settled; the days after it are the ones it was still
    // processing, which no statement has booked yet.
    let newest = &stored[0];
    assert_eq!(newest.source(), &Source::demo());
    assert_eq!(newest.description(), "MARKETPAY FRESH-09");
    assert!(newest.booked_at().is_some(), "nothing pending was stored");
    // The oldest is the deposit's interest, the first row of the quarter.
    let oldest = stored.last().expect("the samples are not empty");
    assert_eq!(oldest.amount().to_string(), "0.00 EUR");
    assert_eq!(oldest.description(), "Капитализация по вкладу");
}

#[test]
fn summarising_the_samples_keeps_currencies_and_transfers_apart() {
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
    // The two 40 000 RUB legs of the transfer between own accounts cancel out.
    assert_eq!(roubles.income_minor, 7_764_019);
    assert_eq!(roubles.expense_minor, 4_150_000);

    let spending = query
        .summarize(&SummaryQuery {
            filter: TransactionQuery {
                analytics_only: true,
                ..TransactionQuery::default()
            },
            group_by: SummaryDimension::Category,
        })
        .expect("summary works");
    // The only analytics-relevant transfer in the sample carries a payment
    // message, so it is categorised by that message rather than as "Переводы".
    assert!(
        !spending.rows.iter().any(|row| row.group == "Переводы"),
        "the transfer label was replaced by the message"
    );
    let cafe = spending
        .rows
        .iter()
        .find(|row| row.group == "Кафе")
        .expect("the message became the category");
    assert_eq!(cafe.count, 1, "own-account transfers drop out of analytics");
    assert_eq!(cafe.expense_minor, 90_000);
}

/// Prompt that replays prepared answers and decisions, in order.
#[derive(Default)]
struct ScriptedPrompt {
    answers: Mutex<VecDeque<String>>,
    decisions: Mutex<VecDeque<LabelDecision>>,
    asked: Mutex<Vec<String>>,
}

impl ScriptedPrompt {
    /// A prompt that answers category questions with `answers`.
    fn new(answers: &[&str]) -> Self {
        Self {
            answers: Mutex::new(answers.iter().map(|answer| (*answer).to_owned()).collect()),
            ..Self::default()
        }
    }

    /// Add label decisions, replayed in order.
    fn reviewing(self, decisions: Vec<LabelDecision>) -> Self {
        Self {
            decisions: Mutex::new(decisions.into()),
            ..self
        }
    }

    /// Descriptions it was asked about, in order.
    fn asked(&self) -> Vec<String> {
        self.asked
            .lock()
            .expect("the prompt is single threaded")
            .clone()
    }
}

impl CategoryPrompt for ScriptedPrompt {
    fn is_available(&self) -> bool {
        true
    }

    fn ask(&self, request: &CategoryRequest<'_>) -> Result<CategoryAnswer, PromptError> {
        self.asked
            .lock()
            .expect("the prompt is single threaded")
            .push(request.description.to_owned());
        self.answers
            .lock()
            .expect("the prompt is single threaded")
            .pop_front()
            .map(CategoryAnswer::Category)
            .ok_or_else(|| PromptError::Unavailable("the script ran out".to_owned()))
    }

    fn review(&self, _review: &LabelReview<'_>) -> Result<LabelDecision, PromptError> {
        self.decisions
            .lock()
            .expect("the prompt is single threaded")
            .pop_front()
            .ok_or_else(|| PromptError::Unavailable("the script ran out".to_owned()))
    }
}

/// Import the BankT sample with `prompt` deciding the categories.
fn import_sample(database: &Path, prompt: &dyn CategoryPrompt) -> bms_app::ImportReport {
    let repository = SqliteStore::open(database).expect("database opens");
    let reader = FileStatementReader::new();
    let parsers = ParserRegistry::new().with(Box::new(WalletCsvParser::new()));
    let categorize = CategorizeTransactions::new(&repository, &repository, &repository, prompt);
    ImportStatements::new(&reader, &parsers, &repository, &SilentProgress)
        .with_categories(&categorize)
        .execute(Source::sample(), &[example("sample_statement.csv")])
        .expect("the BankT sample imports")
}

/// Import [`SMALL_BankA`] with `prompt` deciding the categories.
fn import_demo(database: &TempDatabase, prompt: &dyn CategoryPrompt) -> bms_app::ImportReport {
    let repository = SqliteStore::open(&database.path).expect("database opens");
    let reader = FileStatementReader::new();
    let parsers = ParserRegistry::new().with(Box::new(CardCsvParser::new()));
    let categorize = CategorizeTransactions::new(&repository, &repository, &repository, prompt);
    ImportStatements::new(&reader, &parsers, &repository, &SilentProgress)
        .with_categories(&categorize)
        .execute(Source::demo(), &[database.statement()])
        .expect("the statement imports")
}

#[test]
fn demo_categories_are_asked_once_and_reused() {
    let database = TempDatabase::new("categories");

    // Three distinct descriptions in the sample: the deposit capitalisation,
    // the two P2P transfers and the two Vietnamese payments.
    let prompt = ScriptedPrompt::new(&["Проценты", "Перевод", "Путешествия"]);
    let first = import_demo(&database, &prompt);
    let categories = first.categories.expect("the categoriser ran");

    assert_eq!(first.inserted, 5);
    assert_eq!(
        categories.learned.len(),
        3,
        "asked once per description, not per row"
    );
    assert!(categories.is_complete());
    assert_eq!(
        categories.updated, 0,
        "nothing was stored before this import"
    );

    let repository = SqliteStore::open(&database.path).expect("database reopens");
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
            Some("Перевод"),
            Some("Перевод"),
            Some("Проценты"),
        ]
    );

    // Re-importing needs no answers at all: the map covers every description.
    let second = import_demo(&database, &SilentPrompt);
    let categories = second.categories.expect("the categoriser ran");
    assert_eq!(second.duplicates, 5);
    assert_eq!(categories.assigned, 5);
    assert!(categories.learned.is_empty());
    assert!(
        categories.is_complete(),
        "an unavailable prompt is never consulted"
    );
}

#[test]
fn editing_a_rule_recategorises_history() {
    let database = TempDatabase::new("rules");
    import_demo(
        &database,
        &ScriptedPrompt::new(&["Проценты", "Перевод", "Путешествия"]),
    );

    let repository = SqliteStore::open(&database.path).expect("database reopens");
    let manage = ManageRules::new(&repository, &repository, &repository);

    // Re-spelled description, and a category already in use typed in the wrong
    // case: the rule still lands on the stored description, and adopts the
    // spelling that is already there.
    let change = manage
        .set("marketpay*fresh", "перевод", Matching::Literal)
        .expect("both sides are filled");
    assert_eq!(change.rule.category(), "Перевод");
    assert_eq!(
        change.updated, 2,
        "both Vietnamese payments were re-categorised"
    );

    // A category nobody has used yet is stored exactly as typed.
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
        Some("Перевод"),
        "other rules are untouched"
    );

    let rules = manage.list().expect("the map is readable");
    assert_eq!(rules.len(), 3);
    assert!(
        manage
            .remove("MARKETPAY*FRESH", Matching::Literal)
            .expect("the map is writable")
    );
    assert_eq!(manage.list().expect("the map is readable").len(), 2);
    // Forgetting a rule leaves the transactions it categorised alone.
    assert_eq!(
        repository
            .list(&TransactionQuery::default())
            .expect("listing works")[0]
            .category(),
        Some("Подписки")
    );
}

#[test]
fn an_unanswerable_import_reports_what_it_could_not_categorise() {
    let database = TempDatabase::new("unanswered");

    let report = import_demo(&database, &SilentPrompt);
    let categories = report.categories.expect("the categoriser ran");

    assert_eq!(report.inserted, 5, "the transactions are stored either way");
    assert!(!categories.is_complete());
    assert_eq!(categories.unresolved.len(), 3);
    assert!(
        categories
            .unresolved
            .contains(&"MARKETPAY*FRESH".to_owned())
    );

    // The map stays empty, so a later interactive import asks again.
    let repository = SqliteStore::open(&database.path).expect("database reopens");
    assert!(repository.all().expect("the map is readable").is_empty());
    assert!(
        CategoryVocabularyRepository::categories(&repository)
            .expect("readable")
            .is_empty()
    );
}

#[test]
fn reviewing_the_sample_labels_settles_them_for_good() {
    let database = TempDatabase::new("normalize");
    // Imported with no categoriser: the BankT rows carry the bank's own
    // labels, exactly the state a first import leaves behind.
    import_samples(&database.path);
    let store = SqliteStore::open(&database.path).expect("database reopens");

    let pending = ReviewCategories::new(&store, &store, &store, &store, &SilentPrompt)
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
            ("Переводы", 2),
            ("Зарплата", 1),
            ("Кафе", 1),
            ("Проценты", 1),
            ("Супермаркеты", 1),
        ],
        "most used first"
    );

    // Переводы means two different things, so it is split by description;
    // the rest are kept as they are, except one merge.
    let prompt = ScriptedPrompt::new(&["Свои счета"]).reviewing(vec![
        LabelDecision::Split,
        LabelDecision::Keep,
        LabelDecision::Keep,
        LabelDecision::Keep,
        LabelDecision::Rename("Продукты".to_owned()),
    ]);
    let review = ReviewCategories::new(&store, &store, &store, &store, &prompt);

    let outcome = review.run().expect("the decisions are usable");

    assert_eq!(prompt.asked(), vec!["Между своими счетами"]);
    assert_eq!(outcome.kept.len(), 3);
    assert_eq!(outcome.renamed.len(), 1);
    assert_eq!(outcome.rules.len(), 1);
    assert_eq!(outcome.updated, 3, "two split rows and one merged row");
    assert!(outcome.skipped.is_empty());

    let settled = review.report().expect("readable");
    assert!(settled.unreviewed.is_empty(), "every label is decided");
    let approved: Vec<&str> = settled
        .categories
        .iter()
        .map(|entry| entry.category.name())
        .collect();
    assert_eq!(
        approved,
        ["Свои счета", "Зарплата", "Кафе", "Продукты", "Проценты"],
        "most used first, then alphabetical"
    );

    // Re-importing the same statement needs no decisions at all: the split
    // rule beats the bank's label, and the merge is applied silently.
    let repeat = import_sample(&database.path, &SilentPrompt);
    let categories = repeat.categories.expect("the categoriser ran");
    assert_eq!(repeat.duplicates, 6, "nothing new was stored");
    assert!(
        categories.unreviewed.is_empty(),
        "no label needs review any more"
    );
    assert!(categories.is_complete());
    assert_eq!(
        categories.assigned, 2,
        "the two own-account transfers took the rule"
    );
    assert_eq!(categories.unified, 1, "Супермаркеты arrived as Продукты");

    let stored = store
        .list(&TransactionQuery::default())
        .expect("listing works");
    let mut labels: Vec<&str> = stored
        .iter()
        .filter_map(bms_domain::Transaction::category)
        .collect();
    labels.sort_unstable();
    assert_eq!(
        labels,
        [
            "Зарплата",
            "Кафе",
            "Продукты",
            "Проценты",
            "Свои счета",
            "Свои счета",
        ]
    );
    assert!(
        stored
            .iter()
            .filter(|row| row.source() == &Source::demo())
            .all(|row| row.category().is_none()),
        "the BankA rows are still uncategorised, having never been asked about"
    );
}

#[test]
fn a_merge_under_the_wrong_name_can_be_renamed_afterwards() {
    let database = TempDatabase::new("rename");
    import_samples(&database.path);
    let store = SqliteStore::open(&database.path).expect("database reopens");
    let review = ReviewCategories::new(&store, &store, &store, &store, &SilentPrompt);
    let rules = ManageRules::new(&store, &store, &store);
    rules
        .set("Маркет", "Супермаркеты", Matching::Literal)
        .expect("a rule is settable");

    // Two labels folded into one category, under the name of the label that
    // happened to be typed first.
    let renaming = review
        .rename("Кафе", "Супермаркеты")
        .expect("both sides are filled");
    assert!(
        matches!(renaming, Renaming::Label(_)),
        "a label nobody approved is a label, not a category"
    );

    // The name that was wanted all along, decided after the merge.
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
    // Both old names still resolve, so a later statement using either lands in
    // the renamed category without asking again.
    let repeat = import_sample(&database.path, &SilentPrompt);
    let categories = repeat.categories.expect("the categoriser ran");
    assert_eq!(categories.unified, 2, "Супермаркеты and Кафе both folded");

    // Forgetting one of those labels leaves the category, and its own rows,
    // alone.
    let removal = review.remove("кафе").expect("readable");
    assert!(matches!(removal, Removal::Alias(_)));

    // Forgetting the category itself puts its labels back up for review
    // without touching a single transaction.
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
        [
            ("Переводы", 2),
            ("Продукты", 2),
            ("Зарплата", 1),
            ("Проценты", 1)
        ],
        "the history is untouched; its labels simply stopped resolving"
    );
}
