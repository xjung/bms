//! Categorisation during an import: the learned rules and the approved
//! vocabulary decide; what neither covers is reported for a decision.

use std::cmp::Reverse;
use std::collections::{HashMap, HashSet};

use bms_domain::{
    Category, CategoryRule, Facts, Fingerprint, Matching, RuleMap, Transaction, Vocabulary,
    label_key,
};
use thiserror::Error;

use crate::ports::{
    CategoryRuleRepository, CategoryVocabularyRepository, RepositoryError, RuleMatch,
    TransactionRepository,
};

/// Failure while categorising.
#[derive(Debug, Error)]
pub enum CategorizationError {
    /// A description, label or category was blank.
    #[error(transparent)]
    Invalid(#[from] bms_domain::CategoryError),
    /// Storage failed.
    #[error(transparent)]
    Repository(#[from] RepositoryError),
    /// A transaction was named by something that is not a fingerprint.
    #[error(transparent)]
    Transaction(#[from] bms_domain::TransactionError),
}

/// A category label a bank supplied that nobody has reviewed yet.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnreviewedLabel {
    /// The label as the statement spelled it.
    pub label: String,
    /// Transactions in this batch carrying it.
    pub transactions: usize,
}

/// What a categorisation pass did.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CategoryOutcome {
    /// Transactions categorised from a rule that already existed.
    pub assigned: usize,
    /// Labels rewritten to the approved spelling of their category.
    pub unified: usize,
    /// Descriptions still without a category, in first-seen order.
    pub unresolved: Vec<String>,
    /// Bank labels in this batch that still need reviewing, most used first.
    pub unreviewed: Vec<UnreviewedLabel>,
}

impl CategoryOutcome {
    /// Whether every description ended up with a category.
    #[must_use]
    pub fn is_complete(&self) -> bool {
        self.unresolved.is_empty()
    }
}

/// Assign categories to freshly parsed transactions.
///
/// A transaction's category is decided in this order:
///
/// 1. a learned rule for its description — or a condition it satisfies —
///    which is a decision the account owner made, and so outranks anything
///    the bank says;
/// 2. the label the statement supplied, resolved through the approved
///    vocabulary, so a label that has been renamed or merged arrives as the
///    approved name.
///
/// Anything neither covers keeps no category: the descriptions are reported
/// as `unresolved` and the bare bank labels as `unreviewed`, for a rule to be
/// written about them later.
pub struct CategorizeTransactions<'a> {
    rules: &'a dyn CategoryRuleRepository,
    vocabulary: &'a dyn CategoryVocabularyRepository,
}

impl<'a> CategorizeTransactions<'a> {
    /// Wire the use case to its ports.
    #[must_use]
    pub const fn new(
        rules: &'a dyn CategoryRuleRepository,
        vocabulary: &'a dyn CategoryVocabularyRepository,
    ) -> Self {
        Self { rules, vocabulary }
    }

    /// Categorise `transactions` in place.
    ///
    /// # Errors
    ///
    /// Returns [`CategorizationError`] if the maps cannot be read. A
    /// description nothing covers is not an error: it is reported as
    /// unresolved instead.
    pub fn apply(
        &self,
        transactions: &mut [Transaction],
    ) -> Result<CategoryOutcome, CategorizationError> {
        let vocabulary = Vocabulary::new(self.vocabulary.categories()?, self.vocabulary.aliases()?);
        let rules = RuleMap::new(self.rules.all()?);
        let mut outcome = CategoryOutcome::default();
        resolve(transactions, &rules, &vocabulary, &mut outcome);
        Ok(outcome)
    }
}

/// Apply rules and the vocabulary to every row, and report the gaps.
///
/// A row the rules claim is assigned; a row carrying a label the vocabulary
/// resolves is rewritten to the approved spelling; everything else is counted
/// under the description nothing covered, or under the bare bank label.
fn resolve(
    transactions: &mut [Transaction],
    rules: &RuleMap,
    vocabulary: &Vocabulary,
    outcome: &mut CategoryOutcome,
) {
    // Folded keys of the descriptions already reported, so one description is
    // reported once whatever its spellings.
    let mut asked: HashSet<String> = HashSet::new();
    // Positions in `unreviewed` by folded label, so the spellings of one label
    // count together.
    let mut seen: HashMap<String, usize> = HashMap::new();
    let mut unreviewed: Vec<UnreviewedLabel> = Vec::new();

    for transaction in transactions.iter_mut() {
        // Bound before mutating: this borrow of the transaction ends here.
        let ruled = rules
            .category_for(&Facts::of(transaction))
            .map(str::to_owned);
        if let Some(category) = ruled {
            if transaction.category() != Some(category.as_str()) {
                transaction.set_category(Some(category));
                outcome.assigned += 1;
            }
            continue;
        }

        let Some(label) = transaction.category().map(str::to_owned) else {
            if asked.insert(label_key(transaction.description())) {
                outcome
                    .unresolved
                    .push(transaction.description().to_owned());
            }
            continue;
        };
        match vocabulary.resolve(&label) {
            Some(approved) => {
                if approved != label {
                    transaction.set_category(Some(approved.to_owned()));
                    outcome.unified += 1;
                }
            }
            None => match seen.get(&label_key(&label)) {
                Some(&at) => unreviewed[at].transactions += 1,
                None => {
                    seen.insert(label_key(&label), unreviewed.len());
                    unreviewed.push(UnreviewedLabel {
                        label,
                        transactions: 1,
                    });
                }
            },
        }
    }
    unreviewed.sort_by_key(|label| Reverse(label.transactions));
    outcome.unreviewed = unreviewed;
}

/// Read and edit the description to category rules.
pub struct ManageRules<'a> {
    rules: &'a dyn CategoryRuleRepository,
    vocabulary: &'a dyn CategoryVocabularyRepository,
    transactions: &'a dyn TransactionRepository,
}

/// What setting a rule did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RuleChange {
    /// The rule as stored, with the category spelling that was actually used.
    pub rule: CategoryRule,
    /// Stored transactions the rules re-decided, the new rule's rows among
    /// them — and any row an earlier change had left behind.
    pub updated: usize,
}

/// What setting a rule *would* do, asked before deciding to.
///
/// Two numbers, not one, and the difference between them is the whole reason
/// this exists: a sentence can be true of a hundred rows and move three,
/// because a stricter rule's rows stay that rule's. A preview reporting only
/// the hundred would be a confident wrong answer about somebody's money.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RulePreview {
    /// The rule as it would be stored.
    pub rule: CategoryRule,
    /// The first matching rows, newest first, up to the limit asked for.
    pub rows: Vec<RuleMatch>,
    /// How many rows the rule's sentence is true of.
    pub matched: usize,
    /// How many of those saving it would actually move.
    pub moving: usize,
    /// Whether this was tried as a description, found nothing, and would
    /// have read as a condition.
    ///
    /// Almost certainly somebody who wrote a sentence and left the box
    /// unticked: the honest answer is still "nothing matches", but saying
    /// only that answers a question they did not ask.
    pub meant_a_condition: bool,
}

impl<'a> ManageRules<'a> {
    /// Wire the use case to its ports.
    #[must_use]
    pub const fn new(
        rules: &'a dyn CategoryRuleRepository,
        vocabulary: &'a dyn CategoryVocabularyRepository,
        transactions: &'a dyn TransactionRepository,
    ) -> Self {
        Self {
            rules,
            vocabulary,
            transactions,
        }
    }

    /// Every rule, ordered by description.
    ///
    /// # Errors
    ///
    /// Returns [`RepositoryError`] if the rules cannot be read.
    pub fn list(&self) -> Result<Vec<CategoryRule>, RepositoryError> {
        self.rules.all()
    }

    /// Map `description` to `category`, then decide the stored history again.
    ///
    /// The category is resolved through the vocabulary, so a name that has
    /// been renamed lands on the rename, and a new name is approved.
    /// `matching` decides whether `description` names one merchant or is a
    /// pattern covering many.
    ///
    /// # Errors
    ///
    /// Returns [`CategorizationError`] if either side is blank, if a pattern
    /// does not compile, or if storage fails.
    pub fn set(
        &self,
        description: &str,
        category: &str,
        matching: Matching,
    ) -> Result<RuleChange, CategorizationError> {
        let mut vocabulary =
            Vocabulary::new(self.vocabulary.categories()?, self.vocabulary.aliases()?);
        let approved = match vocabulary.resolve(category) {
            Some(approved) => Category::new(approved)?,
            None => {
                let approved = vocabulary.approve(category)?;
                self.vocabulary.approve(&approved)?;
                approved
            }
        };

        let rule = CategoryRule::matching(description, approved.name(), matching)?;
        self.rules.save(&rule)?;
        let updated = self.redecide()?;
        Ok(RuleChange { rule, updated })
    }

    /// What [`Self::set`] would do, without doing any of it.
    ///
    /// Nothing is written: a category nobody has approved yet is reported as
    /// it was typed rather than approved into the vocabulary, because testing
    /// a rule must not leave a category behind. A sentence that does not read
    /// fails here exactly as it would on saving, with the word it stopped at.
    ///
    /// # Errors
    ///
    /// Returns [`CategorizationError`] if either side is blank, the condition
    /// does not read, or the store cannot be read.
    pub fn preview(
        &self,
        description: &str,
        category: &str,
        matching: Matching,
        limit: usize,
    ) -> Result<RulePreview, CategorizationError> {
        let vocabulary = Vocabulary::new(self.vocabulary.categories()?, self.vocabulary.aliases()?);
        // Resolved if the vocabulary knows it, taken as typed if not. `set`
        // would approve it; a test has no business adding to the vocabulary
        // of somebody who has not decided yet.
        let approved = vocabulary.resolve(category).unwrap_or(category).to_owned();
        let rule = CategoryRule::matching(description, &approved, matching)?;
        // The rule is not stored, so the map is the rules as they stand; what
        // outranks it is the same question `set` asks after storing it.
        let outranking = RuleMap::new(self.rules.all()?).outranking(&rule);
        let matches = self.transactions.matching(&rule, &outranking, limit)?;
        // A sentence tested as a description matches nothing, and says so
        // without saying why — somebody who wrote a condition and left the
        // box unticked gets a blank answer to a good question. Worth one
        // parse to be able to point at the box.
        let meant_a_condition = matching == Matching::Literal
            && matches.matched == 0
            && bms_domain::Condition::parse(description).is_ok();
        Ok(RulePreview {
            rule,
            rows: matches.rows,
            matched: matches.matched,
            moving: matches.moving,
            meant_a_condition,
        })
    }

    /// Forget the rule for `description`, reporting whether one existed.
    ///
    /// The rows it used to decide are decided again by the rules that remain,
    /// exactly as an import would decide a fresh row; a row no remaining rule
    /// covers keeps the category it carries, because forgetting a decision is
    /// not a decision about that row.
    ///
    /// # Errors
    ///
    /// Returns [`CategorizationError`] if the rules cannot be read or written,
    /// or the history cannot be rewritten.
    pub fn remove(
        &self,
        description: &str,
        matching: Matching,
    ) -> Result<bool, CategorizationError> {
        if !self.rules.remove(description, matching)? {
            return Ok(false);
        }
        self.redecide()?;
        Ok(true)
    }

    /// Decide the category of every stored row the rules cover, again.
    ///
    /// A rule change is a decision about a merchant, and the history follows
    /// it — whichever front door made the change. One pass per rule, each
    /// leaving the rows a stricter rule covers alone, so the rules as a whole
    /// decide in their own order and no row is written twice. A pinned row is
    /// nobody's to move, and a row no rule covers keeps the category it
    /// carries: the vocabulary may have put it there, and nothing here undoes
    /// a decision that is not this one's.
    ///
    /// # Errors
    ///
    /// Returns [`CategorizationError`] if the rules cannot be read or a pass
    /// cannot be written.
    fn redecide(&self) -> Result<usize, CategorizationError> {
        let rules = self.rules.all()?;
        let map = RuleMap::new(rules.clone());
        let mut updated = 0;
        // A rule naming one description is the first thing an import tries,
        // and nothing outranks it; every condition then leaves the rows a
        // stricter rule claims to that rule.
        for rule in rules.iter().filter(|rule| !rule.is_condition()) {
            updated += self.transactions.recategorize(rule, &[])?;
        }
        for rule in rules.iter().filter(|rule| rule.is_condition()) {
            updated += self
                .transactions
                .recategorize(rule, &map.outranking(rule))?;
        }
        Ok(updated)
    }
}

/// Deciding the category of one transaction, rather than of a merchant.
///
/// Everything else in this program decides what a *description* means, which
/// is right almost always and wrong in one situation: the same counterparty
/// sending money twice for different reasons. A friend repaying a debt and the
/// same friend paying for a service arrive with the same wording and cannot be
/// told apart by any rule. Pinning is how that row is settled by hand, and
/// stays settled.
pub struct PinCategory<'a> {
    transactions: &'a dyn TransactionRepository,
    rules: &'a dyn CategoryRuleRepository,
    vocabulary: &'a dyn CategoryVocabularyRepository,
}

/// What pinning one transaction did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PinChange {
    /// The approved category the row now carries.
    pub category: Category,
    /// Whether a transaction with that fingerprint was stored.
    pub found: bool,
}

/// What releasing one transaction did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReleaseChange {
    /// The category the rules decided for the row, when one covers it.
    pub category: Option<String>,
    /// Whether a pinned transaction with that fingerprint was stored.
    pub found: bool,
}

impl<'a> PinCategory<'a> {
    /// Wire the use case to its ports.
    #[must_use]
    pub const fn new(
        transactions: &'a dyn TransactionRepository,
        rules: &'a dyn CategoryRuleRepository,
        vocabulary: &'a dyn CategoryVocabularyRepository,
    ) -> Self {
        Self {
            transactions,
            rules,
            vocabulary,
        }
    }

    /// Set the category of the transaction `fingerprint` names, and keep the
    /// rules off it from now on.
    ///
    /// The category is resolved through the vocabulary exactly as a rule's is,
    /// so a name that has been renamed lands on the rename and a new name is
    /// approved.
    ///
    /// # Errors
    ///
    /// Returns [`CategorizationError`] if the fingerprint is not one, the
    /// category is blank, or storage fails.
    pub fn pin(&self, fingerprint: &str, category: &str) -> Result<PinChange, CategorizationError> {
        let fingerprint = Fingerprint::from_hex(fingerprint)?;
        let mut vocabulary =
            Vocabulary::new(self.vocabulary.categories()?, self.vocabulary.aliases()?);
        let approved = match vocabulary.resolve(category) {
            Some(approved) => Category::new(approved)?,
            None => {
                let approved = vocabulary.approve(category)?;
                self.vocabulary.approve(&approved)?;
                approved
            }
        };
        let found = self
            .transactions
            .pin_category(&fingerprint, approved.name())?;
        Ok(PinChange {
            category: approved,
            found,
        })
    }

    /// Let the rules decide that transaction again.
    ///
    /// Unpinning alone would leave the category a person chose on the row
    /// until the next rule change happened to rewrite it, which is not what
    /// anybody releasing a row means by "back to the rules". So the same
    /// question an import asks is asked here — [`RuleMap::category_for`] over
    /// the row's own [`Facts`] — and the answer written back: a row the rules
    /// cover lands exactly where a fresh import would put it. A row no rule
    /// covers keeps the category it carries, because the bank's own label was
    /// overwritten when it was pinned and giving up a decision is not
    /// inventing one.
    ///
    /// # Errors
    ///
    /// Returns [`CategorizationError`] if the fingerprint is not one or
    /// storage fails.
    pub fn release(&self, fingerprint: &str) -> Result<ReleaseChange, CategorizationError> {
        let fingerprint = Fingerprint::from_hex(fingerprint)?;
        let found = self.transactions.release_category(&fingerprint)?;
        let Some(transaction) = self.transactions.find(&fingerprint)? else {
            return Ok(ReleaseChange {
                category: None,
                found,
            });
        };
        let map = RuleMap::new(self.rules.all()?);
        let Some(ruled) = map
            .category_for(&Facts::of(&transaction))
            .map(str::to_owned)
        else {
            return Ok(ReleaseChange {
                category: None,
                found,
            });
        };
        if transaction.category() != Some(ruled.as_str()) {
            self.transactions.set_category(&fingerprint, &ruled)?;
        }
        Ok(ReleaseChange {
            category: Some(ruled),
            found,
        })
    }
}

#[cfg(test)]
mod tests {
    use bms_domain::{CategoryAlias, CategoryRule, Currency, Matching, Money, Source};
    use time::PrimitiveDateTime;
    use time::macros::datetime;

    use super::*;
    use crate::testing::{
        FakeRuleRepository, FakeTransactionRepository, FakeVocabulary, dated_transaction,
        transaction,
    };

    fn rule(description: &str, category: &str) -> CategoryRule {
        CategoryRule::new(description, category).expect("fixture rule is valid")
    }

    fn category(name: &str) -> Category {
        Category::new(name).expect("fixture category is valid")
    }

    fn alias(label: &str, name: &str) -> CategoryAlias {
        CategoryAlias::new(label, name).expect("fixture alias is valid")
    }

    #[test]
    fn an_existing_rule_categorises_the_batch() {
        let rules = FakeRuleRepository::with_rules(vec![rule("MARKETPAY*FRESH", "Путешествия")]);
        let vocabulary = FakeVocabulary::with(vec![category("Путешествия")], Vec::new());
        let mut batch = vec![
            transaction("MARKETPAY*FRESH", None),
            // Same merchant, re-spelled by a later export.
            dated_transaction(datetime!(2026-07-20 11:20:00), "marketpay*fresh  ", None),
        ];

        let outcome = CategorizeTransactions::new(&rules, &vocabulary)
            .apply(&mut batch)
            .expect("the rules cover both rows");

        assert_eq!(outcome.assigned, 2);
        assert!(outcome.is_complete());
        assert!(outcome.unreviewed.is_empty());
        assert!(
            batch
                .iter()
                .all(|row| row.category() == Some("Путешествия"))
        );
    }

    #[test]
    fn a_rule_outranks_the_label_the_bank_supplied() {
        // Answered once for this merchant, whatever the statement calls it.
        let rules =
            FakeRuleRepository::with_rules(vec![rule("Между своими счетами", "Свои счета")]);
        let vocabulary = FakeVocabulary::with(vec![category("Свои счета")], Vec::new());
        let mut batch = vec![transaction("Между своими счетами", Some("Переводы"))];

        let outcome = CategorizeTransactions::new(&rules, &vocabulary)
            .apply(&mut batch)
            .expect("the rule covers the row");

        assert_eq!(batch[0].category(), Some("Свои счета"));
        assert_eq!(outcome.assigned, 1);
        assert!(
            outcome.unreviewed.is_empty(),
            "the bank's label never reached the transaction"
        );
    }

    #[test]
    fn a_bank_label_is_rewritten_to_its_approved_category() {
        let rules = FakeRuleRepository::default();
        let vocabulary = FakeVocabulary::with(
            vec![category("Продукты")],
            vec![alias("Супермаркеты", "Продукты")],
        );
        let mut batch = vec![
            transaction("Магазин 21", Some("супермаркеты")),
            dated_transaction(datetime!(2026-08-11 18:45:00), "Евроопт", Some("Продукты")),
        ];

        let outcome = CategorizeTransactions::new(&rules, &vocabulary)
            .apply(&mut batch)
            .expect("the vocabulary covers both labels");

        assert_eq!(
            outcome.unified, 1,
            "only the row that needed rewriting counted"
        );
        assert_eq!(batch[0].category(), Some("Продукты"));
        assert_eq!(batch[1].category(), Some("Продукты"));
        assert!(outcome.unreviewed.is_empty());
    }

    #[test]
    fn labels_the_vocabulary_does_not_cover_are_reported() {
        let rules = FakeRuleRepository::default();
        let vocabulary = FakeVocabulary::default();
        let mut batch = vec![
            transaction("Магазин 21", Some("Супермаркеты")),
            dated_transaction(
                datetime!(2026-08-12 10:00:00),
                "Евроопт",
                Some("супермаркеты"),
            ),
            dated_transaction(datetime!(2026-08-13 10:00:00), "Ольга П.", Some("Переводы")),
        ];

        let outcome = CategorizeTransactions::new(&rules, &vocabulary)
            .apply(&mut batch)
            .expect("unreviewed labels are not a failure");

        // Spellings fold together, most used first, and nothing is rewritten.
        assert_eq!(
            outcome.unreviewed,
            vec![
                UnreviewedLabel {
                    label: "Супермаркеты".to_owned(),
                    transactions: 2
                },
                UnreviewedLabel {
                    label: "Переводы".to_owned(),
                    transactions: 1
                },
            ]
        );
        assert_eq!(batch[1].category(), Some("супермаркеты"));
    }

    /// Nothing decides a description the rules and the vocabulary do not
    /// cover, so it is named for a rule to be written about it.
    #[test]
    fn a_description_nothing_covers_is_reported() {
        let rules = FakeRuleRepository::with_rules(vec![rule("Магазин 21", "Продукты")]);
        let vocabulary = FakeVocabulary::with(vec![category("Продукты")], Vec::new());
        let mut batch = vec![
            transaction("Магазин 21", None),
            dated_transaction(datetime!(2026-07-20 11:20:00), "MARKETPAY*FRESH", None),
            dated_transaction(datetime!(2026-07-21 11:20:00), "marketpay*fresh", None),
        ];

        let outcome = CategorizeTransactions::new(&rules, &vocabulary)
            .apply(&mut batch)
            .expect("an unknown description is not a failure");

        assert_eq!(outcome.assigned, 1);
        // Reported once, whatever the spellings.
        assert_eq!(outcome.unresolved, vec!["MARKETPAY*FRESH"]);
        assert!(!outcome.is_complete());
        assert_eq!(batch[0].category(), Some("Продукты"));
        assert_eq!(batch[1].category(), None);
        assert!(rules.all().expect("readable").len() == 1, "nothing learned");
    }

    #[test]
    fn setting_a_rule_by_hand_applies_it_to_history() {
        let rules = FakeRuleRepository::default();
        let vocabulary = FakeVocabulary::default();
        let store = FakeTransactionRepository::with_stored(vec![
            transaction("MARKETPAY*FRESH", None),
            dated_transaction(datetime!(2026-07-20 11:20:00), "marketpay*fresh", None),
            dated_transaction(datetime!(2026-08-11 18:45:00), "Магазин 21", Some("Продукты")),
        ]);
        let manage = ManageRules::new(&rules, &vocabulary, &store);

        let change = manage
            .set("MARKETPAY*FRESH", "Подписки", Matching::Literal)
            .expect("both sides are filled");

        assert_eq!(change.rule.category(), "Подписки");
        assert_eq!(
            change.updated, 2,
            "both spellings of the description matched"
        );
        assert_eq!(manage.list().expect("readable").len(), 1);
        // The category typed by hand is approved, like an answer at import.
        assert_eq!(
            vocabulary.categories().expect("readable"),
            vec![category("Подписки")]
        );

        assert!(
            manage
                .remove("marketpay*fresh", Matching::Literal)
                .expect("readable")
        );
        assert!(
            !manage
                .remove("MARKETPAY*FRESH", Matching::Literal)
                .expect("readable")
        );
        // Forgetting a rule leaves the transactions it categorised alone.
        assert_eq!(store.stored()[0].category(), Some("Подписки"));
    }

    #[test]
    fn a_condition_rule_categorises_every_description_it_covers() {
        let store = FakeTransactionRepository::with_stored(vec![
            transaction("Uber* TRIP-4821", None),
            dated_transaction(
                datetime!(2026-08-12 10:00:00),
                "UBER* TRIP-1096",
                None,
            ),
            dated_transaction(datetime!(2026-08-13 10:00:00), "Магазин 21", None),
        ]);
        let rules = FakeRuleRepository::default();
        let vocabulary = FakeVocabulary::default();
        let manage = ManageRules::new(&rules, &vocabulary, &store);

        let change = manage
            .set(
                r#"description like "Uber\*.*""#,
                "Такси",
                Matching::Condition,
            )
            .expect("a condition that reads");

        assert!(change.rule.is_condition());
        assert_eq!(change.updated, 2, "both rides, whatever their case");
        assert_eq!(store.stored()[2].category(), None, "and nothing else");
        // The category a condition names is approved like any other answer.
        assert_eq!(
            vocabulary.categories().expect("readable"),
            vec![category("Такси")]
        );
    }

    /// A Uber payment of `minor` in dong, charged against a euro account.
    fn uber_payment(occurred_at: PrimitiveDateTime, minor: i64) -> Transaction {
        let vnd = Currency::new("VND").expect("VND is a valid code");
        let eur = Currency::new("EUR").expect("EUR is a valid code");
        Transaction::builder(
            Source::demo(),
            occurred_at,
            Money::from_minor_units(-minor / 3000, eur),
            "Uber* TRIP-4821",
        )
        .original_amount(Some(Money::from_minor_units(-minor, vnd)))
        .build()
    }

    /// The fare at 250000 dong, the 5000 tip, and 100000 which is neither:
    /// below the bound one rule sets and not an amount the other names.
    fn uber_history() -> FakeTransactionRepository {
        FakeTransactionRepository::with_stored(vec![
            uber_payment(datetime!(2026-09-11 9:30:00), 25_000_000),
            uber_payment(datetime!(2026-09-11 9:31:00), 500_000),
            uber_payment(datetime!(2026-09-12 9:31:00), 10_000_000),
        ])
    }

    #[test]
    fn a_fallback_written_last_leaves_the_stricter_rules_their_transactions() {
        let store = uber_history();
        let rules = FakeRuleRepository::default();
        let vocabulary = FakeVocabulary::default();
        let manage = ManageRules::new(&rules, &vocabulary, &store);

        // Written strictest first, with the fallback last: the order that used
        // to leave every row in the last category written.
        manage
            .set(
                r#"description like "Uber\*.*" and amount > 200000"#,
                "Доставка еды",
                Matching::Condition,
            )
            .expect("a condition that reads");
        manage
            .set(
                r#"description like "Uber\*.*" and amount in (5000)"#,
                "Чаевые",
                Matching::Condition,
            )
            .expect("a condition that reads");
        let fallback = manage
            .set(
                r#"description like "Uber\*.*""#,
                "Такси",
                Matching::Condition,
            )
            .expect("a condition that reads");

        assert_eq!(
            fallback.updated, 1,
            "only the payment neither stricter rule names"
        );
        let stored = store.stored();
        assert_eq!(stored[0].category(), Some("Доставка еды"), "the fare");
        assert_eq!(stored[1].category(), Some("Чаевые"), "the tip");
        assert_eq!(stored[2].category(), Some("Такси"), "neither, so the name");
    }

    #[test]
    fn a_rule_naming_one_description_keeps_its_rows_from_every_condition() {
        let store = uber_history();
        let rules = FakeRuleRepository::default();
        let vocabulary = FakeVocabulary::default();
        let manage = ManageRules::new(&rules, &vocabulary, &store);

        manage
            .set("Uber* TRIP-4821", "Подарки", Matching::Literal)
            .expect("a description");
        let condition = manage
            .set(
                r#"description like "Uber\*.*" and amount > 200000"#,
                "Доставка еды",
                Matching::Condition,
            )
            .expect("a condition that reads");

        assert_eq!(
            condition.updated, 0,
            "the description was named in full, which is the stronger decision"
        );
        assert!(
            store
                .stored()
                .iter()
                .all(|stored| stored.category() == Some("Подарки"))
        );
    }

    #[test]
    fn a_condition_and_a_description_spelled_alike_are_two_rules() {
        let written = r#"description like "Uber\*""#;
        let store = FakeTransactionRepository::new();
        let rules = FakeRuleRepository::default();
        let vocabulary = FakeVocabulary::default();
        let manage = ManageRules::new(&rules, &vocabulary, &store);
        manage
            .set(written, "Такси", Matching::Condition)
            .expect("a condition that reads");
        manage
            .set(written, "Подарки", Matching::Literal)
            .expect("a description may be spelled like a condition");

        assert_eq!(manage.list().expect("readable").len(), 2);
        assert!(
            manage
                .remove(written, Matching::Condition)
                .expect("readable")
        );
        let kept = manage.list().expect("readable");
        let [left] = kept.as_slice() else {
            panic!("the description should still be there")
        };
        assert!(!left.is_condition());
        assert_eq!(left.category(), "Подарки");
    }

    /// The report behind the bug: a rule written for one description keeps the
    /// rows a later condition covers, which is right; forgetting that rule
    /// must hand the rows to the condition that remains, not leave them where
    /// the forgotten decision had put them.
    #[test]
    fn a_forgotten_rule_hands_its_rows_to_the_rule_that_remains() {
        let store =
            FakeTransactionRepository::with_stored(vec![spent("Uber* TRI", 2_500_000, None)]);
        let rules = FakeRuleRepository::default();
        let vocabulary = FakeVocabulary::default();
        let manage = ManageRules::new(&rules, &vocabulary, &store);

        manage
            .set("Uber* TRI", "Подарки", Matching::Literal)
            .expect("a description");
        let condition = manage
            .set(
                r#"description like "Uber\*.*" and amount > 20000"#,
                "Доставка",
                Matching::Condition,
            )
            .expect("a sentence that reads");
        assert_eq!(
            condition.updated, 0,
            "the named description is the stronger decision"
        );
        assert_eq!(store.stored()[0].category(), Some("Подарки"));

        assert!(
            manage
                .remove("Uber* TRI", Matching::Literal)
                .expect("readable")
        );

        // With the description rule gone, the sentence decides the row again.
        assert_eq!(store.stored()[0].category(), Some("Доставка"));
    }

    /// Forgetting a decision is not a decision about the rows it used to own:
    /// where no remaining rule covers them, they keep the category they carry.
    #[test]
    fn a_row_no_remaining_rule_covers_keeps_its_category() {
        let store =
            FakeTransactionRepository::with_stored(vec![spent("Uber* TRI", 500_000, None)]);
        let rules = FakeRuleRepository::default();
        let vocabulary = FakeVocabulary::default();
        let manage = ManageRules::new(&rules, &vocabulary, &store);

        manage
            .set("Uber* TRI", "Подарки", Matching::Literal)
            .expect("a description");
        assert!(
            manage
                .remove("Uber* TRI", Matching::Literal)
                .expect("readable")
        );

        assert_eq!(store.stored()[0].category(), Some("Подарки"));
    }

    #[test]
    fn a_condition_that_does_not_read_is_refused() {
        let store = FakeTransactionRepository::new();
        let rules = FakeRuleRepository::default();
        let vocabulary = FakeVocabulary::default();

        let error = ManageRules::new(&rules, &vocabulary, &store)
            .set("amount > lots", "Такси", Matching::Condition)
            .expect_err("`lots` is not a figure");

        assert!(matches!(error, CategorizationError::Invalid(_)));
        assert!(rules.all().expect("readable").is_empty());
    }

    #[test]
    fn a_pinned_row_keeps_its_category_when_the_rule_disagrees() {
        // The case this exists for: the same friend, the same wording, money
        // returned one week and paid for a service the next.
        let store = FakeTransactionRepository::with_stored(vec![
            transaction("Ольга П.", None),
            dated_transaction(datetime!(2026-08-12 10:00:00), "Ольга П.", None),
        ]);
        let rules = FakeRuleRepository::default();
        let vocabulary = FakeVocabulary::default();
        let service = store.stored()[1].fingerprint().to_hex();

        let pinned = PinCategory::new(&store, &rules, &vocabulary)
            .pin(&service, "Услуги")
            .expect("the fingerprint names a stored row");

        assert!(pinned.found);
        assert_eq!(pinned.category.name(), "Услуги");
        // Typing a category pins nothing else: it is approved like any answer.
        assert_eq!(
            vocabulary.categories().expect("readable"),
            vec![category("Услуги")]
        );

        let change = ManageRules::new(&rules, &vocabulary, &store)
            .set("Ольга П.", "Долг", Matching::Literal)
            .expect("both sides are filled");

        assert_eq!(
            change.updated, 1,
            "the pinned row is not the rule's to move"
        );
        let stored = store.stored();
        assert_eq!(stored[0].category(), Some("Долг"));
        assert_eq!(stored[1].category(), Some("Услуги"));
        assert!(stored[1].is_pinned());
    }

    #[test]
    fn releasing_a_row_hands_it_back_to_the_rules() {
        let store = FakeTransactionRepository::with_stored(vec![transaction("Ольга П.", None)]);
        let rules = FakeRuleRepository::with_rules(vec![rule("Ольга П.", "Долг")]);
        let vocabulary = FakeVocabulary::default();
        let pin = PinCategory::new(&store, &rules, &vocabulary);
        let row = store.stored()[0].fingerprint().to_hex();
        pin.pin(&row, "Услуги").expect("pinnable");

        // The rule was there all along; the pin was the only thing keeping it
        // off the row.
        let released = pin.release(&row).expect("readable");
        assert_eq!(
            released,
            ReleaseChange {
                category: Some("Долг".to_owned()),
                found: true,
            }
        );
        assert!(
            !pin.release(&row).expect("readable").found,
            "releasing twice releases nothing"
        );
        assert_eq!(store.stored()[0].category(), Some("Долг"));
        assert!(!store.stored()[0].is_pinned());
    }

    #[test]
    fn a_released_row_no_rule_covers_keeps_the_category_it_carries() {
        let store = FakeTransactionRepository::with_stored(vec![transaction("Ольга П.", None)]);
        let rules = FakeRuleRepository::default();
        let vocabulary = FakeVocabulary::default();
        let pin = PinCategory::new(&store, &rules, &vocabulary);
        let row = store.stored()[0].fingerprint().to_hex();
        pin.pin(&row, "Услуги").expect("pinnable");

        // No rule covers the description, and the bank's own label is gone
        // with the pin: there is nothing to invent a category from.
        let released = pin.release(&row).expect("readable");
        assert_eq!(
            released,
            ReleaseChange {
                category: None,
                found: true,
            }
        );
        assert_eq!(store.stored()[0].category(), Some("Услуги"));
        assert!(!store.stored()[0].is_pinned());
    }

    #[test]
    fn a_condition_decides_a_released_row_as_an_import_would_decide_it() {
        let store = FakeTransactionRepository::with_stored(vec![transaction("Ольга П.", None)]);
        let condition = CategoryRule::matching("amount > 20", "Крупное", Matching::Condition)
            .expect("the condition reads");
        let rules = FakeRuleRepository::with_rules(vec![condition]);
        let vocabulary = FakeVocabulary::default();
        let pin = PinCategory::new(&store, &rules, &vocabulary);
        let row = store.stored()[0].fingerprint().to_hex();
        pin.pin(&row, "Услуги").expect("pinnable");

        let released = pin.release(&row).expect("readable");
        assert_eq!(released.category.as_deref(), Some("Крупное"));
        assert_eq!(store.stored()[0].category(), Some("Крупное"));
    }

    #[test]
    fn a_row_nobody_stored_is_reported_rather_than_invented() {
        let store = FakeTransactionRepository::new();
        let rules = FakeRuleRepository::default();
        let vocabulary = FakeVocabulary::default();
        let pin = PinCategory::new(&store, &rules, &vocabulary);
        let absent = transaction("Ольга П.", None).fingerprint().to_hex();

        let change = pin.pin(&absent, "Услуги").expect("the fingerprint is one");

        assert!(!change.found);
        assert!(matches!(
            pin.pin("not a fingerprint", "Услуги"),
            Err(CategorizationError::Transaction(_))
        ));
    }

    #[test]
    fn a_blank_side_is_rejected() {
        let rules = FakeRuleRepository::default();
        let vocabulary = FakeVocabulary::default();
        let store = FakeTransactionRepository::new();
        let manage = ManageRules::new(&rules, &vocabulary, &store);

        assert!(matches!(
            manage.set("Магазин 21", "  ", Matching::Literal),
            Err(CategorizationError::Invalid(_))
        ));
        assert!(matches!(
            manage.set(" ", "Кафе", Matching::Literal),
            Err(CategorizationError::Invalid(_))
        ));
    }

    /// Three Uber rows: one a stricter stored rule already claims, one free,
    /// one already in the category the rule would assign. A preview that
    /// reported "three" would be promising two moves that will not happen.
    #[test]
    fn a_preview_counts_what_would_move_apart_from_what_matches() {
        let rules = FakeRuleRepository::default();
        rules
            .save(
                &CategoryRule::matching(
                    "description like \".*Uber.*\" and amount > 20000",
                    "Такси",
                    Matching::Condition,
                )
                .expect("a stricter sentence"),
            )
            .expect("storable");
        let vocabulary = FakeVocabulary::default();
        // A condition's `amount` is written the way money is written, so
        // `> 20000` is twenty thousand dong: 2 000 000 minor units.
        let store = FakeTransactionRepository::with_stored(vec![
            spent("Uber* TRI", 2_500_000, None),
            spent("Uber* CAB-01", 500_000, None),
            spent("Uber* CAB-02", 700_000, Some("Доставка")),
        ]);

        let preview = ManageRules::new(&rules, &vocabulary, &store)
            .preview(
                "description like \".*Uber.*\"",
                "Доставка",
                Matching::Condition,
                10,
            )
            .expect("the sentence reads");

        assert_eq!(preview.matched, 3, "the sentence is true of all three");
        assert_eq!(
            preview.moving, 1,
            "one is a stricter rule's, one is already there"
        );
        let moving: Vec<&str> = preview
            .rows
            .iter()
            .filter(|row| row.would_move)
            .map(|row| row.transaction.description())
            .collect();
        assert_eq!(moving, ["Uber* CAB-01"]);
        assert_eq!(
            preview.rows.len(),
            3,
            "every match is listed, moving or not"
        );
    }

    /// The promise a preview makes has to be the promise saving keeps: every
    /// row it flagged as moving lands in the rule's category. Saving may move
    /// *more* — the rules as a whole decide the history, so a row an older
    /// rule had been leaving behind is settled too — but never less.
    #[test]
    fn what_a_preview_promises_is_what_saving_does() {
        let build = || {
            let rules = FakeRuleRepository::default();
            rules
                .save(
                    &CategoryRule::matching(
                        "description like \".*Uber.*\" and amount > 20000",
                        "Такси",
                        Matching::Condition,
                    )
                    .expect("a stricter sentence"),
                )
                .expect("storable");
            let store = FakeTransactionRepository::with_stored(vec![
                spent("Uber* TRI", 2_500_000, None),
                spent("Uber* CAB-01", 500_000, None),
                spent("Uber* CAB-02", 700_000, Some("Доставка")),
            ]);
            (rules, FakeVocabulary::default(), store)
        };

        let (rules, vocabulary, store) = build();
        let preview = ManageRules::new(&rules, &vocabulary, &store)
            .preview(
                "description like \".*Uber.*\"",
                "Доставка",
                Matching::Condition,
                10,
            )
            .expect("the sentence reads");
        let promised: Vec<String> = preview
            .rows
            .iter()
            .filter(|row| row.would_move)
            .map(|row| row.transaction.fingerprint().to_hex())
            .collect();

        let (rules, vocabulary, store) = build();
        let manage = ManageRules::new(&rules, &vocabulary, &store);
        let done = manage
            .set(
                "description like \".*Uber.*\"",
                "Доставка",
                Matching::Condition,
            )
            .expect("the sentence reads");

        assert!(done.updated >= promised.len(), "the promise is kept");
        let decided: Vec<String> = store
            .stored()
            .iter()
            .filter(|row| row.category() == Some("Доставка"))
            .map(|row| row.fingerprint().to_hex())
            .collect();
        for fingerprint in promised {
            assert!(
                decided.contains(&fingerprint),
                "every row the preview named moved"
            );
        }
    }

    /// A test must leave nothing behind: approving the category would mean
    /// trying a rule and finding a category you never decided to keep.
    #[test]
    fn previewing_a_rule_writes_nothing() {
        let rules = FakeRuleRepository::default();
        let vocabulary = FakeVocabulary::default();
        let store = FakeTransactionRepository::with_stored(vec![spent("Uber* TRI", 1_000, None)]);

        ManageRules::new(&rules, &vocabulary, &store)
            .preview("Uber* TRI", "Совершенно новая", Matching::Literal, 10)
            .expect("a literal rule is always readable");

        assert!(
            vocabulary.categories().expect("readable").is_empty(),
            "no category was approved"
        );
        assert!(rules.all().expect("readable").is_empty(), "no rule stored");
        assert_eq!(
            store.stored()[0].category(),
            None,
            "no transaction re-categorised"
        );
    }

    /// The same refusal `rules set` gives, at the same word, before anything
    /// is stored — which is the point of testing a sentence first.
    #[test]
    fn a_sentence_that_does_not_read_is_refused_by_the_preview_too() {
        let rules = FakeRuleRepository::default();
        let vocabulary = FakeVocabulary::default();
        let store = FakeTransactionRepository::new();

        let refused = ManageRules::new(&rules, &vocabulary, &store).preview(
            "description like",
            "Доставка",
            Matching::Condition,
            10,
        );

        assert!(matches!(refused, Err(CategorizationError::Invalid(_))));
    }

    /// Writing a sentence and leaving the box unticked tests it as a
    /// description, which matches nothing and says nothing about why. The
    /// preview has to be able to point at the box.
    #[test]
    fn a_sentence_tried_as_a_description_says_it_reads_as_a_condition() {
        let rules = FakeRuleRepository::default();
        let vocabulary = FakeVocabulary::default();
        let store =
            FakeTransactionRepository::with_stored(vec![spent("Uber* TRI", 500_000, None)]);
        let manage = ManageRules::new(&rules, &vocabulary, &store);

        let as_text = manage
            .preview(
                "description like \".*Uber.*\"",
                "Доставка",
                Matching::Literal,
                10,
            )
            .expect("a literal is always readable");

        assert_eq!(as_text.matched, 0, "no row is described by that sentence");
        assert!(as_text.meant_a_condition);

        // Ticked, the same text finds the row, and there is nothing to warn
        // about.
        let as_condition = manage
            .preview(
                "description like \".*Uber.*\"",
                "Доставка",
                Matching::Condition,
                10,
            )
            .expect("the sentence reads");
        assert_eq!(as_condition.matched, 1);
        assert!(!as_condition.meant_a_condition);
    }

    /// A description that finds nothing and is not a sentence gets no such
    /// hint: there is nothing to suggest.
    #[test]
    fn a_plain_description_that_matches_nothing_is_not_mistaken_for_a_sentence() {
        let rules = FakeRuleRepository::default();
        let vocabulary = FakeVocabulary::default();
        let store = FakeTransactionRepository::new();

        let preview = ManageRules::new(&rules, &vocabulary, &store)
            .preview("Магазин 21", "Продукты", Matching::Literal, 10)
            .expect("a literal is always readable");

        assert_eq!(preview.matched, 0);
        assert!(!preview.meant_a_condition);
    }

    /// A spent row with a description, a magnitude and whatever category it
    /// already carries.
    fn spent(description: &str, minor: i64, category: Option<&str>) -> Transaction {
        Transaction::builder(
            Source::sample(),
            datetime!(2026-09-11 12:04:50),
            Money::from_minor_units(-minor, Currency::new("VND").expect("valid code")),
            description,
        )
        .category(category.map(str::to_owned))
        .build()
    }
}
