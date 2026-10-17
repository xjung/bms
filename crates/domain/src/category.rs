//! Categories: the approved vocabulary, the aliases that fold bank labels onto
//! it, and the learned map from a transaction description to a category.
//!
//! Two maps, both keyed on the same folded label ([`label_key`]), compose to
//! give a transaction its category:
//!
//! | map | level | written by |
//! | --- | --- | --- |
//! | [`RuleMap`] | description, e.g. `MARKETPAY*FRESH` | the import question |
//! | [`Vocabulary`] | category label, e.g. `Супермаркеты` | the review walk |
//!
//! A label that resolves through the vocabulary has been approved by a person;
//! one that does not is still the bank's wording, waiting to be reviewed. That
//! is the whole of what "normalised" means here: it is a property of the label,
//! derived on demand, never a flag stored per transaction that a later rename
//! would leave stale.

use std::cmp::Reverse;
use std::collections::HashMap;

use thiserror::Error;

use crate::condition::{Condition, Facts};

/// Letter folded away so `ё` and `е` never split a label in two.
const YO: char = '\u{451}';

/// Replacement for [`YO`].
const YE: char = '\u{435}';

/// Failure to build a category, an alias or a rule.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum CategoryError {
    /// A category name with no characters in it.
    #[error("a category needs a name")]
    EmptyCategory,
    /// An alias with nothing to match on.
    #[error("a category alias needs a label")]
    EmptyLabel,
    /// A rule with nothing to match on.
    #[error("a category rule needs a description")]
    EmptyDescription,
    /// A condition rule whose sentence does not read.
    #[error("`{condition}` is not a condition: {detail}")]
    InvalidCondition {
        /// The condition as written.
        condition: String,
        /// Which word the reader stopped at, and what it wanted there.
        detail: String,
    },
}

/// Fold a human label into a key for case- and spacing-insensitive matching.
///
/// Statement exports are inconsistent about capitalisation, `ё` and wrapped
/// whitespace, and a person typing a category is inconsistent about all three,
/// so descriptions and categories are compared through this key rather than
/// literally.
///
/// # Examples
///
/// ```
/// use bms_domain::label_key;
/// assert_eq!(label_key(" Кафе\nу  дома "), "кафе у дома");
/// assert_eq!(label_key("ЖКХ"), label_key("жкх"));
/// ```
#[must_use]
pub fn label_key(text: &str) -> String {
    let folded: String = text
        .to_lowercase()
        .chars()
        .map(|character| if character == YO { YE } else { character })
        .collect();
    folded.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Trim a label and reject it when nothing is left.
///
/// # Errors
///
/// Returns `error` if `text` is blank.
fn require(text: &str, error: CategoryError) -> Result<String, CategoryError> {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return Err(error);
    }
    Ok(trimmed.to_owned())
}

/// A category a person has approved: the spelling reports will use.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Category {
    name: String,
}

impl Category {
    /// Approve `name` as a category.
    ///
    /// # Errors
    ///
    /// Returns [`CategoryError::EmptyCategory`] if `name` is blank.
    ///
    /// # Examples
    ///
    /// ```
    /// use bms_domain::Category;
    /// let category = Category::new(" Продукты ")?;
    /// assert_eq!(category.name(), "Продукты");
    /// assert_eq!(category.key(), "продукты");
    /// # Ok::<(), bms_domain::CategoryError>(())
    /// ```
    pub fn new(name: &str) -> Result<Self, CategoryError> {
        require(name, CategoryError::EmptyCategory).map(|name| Self { name })
    }

    /// The approved spelling.
    #[must_use]
    pub fn name(&self) -> &str {
        &self.name
    }

    /// Matching key of the name.
    #[must_use]
    pub fn key(&self) -> String {
        label_key(&self.name)
    }
}

/// A bank's category label mapped onto an approved [`Category`].
///
/// An alias whose label folds to its category's key records "I looked at this
/// label and it is right as it is"; any other alias is a rename or a merge.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CategoryAlias {
    label: String,
    category: String,
}

impl CategoryAlias {
    /// Map `label` onto `category`.
    ///
    /// # Errors
    ///
    /// Returns [`CategoryError`] if either side is blank.
    pub fn new(label: &str, category: &str) -> Result<Self, CategoryError> {
        Ok(Self {
            label: require(label, CategoryError::EmptyLabel)?,
            category: require(category, CategoryError::EmptyCategory)?,
        })
    }

    /// The label as the statement spelled it.
    #[must_use]
    pub fn label(&self) -> &str {
        &self.label
    }

    /// The approved category it resolves to.
    #[must_use]
    pub fn category(&self) -> &str {
        &self.category
    }

    /// Matching key of the label.
    #[must_use]
    pub fn key(&self) -> String {
        label_key(&self.label)
    }

    /// Whether this alias only confirms a label, rather than changing it.
    #[must_use]
    pub fn is_identity(&self) -> bool {
        self.key() == label_key(&self.category)
    }
}

/// How a rule decides whether it covers a transaction.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Matching {
    /// One description, compared through [`label_key`].
    #[default]
    Literal,
    /// A sentence about a transaction, in the language [`Condition`] reads.
    Condition,
}

impl Matching {
    /// The word used for this kind of matching on the command line and in
    /// storage.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Literal => "literal",
            Self::Condition => "condition",
        }
    }
}

/// A learned association between a transaction and a category.
///
/// A rule is either one description or a condition covering many transactions.
/// The two are kept apart rather than merged into one clever string: a
/// merchant called `C++ Cafe (Hanoi)` is a description, not a broken sentence
/// about money.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CategoryRule {
    description: String,
    category: String,
    matching: Matching,
}

impl CategoryRule {
    /// Build a rule for one description, trimming both sides.
    ///
    /// # Arguments
    ///
    /// * `description` - transaction description the rule matches, kept in the
    ///   spelling it was first seen in
    /// * `category` - category to assign
    ///
    /// # Errors
    ///
    /// Returns [`CategoryError`] if either side is blank.
    ///
    /// # Examples
    ///
    /// ```
    /// use bms_domain::CategoryRule;
    /// let rule = CategoryRule::new("MARKETPAY*FRESH", "Путешествия")?;
    /// assert_eq!(rule.key(), "marketpay*fresh");
    /// # Ok::<(), bms_domain::CategoryError>(())
    /// ```
    pub fn new(description: &str, category: &str) -> Result<Self, CategoryError> {
        Ok(Self {
            description: require(description, CategoryError::EmptyDescription)?,
            category: require(category, CategoryError::EmptyCategory)?,
            matching: Matching::Literal,
        })
    }

    /// Build a rule covering every transaction a condition is true of.
    ///
    /// # Errors
    ///
    /// Returns [`CategoryError`] if either side is blank, and
    /// [`CategoryError::InvalidCondition`] if the condition does not read.
    ///
    /// # Examples
    ///
    /// ```
    /// use bms_domain::CategoryRule;
    /// let rule = CategoryRule::condition(r#"description like "Uber\*""#, "Такси")?;
    /// assert!(rule.is_condition());
    /// # Ok::<(), bms_domain::CategoryError>(())
    /// ```
    pub fn condition(condition: &str, category: &str) -> Result<Self, CategoryError> {
        let rule = Self {
            description: require(condition, CategoryError::EmptyDescription)?,
            category: require(category, CategoryError::EmptyCategory)?,
            matching: Matching::Condition,
        };
        rule.compile().map(|_| rule)
    }

    /// Build a rule of either kind.
    ///
    /// # Errors
    ///
    /// Returns [`CategoryError`] if either side is blank or a condition does
    /// not read.
    pub fn matching(
        description: &str,
        category: &str,
        matching: Matching,
    ) -> Result<Self, CategoryError> {
        match matching {
            Matching::Literal => Self::new(description, category),
            Matching::Condition => Self::condition(description, category),
        }
    }

    /// The description as first seen, or the condition as written.
    #[must_use]
    pub fn description(&self) -> &str {
        &self.description
    }

    /// The category to assign.
    #[must_use]
    pub fn category(&self) -> &str {
        &self.category
    }

    /// How this rule matches.
    #[must_use]
    pub const fn matches_by(&self) -> Matching {
        self.matching
    }

    /// Whether this rule is a condition.
    #[must_use]
    pub const fn is_condition(&self) -> bool {
        matches!(self.matching, Matching::Condition)
    }

    /// What identifies the rule: the folded description, or the condition as
    /// written.
    ///
    /// A condition is not folded, because the case and spacing inside its
    /// quoted values are part of what it means.
    #[must_use]
    pub fn key(&self) -> String {
        match self.matching {
            Matching::Literal => label_key(&self.description),
            Matching::Condition => self.description.clone(),
        }
    }

    /// Whether this rule covers `facts`.
    #[must_use]
    pub fn covers(&self, facts: &Facts<'_>) -> bool {
        match self.matching {
            Matching::Literal => label_key(facts.description) == self.key(),
            Matching::Condition => self
                .compile()
                .is_ok_and(|condition| condition.matches(facts)),
        }
    }

    /// Read the condition, which [`Self::condition`] has already accepted
    /// once.
    ///
    /// # Errors
    ///
    /// Returns [`CategoryError::InvalidCondition`] if it no longer reads,
    /// which for a stored rule means it was written by something other than
    /// this program.
    fn compile(&self) -> Result<Condition, CategoryError> {
        Condition::parse(&self.description).map_err(|error| CategoryError::InvalidCondition {
            condition: self.description.clone(),
            detail: error.to_string(),
        })
    }
}

/// The approved categories and the labels that fold onto them.
#[derive(Debug, Clone, Default)]
pub struct Vocabulary {
    /// Approved categories by key.
    categories: HashMap<String, Category>,
    /// Label key to approved category key.
    aliases: HashMap<String, String>,
}

impl Vocabulary {
    /// Build a vocabulary from stored categories and aliases.
    ///
    /// Aliases pointing at an unknown category are dropped: the category table
    /// is the authority on what exists.
    #[must_use]
    pub fn new(
        categories: impl IntoIterator<Item = Category>,
        aliases: impl IntoIterator<Item = CategoryAlias>,
    ) -> Self {
        let mut vocabulary = Self {
            categories: categories
                .into_iter()
                .map(|category| (category.key(), category))
                .collect(),
            aliases: HashMap::new(),
        };
        for alias in aliases {
            let target = label_key(alias.category());
            if vocabulary.categories.contains_key(&target) {
                vocabulary.aliases.insert(alias.key(), target);
            }
        }
        // An approved category always answers to its own name, even if no
        // alias row says so, so rule targets never look unreviewed.
        for key in vocabulary.categories.keys().cloned().collect::<Vec<_>>() {
            vocabulary.aliases.entry(key.clone()).or_insert(key);
        }
        vocabulary
    }

    /// The approved category `label` resolves to, if it has been reviewed.
    #[must_use]
    pub fn resolve(&self, label: &str) -> Option<&str> {
        self.aliases
            .get(&label_key(label))
            .and_then(|target| self.categories.get(target))
            .map(Category::name)
    }

    /// Whether `label` has been reviewed.
    #[must_use]
    pub fn is_reviewed(&self, label: &str) -> bool {
        self.resolve(label).is_some()
    }

    /// Approve `name` as a category, so it resolves to itself.
    ///
    /// # Errors
    ///
    /// Returns [`CategoryError::EmptyCategory`] if `name` is blank.
    pub fn approve(&mut self, name: &str) -> Result<Category, CategoryError> {
        let category = Category::new(name)?;
        let key = category.key();
        // The first approved spelling stays canonical: transactions already
        // carry it, and storage keeps it for the same reason.
        let kept = self
            .categories
            .entry(key.clone())
            .or_insert(category)
            .clone();
        // `or_insert`, not `insert`: a category deliberately renamed into
        // another one keeps pointing there, and its own name stays shadowed.
        self.aliases.entry(key.clone()).or_insert(key);
        Ok(kept)
    }

    /// Map `label` onto an approved category.
    ///
    /// # Errors
    ///
    /// Returns [`CategoryError::EmptyLabel`] if `label` is blank.
    pub fn alias(
        &mut self,
        label: &str,
        category: &Category,
    ) -> Result<CategoryAlias, CategoryError> {
        let alias = CategoryAlias::new(label, category.name())?;
        self.categories
            .entry(category.key())
            .or_insert_with(|| category.clone());
        self.aliases.insert(alias.key(), category.key());
        Ok(alias)
    }

    /// The approved category stored under `name`'s key, if there is one.
    ///
    /// This is not [`Self::resolve`]: it answers "is this a category in its
    /// own right", which a label pointed at another category is not. That is
    /// what tells renaming a category from relabelling a bank's wording.
    ///
    /// # Examples
    ///
    /// ```
    /// use bms_domain::{Category, CategoryAlias, Vocabulary};
    /// let vocabulary = Vocabulary::new(
    ///     [Category::new("Продукты")?],
    ///     [CategoryAlias::new("Супермаркеты", "Продукты")?],
    /// );
    /// assert!(vocabulary.category("продукты").is_some());
    /// assert!(vocabulary.category("Супермаркеты").is_none());
    /// # Ok::<(), bms_domain::CategoryError>(())
    /// ```
    #[must_use]
    pub fn category(&self, name: &str) -> Option<&Category> {
        self.categories.get(&label_key(name))
    }

    /// The keys of every label resolving to `category`, sorted, its own key
    /// included.
    ///
    /// Keys rather than spellings: one entry is held per label however it was
    /// spelled, and a key matches every spelling of it, which is what
    /// rewriting stored rows needs.
    #[must_use]
    pub fn labels_for(&self, category: &str) -> Vec<&str> {
        let target = label_key(category);
        let mut labels: Vec<&str> = self
            .aliases
            .iter()
            .filter(|(_, resolved)| **resolved == target)
            .map(|(label, _)| label.as_str())
            .collect();
        // A hash map hands them over in no order; callers rewrite rows with
        // them and tests compare them, so both want the same order every run.
        labels.sort_unstable();
        labels
    }

    /// Every approved category, sorted, for offering a choice.
    #[must_use]
    pub fn categories(&self) -> Vec<&str> {
        let mut names: Vec<&str> = self.categories.values().map(Category::name).collect();
        names.sort_unstable();
        names
    }

    /// Number of approved categories.
    #[must_use]
    pub fn len(&self) -> usize {
        self.categories.len()
    }

    /// Whether nothing has been approved yet.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.categories.is_empty()
    }
}

/// Where a condition rule stands in the order rules are tried in: the greater
/// this is, the sooner the rule gets its say.
///
/// Strictness decides it. The two tie-breaks that follow decide nothing about
/// money — two conditions of equal strength narrow equally — and exist so that
/// the order is the same whichever sequence the rules were written in: the
/// longer sentence first, and failing that the text itself. `Reverse` on the
/// text is because this key reads largest-first while text reads smallest-first.
fn precedence<'a>(condition: &Condition, rule: &'a CategoryRule) -> (u32, usize, Reverse<&'a str>) {
    (
        condition.strength(),
        rule.description().len(),
        Reverse(rule.description()),
    )
}

/// The learned map from a transaction to its category.
///
/// A description is looked up before anything is evaluated: one rule naming it
/// exactly outranks every condition, because it is the more specific decision
/// and because the lookup costs nothing. Conditions are then tried strictest
/// first, by [`Condition::strength`], so the sentence that narrows things most
/// wins and a short sentence is the fallback under the long ones. Equal
/// strength falls back to the longer text, and then to the text itself, so the
/// order never depends on which rule happened to be stored first.
#[derive(Debug, Clone, Default)]
pub struct RuleMap {
    /// Rules naming one description, by folded key.
    literals: HashMap<String, CategoryRule>,
    /// Condition rules, already read, strictest condition first.
    conditions: Vec<(Condition, CategoryRule)>,
}

impl RuleMap {
    /// Build a map from stored rules, reading each condition once.
    ///
    /// A stored condition that no longer reads is dropped rather than failing
    /// the import: it cannot match anything, and every other rule still
    /// should.
    #[must_use]
    pub fn new(rules: impl IntoIterator<Item = CategoryRule>) -> Self {
        let mut map = Self::default();
        for rule in rules {
            map.insert(rule);
        }
        map
    }

    /// The category for a transaction, if a rule covers it.
    #[must_use]
    pub fn category_for(&self, facts: &Facts<'_>) -> Option<&str> {
        if let Some(rule) = self.literals.get(&label_key(facts.description)) {
            return Some(rule.category());
        }
        self.conditions
            .iter()
            .find(|(condition, _)| condition.matches(facts))
            .map(|(_, rule)| rule.category())
    }

    /// Add a rule, replacing any rule matching the same way on the same key.
    pub fn insert(&mut self, rule: CategoryRule) {
        if !rule.is_condition() {
            self.literals.insert(rule.key(), rule);
            return;
        }
        let Ok(condition) = rule.compile() else {
            return;
        };
        self.conditions.retain(|(_, kept)| kept.key() != rule.key());
        self.conditions.push((condition, rule));
        // Strictest first. The parsed conditions are to hand, so this costs a
        // walk of each tree rather than a re-reading of each sentence.
        self.conditions
            .sort_by(|(left, left_rule), (right, right_rule)| {
                precedence(right, right_rule).cmp(&precedence(left, left_rule))
            });
    }

    /// The rules that outrank `rule`: every one whose decision comes first.
    ///
    /// A transaction any of these covers belongs to them, not to `rule`.
    /// [`Self::category_for`] gets that by trying them in order, which works
    /// when the transaction is in hand; applying a rule to a history already
    /// stored has to ask the question the other way round, which is what this
    /// is for.
    ///
    /// Nothing outranks a rule naming one description: another such rule would
    /// have the same key and have replaced it.
    #[must_use]
    pub fn outranking(&self, rule: &CategoryRule) -> Vec<CategoryRule> {
        let Ok(condition) = rule.compile() else {
            // A literal, or a sentence that no longer reads: in both cases
            // nothing is above it. A literal is the first thing looked up, and
            // a condition nobody can read covers no transaction at all.
            return Vec::new();
        };
        let theirs = precedence(&condition, rule);
        // The conditions are sorted strictest first, so the ones that beat
        // this rule are the ones before it. Every literal beats every
        // condition, so they all come first.
        let stricter = self
            .conditions
            .iter()
            .take_while(|(condition, kept)| precedence(condition, kept) > theirs)
            .map(|(_, kept)| kept);
        self.literals.values().chain(stricter).cloned().collect()
    }

    /// Number of rules held.
    #[must_use]
    pub fn len(&self) -> usize {
        self.literals.len() + self.conditions.len()
    }

    /// Whether the map holds no rules.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.literals.is_empty() && self.conditions.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn category(name: &str) -> Category {
        Category::new(name).expect("fixture category is valid")
    }

    fn alias(label: &str, name: &str) -> CategoryAlias {
        CategoryAlias::new(label, name).expect("fixture alias is valid")
    }

    fn rule(description: &str, name: &str) -> CategoryRule {
        CategoryRule::new(description, name).expect("fixture rule is valid")
    }

    #[test]
    fn keys_fold_case_spacing_and_yo() {
        assert_eq!(label_key("MARKETPAY*FRESH"), "marketpay*fresh");
        assert_eq!(label_key(" Кафе\nу  дома "), "кафе у дома");
        assert_eq!(label_key("Ёлки"), label_key("елки"));
        assert_eq!(label_key("   "), "");
    }

    #[test]
    fn blank_sides_are_rejected() {
        assert_eq!(Category::new(" "), Err(CategoryError::EmptyCategory));
        assert_eq!(
            CategoryAlias::new(" ", "Кафе"),
            Err(CategoryError::EmptyLabel)
        );
        assert_eq!(
            CategoryAlias::new("Кафе", ""),
            Err(CategoryError::EmptyCategory)
        );
        assert_eq!(
            CategoryRule::new(" ", "Кафе"),
            Err(CategoryError::EmptyDescription)
        );
        assert_eq!(
            CategoryRule::new("Кафе", ""),
            Err(CategoryError::EmptyCategory)
        );
    }

    #[test]
    fn an_identity_alias_only_confirms_a_label() {
        assert!(alias("Супермаркеты", "Супермаркеты").is_identity());
        assert!(alias("супермаркеты", "Супермаркеты").is_identity());
        assert!(!alias("Супермаркеты", "Продукты").is_identity());
    }

    #[test]
    fn labels_resolve_through_aliases_ignoring_spelling() {
        let vocabulary =
            Vocabulary::new([category("Продукты")], [alias("Супермаркеты", "Продукты")]);

        assert_eq!(vocabulary.resolve("супермаркеты"), Some("Продукты"));
        assert_eq!(vocabulary.resolve("  СУПЕРМАРКЕТЫ  "), Some("Продукты"));
        // An approved category answers to its own name without an alias row.
        assert_eq!(vocabulary.resolve("продукты"), Some("Продукты"));
        assert_eq!(vocabulary.resolve("Переводы"), None);
        assert!(!vocabulary.is_reviewed("Переводы"));
        assert_eq!(vocabulary.len(), 1);
    }

    #[test]
    fn a_category_is_told_apart_from_a_label_pointed_at_one() {
        let vocabulary = Vocabulary::new(
            [category("Продукты"), category("Кафе")],
            [alias("Супермаркеты", "Продукты")],
        );

        assert_eq!(
            vocabulary.category("продукты").map(Category::name),
            Some("Продукты"),
            "a category answers to any spelling of its name"
        );
        assert_eq!(
            vocabulary.category("Супермаркеты"),
            None,
            "a label that resolves is still not a category"
        );
        assert_eq!(
            vocabulary.labels_for("Продукты"),
            ["продукты", "супермаркеты"]
        );
        assert_eq!(vocabulary.labels_for("Кафе"), ["кафе"]);
        assert!(vocabulary.labels_for("Переводы").is_empty());
    }

    #[test]
    fn an_alias_to_an_unknown_category_is_dropped() {
        // The category table is the authority: a dangling alias must not
        // make a label look reviewed.
        let vocabulary = Vocabulary::new([], [alias("Супермаркеты", "Продукты")]);

        assert_eq!(vocabulary.resolve("Супермаркеты"), None);
        assert!(vocabulary.is_empty());
    }

    #[test]
    fn approving_makes_a_category_resolve_to_itself() {
        let mut vocabulary = Vocabulary::default();

        let approved = vocabulary
            .approve(" Подписки ")
            .expect("a filled name is approvable");

        assert_eq!(approved.name(), "Подписки");
        assert_eq!(vocabulary.resolve("подписки"), Some("Подписки"));
        assert_eq!(vocabulary.categories(), ["Подписки"]);
        assert!(vocabulary.approve("  ").is_err());
        // A second spelling of the same category does not replace the first.
        assert_eq!(
            vocabulary.approve("ПОДПИСКИ").expect("approvable").name(),
            "Подписки"
        );
    }

    #[test]
    fn aliasing_points_a_label_at_an_approved_category() {
        let mut vocabulary = Vocabulary::default();
        let products = vocabulary.approve("Продукты").expect("approvable");

        let alias = vocabulary
            .alias("Супермаркеты", &products)
            .expect("a filled label is aliasable");

        assert_eq!(alias.category(), "Продукты");
        assert!(!alias.is_identity());
        assert_eq!(vocabulary.resolve("Супермаркеты"), Some("Продукты"));
        // Renaming the label a second time moves it.
        let cafe = vocabulary.approve("Кафе").expect("approvable");
        vocabulary.alias("Супермаркеты", &cafe).expect("aliasable");
        assert_eq!(vocabulary.resolve("Супермаркеты"), Some("Кафе"));
    }

    #[test]
    fn a_rename_shadows_the_old_category_for_new_imports() {
        let mut vocabulary = Vocabulary::new([category("Продукты")], []);
        let food = vocabulary.approve("Еда").expect("approvable");

        vocabulary.alias("Продукты", &food).expect("aliasable");

        // A rule still naming the old category now resolves to the new one.
        assert_eq!(vocabulary.resolve("Продукты"), Some("Еда"));
    }

    /// What a condition is asked about: a transaction with this description,
    /// and nothing else worth naming.
    fn said(description: &str) -> Facts<'_> {
        Facts {
            description,
            amount_minor: 100,
            currency: crate::Currency::new("EUR").expect("valid code"),
            bank: "demo",
            category: None,
            operation_type: None,
            city: None,
            mcc: None,
            income: false,
        }
    }

    #[test]
    fn a_condition_rule_covers_every_transaction_its_sentence_is_true_of() {
        let taxi =
            CategoryRule::condition(r#"description like "Uber\*.*""#, "Такси").expect("reads");

        assert!(taxi.is_condition());
        assert!(taxi.covers(&said("Uber* TRIP-4821")));
        assert!(
            taxi.covers(&said("UBER* TRIP-1096")),
            "case is ignored"
        );
        assert!(!taxi.covers(&said("Grub Street")));
        // The condition is what identifies the rule, and it is kept verbatim:
        // case and spacing inside its quotes are part of what it means.
        assert_eq!(taxi.key(), r#"description like "Uber\*.*""#);
        assert_eq!(taxi.matches_by(), Matching::Condition);
        assert_eq!(Matching::Condition.as_str(), "condition");
    }

    #[test]
    fn a_condition_that_does_not_read_is_rejected() {
        let error = CategoryRule::condition("colour = red", "Такси").expect_err("no such field");

        assert!(matches!(error, CategoryError::InvalidCondition { .. }));
        assert!(error.to_string().contains("colour"));
        assert_eq!(
            CategoryRule::condition(" ", "Такси"),
            Err(CategoryError::EmptyDescription)
        );
    }

    #[test]
    fn a_named_description_outranks_a_condition_and_the_longest_condition_wins() {
        let rules = RuleMap::new([
            CategoryRule::condition(r#"description like "Uber\*.*""#, "Такси").expect("reads"),
            CategoryRule::condition(r#"description like "Uber\*TRIP-4821.*""#, "Аренда").expect("reads"),
            rule("Uber* EATS-2210", "Подарки"),
        ]);

        assert_eq!(rules.len(), 3);
        // The description named in full is the more specific decision.
        assert_eq!(
            rules.category_for(&said("uber*  eats-2210")),
            Some("Подарки")
        );
        // Both conditions are one pattern and so equally strict; the wordier
        // one is the tie-break.
        assert_eq!(
            rules.category_for(&said("Uber*TRIP-4821")),
            Some("Аренда")
        );
        assert_eq!(
            rules.category_for(&said("Uber* TRIP-1096")),
            Some("Такси")
        );
        assert_eq!(rules.category_for(&said("MARKETPAY*FRESH")), None);
    }

    /// The three rules of the case this ordering was written for: two ways of
    /// being a Uber payment, and the bare name as the fallback under both.
    fn uber() -> [CategoryRule; 3] {
        [
            CategoryRule::condition(r#"description like "Uber\*.*""#, "Такси").expect("reads"),
            CategoryRule::condition(
                r#"description like "Uber\*.*" and amount > 200000"#,
                "Доставка еды",
            )
            .expect("reads"),
            CategoryRule::condition(
                r#"description like "Uber\*.*" and amount in (5000, 10000, 20000)"#,
                "Чаевые",
            )
            .expect("reads"),
        ]
    }

    /// A Uber payment of `minor` in dong.
    fn uber_payment(minor: i64) -> Facts<'static> {
        Facts {
            description: "Uber* TRIP-4821",
            amount_minor: minor,
            currency: crate::Currency::new("VND").expect("valid code"),
            ..said("Uber* TRIP-4821")
        }
    }

    #[test]
    fn the_condition_with_fewer_tests_is_the_fallback_under_the_stricter_ones() {
        let rules = RuleMap::new(uber());

        assert_eq!(rules.category_for(&uber_payment(500_000)), Some("Чаевые"));
        assert_eq!(
            rules.category_for(&uber_payment(25_000_000)),
            Some("Доставка еды")
        );
        // Neither a named amount nor above the bound: the bare name catches it.
        assert_eq!(rules.category_for(&uber_payment(300_000)), Some("Такси"));
    }

    #[test]
    fn the_order_does_not_depend_on_which_rule_was_written_first() {
        let [fallback, bounded, named] = uber();
        let one_way = RuleMap::new([fallback.clone(), bounded.clone(), named.clone()]);
        let other_way = RuleMap::new([named, bounded, fallback]);

        for amount in [500_000, 25_000_000, 300_000] {
            assert_eq!(
                one_way.category_for(&uber_payment(amount)),
                other_way.category_for(&uber_payment(amount)),
                "{amount} is decided by the rules, not by the typing order"
            );
        }
    }

    #[test]
    fn the_rules_above_one_are_the_stricter_ones_and_every_named_description() {
        let [fallback, bounded, named] = uber();
        let mut rules = RuleMap::new([fallback.clone(), bounded.clone(), named.clone()]);
        rules.insert(rule("Uber* EATS-2210", "Подарки"));

        // Above the fallback: both stricter sentences, and the literal.
        let above_fallback = rules.outranking(&fallback);
        assert_eq!(above_fallback.len(), 3);
        assert!(above_fallback.contains(&named));
        assert!(above_fallback.contains(&bounded));
        assert!(above_fallback.iter().any(|above| !above.is_condition()));

        // Above the bounded one: only the one naming amounts, and the literal.
        let above_bounded = rules.outranking(&bounded);
        assert!(above_bounded.contains(&named));
        assert!(!above_bounded.contains(&fallback));
        assert_eq!(above_bounded.len(), 2);

        // Nothing is above the strictest sentence but the literal.
        assert_eq!(rules.outranking(&named).len(), 1);
        // And nothing at all is above a rule naming one description.
        assert!(
            rules
                .outranking(&rule("Uber* EATS-2210", "Подарки"))
                .is_empty()
        );
    }

    #[test]
    fn a_condition_replaces_the_rule_written_for_the_same_condition() {
        let written = r#"description like "Uber\*.*""#;
        let mut rules = RuleMap::new([CategoryRule::condition(written, "Такси").expect("reads")]);

        rules.insert(CategoryRule::condition(written, "Аренда").expect("reads"));

        assert_eq!(rules.len(), 1, "replaced, not added");
        assert_eq!(rules.category_for(&said("Uber* TRI")), Some("Аренда"));
        // A literal rule spelled like the condition is a rule of its own.
        rules.insert(rule(written, "Подарки"));
        assert_eq!(rules.len(), 2);
    }

    #[test]
    fn a_condition_can_ask_about_more_than_the_description() {
        let rules =
            RuleMap::new([
                CategoryRule::condition("amount > 100 and currency = EUR", "Крупное")
                    .expect("reads"),
            ]);
        let small = said("Рынок");
        let large = Facts {
            amount_minor: 50_000,
            ..small
        };

        assert_eq!(rules.category_for(&small), None, "1.00 EUR is not large");
        assert_eq!(rules.category_for(&large), Some("Крупное"));
    }

    #[test]
    fn rules_resolve_descriptions_through_their_key() {
        let mut rules = RuleMap::new([rule("MARKETPAY*FRESH", "Путешествия")]);

        assert_eq!(
            rules.category_for(&said("marketpay*fresh  ")),
            Some("Путешествия")
        );
        assert_eq!(rules.category_for(&said("MARKETPAY")), None);
        assert_eq!(rules.len(), 1);

        rules.insert(rule("marketpay*fresh", "Подписки"));
        assert_eq!(
            rules.category_for(&said("MARKETPAY*FRESH")),
            Some("Подписки"),
            "replaced, not added"
        );
        assert_eq!(rules.len(), 1);
        assert!(!rules.is_empty());
    }
}
