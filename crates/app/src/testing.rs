//! In-memory test doubles for the ports, shared by the use case tests.

use std::cmp::Reverse;
use std::collections::{HashMap, VecDeque};
use std::sync::Mutex;

use bms_domain::{
    Budget, Category, CategoryAlias, CategoryGroup, CategoryRule, Currency, ExchangeRate, Facts,
    Fingerprint, Matching, Money, Month, RateTable, Source, Transaction, label_key,
};
use time::macros::datetime;
use time::{Date, PrimitiveDateTime};

use crate::ports::{
    BudgetRepository, CategoryAnswer, CategoryGroupRepository, CategoryPrompt, CategoryRequest,
    CategoryRuleRepository, CategoryUsage, CategoryVocabularyRepository, DescriptionUsage,
    ExchangeRateRepository, LabelDecision, LabelReview, PromptError, RateSource, RateSourceError,
    RepositoryError, RuleMatch, RuleMatches, SaveOutcome, SettingsRepository, SummaryQuery,
    SummaryRow, TransactionQuery, TransactionRepository,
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
    /// Which group each category is in, folded key to group name.
    ///
    /// The real store reads this from `category_groups`; here it is seeded by
    /// a test, because summarising by group has to resolve it somehow and the
    /// port offers one method, not two.
    grouping: Mutex<HashMap<String, String>>,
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
            grouping: Mutex::new(HashMap::new()),
        }
    }

    /// Say which group each of `memberships` puts its category in.
    pub fn group(&self, memberships: &[(&str, &str)]) {
        let mut grouping = lock(&self.grouping);
        for (group, category) in memberships {
            grouping.insert(label_key(category), (*group).to_owned());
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

    /// Group the stored rows the way the database would.
    ///
    /// Only the period and the grouping are honoured, which is all any use
    /// case tested against this double asks for; the rest of a
    /// [`TransactionQuery`] is the store's own business and is covered
    /// against real SQLite.
    fn summarize(&self, query: &SummaryQuery) -> Result<Vec<SummaryRow>, RepositoryError> {
        let mut rows: Vec<SummaryRow> = Vec::new();
        for transaction in lock(&self.stored).iter() {
            let when = transaction.occurred_at();
            if query.filter.from.is_some_and(|from| when < from)
                || query.filter.to.is_some_and(|to| when > to)
            {
                continue;
            }
            let group = match query.group_by {
                crate::ports::SummaryDimension::Category => transaction
                    .category()
                    .unwrap_or("(uncategorised)")
                    .to_owned(),
                crate::ports::SummaryDimension::Month => {
                    crate::ports::SummaryDimension::Month.as_str().to_owned()
                }
                crate::ports::SummaryDimension::Group => transaction
                    .category()
                    .and_then(|category| lock(&self.grouping).get(&label_key(category)).cloned())
                    .unwrap_or_else(|| "(no group)".to_owned()),
                crate::ports::SummaryDimension::Source => transaction.source().to_string(),
            };
            let amount = transaction.amount();
            let row = rows
                .iter_mut()
                .find(|row| row.group == group && row.currency == amount.currency());
            let row = match row {
                Some(row) => row,
                None => {
                    rows.push(SummaryRow {
                        group,
                        currency: amount.currency(),
                        income_minor: 0,
                        expense_minor: 0,
                        count: 0,
                    });
                    rows.last_mut().expect("just pushed")
                }
            };
            if amount.minor_units() < 0 {
                row.expense_minor -= amount.minor_units();
            } else {
                row.income_minor += amount.minor_units();
            }
            row.count += 1;
        }
        Ok(rows)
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

    /// The same question [`Self::recategorize`] answers, without the write.
    ///
    /// Deliberately the same predicate, written the same way round: if these
    /// two ever disagree, a preview is promising something the save will not
    /// do, which is the one thing a preview must not do.
    fn matching(
        &self,
        rule: &CategoryRule,
        outranking: &[CategoryRule],
        limit: usize,
    ) -> Result<RuleMatches, RepositoryError> {
        let mut rows = Vec::new();
        let mut matched = 0;
        let mut moving = 0;
        let stored = lock(&self.stored);
        let mut hits: Vec<&Transaction> = stored
            .iter()
            .filter(|transaction| rule.covers(&Facts::of(transaction)))
            .collect();
        hits.sort_by_key(|transaction| Reverse(transaction.occurred_at()));
        for transaction in hits {
            let facts = Facts::of(transaction);
            let would_move = !transaction.is_pinned()
                && transaction.category() != Some(rule.category())
                && !outranking.iter().any(|above| above.covers(&facts));
            matched += 1;
            if would_move {
                moving += 1;
            }
            if rows.len() < limit {
                rows.push(RuleMatch {
                    transaction: transaction.clone(),
                    would_move,
                });
            }
        }
        Ok(RuleMatches {
            rows,
            matched,
            moving,
        })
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

/// In-memory exchange rates, keyed as the database keys them.
#[derive(Debug, Default)]
pub struct FakeRates {
    held: Mutex<Vec<(Date, Currency, Currency, f64)>>,
}

impl FakeRates {
    /// How many rates are held.
    #[must_use]
    pub fn len(&self) -> usize {
        lock(&self.held).len()
    }
}

impl ExchangeRateRepository for FakeRates {
    fn save_rates(&self, table: &RateTable) -> Result<usize, RepositoryError> {
        let mut held = lock(&self.held);
        let mut stored = 0;
        for rate in table.rates() {
            let key = (table.on(), rate.base(), rate.quote());
            let row = (key.0, key.1, key.2, rate.units());
            match held
                .iter_mut()
                .find(|(on, base, quote, _)| (*on, *base, *quote) == key)
            {
                Some(existing) => *existing = row,
                None => held.push(row),
            }
            stored += 1;
        }
        Ok(stored)
    }

    fn rate_near(
        &self,
        base: Currency,
        quote: Currency,
        on: Date,
    ) -> Result<Option<(ExchangeRate, Date)>, RepositoryError> {
        let held = lock(&self.held);
        let mut nearest: Option<(ExchangeRate, Date)> = None;
        for &(day, stored_base, stored_quote, units) in held.iter() {
            // Either direction answers: a rate is a rate read backwards.
            let rate = if (stored_base, stored_quote) == (base, quote) {
                ExchangeRate::new(base, quote, units)
            } else if (stored_base, stored_quote) == (quote, base) {
                ExchangeRate::new(quote, base, units)
            } else {
                continue;
            }
            .map_err(|error| RepositoryError::Corrupt(error.to_string()))?;
            let closer = nearest.is_none_or(|(_, held_day)| {
                let (near, far) = (gap(day, on), gap(held_day, on));
                near < far || (near == far && day < held_day)
            });
            if closer {
                nearest = Some((rate, day));
            }
        }
        Ok(nearest)
    }
}

/// How many days apart two days are, in either direction.
fn gap(left: Date, right: Date) -> i64 {
    (left - right).whole_days().abs()
}

/// In-memory budgets, keyed by month and group as the database keys them.
#[derive(Debug, Default)]
pub struct FakeBudgets {
    held: Mutex<Vec<Budget>>,
    /// What each month is expected to bring in, by month.
    expected: Mutex<HashMap<String, Money>>,
}

impl BudgetRepository for FakeBudgets {
    fn budgets(&self, month: Month) -> Result<Vec<Budget>, RepositoryError> {
        Ok(lock(&self.held)
            .iter()
            .filter(|budget| budget.month() == month)
            .cloned()
            .collect())
    }

    fn set_budget(&self, budget: &Budget) -> Result<(), RepositoryError> {
        let mut held = lock(&self.held);
        held.retain(|kept| !(kept.month() == budget.month() && kept.key() == budget.key()));
        held.push(budget.clone());
        Ok(())
    }

    fn remove_budget(&self, month: Month, group: &str) -> Result<bool, RepositoryError> {
        let mut held = lock(&self.held);
        let key = label_key(group);
        let before = held.len();
        held.retain(|kept| !(kept.month() == month && kept.key() == key));
        Ok(held.len() != before)
    }

    fn rebudget(&self, from: &str, to: &str) -> Result<usize, RepositoryError> {
        let mut held = lock(&self.held);
        let (from, to) = (label_key(from), label_key(to));
        if from == to {
            return Ok(0);
        }
        let moving: Vec<Budget> = held
            .iter()
            .filter(|budget| budget.key() == from)
            .cloned()
            .collect();
        held.retain(|budget| budget.key() != from);
        let named = held
            .iter()
            .find(|budget| budget.key() == to)
            .map(|budget| budget.group().to_owned());
        let moved = moving.len();
        for budget in moving {
            let under = budget.under(named.as_deref().unwrap_or(&to));
            let existing = held
                .iter()
                .position(|kept| kept.month() == under.month() && kept.key() == under.key());
            match existing {
                // Two plans for one month are added: the spending is being
                // added too.
                Some(at) => {
                    held[at] = held[at].plus(&under).ok_or_else(|| {
                        RepositoryError::Corrupt(format!(
                            "budgets for {} are in two currencies",
                            under.month()
                        ))
                    })?;
                }
                None => held.push(under),
            }
        }
        Ok(moved)
    }

    fn income(&self, month: Month) -> Result<Option<Money>, RepositoryError> {
        Ok(lock(&self.expected).get(&month.to_string()).copied())
    }

    fn set_income(&self, month: Month, amount: Option<Money>) -> Result<(), RepositoryError> {
        let mut expected = lock(&self.expected);
        match amount {
            Some(amount) => expected.insert(month.to_string(), amount),
            None => expected.remove(&month.to_string()),
        };
        Ok(())
    }
}

/// In-memory group memberships.
#[derive(Debug, Default)]
pub struct FakeGroups {
    held: Mutex<Vec<CategoryGroup>>,
}

impl CategoryGroupRepository for FakeGroups {
    fn groups(&self) -> Result<Vec<CategoryGroup>, RepositoryError> {
        Ok(lock(&self.held).clone())
    }

    fn assign(&self, member: &CategoryGroup) -> Result<(), RepositoryError> {
        let mut held = lock(&self.held);
        // One category, one group: assigning it again moves it.
        held.retain(|kept| kept.category_key() != member.category_key());
        held.push(member.clone());
        Ok(())
    }

    fn unassign(&self, category: &str) -> Result<bool, RepositoryError> {
        let mut held = lock(&self.held);
        let key = label_key(category);
        let before = held.len();
        held.retain(|kept| kept.category_key() != key);
        Ok(held.len() != before)
    }

    fn rename_group(&self, from: &str, to: &str) -> Result<usize, RepositoryError> {
        let mut held = lock(&self.held);
        let (from, to) = (label_key(from), label_key(to));
        if from == to {
            return Ok(0);
        }
        let named = held
            .iter()
            .find(|member| member.group_key() == to)
            .map(|member| member.group().to_owned());
        let mut moved = 0;
        for member in held.iter_mut() {
            if member.group_key() != from {
                continue;
            }
            *member = CategoryGroup::new(named.as_deref().unwrap_or(&to), member.category())
                .map_err(|error| RepositoryError::Corrupt(error.to_string()))?;
            moved += 1;
        }
        Ok(moved)
    }

    fn regroup(&self, alias: &CategoryAlias) -> Result<usize, RepositoryError> {
        let mut held = lock(&self.held);
        let (from, to) = (alias.key(), label_key(alias.category()));
        if from == to {
            return Ok(0);
        }
        let mut moved = 0;
        for at in (0..held.len()).rev() {
            if held[at].category_key() != from {
                continue;
            }
            let group = held[at].group().to_owned();
            held.remove(at);
            // A merge leaves one membership where there were two.
            held.retain(|kept| kept.category_key() != to);
            held.push(
                CategoryGroup::new(&group, alias.category())
                    .map_err(|error| RepositoryError::Corrupt(error.to_string()))?,
            );
            moved += 1;
        }
        Ok(moved)
    }
}
/// In-memory settings.
#[derive(Debug, Default)]
pub struct FakeSettings {
    held: Mutex<Vec<(String, String)>>,
}

impl SettingsRepository for FakeSettings {
    fn setting(&self, key: &str) -> Result<Option<String>, RepositoryError> {
        Ok(lock(&self.held)
            .iter()
            .find(|(held, _)| held == key)
            .map(|(_, value)| value.clone()))
    }

    fn set_setting(&self, key: &str, value: Option<&str>) -> Result<(), RepositoryError> {
        let mut held = lock(&self.held);
        held.retain(|(held, _)| held != key);
        if let Some(value) = value {
            held.push((key.to_owned(), value.to_owned()));
        }
        Ok(())
    }
}

/// A rate source that answers from nowhere, for the use case tests.
#[derive(Debug)]
pub struct FakeRateSource {
    site: String,
    /// The days this source has rates for; every other day is a gap.
    has: Vec<Date>,
    /// Days it was asked about, in order.
    asked: Mutex<Vec<Date>>,
    /// Quotes it was asked for, as of the last call.
    wanted: Mutex<Vec<Currency>>,
}

impl FakeRateSource {
    /// A source answering for `has` and calling itself `site`.
    #[must_use]
    pub fn new(site: &str, has: impl IntoIterator<Item = Date>) -> Self {
        Self {
            site: site.to_owned(),
            has: has.into_iter().collect(),
            asked: Mutex::new(Vec::new()),
            wanted: Mutex::new(Vec::new()),
        }
    }

    /// Every day this source was asked about.
    #[must_use]
    pub fn asked(&self) -> Vec<Date> {
        lock(&self.asked).clone()
    }

    /// The quotes it was last asked for.
    #[must_use]
    pub fn wanted(&self) -> Vec<Currency> {
        lock(&self.wanted).clone()
    }
}

impl RateSource for FakeRateSource {
    fn site(&self) -> &str {
        &self.site
    }

    fn rates_on(
        &self,
        base: Currency,
        quotes: &[Currency],
        on: Date,
    ) -> Result<RateTable, RateSourceError> {
        lock(&self.asked).push(on);
        *lock(&self.wanted) = quotes.to_vec();
        if !self.has.contains(&on) {
            return Err(RateSourceError::NoSuchDay {
                site: self.site.clone(),
                day: on.to_string(),
            });
        }
        // Whatever was asked for, at a rate that is the same every day: these
        // tests are about which days and which currencies, not about figures.
        let mut table = RateTable::new(on, base);
        for quote in quotes {
            let units = match quote.as_str() {
                "VND" => 29_389.64,
                "RUB" => 94.897_569,
                _ => 1.1,
            };
            table
                .insert(*quote, units)
                .map_err(|error| RateSourceError::Unreadable {
                    site: self.site.clone(),
                    detail: error.to_string(),
                })?;
        }
        Ok(table)
    }
}
