//! In-memory test doubles for the ports, shared by the use case tests.

use std::cmp::Reverse;
use std::collections::VecDeque;
use std::sync::Mutex;

use bms_domain::{
    Category, CategoryAlias, CategoryRule, Currency, Facts, Fingerprint, Matching, Money, Source,
    Transaction, label_key,
};
use time::PrimitiveDateTime;
use time::macros::datetime;

use crate::ports::{
    CategoryAnswer, CategoryPrompt, CategoryRequest, CategoryRuleRepository, CategoryUsage,
    CategoryVocabularyRepository, DescriptionUsage, LabelDecision, LabelReview, PromptError,
    RepositoryError, SaveOutcome, SummaryQuery, SummaryRow, TransactionQuery,
    TransactionRepository,
};

/// Add `amount` to the matching total, keeping money in and money out apart.
fn add(totals: &mut Vec<Money>, amount: Money) {
    let same_direction = totals.iter_mut().find(|total| {
        total.currency() == amount.currency() && total.is_negative() == amount.is_negative()
    });
    match same_direction {
        Some(total) => {
            *total = Money::from_minor_units(
                total.minor_units() + amount.minor_units(),
                amount.currency(),
            );
        }
        None => totals.push(amount),
    }
}

/// Lock a test double's state.
fn lock<T>(cell: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    cell.lock()
        .expect("test doubles are single threaded and never poisoned")
}

/// A transaction with the given description and category, for test fixtures.
#[must_use]
pub fn transaction(description: &str, category: Option<&str>) -> Transaction {
    dated_transaction(datetime!(2026-07-19 10:15:00), description, category)
}

/// A transaction at a specific time, so fingerprints differ.
#[must_use]
pub fn dated_transaction(
    occurred_at: PrimitiveDateTime,
    description: &str,
    category: Option<&str>,
) -> Transaction {
    let currency = Currency::new("EUR").expect("EUR is a valid code");
    Transaction::builder(
        Source::demo(),
        occurred_at,
        Money::from_minor_units(-2000, currency),
        description,
    )
    .operation_type(Some("Безналичная оплата".to_owned()))
    .category(category.map(str::to_owned))
    .build()
}

/// Transaction store backed by a vector.
#[derive(Default)]
pub struct FakeTransactionRepository {
    stored: Mutex<Vec<Transaction>>,
}

impl FakeTransactionRepository {
    /// An empty store.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// A store already holding `transactions`.
    #[must_use]
    pub fn with_stored(transactions: Vec<Transaction>) -> Self {
        Self {
            stored: Mutex::new(transactions),
        }
    }

    /// Everything currently stored.
    #[must_use]
    pub fn stored(&self) -> Vec<Transaction> {
        lock(&self.stored).clone()
    }
}

impl TransactionRepository for FakeTransactionRepository {
    fn save_all(&self, transactions: &[Transaction]) -> Result<SaveOutcome, RepositoryError> {
        let mut stored = lock(&self.stored);
        let before = stored.len();
        for transaction in transactions {
            if !stored
                .iter()
                .any(|kept| kept.fingerprint() == transaction.fingerprint())
            {
                stored.push(transaction.clone());
            }
        }
        let inserted = stored.len() - before;
        Ok(SaveOutcome {
            inserted,
            duplicates: transactions.len() - inserted,
        })
    }

    fn list(&self, _query: &TransactionQuery) -> Result<Vec<Transaction>, RepositoryError> {
        Ok(self.stored())
    }

    fn summarize(&self, _query: &SummaryQuery) -> Result<Vec<SummaryRow>, RepositoryError> {
        Ok(Vec::new())
    }

    fn category_usage(&self) -> Result<Vec<CategoryUsage>, RepositoryError> {
        let mut usage: Vec<CategoryUsage> = Vec::new();
        for transaction in lock(&self.stored).iter() {
            let Some(label) = transaction.category() else {
                continue;
            };
            match usage.iter_mut().find(|seen| seen.label == label) {
                Some(seen) => seen.transactions += 1,
                None => {
                    usage.push(CategoryUsage {
                        label: label.to_owned(),
                        transactions: 1,
                    });
                }
            }
        }
        usage.sort_by_key(|entry| Reverse(entry.transactions));
        Ok(usage)
    }

    fn description_usage(&self, label: &str) -> Result<Vec<DescriptionUsage>, RepositoryError> {
        let key = label_key(label);
        let mut usage: Vec<DescriptionUsage> = Vec::new();
        for transaction in lock(&self.stored).iter() {
            if transaction.category().map(label_key).as_deref() != Some(key.as_str()) {
                continue;
            }
            let amount = transaction.amount();
            match usage
                .iter_mut()
                .find(|seen| label_key(&seen.description) == label_key(transaction.description()))
            {
                Some(seen) => {
                    seen.transactions += 1;
                    add(&mut seen.totals, amount);
                }
                None => usage.push(DescriptionUsage {
                    description: transaction.description().to_owned(),
                    transactions: 1,
                    totals: vec![amount],
                }),
            }
        }
        usage.sort_by_key(|entry| Reverse(entry.transactions));
        Ok(usage)
    }

    fn recategorize(
        &self,
        rule: &CategoryRule,
        outranking: &[CategoryRule],
    ) -> Result<usize, RepositoryError> {
        Ok(self.rewrite(
            |transaction| {
                let facts = Facts::of(transaction);
                !transaction.is_pinned()
                    && rule.covers(&facts)
                    && !outranking.iter().any(|above| above.covers(&facts))
            },
            rule.category(),
        ))
    }

    fn pin_category(
        &self,
        fingerprint: &Fingerprint,
        category: &str,
    ) -> Result<bool, RepositoryError> {
        let mut found = false;
        for transaction in lock(&self.stored).iter_mut() {
            if transaction.fingerprint() == fingerprint {
                transaction.set_category(Some(category.to_owned()));
                transaction.set_pinned(true);
                found = true;
            }
        }
        Ok(found)
    }

    fn release_category(&self, fingerprint: &Fingerprint) -> Result<bool, RepositoryError> {
        let mut released = false;
        for transaction in lock(&self.stored).iter_mut() {
            if transaction.fingerprint() == fingerprint && transaction.is_pinned() {
                transaction.set_pinned(false);
                released = true;
            }
        }
        Ok(released)
    }

    fn find(&self, fingerprint: &Fingerprint) -> Result<Option<Transaction>, RepositoryError> {
        Ok(lock(&self.stored)
            .iter()
            .find(|stored| stored.fingerprint() == fingerprint)
            .cloned())
    }

    fn replace(
        &self,
        previous: &Fingerprint,
        transaction: &Transaction,
    ) -> Result<bool, RepositoryError> {
        let mut stored = lock(&self.stored);
        let Some(at) = stored
            .iter()
            .position(|kept| kept.fingerprint() == previous)
        else {
            return Ok(false);
        };
        if stored
            .iter()
            .enumerate()
            .any(|(index, kept)| index != at && kept.fingerprint() == transaction.fingerprint())
        {
            return Err(RepositoryError::Backend(
                "another transaction already carries that identity".to_owned(),
            ));
        }
        stored[at] = transaction.clone();
        Ok(true)
    }

    fn remove_transaction(&self, fingerprint: &Fingerprint) -> Result<bool, RepositoryError> {
        let mut stored = lock(&self.stored);
        let before = stored.len();
        stored.retain(|kept| kept.fingerprint() != fingerprint);
        Ok(stored.len() < before)
    }

    fn relabel(&self, alias: &CategoryAlias) -> Result<usize, RepositoryError> {
        let key = alias.key();
        Ok(self.rewrite(
            |transaction| transaction.category().map(label_key).as_deref() == Some(key.as_str()),
            alias.category(),
        ))
    }
}

impl FakeTransactionRepository {
    /// Set `category` on every stored transaction `matches` selects.
    fn rewrite(&self, matches: impl Fn(&Transaction) -> bool, category: &str) -> usize {
        let mut updated = 0;
        for transaction in lock(&self.stored).iter_mut() {
            if matches(transaction) && transaction.category() != Some(category) {
                transaction.set_category(Some(category.to_owned()));
                updated += 1;
            }
        }
        updated
    }
}

/// Approved vocabulary backed by two vectors.
#[derive(Default)]
pub struct FakeVocabulary {
    categories: Mutex<Vec<Category>>,
    aliases: Mutex<Vec<CategoryAlias>>,
}

impl FakeVocabulary {
    /// A vocabulary holding `categories` and `aliases`.
    #[must_use]
    pub fn with(categories: Vec<Category>, aliases: Vec<CategoryAlias>) -> Self {
        Self {
            categories: Mutex::new(categories),
            aliases: Mutex::new(aliases),
        }
    }
}

impl CategoryVocabularyRepository for FakeVocabulary {
    fn categories(&self) -> Result<Vec<Category>, RepositoryError> {
        Ok(lock(&self.categories).clone())
    }

    fn aliases(&self) -> Result<Vec<CategoryAlias>, RepositoryError> {
        Ok(lock(&self.aliases).clone())
    }

    fn approve(&self, category: &Category) -> Result<(), RepositoryError> {
        let mut categories = lock(&self.categories);
        if !categories.iter().any(|kept| kept.key() == category.key()) {
            categories.push(category.clone());
        }
        drop(categories);
        let identity = CategoryAlias::new(category.name(), category.name())
            .expect("an approved category is never blank");
        self.save_alias(&identity)
    }

    fn save_alias(&self, alias: &CategoryAlias) -> Result<(), RepositoryError> {
        let mut aliases = lock(&self.aliases);
        aliases.retain(|kept| kept.key() != alias.key());
        aliases.push(alias.clone());
        Ok(())
    }

    fn rename(&self, from: &Category, to: &Category) -> Result<(), RepositoryError> {
        let (source, target) = (from.key(), to.key());
        {
            let mut categories = lock(&self.categories);
            categories.retain(|kept| kept.key() != source && kept.key() != target);
            categories.push(to.clone());
        }
        {
            let mut aliases = lock(&self.aliases);
            for alias in aliases.iter_mut() {
                let resolved = label_key(alias.category());
                if resolved == source || resolved == target {
                    *alias = CategoryAlias::new(alias.label(), to.name())
                        .expect("a stored label and an approved category are never blank");
                }
            }
        }
        let identity =
            CategoryAlias::new(to.name(), to.name()).expect("an approved category is never blank");
        self.save_alias(&identity)?;
        if source == target {
            return Ok(());
        }
        let kept = CategoryAlias::new(from.name(), to.name())
            .expect("an approved category is never blank");
        self.save_alias(&kept)
    }

    fn remove_category(&self, category: &Category) -> Result<bool, RepositoryError> {
        let key = category.key();
        let mut categories = lock(&self.categories);
        let before = categories.len();
        categories.retain(|kept| kept.key() != key);
        let removed = categories.len() != before;
        drop(categories);
        // The aliases go with it, as the foreign key does in SQLite.
        lock(&self.aliases).retain(|alias| label_key(alias.category()) != key);
        Ok(removed)
    }

    fn remove_alias(&self, label: &str) -> Result<bool, RepositoryError> {
        let key = label_key(label);
        let mut aliases = lock(&self.aliases);
        let before = aliases.len();
        aliases.retain(|kept| kept.key() != key);
        Ok(before != aliases.len())
    }
}

/// Category map backed by a vector.
#[derive(Default)]
pub struct FakeRuleRepository {
    rules: Mutex<Vec<CategoryRule>>,
}

impl FakeRuleRepository {
    /// A map holding `rules`.
    #[must_use]
    pub fn with_rules(rules: Vec<CategoryRule>) -> Self {
        Self {
            rules: Mutex::new(rules),
        }
    }
}

impl CategoryRuleRepository for FakeRuleRepository {
    fn all(&self) -> Result<Vec<CategoryRule>, RepositoryError> {
        Ok(lock(&self.rules).clone())
    }

    fn save(&self, rule: &CategoryRule) -> Result<(), RepositoryError> {
        let mut rules = lock(&self.rules);
        rules.retain(|kept| kept.key() != rule.key() || kept.matches_by() != rule.matches_by());
        rules.push(rule.clone());
        Ok(())
    }

    fn remove(&self, description: &str, matching: Matching) -> Result<bool, RepositoryError> {
        let removed = CategoryRule::matching(description, "removed", matching);
        let Ok(removed) = removed else {
            return Ok(false);
        };
        let mut rules = lock(&self.rules);
        let before = rules.len();
        rules.retain(|kept| {
            kept.key() != removed.key() || kept.matches_by() != removed.matches_by()
        });
        Ok(rules.len() != before)
    }

    fn reassign(&self, alias: &CategoryAlias) -> Result<usize, RepositoryError> {
        let key = alias.key();
        let mut updated = 0;
        for rule in lock(&self.rules).iter_mut() {
            if label_key(rule.category()) == key && rule.category() != alias.category() {
                let renamed = CategoryRule::new(rule.description(), alias.category())
                    .expect("a stored rule and an approved category are never blank");
                *rule = renamed;
                updated += 1;
            }
        }
        Ok(updated)
    }
}

/// Prompt that replays prepared answers and records what it was asked.
#[derive(Default)]
pub struct ScriptedPrompt {
    answers: Mutex<VecDeque<CategoryAnswer>>,
    decisions: Mutex<VecDeque<LabelDecision>>,
    asked: Mutex<Vec<String>>,
    reviewed: Mutex<Vec<Vec<String>>>,
    offered: Mutex<Vec<Vec<String>>>,
    hints: Mutex<Vec<Option<String>>>,
}

impl ScriptedPrompt {
    /// A prompt that answers category questions with `answers`, in order.
    #[must_use]
    pub fn new(answers: Vec<CategoryAnswer>) -> Self {
        Self {
            answers: Mutex::new(answers.into()),
            ..Self::default()
        }
    }

    /// Add label decisions, replayed in order.
    #[must_use]
    pub fn reviewing(self, decisions: Vec<LabelDecision>) -> Self {
        Self {
            decisions: Mutex::new(decisions.into()),
            ..self
        }
    }

    /// Descriptions it was asked about, in order.
    #[must_use]
    pub fn asked(&self) -> Vec<String> {
        lock(&self.asked).clone()
    }

    /// Label spellings it was asked to review, in order.
    #[must_use]
    pub fn reviewed(&self) -> Vec<Vec<String>> {
        lock(&self.reviewed).clone()
    }

    /// Category choices offered on each question.
    #[must_use]
    pub fn offered(&self) -> Vec<Vec<String>> {
        lock(&self.offered).clone()
    }

    /// Hints offered on each question.
    #[must_use]
    pub fn hints(&self) -> Vec<Option<String>> {
        lock(&self.hints).clone()
    }
}

/// Copy the offered choices out of a question.
fn offered(known: &[&str]) -> Vec<String> {
    known
        .iter()
        .map(|category| (*category).to_owned())
        .collect()
}

impl CategoryPrompt for ScriptedPrompt {
    fn is_available(&self) -> bool {
        true
    }

    fn ask(&self, request: &CategoryRequest<'_>) -> Result<CategoryAnswer, PromptError> {
        lock(&self.asked).push(request.description.to_owned());
        lock(&self.offered).push(offered(request.known));
        lock(&self.hints).push(request.suggestion.map(str::to_owned));
        lock(&self.answers)
            .pop_front()
            .ok_or_else(|| PromptError::Unavailable("the script ran out".to_owned()))
    }

    fn review(&self, review: &LabelReview<'_>) -> Result<LabelDecision, PromptError> {
        lock(&self.reviewed).push(review.spellings.to_vec());
        lock(&self.offered).push(offered(review.known));
        lock(&self.decisions)
            .pop_front()
            .ok_or_else(|| PromptError::Unavailable("the script ran out".to_owned()))
    }
}
