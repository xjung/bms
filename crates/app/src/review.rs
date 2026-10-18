//! Reviewing the category vocabulary: walking the labels the banks supplied
//! and deciding, once, what each of them means.
//!
//! Deciding is not a bulk edit. Every decision is stored — as an approved
//! category, an alias onto one, or a description rule — so the next import of
//! the same label needs no decision at all. That is also what makes
//! "normalised" a derived fact: a label is normalised when the vocabulary
//! resolves it.

use std::cmp::Reverse;
use std::collections::HashMap;

use bms_domain::{Category, CategoryAlias, CategoryRule, Vocabulary, label_key};

use crate::categorize::CategorizationError;
use crate::ports::{
    CategoryAnswer, CategoryGroupRepository, CategoryPrompt, CategoryRequest,
    CategoryRuleRepository, CategoryUsage, CategoryVocabularyRepository, DescriptionUsage,
    LabelDecision, LabelReview, PromptError, RepositoryError, RequestContext,
    TransactionRepository,
};

/// One category label, with every spelling of it in use.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LabelGroup {
    /// Spellings in use, most common first.
    pub spellings: Vec<String>,
    /// Transactions carrying any of them.
    pub transactions: u64,
}

impl LabelGroup {
    /// The most common spelling, which is the one a decision applies to.
    #[must_use]
    pub fn label(&self) -> &str {
        self.spellings.first().map_or("", String::as_str)
    }
}

/// An approved category and how much it is used.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VocabularyEntry {
    /// The approved category.
    pub category: Category,
    /// Transactions resolving to it.
    pub transactions: u64,
    /// Labels that resolve to it, its own name included.
    pub labels: usize,
}

/// The state of the vocabulary: what is approved, and what is still waiting.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VocabularyReport {
    /// Approved categories, most used first.
    pub categories: Vec<VocabularyEntry>,
    /// Labels no decision covers yet, most used first.
    pub unreviewed: Vec<LabelGroup>,
}

/// What a review walk decided.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ReviewOutcome {
    /// Labels approved as categories in their own right.
    pub kept: Vec<Category>,
    /// Labels renamed or merged into another category.
    pub renamed: Vec<CategoryAlias>,
    /// Description rules written while splitting a label.
    pub rules: Vec<CategoryRule>,
    /// Stored transactions whose category changed.
    pub updated: usize,
    /// Labels left for later.
    pub skipped: Vec<String>,
}

impl ReviewOutcome {
    /// Whether the walk decided anything at all.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.kept.is_empty() && self.renamed.is_empty() && self.rules.is_empty()
    }
}

/// What a single relabelling did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RelabelChange {
    /// The alias as stored.
    pub alias: CategoryAlias,
    /// Stored transactions whose category changed.
    pub updated: usize,
}

/// What renaming an approved category did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CategoryRename {
    /// The category as it was named.
    pub from: Category,
    /// What it is called now.
    pub to: Category,
    /// Whether `to` was approved already, which makes this a merge.
    pub merged: bool,
    /// Labels resolving to `to` afterwards, the old name included.
    pub labels: usize,
    /// Stored transactions whose category changed.
    pub updated: usize,
    /// Rules that named the old category and now name the new one.
    pub rules: usize,
    /// Group memberships rewritten to the new name, so a renamed category
    /// keeps its place in whatever group it was in.
    pub grouped: usize,
}

/// What a rename did, which depends on what was named.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Renaming {
    /// An approved category was renamed, or merged into another one.
    Category(CategoryRename),
    /// A label the banks supplied was pointed at a category.
    Label(RelabelChange),
}

/// What removing an approved category left behind.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CategoryRemoval {
    /// The category that is gone.
    pub category: Category,
    /// Keys of the labels that resolved to it and now need reviewing again.
    pub labels: Vec<String>,
    /// Transactions carrying one of those labels.
    pub transactions: u64,
    /// Rules still assigning it, which would write the label back.
    pub rules: Vec<CategoryRule>,
}

/// What a removal forgot.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Removal {
    /// An approved category, with every alias onto it.
    Category(CategoryRemoval),
    /// One alias: its label counts as a bank label again.
    Alias(CategoryAlias),
    /// Nothing was known by that name.
    Unknown,
}

/// Review and edit the approved category vocabulary.
pub struct ReviewCategories<'a> {
    transactions: &'a dyn TransactionRepository,
    vocabulary: &'a dyn CategoryVocabularyRepository,
    rules: &'a dyn CategoryRuleRepository,
    groups: &'a dyn CategoryGroupRepository,
    prompt: &'a dyn CategoryPrompt,
}

impl<'a> ReviewCategories<'a> {
    /// Wire the use case to its ports.
    #[must_use]
    pub const fn new(
        transactions: &'a dyn TransactionRepository,
        vocabulary: &'a dyn CategoryVocabularyRepository,
        rules: &'a dyn CategoryRuleRepository,
        groups: &'a dyn CategoryGroupRepository,
        prompt: &'a dyn CategoryPrompt,
    ) -> Self {
        Self {
            transactions,
            vocabulary,
            rules,
            groups,
            prompt,
        }
    }

    /// What is approved, and what still needs a decision.
    ///
    /// # Errors
    ///
    /// Returns [`RepositoryError`] if the vocabulary or the transactions
    /// cannot be read.
    pub fn report(&self) -> Result<VocabularyReport, RepositoryError> {
        let categories = self.vocabulary.categories()?;
        let aliases = self.vocabulary.aliases()?;
        let vocabulary = Vocabulary::new(categories.clone(), aliases.clone());
        let usage = self.transactions.category_usage()?;

        // Transactions per approved category, counted through the aliases.
        let mut counts: HashMap<String, u64> = HashMap::new();
        for entry in &usage {
            if let Some(approved) = vocabulary.resolve(&entry.label) {
                *counts.entry(label_key(approved)).or_default() += entry.transactions;
            }
        }
        // Every category answers to its own name, so that counts as a label.
        let mut labels: HashMap<String, usize> = HashMap::new();
        for category in &categories {
            labels.insert(category.key(), 1);
        }
        for alias in &aliases {
            if !alias.is_identity() {
                *labels.entry(label_key(alias.category())).or_default() += 1;
            }
        }

        let mut entries: Vec<VocabularyEntry> = categories
            .into_iter()
            .map(|category| {
                let key = category.key();
                VocabularyEntry {
                    transactions: counts.get(&key).copied().unwrap_or_default(),
                    labels: labels.get(&key).copied().unwrap_or_default(),
                    category,
                }
            })
            .collect();
        entries.sort_by(|left, right| {
            right
                .transactions
                .cmp(&left.transactions)
                .then_with(|| left.category.name().cmp(right.category.name()))
        });

        Ok(VocabularyReport {
            categories: entries,
            unreviewed: group(&usage, &vocabulary),
        })
    }

    /// The distinct descriptions carrying `label`, most used first.
    ///
    /// What [`Self::run`] drills into when a label means several things, and
    /// what a page needs to ask the same questions without a terminal: one
    /// request per label, then one rule per answer.
    ///
    /// # Errors
    ///
    /// Returns [`RepositoryError`] if the transactions cannot be read.
    pub fn descriptions(&self, label: &str) -> Result<Vec<DescriptionUsage>, RepositoryError> {
        self.transactions.description_usage(label)
    }

    /// Walk every unreviewed label, asking what it means.
    ///
    /// # Errors
    ///
    /// Returns [`CategorizationError::Prompt`] if there is nobody to ask, and
    /// [`CategorizationError`] if a decision cannot be stored.
    pub fn run(&self) -> Result<ReviewOutcome, CategorizationError> {
        let mut vocabulary =
            Vocabulary::new(self.vocabulary.categories()?, self.vocabulary.aliases()?);
        let mut outcome = ReviewOutcome::default();
        let groups = group(&self.transactions.category_usage()?, &vocabulary);
        if groups.is_empty() {
            return Ok(outcome);
        }
        if !self.prompt.is_available() {
            return Err(PromptError::Unavailable(
                "reviewing categories needs a terminal on standard input".to_owned(),
            )
            .into());
        }

        for (reviewed, group) in groups.iter().enumerate() {
            let known = vocabulary.categories();
            let decision = self.prompt.review(&LabelReview {
                spellings: &group.spellings,
                transactions: group.transactions,
                known: &known,
                remaining: groups.len() - reviewed,
            })?;

            match decision {
                LabelDecision::Keep => {
                    let category = self.approve(&mut vocabulary, group.label())?;
                    // Rewrites the other spellings of the label onto this one.
                    let alias = vocabulary.alias(group.label(), &category)?;
                    self.vocabulary.save_alias(&alias)?;
                    outcome.updated += self.transactions.relabel(&alias)?;
                    outcome.kept.push(category);
                }
                LabelDecision::Rename(name) => {
                    let alias = self.relabel(&mut vocabulary, group.label(), &name)?;
                    outcome.updated += alias.updated;
                    outcome.renamed.push(alias.alias);
                }
                LabelDecision::Split => self.split(group, &mut vocabulary, &mut outcome)?,
                LabelDecision::Skip => outcome.skipped.push(group.label().to_owned()),
                LabelDecision::StopAsking => {
                    outcome.skipped.extend(
                        groups[reviewed..]
                            .iter()
                            .map(|left| left.label().to_owned()),
                    );
                    break;
                }
            }
        }
        Ok(outcome)
    }

    /// Rename `from` to `to`, whether `from` is a category or a bank label.
    ///
    /// An approved category is renamed as a category: its labels, its rules
    /// and its transactions all follow, and a `to` that is approved already
    /// swallows it. Anything else is a label the banks supplied, which is
    /// pointed at `to` instead, creating `to` if it is new.
    ///
    /// The two readings agree on what a person means by "call this that", and
    /// the category one is the only one that can undo a merge: it takes `to`
    /// literally rather than resolving it, so a name currently pointed
    /// somewhere else can be claimed back.
    ///
    /// # Errors
    ///
    /// Returns [`CategorizationError`] if either side is blank or storage
    /// fails.
    pub fn rename(&self, from: &str, to: &str) -> Result<Renaming, CategorizationError> {
        let mut vocabulary =
            Vocabulary::new(self.vocabulary.categories()?, self.vocabulary.aliases()?);
        match vocabulary.category(from).cloned() {
            Some(category) => self
                .rename_category(&vocabulary, &category, to)
                .map(Renaming::Category),
            None => self.relabel(&mut vocabulary, from, to).map(Renaming::Label),
        }
    }

    /// Forget an approved category and its aliases, or forget one alias.
    ///
    /// Nothing is deleted from the history: the transactions keep the label
    /// they carry, which simply stops resolving, so
    /// [`Self::run`] offers it again.
    ///
    /// Its place in a budget group goes with it. A membership names a
    /// category, and there is no longer a category of that name; leaving the
    /// row would have the Groups page listing something the vocabulary has
    /// never heard of.
    ///
    /// # Errors
    ///
    /// Returns [`CategorizationError`] if the vocabulary cannot be read or
    /// written.
    pub fn remove(&self, name: &str) -> Result<Removal, CategorizationError> {
        let aliases = self.vocabulary.aliases()?;
        let vocabulary = Vocabulary::new(self.vocabulary.categories()?, aliases.clone());
        let Some(category) = vocabulary.category(name).cloned() else {
            let key = label_key(name);
            let Some(alias) = aliases.into_iter().find(|alias| alias.key() == key) else {
                return Ok(Removal::Unknown);
            };
            self.vocabulary.remove_alias(alias.label())?;
            return Ok(Removal::Alias(alias));
        };

        // Counted before the removal: afterwards nothing says which labels
        // used to resolve here.
        let labels: Vec<String> = vocabulary
            .labels_for(category.name())
            .into_iter()
            .map(str::to_owned)
            .collect();
        let resolved = |label: &str| labels.binary_search(&label_key(label)).is_ok();
        let transactions = self
            .transactions
            .category_usage()?
            .iter()
            .filter(|usage| resolved(&usage.label))
            .map(|usage| usage.transactions)
            .sum();
        let rules = self
            .rules
            .all()?
            .into_iter()
            .filter(|rule| resolved(rule.category()))
            .collect();

        self.vocabulary.remove_category(&category)?;
        self.groups.unassign(category.name())?;
        Ok(Removal::Category(CategoryRemoval {
            category,
            labels,
            transactions,
            rules,
        }))
    }

    /// Move an approved category, and everything pointing at it, onto `to`.
    ///
    /// # Errors
    ///
    /// Returns [`CategorizationError`] if `to` is blank or storage fails.
    fn rename_category(
        &self,
        vocabulary: &Vocabulary,
        from: &Category,
        to: &str,
    ) -> Result<CategoryRename, CategorizationError> {
        let target = Category::new(to)?;
        let merged = target.key() != from.key() && vocabulary.category(target.name()).is_some();
        // Both sides' labels, because a merge inherits the target's too, plus
        // the new name itself, which rows may already carry in another
        // spelling. Sorted and deduplicated, so nothing is rewritten twice.
        let mut labels: Vec<String> = vocabulary
            .labels_for(from.name())
            .into_iter()
            .chain(vocabulary.labels_for(target.name()))
            .map(str::to_owned)
            .chain([target.key()])
            .collect();
        labels.sort_unstable();
        labels.dedup();

        self.vocabulary.rename(from, &target)?;
        let mut updated = 0;
        let mut rules = 0;
        let mut grouped = 0;
        for label in &labels {
            // The key stands in for the label: it matches every spelling of
            // it, which is exactly what the stored rows need rewriting by.
            let alias = CategoryAlias::new(label, target.name())?;
            updated += self.transactions.relabel(&alias)?;
            rules += self.rules.reassign(&alias)?;
            // A renamed category keeps its place in its group, as it keeps
            // its rows and its rules.
            grouped += self.groups.regroup(&alias)?;
        }

        Ok(CategoryRename {
            from: from.clone(),
            to: target,
            merged,
            labels: labels.len(),
            updated,
            rules,
            grouped,
        })
    }

    /// Ask about each description carrying a label, writing a rule per answer.
    ///
    /// The label itself stays unreviewed: whatever rows a split leaves behind
    /// still carry it, so the next walk offers them again.
    ///
    /// # Errors
    ///
    /// Returns [`CategorizationError`] if a rule cannot be stored.
    fn split(
        &self,
        group: &LabelGroup,
        vocabulary: &mut Vocabulary,
        outcome: &mut ReviewOutcome,
    ) -> Result<(), CategorizationError> {
        let usage = self.transactions.description_usage(group.label())?;
        for (asked, description) in usage.iter().enumerate() {
            let known = vocabulary.categories();
            let answer = self.prompt.ask(&CategoryRequest {
                description: &description.description,
                // The label being split is what these rows already say, so it
                // is no use as a default.
                suggestion: None,
                known: &known,
                context: RequestContext::Usage {
                    transactions: description.transactions,
                    totals: &description.totals,
                },
                remaining: usage.len() - asked,
            })?;

            match answer {
                CategoryAnswer::Category(name) => {
                    let category = self.approve(vocabulary, &name)?;
                    let rule = CategoryRule::new(&description.description, category.name())?;
                    self.rules.save(&rule)?;
                    // A split names one description, and nothing outranks such
                    // a rule.
                    outcome.updated += self.transactions.recategorize(&rule, &[])?;
                    outcome.rules.push(rule);
                }
                CategoryAnswer::Skip => {}
                CategoryAnswer::StopAsking => break,
            }
        }
        Ok(())
    }

    /// Point `label` at `category`, approving the category if it is new.
    ///
    /// # Errors
    ///
    /// Returns [`CategorizationError`] if either side is blank or storage
    /// fails.
    fn relabel(
        &self,
        vocabulary: &mut Vocabulary,
        label: &str,
        category: &str,
    ) -> Result<RelabelChange, CategorizationError> {
        let approved = self.approve(vocabulary, category)?;
        let alias = vocabulary.alias(label, &approved)?;
        self.vocabulary.save_alias(&alias)?;
        let updated = self.transactions.relabel(&alias)?;
        Ok(RelabelChange { alias, updated })
    }

    /// The approved category for `name`, approving it if it is new.
    ///
    /// A name the vocabulary already resolves keeps the approved spelling, so
    /// answering with a label that has itself been renamed lands on the
    /// rename.
    ///
    /// # Errors
    ///
    /// Returns [`CategorizationError`] if `name` is blank or cannot be stored.
    fn approve(
        &self,
        vocabulary: &mut Vocabulary,
        name: &str,
    ) -> Result<Category, CategorizationError> {
        if let Some(approved) = vocabulary.resolve(name) {
            return Ok(Category::new(approved)?);
        }
        let category = vocabulary.approve(name)?;
        self.vocabulary.approve(&category)?;
        Ok(category)
    }
}

/// Fold the labels in use into groups the vocabulary does not resolve.
///
/// `usage` arrives most used first, so each group's first spelling is its most
/// common one.
fn group(usage: &[CategoryUsage], vocabulary: &Vocabulary) -> Vec<LabelGroup> {
    let mut groups: Vec<LabelGroup> = Vec::new();
    let mut seen: HashMap<String, usize> = HashMap::new();

    for entry in usage {
        if vocabulary.is_reviewed(&entry.label) {
            continue;
        }
        match seen.get(&label_key(&entry.label)) {
            Some(&at) => {
                let group: &mut LabelGroup = &mut groups[at];
                group.spellings.push(entry.label.clone());
                group.transactions += entry.transactions;
            }
            None => {
                seen.insert(label_key(&entry.label), groups.len());
                groups.push(LabelGroup {
                    spellings: vec![entry.label.clone()],
                    transactions: entry.transactions,
                });
            }
        }
    }
    groups.sort_by_key(|group| Reverse(group.transactions));
    groups
}

#[cfg(test)]
mod tests {
    use time::macros::datetime;

    use bms_domain::CategoryGroup;

    use super::*;
    use crate::ports::{CategoryAnswer, SilentPrompt};
    use crate::testing::{
        FakeGroups, FakeRuleRepository, FakeTransactionRepository, FakeVocabulary, ScriptedPrompt,
        dated_transaction, transaction,
    };

    fn category(name: &str) -> Category {
        Category::new(name).expect("fixture category is valid")
    }

    fn alias(label: &str, name: &str) -> CategoryAlias {
        CategoryAlias::new(label, name).expect("fixture alias is valid")
    }

    /// Two spellings of one label plus a second label, as a bank would leave
    /// them.
    fn store() -> FakeTransactionRepository {
        FakeTransactionRepository::with_stored(vec![
            transaction("Магазин 21", Some("Супермаркеты")),
            dated_transaction(
                datetime!(2026-08-12 10:00:00),
                "Евроопт",
                Some("Супермаркеты"),
            ),
            dated_transaction(
                datetime!(2026-08-13 10:00:00),
                "Магазин 21",
                Some("супермаркеты"),
            ),
            dated_transaction(datetime!(2026-08-14 10:00:00), "Ольга П.", Some("Переводы")),
        ])
    }

    #[test]
    fn keeping_a_label_approves_it_and_unifies_its_spellings() {
        let store = store();
        let vocabulary = FakeVocabulary::default();
        let rules = FakeRuleRepository::default();
        let groups = FakeGroups::default();
        let prompt =
            ScriptedPrompt::default().reviewing(vec![LabelDecision::Keep, LabelDecision::Skip]);

        let outcome = ReviewCategories::new(&store, &vocabulary, &rules, &groups, &prompt)
            .run()
            .expect("the decisions are usable");

        // Most used label first, with both spellings shown.
        assert_eq!(
            prompt.reviewed(),
            vec![
                vec!["Супермаркеты".to_owned(), "супермаркеты".to_owned()],
                vec!["Переводы".to_owned()],
            ]
        );
        assert_eq!(outcome.kept, vec![category("Супермаркеты")]);
        assert_eq!(outcome.updated, 1, "the odd spelling was rewritten");
        assert_eq!(outcome.skipped, vec!["Переводы"]);
        assert_eq!(
            vocabulary.categories().expect("readable"),
            vec![category("Супермаркеты")]
        );
        let stored = store.stored();
        let labels: Vec<Option<&str>> = stored
            .iter()
            .map(bms_domain::Transaction::category)
            .collect();
        assert_eq!(
            labels,
            [
                Some("Супермаркеты"),
                Some("Супермаркеты"),
                Some("Супермаркеты"),
                Some("Переводы")
            ]
        );
    }

    #[test]
    fn renaming_merges_a_label_into_a_category() {
        let store = store();
        let vocabulary = FakeVocabulary::with(vec![category("Продукты")], Vec::new());
        let rules = FakeRuleRepository::default();
        let groups = FakeGroups::default();
        let prompt = ScriptedPrompt::default().reviewing(vec![
            LabelDecision::Rename("продукты".to_owned()),
            LabelDecision::StopAsking,
        ]);

        let outcome = ReviewCategories::new(&store, &vocabulary, &rules, &groups, &prompt)
            .run()
            .expect("the decisions are usable");

        // The approved spelling wins over the one typed.
        assert_eq!(outcome.renamed, vec![alias("Супермаркеты", "Продукты")]);
        assert_eq!(outcome.updated, 3, "every spelling of the label moved");
        assert_eq!(outcome.skipped, vec!["Переводы"]);
        assert_eq!(store.stored()[0].category(), Some("Продукты"));
        assert_eq!(prompt.offered()[0], vec!["Продукты".to_owned()]);
    }

    #[test]
    fn a_reviewed_label_is_not_offered_again() {
        let store = store();
        let vocabulary = FakeVocabulary::with(
            vec![category("Продукты")],
            vec![alias("Супермаркеты", "Продукты")],
        );
        let rules = FakeRuleRepository::default();
        let groups = FakeGroups::default();
        let prompt = ScriptedPrompt::default().reviewing(vec![LabelDecision::Keep]);

        let outcome = ReviewCategories::new(&store, &vocabulary, &rules, &groups, &prompt)
            .run()
            .expect("the decision is usable");

        assert_eq!(prompt.reviewed(), vec![vec!["Переводы".to_owned()]]);
        assert_eq!(outcome.kept, vec![category("Переводы")]);
    }

    #[test]
    fn splitting_asks_about_each_description_and_leaves_the_rest() {
        let store = FakeTransactionRepository::with_stored(vec![
            transaction("Ольга П.", Some("Переводы")),
            dated_transaction(datetime!(2026-08-12 10:00:00), "Ольга П.", Some("Переводы")),
            dated_transaction(
                datetime!(2026-08-13 10:00:00),
                "Между своими счетами",
                Some("Переводы"),
            ),
        ]);
        let vocabulary = FakeVocabulary::default();
        let rules = FakeRuleRepository::default();
        let groups = FakeGroups::default();
        let prompt = ScriptedPrompt::new(vec![
            CategoryAnswer::Category("Кафе".to_owned()),
            CategoryAnswer::Skip,
        ])
        .reviewing(vec![LabelDecision::Split]);

        let outcome = ReviewCategories::new(&store, &vocabulary, &rules, &groups, &prompt)
            .run()
            .expect("the decisions are usable");

        // Descriptions are offered most used first, and no hint is given: the
        // label being split is what the rows already say.
        assert_eq!(prompt.asked(), vec!["Ольга П.", "Между своими счетами"]);
        assert_eq!(prompt.hints(), vec![None, None]);
        assert_eq!(
            outcome.rules,
            vec![CategoryRule::new("Ольга П.", "Кафе").expect("valid")]
        );
        assert_eq!(outcome.updated, 2);
        assert_eq!(rules.all().expect("readable").len(), 1);

        let stored = store.stored();
        let labels: Vec<Option<&str>> = stored
            .iter()
            .map(bms_domain::Transaction::category)
            .collect();
        assert_eq!(labels, [Some("Кафе"), Some("Кафе"), Some("Переводы")]);
        // The label keeps the row nobody decided about, so the next walk
        // offers it again.
        let left = ReviewCategories::new(&store, &vocabulary, &rules, &groups, &SilentPrompt)
            .report()
            .expect("readable");
        assert_eq!(left.unreviewed.len(), 1);
        assert_eq!(left.unreviewed[0].label(), "Переводы");
        assert_eq!(left.unreviewed[0].transactions, 1);
    }

    #[test]
    fn the_report_counts_transactions_through_the_aliases() {
        let store = store();
        let vocabulary = FakeVocabulary::with(
            vec![category("Продукты"), category("Подписки")],
            vec![alias("Супермаркеты", "Продукты")],
        );
        let rules = FakeRuleRepository::default();
        let groups = FakeGroups::default();

        let report = ReviewCategories::new(&store, &vocabulary, &rules, &groups, &SilentPrompt)
            .report()
            .expect("readable");

        // Both spellings of the aliased label count towards Продукты.
        assert_eq!(report.categories[0].category, category("Продукты"));
        assert_eq!(report.categories[0].transactions, 3);
        assert_eq!(
            report.categories[0].labels, 2,
            "its own name plus one alias"
        );
        // An approved category nothing uses yet still shows.
        assert_eq!(report.categories[1].category, category("Подписки"));
        assert_eq!(report.categories[1].transactions, 0);
        assert_eq!(report.categories[1].labels, 1);
        assert_eq!(report.unreviewed.len(), 1);
        assert_eq!(report.unreviewed[0].label(), "Переводы");
    }

    #[test]
    fn renaming_outside_a_walk_records_the_same_decision() {
        let store = store();
        let vocabulary = FakeVocabulary::default();
        let rules = FakeRuleRepository::default();
        let groups = FakeGroups::default();
        let review = ReviewCategories::new(&store, &vocabulary, &rules, &groups, &SilentPrompt);

        let renaming = review
            .rename("супермаркеты", "Продукты")
            .expect("both sides are filled");

        let Renaming::Label(change) = renaming else {
            panic!("a label nobody approved is a label, not a category")
        };
        assert_eq!(change.alias, alias("супермаркеты", "Продукты"));
        assert_eq!(change.updated, 3);
        assert_eq!(
            vocabulary.categories().expect("readable"),
            vec![category("Продукты")]
        );
        // Nothing is left to review but the other label.
        let report = review.report().expect("readable");
        assert_eq!(report.unreviewed.len(), 1);
        assert!(review.rename("Переводы", " ").is_err());
    }

    /// The mess a rename has to undo: `Долг` was merged into `В долг`, so the
    /// wanted name is now only an alias of the unwanted one.
    fn merged_by_mistake() -> (
        FakeTransactionRepository,
        FakeVocabulary,
        FakeRuleRepository,
    ) {
        let store = FakeTransactionRepository::with_stored(vec![
            transaction("Ольга П.", Some("В долг")),
            dated_transaction(datetime!(2026-08-12 10:00:00), "Пётр С.", Some("В долг")),
        ]);
        let vocabulary = FakeVocabulary::with(
            vec![category("В долг")],
            vec![alias("В долг", "В долг"), alias("Долг", "В долг")],
        );
        let rules = FakeRuleRepository::with_rules(vec![
            CategoryRule::new("Ольга П.", "В долг").expect("fixture rule is valid"),
        ]);
        (store, vocabulary, rules)
    }

    #[test]
    fn renaming_a_category_takes_its_labels_rules_and_history_with_it() {
        let (store, vocabulary, rules) = merged_by_mistake();
        let groups = FakeGroups::default();
        let review = ReviewCategories::new(&store, &vocabulary, &rules, &groups, &SilentPrompt);

        let renaming = review
            .rename("В долг", "Долг")
            .expect("both sides are filled");

        let Renaming::Category(renamed) = renaming else {
            panic!("an approved category is renamed, not aliased")
        };
        assert_eq!(renamed.to, category("Долг"));
        assert!(
            !renamed.merged,
            "the wanted name was an alias, not a category of its own"
        );
        assert_eq!(renamed.labels, 2, "the old name still resolves");
        assert_eq!(renamed.updated, 2);
        assert_eq!(renamed.rules, 1);
        assert_eq!(
            vocabulary.categories().expect("readable"),
            vec![category("Долг")],
            "the old category is gone rather than shadowed"
        );
        assert!(
            store
                .stored()
                .iter()
                .all(|stored| stored.category() == Some("Долг"))
        );
        assert_eq!(rules.all().expect("readable")[0].category(), "Долг");
        // A later statement using the old wording still lands in the category.
        let now = Vocabulary::new(
            vocabulary.categories().expect("readable"),
            vocabulary.aliases().expect("readable"),
        );
        assert_eq!(now.resolve("в долг"), Some("Долг"));
        assert_eq!(review.report().expect("readable").unreviewed, []);
    }

    #[test]
    fn renaming_onto_an_approved_category_merges_the_two() {
        let store = FakeTransactionRepository::with_stored(vec![
            transaction("Магазин 21", Some("Супермаркеты")),
            dated_transaction(datetime!(2026-08-12 10:00:00), "Соседи", Some("Продукты")),
        ]);
        let vocabulary = FakeVocabulary::with(
            vec![category("Супермаркеты"), category("Продукты")],
            vec![
                alias("Супермаркеты", "Супермаркеты"),
                alias("Продукты", "Продукты"),
                alias("Магазины", "Супермаркеты"),
            ],
        );
        let rules = FakeRuleRepository::default();
        let groups = FakeGroups::default();
        let review = ReviewCategories::new(&store, &vocabulary, &rules, &groups, &SilentPrompt);

        let renaming = review
            .rename("Супермаркеты", "Продукты")
            .expect("both sides are filled");

        let Renaming::Category(renamed) = renaming else {
            panic!("an approved category is renamed, not aliased")
        };
        assert!(renamed.merged);
        assert_eq!(renamed.labels, 3, "both sides' labels, and no duplicates");
        assert_eq!(renamed.updated, 1, "the rows already there are left alone");
        assert_eq!(
            vocabulary.categories().expect("readable"),
            vec![category("Продукты")]
        );
    }

    #[test]
    fn re_spelling_a_category_keeps_it_and_its_labels() {
        let store =
            FakeTransactionRepository::with_stored(vec![transaction("Соседи", Some("еда"))]);
        let vocabulary = FakeVocabulary::with(vec![category("еда")], vec![alias("еда", "еда")]);
        let rules = FakeRuleRepository::default();
        let groups = FakeGroups::default();
        let review = ReviewCategories::new(&store, &vocabulary, &rules, &groups, &SilentPrompt);

        let renaming = review.rename("ЕДА", "Еда").expect("both sides are filled");

        let Renaming::Category(renamed) = renaming else {
            panic!("an approved category is renamed, not aliased")
        };
        assert!(!renamed.merged, "a category cannot merge into itself");
        assert_eq!(renamed.labels, 1);
        assert_eq!(renamed.updated, 1, "the stored rows adopt the new spelling");
        assert_eq!(
            vocabulary.categories().expect("readable"),
            vec![category("Еда")]
        );
        assert_eq!(store.stored()[0].category(), Some("Еда"));
    }

    #[test]
    fn removing_a_category_puts_its_labels_back_up_for_review() {
        let (store, vocabulary, rules) = merged_by_mistake();
        let groups = FakeGroups::default();
        let review = ReviewCategories::new(&store, &vocabulary, &rules, &groups, &SilentPrompt);

        let removal = review.remove("в долг").expect("readable");

        let Removal::Category(removed) = removal else {
            panic!("an approved category is removed as a category")
        };
        assert_eq!(removed.category, category("В долг"));
        assert_eq!(removed.labels, ["в долг", "долг"]);
        assert_eq!(removed.transactions, 2);
        assert_eq!(removed.rules.len(), 1, "the rule would write it back");
        assert!(vocabulary.categories().expect("readable").is_empty());
        assert!(vocabulary.aliases().expect("readable").is_empty());
        // The history keeps its label; it is simply unreviewed again.
        assert_eq!(store.stored()[0].category(), Some("В долг"));
        let report = review.report().expect("readable");
        assert_eq!(report.unreviewed.len(), 1);
        assert_eq!(report.unreviewed[0].transactions, 2);
    }

    /// A membership names a category, so forgetting the category has to take
    /// the membership with it — otherwise the Groups page goes on listing
    /// something the vocabulary has never heard of.
    #[test]
    fn forgetting_a_category_takes_it_out_of_its_group() {
        let (store, vocabulary, rules) = merged_by_mistake();
        let groups = FakeGroups::default();
        groups
            .assign(&CategoryGroup::new("Займы", "В долг").expect("a membership"))
            .expect("storable");
        let review = ReviewCategories::new(&store, &vocabulary, &rules, &groups, &SilentPrompt);

        review.remove("в долг").expect("readable");

        assert!(
            groups.groups().expect("readable").is_empty(),
            "no group goes on naming a category that is gone"
        );
    }

    #[test]
    fn removing_a_label_forgets_only_what_it_resolved_to() {
        let (store, vocabulary, rules) = merged_by_mistake();
        let groups = FakeGroups::default();
        let review = ReviewCategories::new(&store, &vocabulary, &rules, &groups, &SilentPrompt);

        let removal = review.remove("ДОЛГ").expect("readable");

        assert_eq!(removal, Removal::Alias(alias("Долг", "В долг")));
        assert_eq!(
            vocabulary.categories().expect("readable"),
            vec![category("В долг")],
            "the category it pointed at stays"
        );
        assert_eq!(
            vocabulary.aliases().expect("readable"),
            vec![alias("В долг", "В долг")]
        );
        assert_eq!(review.remove("Долг").expect("readable"), Removal::Unknown);
    }

    #[test]
    fn a_review_without_anyone_to_ask_is_refused() {
        let store = store();
        let vocabulary = FakeVocabulary::default();
        let rules = FakeRuleRepository::default();
        let groups = FakeGroups::default();

        let error = ReviewCategories::new(&store, &vocabulary, &rules, &groups, &SilentPrompt)
            .run()
            .expect_err("there is nothing a silent review could decide");

        assert!(matches!(error, CategorizationError::Prompt(_)));
        assert!(error.to_string().contains("terminal"));
    }

    #[test]
    fn a_fully_reviewed_store_needs_no_terminal() {
        let store =
            FakeTransactionRepository::with_stored(vec![transaction("Магазин 21", Some("Продукты"))]);
        let vocabulary = FakeVocabulary::with(vec![category("Продукты")], Vec::new());
        let rules = FakeRuleRepository::default();
        let groups = FakeGroups::default();

        let outcome = ReviewCategories::new(&store, &vocabulary, &rules, &groups, &SilentPrompt)
            .run()
            .expect("there is nothing to ask about");

        assert!(outcome.is_empty());
        assert!(outcome.skipped.is_empty());
    }
}
