//! What a month was meant to cost: a planned figure per group of categories.
//!
//! A budget is the one number in this program that nobody's bank said and
//! nobody's rate produced — it is a decision a person typed. That is what
//! decides how it is kept:
//!
//! * **It holds the currency it was typed in**, the way a transaction holds
//!   the amount its merchant charged. Changing the currency reports are
//!   totalled in converts nothing: `100 000 ₽` planned in March is still
//!   `100 000 ₽` in March a year later, however the accounts are read now.
//!   Converting it would turn a round number somebody chose into
//!   `1 063.83 €`, and turn it back into `99 998.71 ₽`.
//! * **It belongs to a month**, which is the unit people plan in.
//! * **It belongs to a group, never to a category.** Nobody budgets
//!   `Рестораны` and `Кафе` and `Доставка` separately; they budget eating
//!   out. A [`CategoryGroup`] is that idea, and the budget page is made of
//!   them.
//!
//! A budget may be negative, because what a group costs may be. Money comes
//! back — a friend settles their half, a shop refunds — and a group whose
//! income beats its spending cost less than nothing that month.

use std::collections::HashMap;
use std::fmt;

use thiserror::Error;
use time::{Date, Month as Calendar};

use crate::category::label_key;
use crate::money::Money;

/// Why a budget or a group could not be built.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum BudgetError {
    /// A budget for nothing at all.
    #[error("a budget needs a group")]
    EmptyGroup,
    /// A group membership naming no category.
    #[error("a group member needs a category")]
    EmptyCategory,
    /// A month that is not written `YYYY-MM`.
    #[error("`{0}` is not a `YYYY-MM` month")]
    NotAMonth(String),
}

/// One calendar month.
///
/// Held as its first day, which gives ordering and date arithmetic for
/// nothing and cannot represent a month that does not exist.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Month(Date);

impl Month {
    /// The month `date` falls in.
    #[must_use]
    pub fn of(date: Date) -> Self {
        Self(
            date.replace_day(1)
                .expect("the first day exists in every month"),
        )
    }

    /// Read a month written `YYYY-MM`.
    ///
    /// # Errors
    ///
    /// Returns [`BudgetError::NotAMonth`] for anything else.
    ///
    /// # Examples
    ///
    /// ```
    /// use bms_domain::Month;
    /// let march = Month::parse("2026-03")?;
    /// assert_eq!(march.to_string(), "2026-03");
    /// assert_eq!(march.last_day().to_string(), "2026-03-31");
    /// # Ok::<(), bms_domain::BudgetError>(())
    /// ```
    pub fn parse(text: &str) -> Result<Self, BudgetError> {
        let wrong = || BudgetError::NotAMonth(text.to_owned());
        let (year, month) = text.trim().split_once('-').ok_or_else(wrong)?;
        let year: i32 = year.parse().map_err(|_| wrong())?;
        let month: u8 = month.parse().map_err(|_| wrong())?;
        let month = Calendar::try_from(month).map_err(|_| wrong())?;
        Date::from_calendar_date(year, month, 1)
            .map(Self)
            .map_err(|_| wrong())
    }

    /// The first day of the month.
    #[must_use]
    pub const fn first_day(self) -> Date {
        self.0
    }

    /// The last day of the month.
    ///
    /// Which is the day a report of this month converts at, so it is the day
    /// a budget is compared at too.
    #[must_use]
    pub fn last_day(self) -> Date {
        let days = self.0.month().length(self.0.year());
        self.0
            .replace_day(days)
            .expect("a month is as long as it is")
    }

    /// The month before this one.
    #[must_use]
    pub fn previous(self) -> Self {
        Self::of(self.0 - time::Duration::days(1))
    }

    /// The month after this one.
    #[must_use]
    pub fn next(self) -> Self {
        Self::of(self.last_day() + time::Duration::days(1))
    }
}

impl fmt::Display for Month {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:04}-{:02}", self.0.year(), u8::from(self.0.month()))
    }
}

/// One category's membership of one group.
///
/// Membership is the whole of what a group is: a group exists because
/// categories are in it, and stops existing when the last one leaves. There
/// is no separate list of groups to keep in step with this one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CategoryGroup {
    group: String,
    category: String,
}

impl CategoryGroup {
    /// Put `category` in `group`.
    ///
    /// # Errors
    ///
    /// Returns [`BudgetError`] if either side is blank.
    ///
    /// # Examples
    ///
    /// ```
    /// use bms_domain::CategoryGroup;
    /// let member = CategoryGroup::new(" Еда вне дома ", "Кафе")?;
    /// assert_eq!(member.group(), "Еда вне дома");
    /// assert_eq!(member.group_key(), "еда вне дома");
    /// # Ok::<(), bms_domain::BudgetError>(())
    /// ```
    pub fn new(group: &str, category: &str) -> Result<Self, BudgetError> {
        let group = group.trim();
        let category = category.trim();
        if group.is_empty() {
            return Err(BudgetError::EmptyGroup);
        }
        if category.is_empty() {
            return Err(BudgetError::EmptyCategory);
        }
        Ok(Self {
            group: group.to_owned(),
            category: category.to_owned(),
        })
    }

    /// The group, in the spelling it was given.
    #[must_use]
    pub fn group(&self) -> &str {
        &self.group
    }

    /// The category in it, in the spelling it was given.
    #[must_use]
    pub fn category(&self) -> &str {
        &self.category
    }

    /// What identifies the group: its folded name.
    #[must_use]
    pub fn group_key(&self) -> String {
        label_key(&self.group)
    }

    /// What identifies the category: its folded name.
    #[must_use]
    pub fn category_key(&self) -> String {
        label_key(&self.category)
    }
}

/// Which group each category belongs to, and which categories each group has.
///
/// Built once per read and asked many times, the way [`crate::Vocabulary`] is.
#[derive(Debug, Clone, Default)]
pub struct Grouping {
    /// Folded category to the group's name as written.
    of: HashMap<String, String>,
    /// Folded group to the group's name as written.
    names: HashMap<String, String>,
}

impl Grouping {
    /// Build from stored memberships.
    ///
    /// A category named twice lands in whichever group was named last: one
    /// category is in one group, because a payment counted twice is a total
    /// nobody can trust.
    #[must_use]
    pub fn new(members: impl IntoIterator<Item = CategoryGroup>) -> Self {
        let mut grouping = Self::default();
        for member in members {
            grouping
                .names
                .insert(member.group_key(), member.group().to_owned());
            grouping
                .of
                .insert(member.category_key(), member.group().to_owned());
        }
        grouping
    }

    /// The group `category` is in, if it is in one.
    #[must_use]
    pub fn group_of(&self, category: &str) -> Option<&str> {
        self.of.get(&label_key(category)).map(String::as_str)
    }

    /// Every group, by name, in the order a reader expects: alphabetical.
    #[must_use]
    pub fn groups(&self) -> Vec<String> {
        let mut names: Vec<String> = self.names.values().cloned().collect();
        names.sort_unstable();
        names
    }

    /// The folded categories in `group`, sorted.
    #[must_use]
    pub fn categories_in(&self, group: &str) -> Vec<&str> {
        let key = label_key(group);
        let mut members: Vec<&str> = self
            .of
            .iter()
            .filter(|(_, name)| label_key(name) == key)
            .map(|(category, _)| category.as_str())
            .collect();
        members.sort_unstable();
        members
    }

    /// How many categories are grouped.
    #[must_use]
    pub fn len(&self) -> usize {
        self.of.len()
    }

    /// Whether nothing is grouped at all.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.of.is_empty()
    }
}

/// A planned figure for one group in one month.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Budget {
    month: Month,
    group: String,
    amount: Money,
}

impl Budget {
    /// Plan `amount` for `group` in `month`.
    ///
    /// The figure may be negative: a group whose refunds beat its spending
    /// cost less than nothing, and planning for that is as legitimate as
    /// planning to spend.
    ///
    /// # Errors
    ///
    /// Returns [`BudgetError::EmptyGroup`] if the group is blank.
    ///
    /// # Examples
    ///
    /// ```
    /// use bms_domain::{Budget, Currency, Money, Month};
    /// let rub = Currency::new("RUB")?;
    /// let budget = Budget::new(
    ///     Month::parse("2026-03")?,
    ///     " Еда вне дома ",
    ///     Money::from_minor_units(1_800_000, rub),
    /// )?;
    /// assert_eq!(budget.group(), "Еда вне дома");
    /// assert_eq!(budget.key(), "еда вне дома");
    /// # Ok::<(), Box<dyn std::error::Error>>(())
    /// ```
    pub fn new(month: Month, group: &str, amount: Money) -> Result<Self, BudgetError> {
        let group = group.trim();
        if group.is_empty() {
            return Err(BudgetError::EmptyGroup);
        }
        Ok(Self {
            month,
            group: group.to_owned(),
            amount,
        })
    }

    /// The month it plans.
    #[must_use]
    pub const fn month(&self) -> Month {
        self.month
    }

    /// The group, in the spelling it was given.
    #[must_use]
    pub fn group(&self) -> &str {
        &self.group
    }

    /// What identifies it: the folded group, as everywhere else.
    #[must_use]
    pub fn key(&self) -> String {
        label_key(&self.group)
    }

    /// The planned figure, in the currency it was planned in.
    #[must_use]
    pub const fn amount(&self) -> Money {
        self.amount
    }

    /// The same budget under another group's name.
    #[must_use]
    pub fn under(&self, group: &str) -> Self {
        Self {
            month: self.month,
            group: group.to_owned(),
            amount: self.amount,
        }
    }

    /// This budget and `other` added together.
    ///
    /// Two groups merged into one are one group, and what was planned for
    /// each of them is what is planned for the result. Returns `None` when
    /// the two were planned in different currencies, which cannot be added
    /// without inventing a rate.
    #[must_use]
    pub fn plus(&self, other: &Self) -> Option<Self> {
        (self.amount.currency() == other.amount.currency()).then(|| Self {
            month: self.month,
            group: self.group.clone(),
            amount: Money::from_minor_units(
                self.amount.minor_units() + other.amount.minor_units(),
                self.amount.currency(),
            ),
        })
    }
}

#[cfg(test)]
mod tests {
    use time::macros::date;

    use super::*;
    use crate::money::Currency;

    /// A currency for fixtures.
    fn currency(code: &str) -> Currency {
        Currency::new(code).expect("fixture currency is valid")
    }

    /// `minor` of `code` planned for March.
    fn budget(group: &str, minor: i64, code: &str) -> Budget {
        Budget::new(
            Month::parse("2026-03").expect("a month"),
            group,
            Money::from_minor_units(minor, currency(code)),
        )
        .expect("a fixture budget")
    }

    #[test]
    fn a_month_is_read_written_and_walked() {
        let march = Month::parse("2026-03").expect("a month");

        assert_eq!(march.to_string(), "2026-03");
        assert_eq!(march.first_day(), date!(2026 - 03 - 01));
        assert_eq!(march.last_day(), date!(2026 - 03 - 31));
        assert_eq!(march.previous().to_string(), "2026-02");
        assert_eq!(march.next().to_string(), "2026-04");
        // Over a year's edge, which is where a naive month number breaks.
        assert_eq!(
            Month::parse("2026-01")
                .expect("a month")
                .previous()
                .to_string(),
            "2025-12"
        );
        assert_eq!(
            Month::parse("2026-12").expect("a month").next().to_string(),
            "2027-01"
        );
        // February is as long as the year says.
        assert_eq!(
            Month::parse("2028-02").expect("a month").last_day(),
            date!(2028 - 02 - 29)
        );
    }

    #[test]
    fn a_month_that_is_not_one_is_refused() {
        for wrong in ["2026", "2026-13", "2026-00", "march", "", "2026-3-1"] {
            assert!(
                matches!(Month::parse(wrong), Err(BudgetError::NotAMonth(_))),
                "{wrong} was accepted"
            );
        }
        // A single-digit month is written with its zero, as the format says.
        assert_eq!(
            Month::parse("2026-3").expect("a month").to_string(),
            "2026-03"
        );
    }

    #[test]
    fn a_month_can_be_taken_from_any_day_in_it() {
        assert_eq!(Month::of(date!(2026 - 03 - 17)).to_string(), "2026-03");
        assert_eq!(Month::of(date!(2026 - 03 - 01)).to_string(), "2026-03");
    }

    #[test]
    fn a_budget_keeps_the_currency_it_was_typed_in() {
        let planned = budget("Еда вне дома", 1_800_000, "RUB");

        assert_eq!(planned.amount().currency(), currency("RUB"));
        assert_eq!(planned.amount().minor_units(), 1_800_000);
        assert_eq!(planned.group(), "Еда вне дома");
        assert_eq!(planned.key(), "еда вне дома", "folded, as every label is");
    }

    #[test]
    fn a_budget_may_be_negative_because_a_group_may_cost_less_than_nothing() {
        let month = Month::parse("2026-03").expect("a month");
        let rub = currency("RUB");

        // A group that is mostly other people settling up runs the other way.
        let refunded = Budget::new(
            month,
            "Общие расходы",
            Money::from_minor_units(-50_000, rub),
        )
        .expect("a plan can run either way");
        assert_eq!(refunded.amount().minor_units(), -50_000);

        assert!(matches!(
            Budget::new(month, "  ", Money::from_minor_units(100, rub)),
            Err(BudgetError::EmptyGroup)
        ));
    }

    #[test]
    fn a_grouping_answers_both_ways_round() {
        let grouping = Grouping::new([
            CategoryGroup::new("Еда вне дома", "Кафе").expect("a membership"),
            CategoryGroup::new("Еда вне дома", "Рестораны").expect("a membership"),
            CategoryGroup::new("Дом", "ЖКХ").expect("a membership"),
        ]);

        assert_eq!(grouping.group_of("кафе"), Some("Еда вне дома"));
        assert_eq!(grouping.group_of("КАФЕ"), Some("Еда вне дома"), "folded");
        assert_eq!(grouping.group_of("Такси"), None);
        assert_eq!(grouping.groups(), vec!["Дом", "Еда вне дома"]);
        assert_eq!(
            grouping.categories_in("еда вне дома"),
            vec!["кафе", "рестораны"]
        );
        assert_eq!(grouping.len(), 3);
        assert!(!grouping.is_empty());
    }

    #[test]
    fn a_category_is_in_one_group_at_a_time() {
        // Naming it again moves it rather than putting it in both: a payment
        // counted twice is a total nobody can trust.
        let grouping = Grouping::new([
            CategoryGroup::new("Еда вне дома", "Кафе").expect("a membership"),
            CategoryGroup::new("Развлечения", "Кафе").expect("a membership"),
        ]);

        assert_eq!(grouping.group_of("Кафе"), Some("Развлечения"));
        assert_eq!(grouping.len(), 1);
    }

    #[test]
    fn a_membership_needs_both_halves() {
        assert!(matches!(
            CategoryGroup::new("  ", "Кафе"),
            Err(BudgetError::EmptyGroup)
        ));
        assert!(matches!(
            CategoryGroup::new("Еда вне дома", " "),
            Err(BudgetError::EmptyCategory)
        ));
    }

    #[test]
    fn two_budgets_merged_are_added_together() {
        let cafes = budget("Еда вне дома", 1_000_000, "RUB");
        let restaurants = budget("Еда вне дома", 1_500_000, "RUB");

        let merged = cafes.plus(&restaurants).expect("both in roubles");

        assert_eq!(merged.amount().minor_units(), 2_500_000);
        assert_eq!(merged.group(), "Еда вне дома");
    }

    #[test]
    fn budgets_in_two_currencies_are_not_added_behind_a_rate() {
        let roubles = budget("Еда вне дома", 1_000_000, "RUB");
        let euros = budget("Еда вне дома", 10_000, "EUR");

        assert_eq!(
            roubles.plus(&euros),
            None,
            "adding these needs a rate, and a rate is not a fact about a plan"
        );
    }
}
