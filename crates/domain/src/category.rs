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

use std::collections::HashMap;

use regex::{Regex, RegexBuilder};
use thiserror::Error;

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
    /// A pattern rule whose regular expression does not compile.
    #[error("`{pattern}` is not a valid pattern: {detail}")]
    InvalidPattern {
        /// The pattern as written.
        pattern: String,
        /// What the regular expression engine objected to.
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

/// A compiled rule pattern.
///
/// Patterns are matched in two places — here, and inside SQLite when a rule is
/// applied to transactions already stored — so what a pattern means is defined
/// once, in this type, and both callers compile through it.
#[derive(Debug, Clone)]
pub struct Pattern(Regex);

impl Pattern {
    /// Compile `expression` as a rule pattern.
    ///
    /// Matching is case insensitive and unanchored: `Uber\*` covers every
    /// description the substring appears in, however it is capitalised.
    ///
    /// # Errors
    ///
    /// Returns [`CategoryError::InvalidPattern`] if the expression is not a
    /// valid regular expression.
    ///
    /// # Examples
    ///
    /// ```
    /// use bms_domain::Pattern;
    /// let pattern = Pattern::new(r"Uber\*")?;
    /// assert!(pattern.is_match("UBER* TRIP-4821"));
    /// # Ok::<(), bms_domain::CategoryError>(())
    /// ```
    pub fn new(expression: &str) -> Result<Self, CategoryError> {
        RegexBuilder::new(expression)
            .case_insensitive(true)
            .build()
            .map(Self)
            .map_err(|error| CategoryError::InvalidPattern {
                pattern: expression.to_owned(),
                detail: error.to_string(),
            })
    }

    /// Whether the pattern occurs anywhere in `text`.
    #[must_use]
    pub fn is_match(&self, text: &str) -> bool {
        self.0.is_match(text)
    }
}

/// How a rule decides whether it covers a description.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Matching {
    /// One description, compared through [`label_key`].
    #[default]
    Literal,
    /// A regular expression, matched case insensitively against the
    /// description as the statement spelled it.
    Pattern,
}

impl Matching {
    /// The word used for this kind of matching on the command line and in
    /// storage.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Literal => "literal",
            Self::Pattern => "pattern",
        }
    }
}

/// A learned association between a transaction description and a category.
///
/// A rule is either one description or a pattern covering many of them. The
/// two are kept apart rather than merged into one clever string: a merchant
/// called `C++ Cafe (Hanoi)` is a description, not a broken regular
/// expression.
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

    /// Build a rule matching every description a pattern covers.
    ///
    /// The pattern is a regular expression, matched case insensitively and
    /// unanchored, so `Uber\*` covers every ride a statement lists.
    ///
    /// # Errors
    ///
    /// Returns [`CategoryError`] if either side is blank, and
    /// [`CategoryError::InvalidPattern`] if the pattern does not compile.
    ///
    /// # Examples
    ///
    /// ```
    /// use bms_domain::CategoryRule;
    /// let rule = CategoryRule::pattern(r"Uber\*.*", "Такси")?;
    /// assert!(rule.covers("UBER* TRIP-4821"));
    /// assert!(!rule.covers("Grub Street"));
    /// # Ok::<(), bms_domain::CategoryError>(())
    /// ```
    pub fn pattern(pattern: &str, category: &str) -> Result<Self, CategoryError> {
        let rule = Self {
            description: require(pattern, CategoryError::EmptyDescription)?,
            category: require(category, CategoryError::EmptyCategory)?,
            matching: Matching::Pattern,
        };
        rule.compile().map(|_| rule)
    }

    /// Build a rule of either kind.
    ///
    /// # Errors
    ///
    /// Returns [`CategoryError`] if either side is blank or a pattern does not
    /// compile.
    pub fn matching(
        description: &str,
        category: &str,
        matching: Matching,
    ) -> Result<Self, CategoryError> {
        match matching {
            Matching::Literal => Self::new(description, category),
            Matching::Pattern => Self::pattern(description, category),
        }
    }

    /// The description as first seen, or the pattern as written.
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

    /// Whether this rule is a pattern.
    #[must_use]
    pub const fn is_pattern(&self) -> bool {
        matches!(self.matching, Matching::Pattern)
    }

    /// What identifies the rule: the folded description, or the pattern as
    /// written.
    ///
    /// A pattern is not folded, because case and spacing are part of what a
    /// regular expression means.
    #[must_use]
    pub fn key(&self) -> String {
        match self.matching {
            Matching::Literal => label_key(&self.description),
            Matching::Pattern => self.description.clone(),
        }
    }

    /// Whether this rule covers `description`.
    #[must_use]
    pub fn covers(&self, description: &str) -> bool {
        match self.matching {
            Matching::Literal => label_key(description) == self.key(),
            Matching::Pattern => self
                .compile()
                .is_ok_and(|regex| regex.is_match(description)),
        }
    }

    /// Compile the pattern, which [`Self::pattern`] has already accepted once.
    ///
    /// # Errors
    ///
    /// Returns [`CategoryError::InvalidPattern`] if the expression is not
    /// valid, which for a stored rule means it was written by something other
    /// than this program.
    fn compile(&self) -> Result<Pattern, CategoryError> {
        Pattern::new(&self.description)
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

/// The learned map from transaction description to category.
///
/// A description is looked up before it is matched: one rule naming it
/// exactly outranks every pattern, because it is the more specific decision
/// and because the lookup costs nothing. Patterns are then tried longest
/// first, so `Uber\*TRI` wins over `Uber\*` where both would fit.
#[derive(Debug, Clone, Default)]
pub struct RuleMap {
    /// Rules naming one description, by folded key.
    literals: HashMap<String, CategoryRule>,
    /// Pattern rules with their compiled expressions, longest pattern first.
    patterns: Vec<(Pattern, CategoryRule)>,
}

impl RuleMap {
    /// Build a map from stored rules, compiling each pattern once.
    ///
    /// A stored pattern that no longer compiles is dropped rather than
    /// failing the import: it cannot match anything, and every other rule
    /// still should.
    #[must_use]
    pub fn new(rules: impl IntoIterator<Item = CategoryRule>) -> Self {
        let mut map = Self::default();
        for rule in rules {
            map.insert(rule);
        }
        map
    }

    /// The category for `description`, if a rule covers it.
    #[must_use]
    pub fn category_for(&self, description: &str) -> Option<&str> {
        if let Some(rule) = self.literals.get(&label_key(description)) {
            return Some(rule.category());
        }
        self.patterns
            .iter()
            .find(|(pattern, _)| pattern.is_match(description))
            .map(|(_, rule)| rule.category())
    }

    /// Add a rule, replacing any rule matching the same way on the same key.
    pub fn insert(&mut self, rule: CategoryRule) {
        if !rule.is_pattern() {
            self.literals.insert(rule.key(), rule);
            return;
        }
        let Ok(pattern) = rule.compile() else {
            return;
        };
        self.patterns.retain(|(_, kept)| kept.key() != rule.key());
        self.patterns.push((pattern, rule));
        // Longest first, then by the pattern itself so the order never depends
        // on which rule happened to be stored first.
        self.patterns.sort_by(|(_, left), (_, right)| {
            right
                .description()
                .len()
                .cmp(&left.description().len())
                .then_with(|| left.description().cmp(right.description()))
        });
    }

    /// Number of rules held.
    #[must_use]
    pub fn len(&self) -> usize {
        self.literals.len() + self.patterns.len()
    }

    /// Whether the map holds no rules.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.literals.is_empty() && self.patterns.is_empty()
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

    #[test]
    fn a_pattern_rule_covers_every_description_it_matches() {
        let taxi = CategoryRule::pattern(r"Uber\*.*", "Такси").expect("a valid pattern");

        assert!(taxi.is_pattern());
        assert!(taxi.covers("Uber* TRIP-4821"));
        assert!(taxi.covers("UBER* TRIP-1096"), "case is ignored");
        assert!(!taxi.covers("Grub Street"));
        // The pattern is what identifies the rule, and it is kept verbatim:
        // case and spacing are part of what an expression means.
        assert_eq!(taxi.key(), r"Uber\*.*");
        assert_eq!(taxi.matches_by(), Matching::Pattern);
        assert_eq!(Matching::Pattern.as_str(), "pattern");
    }

    #[test]
    fn a_pattern_that_does_not_compile_is_rejected() {
        let error = CategoryRule::pattern("Uber*[", "Такси").expect_err("unbalanced bracket");

        assert!(matches!(error, CategoryError::InvalidPattern { .. }));
        assert!(error.to_string().contains("Uber*["));
        assert_eq!(
            CategoryRule::pattern(" ", "Такси"),
            Err(CategoryError::EmptyDescription)
        );
    }

    #[test]
    fn a_named_description_outranks_a_pattern_and_the_longest_pattern_wins() {
        let rules = RuleMap::new([
            CategoryRule::pattern(r"Uber\*", "Такси").expect("valid"),
            CategoryRule::pattern(r"Uber\*TRIP-4821", "Аренда").expect("valid"),
            rule("Uber* EATS-2210", "Подарки"),
        ]);

        assert_eq!(rules.len(), 3);
        // The description named in full is the more specific decision.
        assert_eq!(
            rules.category_for("uber*  eats-2210"),
            Some("Подарки")
        );
        // Between two patterns, the longer one is the more specific.
        assert_eq!(rules.category_for("Uber*TRIP-4821"), Some("Аренда"));
        assert_eq!(rules.category_for("Uber* TRIP-1096"), Some("Такси"));
        assert_eq!(rules.category_for("MARKETPAY*FRESH"), None);
    }

    #[test]
    fn a_pattern_replaces_the_rule_written_for_the_same_pattern() {
        let mut rules = RuleMap::new([CategoryRule::pattern(r"Uber\*", "Такси").expect("valid")]);

        rules.insert(CategoryRule::pattern(r"Uber\*", "Аренда").expect("valid"));

        assert_eq!(rules.len(), 1, "replaced, not added");
        assert_eq!(rules.category_for("Uber* TRI"), Some("Аренда"));
        // A literal rule spelled like the pattern is a rule of its own.
        rules.insert(rule(r"Uber\*", "Подарки"));
        assert_eq!(rules.len(), 2);
    }

    #[test]
    fn rules_resolve_descriptions_through_their_key() {
        let mut rules = RuleMap::new([rule("MARKETPAY*FRESH", "Путешествия")]);

        assert_eq!(
            rules.category_for("marketpay*fresh  "),
            Some("Путешествия")
        );
        assert_eq!(rules.category_for("MARKETPAY"), None);
        assert_eq!(rules.len(), 1);

        rules.insert(rule("marketpay*fresh", "Подписки"));
        assert_eq!(
            rules.category_for("MARKETPAY*FRESH"),
            Some("Подписки"),
            "replaced, not added"
        );
        assert_eq!(rules.len(), 1);
        assert!(!rules.is_empty());
    }
}
