//! Budgets: grouping categories, planning a month, and reading back how it
//! went.
//!
//! The budget is made of **groups**, not categories. Nobody plans `Кафе` and
//! `Рестораны` and `Доставка` apart; they plan eating out. So a group is the
//! unit here: [`ManageGroups`] decides what is in one, [`ManageBudget`]
//! writes what each is meant to cost, and [`ReadBudget`] puts that beside
//! what happened.
//!
//! Two things about the comparison are worth knowing before reading the code.
//!
//! **What a group cost is its spending less its income.** Ten thousand on
//! dinners and a thousand back from a friend is nine thousand, not ten and
//! not eleven, and a group that took more back than it spent cost less than
//! nothing. The figure is signed for that reason.
//!
//! **The comparison usually needs a rate.** A plan is one figure in one
//! currency and a month's spending is many figures in however many currencies
//! the cards were used in. Everything converted is reported as converted,
//! with the day the rate came from and the currencies nothing could cover.

use bms_domain::{
    Budget, BudgetError, CategoryGroup, Currency, ExchangeRate, Grouping, Money, Month, label_key,
};
use thiserror::Error;
use time::{Date, PrimitiveDateTime, Time};

use crate::ports::{
    BudgetRepository, CategoryGroupRepository, ExchangeRateRepository, RepositoryError,
    SettingsRepository, SummaryDimension, SummaryQuery, TransactionQuery, TransactionRepository,
};

/// Last second of a day, so a month's last day counts whole.
const END_OF_DAY: Time = match Time::from_hms(23, 59, 59) {
    Ok(time) => time,
    Err(_) => unreachable!(),
};

/// The setting naming categories the budget page leaves out.
///
/// One per line, as every other list of labels in this program crosses. A
/// transfer between your own accounts is spending to the ledger and noise to
/// a plan, and this is where it is told apart.
pub const BUDGET_EXCLUDE: &str = "budget_exclude";

/// The setting naming the groups money arrives through.
///
/// One per line, as every list of labels here crosses. A group named in it
/// leaves the budget altogether: it is not a line in [`ReadBudget::of`]'s
/// table, nothing it was planned for counts, and what it brought in is kept
/// in [`BudgetMonth::income`] for the profit chart instead. A group money
/// comes in through is not a thing to budget a cost for, and before this the
/// only way to keep it out was to exclude each of its categories by hand.
///
/// The same split is what keeps profit honest: a group's figure is spending
/// less income, so an income group costs less than nothing, and counting it
/// as income *and* as spending would add the salary once and subtract it
/// again as a negative.
pub const INCOME_GROUPS: &str = "income_groups";

/// Failure to group, to plan, or to read a month back.
#[derive(Debug, Error)]
pub enum BudgetsError {
    /// The budget or the group itself does not make sense.
    #[error(transparent)]
    Invalid(#[from] BudgetError),
    /// Storage failed.
    #[error(transparent)]
    Storage(#[from] RepositoryError),
    /// No currency has been chosen to keep the accounts in.
    #[error("choose a main currency first; a budget is planned in one")]
    NoCurrency,
}

/// A group and what is in it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GroupEntry {
    /// The group, in its approved spelling.
    pub group: String,
    /// The categories in it, sorted.
    pub categories: Vec<String>,
}

/// Decide which categories belong together.
pub struct ManageGroups<'a> {
    groups: &'a dyn CategoryGroupRepository,
    budgets: &'a dyn BudgetRepository,
}

impl<'a> ManageGroups<'a> {
    /// Wire the use case to its ports.
    #[must_use]
    pub const fn new(
        groups: &'a dyn CategoryGroupRepository,
        budgets: &'a dyn BudgetRepository,
    ) -> Self {
        Self { groups, budgets }
    }

    /// Every group, with its categories, alphabetically.
    ///
    /// # Errors
    ///
    /// Returns [`BudgetsError`] if storage fails.
    pub fn report(&self) -> Result<Vec<GroupEntry>, BudgetsError> {
        let members = self.groups.groups()?;
        let grouping = Grouping::new(members.clone());
        Ok(grouping
            .groups()
            .into_iter()
            .map(|group| {
                // The spellings as stored, not the folded keys the grouping
                // indexes by: this is what a reader sees.
                let mut categories: Vec<String> = members
                    .iter()
                    .filter(|member| member.group_key() == label_key(&group))
                    .map(|member| member.category().to_owned())
                    .collect();
                categories.sort_unstable();
                GroupEntry { group, categories }
            })
            .collect())
    }

    /// Put `category` in `group`, taking it out of whichever it was in.
    ///
    /// # Errors
    ///
    /// Returns [`BudgetsError`] if either side is blank, or storage fails.
    pub fn assign(&self, group: &str, category: &str) -> Result<CategoryGroup, BudgetsError> {
        let member = CategoryGroup::new(group, category)?;
        self.groups.assign(&member)?;
        Ok(member)
    }

    /// Take `category` out of its group, reporting whether it was in one.
    ///
    /// # Errors
    ///
    /// Returns [`BudgetsError`] if storage fails.
    pub fn unassign(&self, category: &str) -> Result<bool, BudgetsError> {
        Ok(self.groups.unassign(category)?)
    }

    /// Rename a group, taking its plans with it.
    ///
    /// Renamed onto a group that exists, the two become one: the memberships
    /// join and what was planned for each month is added, because the
    /// spending is being added too. Returns how many memberships and how many
    /// budgets moved.
    ///
    /// # Errors
    ///
    /// Returns [`BudgetsError`] if either name is blank, or storage fails.
    pub fn rename(&self, from: &str, to: &str) -> Result<(usize, usize), BudgetsError> {
        if from.trim().is_empty() || to.trim().is_empty() {
            return Err(BudgetError::EmptyGroup.into());
        }
        let members = self.groups.rename_group(from, to)?;
        let budgets = self.budgets.rebudget(from, to)?;
        Ok((members, budgets))
    }
}

/// Plan a month, or change the plan.
pub struct ManageBudget<'a> {
    budgets: &'a dyn BudgetRepository,
}

impl<'a> ManageBudget<'a> {
    /// Wire the use case to its port.
    #[must_use]
    pub const fn new(budgets: &'a dyn BudgetRepository) -> Self {
        Self { budgets }
    }

    /// Plan `amount` for `group` in `month`.
    ///
    /// # Errors
    ///
    /// Returns [`BudgetsError`] if the group is blank, or storage fails.
    pub fn set(&self, month: Month, group: &str, amount: Money) -> Result<Budget, BudgetsError> {
        let budget = Budget::new(month, group, amount)?;
        self.budgets.set_budget(&budget)?;
        Ok(budget)
    }

    /// Forget what was planned for one group, reporting whether anything was.
    ///
    /// # Errors
    ///
    /// Returns [`BudgetsError`] if storage fails.
    pub fn remove(&self, month: Month, group: &str) -> Result<bool, BudgetsError> {
        Ok(self.budgets.remove_budget(month, group)?)
    }

    /// Expect `amount` in `month`, or forget the expectation when `None`.
    ///
    /// One figure for the whole month, kept in the currency it was typed in
    /// like every plan here. It is what the profit chart measures the
    /// month's income against; which groups the money actually arrives
    /// through is a setting, not a plan.
    ///
    /// # Errors
    ///
    /// Returns [`BudgetsError`] if storage fails.
    pub fn expect_income(&self, month: Month, amount: Option<Money>) -> Result<(), BudgetsError> {
        Ok(self.budgets.set_income(month, amount)?)
    }

    /// Copy every budget of `from` into `to`, leaving alone any group already
    /// planned there.
    ///
    /// Budgets repeat month after month, and typing a dozen of them again
    /// every month is the chore that stops a person using this at all. What
    /// is already planned is not overwritten: a copy fills gaps, it does not
    /// undo a decision.
    ///
    /// # Errors
    ///
    /// Returns [`BudgetsError`] if storage fails.
    pub fn copy(&self, from: Month, to: Month) -> Result<usize, BudgetsError> {
        let planned: Vec<String> = self.budgets.budgets(to)?.iter().map(Budget::key).collect();
        let mut copied = 0;
        for budget in self.budgets.budgets(from)? {
            if planned.contains(&budget.key()) {
                continue;
            }
            self.budgets
                .set_budget(&Budget::new(to, budget.group(), budget.amount())?)?;
            copied += 1;
        }
        Ok(copied)
    }
}

/// One group's month: what was planned, and what happened.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BudgetLine {
    /// The group, in its approved spelling.
    pub group: String,
    /// What was planned, in the currency it was planned in. `None` for a
    /// group that was spent in without a plan.
    pub planned: Option<Money>,
    /// That same figure in the main currency. Equal to `planned` when it was
    /// already in it; `None` when no stored rate covers the two.
    pub planned_converted: Option<Money>,
    /// What the group cost: spending less income, in the main currency.
    /// Negative when more came back than went out.
    pub spent: Money,
    /// Currencies this group was spent in that no rate covered, and which are
    /// therefore missing from `spent`.
    pub missing: Vec<Currency>,
}

impl BudgetLine {
    /// How far past the plan the spending went, as a fraction of the plan's
    /// size: `0.2` is a fifth over, `-0.5` is half of it left.
    ///
    /// Measured against the *magnitude* of the plan, because a plan may be
    /// negative — a group a person expects to be paid through. A ratio of
    /// spent to planned cannot say anything useful there: twice a plan to
    /// receive is twice as good, and twice a plan to spend is twice as bad,
    /// and the two would sort together.
    ///
    /// `None` when there is nothing to compare against — no plan, no rate for
    /// it, or a plan of zero, which nothing divides into.
    #[must_use]
    pub fn overrun(&self) -> Option<f64> {
        let planned = self.planned_converted?.minor_units();
        if planned == 0 {
            return None;
        }
        #[expect(
            clippy::cast_precision_loss,
            reason = "a ratio to order rows by, not a figure anybody reads"
        )]
        Some((self.spent.minor_units() - planned) as f64 / planned.unsigned_abs() as f64)
    }

    /// Whether more was spent than was planned.
    #[must_use]
    pub fn is_over(&self) -> bool {
        self.planned_converted
            .is_some_and(|planned| self.spent.minor_units() > planned.minor_units())
    }
}

/// A month, planned against what happened.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BudgetMonth {
    /// The month reported.
    pub month: Month,
    /// The currency everything is compared in.
    pub currency: Currency,
    /// The groups, those planned first and most overspent at the top.
    pub lines: Vec<BudgetLine>,
    /// Everything planned, added up in the main currency.
    pub planned: Money,
    /// Everything the groups cost, in the main currency.
    pub spent: Money,
    /// What the groups money arrives through brought in, in the main
    /// currency.
    ///
    /// Those groups are *not* in `lines`: a group money comes in through is
    /// not a thing to plan a cost for, and leaving it in the table meant
    /// every reader excluding its categories by hand. The figure is kept
    /// because profit is what it is for.
    pub income: Money,
    /// What was spent in categories belonging to no group at all.
    ///
    /// Reported rather than hidden: the page is about groups, but money that
    /// went somewhere none of them covers is still money, and a page that
    /// quietly dropped it would be lying about the month.
    pub ungrouped: Money,
    /// The day the rates used were read for, if any rate was needed.
    pub on: Option<Date>,
    /// Whether anything on this page had to be converted to be compared.
    pub converted: bool,
}

/// One month of the profit chart.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProfitPoint {
    /// The month.
    pub month: Month,
    /// What was expected to come in, converted.
    pub planned_income: Money,
    /// What every group other than an income group was planned to cost.
    pub planned_spend: Money,
    /// The first less the second.
    pub planned_profit: Money,
    /// Whether anything was planned for this month at all.
    ///
    /// A month nobody planned has a planned profit of zero, which on a chart
    /// is a point like any other and reads as a prediction of breaking even.
    /// This is how the page knows to leave a gap instead.
    pub planned: bool,
    /// What the income groups brought in.
    pub actual_income: Money,
    /// What every other group cost.
    pub actual_spend: Money,
    /// The first less the second.
    pub actual_profit: Money,
}

/// Profit over a run of months, planned beside actual.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProfitReport {
    /// The currency every figure is in.
    pub currency: Currency,
    /// The months, in order.
    pub points: Vec<ProfitPoint>,
    /// Everything expected across the whole run.
    pub planned_income: Money,
    /// Everything planned to be spent across it.
    pub planned_spend: Money,
    /// The first less the second.
    pub planned_profit: Money,
    /// Everything that actually came in.
    pub actual_income: Money,
    /// Everything that actually went out.
    pub actual_spend: Money,
    /// The first less the second.
    pub actual_profit: Money,
    /// Whether any figure here had to be converted to be compared.
    pub converted: bool,
}

/// Read a month back: the plan against the spending.
pub struct ReadBudget<'a> {
    budgets: &'a dyn BudgetRepository,
    groups: &'a dyn CategoryGroupRepository,
    transactions: &'a dyn TransactionRepository,
    rates: &'a dyn ExchangeRateRepository,
    settings: &'a dyn SettingsRepository,
}

impl<'a> ReadBudget<'a> {
    /// Wire the use case to its ports.
    #[must_use]
    pub const fn new(
        budgets: &'a dyn BudgetRepository,
        groups: &'a dyn CategoryGroupRepository,
        transactions: &'a dyn TransactionRepository,
        rates: &'a dyn ExchangeRateRepository,
        settings: &'a dyn SettingsRepository,
    ) -> Self {
        Self {
            budgets,
            groups,
            transactions,
            rates,
            settings,
        }
    }

    /// The categories the budget page leaves out, folded.
    ///
    /// # Errors
    ///
    /// Returns [`RepositoryError`] on backend failure.
    pub fn excluded(settings: &dyn SettingsRepository) -> Result<Vec<String>, RepositoryError> {
        Ok(settings
            .setting(BUDGET_EXCLUDE)?
            .unwrap_or_default()
            .lines()
            .map(label_key)
            .filter(|line| !line.is_empty())
            .collect())
    }

    /// The groups money arrives through, folded.
    ///
    /// # Errors
    ///
    /// Returns [`RepositoryError`] on backend failure.
    pub fn income_groups(
        settings: &dyn SettingsRepository,
    ) -> Result<Vec<String>, RepositoryError> {
        Ok(settings
            .setting(INCOME_GROUPS)?
            .unwrap_or_default()
            .lines()
            .map(label_key)
            .filter(|line| !line.is_empty())
            .collect())
    }

    /// What `month` was planned to cost and what it cost, in `currency`.
    ///
    /// Spending is converted at the rates of the month's last day, which is
    /// the day a report of that month converts at too. A group that was
    /// planned and not spent in is listed at zero; one spent in without a
    /// plan is listed after those.
    ///
    /// # Errors
    ///
    /// Returns [`BudgetsError`] if storage fails.
    pub fn of(&self, month: Month, currency: Currency) -> Result<BudgetMonth, BudgetsError> {
        let excluded = Self::excluded(self.settings)?;
        let grouping = Grouping::new(self.groups.groups()?);
        let budgets = self.budgets.budgets(month)?;
        let on = month.last_day();
        let mut used: Option<Date> = None;
        let mut converted = false;
        let mut ungrouped = 0_i64;

        // What each group cost, by the folded group name.
        let mut costs: Vec<(String, String, i64, Vec<Currency>)> = Vec::new();
        for row in self.transactions.summarize(&SummaryQuery {
            filter: TransactionQuery {
                from: Some(PrimitiveDateTime::new(month.first_day(), Time::MIDNIGHT)),
                to: Some(PrimitiveDateTime::new(month.last_day(), END_OF_DAY)),
                ..TransactionQuery::default()
            },
            group_by: SummaryDimension::Category,
        })? {
            if excluded.contains(&label_key(&row.group)) {
                continue;
            }
            // What the category cost: what went out, less what came back.
            let cost = Money::from_minor_units(row.expense_minor - row.income_minor, row.currency);
            let (money, day) = self.convert(cost, currency, on)?;
            stale(&mut used, day);
            converted |= day.is_some();

            let Some(group) = grouping.group_of(&row.group) else {
                ungrouped += money.map_or(0, |money| money.minor_units());
                continue;
            };
            let key = label_key(group);
            let at = costs.iter().position(|(held, _, _, _)| *held == key);
            let at = match at {
                Some(at) => at,
                None => {
                    costs.push((key, group.to_owned(), 0, Vec::new()));
                    costs.len() - 1
                }
            };
            match money {
                Some(money) => costs[at].2 += money.minor_units(),
                None => costs[at].3.push(row.currency),
            }
        }

        // A group money arrives through is not a thing to budget, so it is
        // taken out of the table here rather than left for the reader to
        // exclude category by category. What it brought in is kept, because
        // the profit chart is what it is for; the sign is flipped because
        // costing less than nothing is what income looks like from the
        // spending side.
        let income_groups = Self::income_groups(self.settings)?;
        let is_income = |group: &str| income_groups.contains(&label_key(group));
        let mut income = 0_i64;
        costs.retain(|(_, group, spent, _)| {
            if is_income(group) {
                income -= *spent;
                return false;
            }
            true
        });

        // Every group with a plan, or with spending, or both.
        let mut lines = Vec::new();
        for budget in &budgets {
            if is_income(budget.group()) {
                continue;
            }
            let spending = costs.iter().find(|(key, _, _, _)| *key == budget.key());
            let (planned_converted, day) = self.convert(budget.amount(), currency, on)?;
            stale(&mut used, day);
            converted |= day.is_some();
            lines.push(BudgetLine {
                group: budget.group().to_owned(),
                planned: Some(budget.amount()),
                planned_converted,
                spent: Money::from_minor_units(spending.map_or(0, |held| held.2), currency),
                missing: spending.map(|held| held.3.clone()).unwrap_or_default(),
            });
        }
        for (key, group, spent, missing) in costs {
            if budgets.iter().any(|budget| budget.key() == key) {
                continue;
            }
            lines.push(BudgetLine {
                group,
                planned: None,
                planned_converted: None,
                spent: Money::from_minor_units(spent, currency),
                missing,
            });
        }

        order(&mut lines);
        let planned = lines
            .iter()
            .filter_map(|line| line.planned_converted)
            .map(Money::minor_units)
            .sum();
        let spent = lines.iter().map(|line| line.spent.minor_units()).sum();
        Ok(BudgetMonth {
            month,
            currency,
            lines,
            planned: Money::from_minor_units(planned, currency),
            spent: Money::from_minor_units(spent, currency),
            income: Money::from_minor_units(income, currency),
            ungrouped: Money::from_minor_units(ungrouped, currency),
            on: used,
            converted,
        })
    }

    /// Profit month by month, from `from` to `to` inclusive.
    ///
    /// Profit is what came in less what went out, planned beside actual:
    ///
    /// * **planned** is the figure typed for the month, less what the month's
    ///   groups were planned to cost;
    /// * **actual** is what the income groups brought in, less what the rest
    ///   of them cost.
    ///
    /// Both sides come straight off [`Self::of`], which has already taken the
    /// income groups out of its table and put what they brought into
    /// [`BudgetMonth::income`]. That is the load-bearing part, and it is done
    /// once, there: a group's cost is already signed — spending less income —
    /// so an income group costs less than nothing, and counting it on both
    /// sides would add the salary once and subtract it again as a negative.
    /// The figure would simply come out too large, which is not a mistake a
    /// reader can catch.
    ///
    /// Reading each month through [`Self::of`] is also what keeps the chart
    /// and the month's own table from drifting apart.
    ///
    /// # Errors
    ///
    /// Returns [`BudgetsError`] if storage fails, or if a month cannot be
    /// read back.
    pub fn profit(
        &self,
        from: Month,
        to: Month,
        currency: Currency,
    ) -> Result<ProfitReport, BudgetsError> {
        let mut points = Vec::new();
        let mut month = from;
        let mut converted = false;
        loop {
            // The month as the Budget page shows it: income groups already
            // taken out of `lines`, what they brought in kept in `income`.
            // There is no second split to get wrong here.
            let read = self.of(month, currency)?;
            converted |= read.converted;
            // The typed figure, in whatever currency it was typed in.
            let planned_income = self.budgets.income(month)?;
            let (planned_income_converted, day) = match planned_income {
                Some(amount) => self.convert(amount, currency, month.last_day())?,
                None => (Some(Money::from_minor_units(0, currency)), None),
            };
            converted |= day.is_some();

            let planned_spend = read.planned.minor_units();
            let actual_spend = read.spent.minor_units();
            let actual_income = read.income.minor_units();
            let planned_income_minor =
                planned_income_converted.map_or(0, |money| money.minor_units());
            points.push(ProfitPoint {
                month,
                planned_income: Money::from_minor_units(planned_income_minor, currency),
                planned_spend: Money::from_minor_units(planned_spend, currency),
                planned_profit: Money::from_minor_units(
                    planned_income_minor - planned_spend,
                    currency,
                ),
                planned: planned_income.is_some() || planned_spend != 0,
                actual_income: Money::from_minor_units(actual_income, currency),
                actual_spend: Money::from_minor_units(actual_spend, currency),
                actual_profit: Money::from_minor_units(actual_income - actual_spend, currency),
            });
            if month == to {
                break;
            }
            month = month.next();
        }
        let sum = |pick: fn(&ProfitPoint) -> Money| {
            Money::from_minor_units(
                points.iter().map(|point| pick(point).minor_units()).sum(),
                currency,
            )
        };
        Ok(ProfitReport {
            currency,
            planned_income: sum(|point| point.planned_income),
            planned_spend: sum(|point| point.planned_spend),
            planned_profit: sum(|point| point.planned_profit),
            actual_income: sum(|point| point.actual_income),
            actual_spend: sum(|point| point.actual_spend),
            actual_profit: sum(|point| point.actual_profit),
            converted,
            points,
        })
    }

    /// `amount` in `currency`, and the day of the rate that got it there.
    ///
    /// The day is `None` when no rate was needed, which is how the caller
    /// knows the figure is exact rather than converted.
    fn convert(
        &self,
        amount: Money,
        currency: Currency,
        on: Date,
    ) -> Result<(Option<Money>, Option<Date>), RepositoryError> {
        if amount.currency() == currency {
            return Ok((Some(amount), None));
        }
        let Some((rate, day)) = self.rates.rate_near(currency, amount.currency(), on)? else {
            return Ok((None, None));
        };
        Ok((ExchangeRate::convert(&rate, amount), Some(day)))
    }
}

/// Keep the furthest day from the one asked for.
fn stale(used: &mut Option<Date>, day: Option<Date>) {
    if let Some(day) = day
        && used.is_none_or(|held| day < held)
    {
        *used = Some(day);
    }
}

/// Planned groups first, the most overspent at the top; then the ones money
/// went to without a plan, largest first.
fn order(lines: &mut [BudgetLine]) {
    lines.sort_by(|left, right| {
        match (left.planned.is_some(), right.planned.is_some()) {
            (true, false) => return std::cmp::Ordering::Less,
            (false, true) => return std::cmp::Ordering::Greater,
            _ => {}
        }
        right
            .overrun()
            .partial_cmp(&left.overrun())
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| right.spent.minor_units().cmp(&left.spent.minor_units()))
            .then_with(|| left.group.cmp(&right.group))
    });
}

#[cfg(test)]
mod tests {
    use bms_domain::{CategoryAlias, RateTable, Source, Transaction};
    use time::macros::{date, datetime};

    use super::*;
    use crate::testing::{
        FakeBudgets, FakeGroups, FakeRates, FakeSettings, FakeTransactionRepository,
    };

    /// A currency for fixtures.
    fn currency(code: &str) -> Currency {
        Currency::new(code).expect("fixture currency is valid")
    }

    /// March 2026, which is the month every one of these plans.
    fn march() -> Month {
        Month::parse("2026-03").expect("a month")
    }

    /// `minor` of `code` spent on `category` in March; negative is income.
    fn moved(category: &str, minor: i64, code: &str) -> Transaction {
        Transaction::builder(
            Source::sample(),
            datetime!(2026-03-15 10:00:00),
            Money::from_minor_units(minor, currency(code)),
            format!("row {minor} {category}"),
        )
        .category(Some(category.to_owned()))
        .build()
    }

    /// Cafés and restaurants in one group, as a person would put them.
    fn grouped() -> FakeGroups {
        let groups = FakeGroups::default();
        for category in ["Кафе", "Рестораны"] {
            groups
                .assign(&CategoryGroup::new("Еда вне дома", category).expect("a membership"))
                .expect("storable");
        }
        groups
    }

    /// A rate store holding the euro's rates for the end of March.
    fn rates() -> FakeRates {
        let store = FakeRates::default();
        let mut table = RateTable::new(date!(2026 - 03 - 31), currency("EUR"));
        table.insert(currency("RUB"), 100.0).expect("positive");
        store.save_rates(&table).expect("storable");
        store
    }

    #[test]
    fn a_group_is_its_members_and_a_category_is_in_one_at_a_time() {
        let groups = FakeGroups::default();
        let budgets = FakeBudgets::default();
        let manage = ManageGroups::new(&groups, &budgets);
        manage.assign("Еда вне дома", "Кафе").expect("assignable");
        manage
            .assign("Еда вне дома", "Рестораны")
            .expect("assignable");

        let report = manage.report().expect("readable");
        assert_eq!(report.len(), 1);
        assert_eq!(report[0].group, "Еда вне дома");
        assert_eq!(report[0].categories, vec!["Кафе", "Рестораны"]);

        // Moving one to another group takes it out of the first.
        manage.assign("Развлечения", "Кафе").expect("assignable");
        let report = manage.report().expect("readable");
        assert_eq!(report.len(), 2);
        assert_eq!(
            report
                .iter()
                .find(|entry| entry.group == "Еда вне дома")
                .expect("still a group")
                .categories,
            vec!["Рестораны"]
        );

        assert!(manage.unassign("рестораны").expect("removable"));
        assert!(!manage.unassign("рестораны").expect("already out"));
        assert_eq!(manage.report().expect("readable").len(), 1);
    }

    #[test]
    fn renaming_a_group_takes_its_plans_with_it_and_adds_them_on_a_merge() {
        let groups = FakeGroups::default();
        let budgets = FakeBudgets::default();
        let rub = currency("RUB");
        let manage = ManageGroups::new(&groups, &budgets);
        manage.assign("Кафе и бары", "Кафе").expect("assignable");
        manage
            .assign("Еда вне дома", "Рестораны")
            .expect("assignable");
        let plan = ManageBudget::new(&budgets);
        plan.set(
            march(),
            "Кафе и бары",
            Money::from_minor_units(1_000_000, rub),
        )
        .expect("a budget");
        plan.set(
            march(),
            "Еда вне дома",
            Money::from_minor_units(1_500_000, rub),
        )
        .expect("a budget");

        let (members, moved) = manage
            .rename("Кафе и бары", "Еда вне дома")
            .expect("renamable");

        assert_eq!((members, moved), (1, 1));
        let report = manage.report().expect("readable");
        assert_eq!(report.len(), 1, "two groups are now one");
        assert_eq!(report[0].categories, vec!["Кафе", "Рестораны"]);
        let planned = budgets.budgets(march()).expect("readable");
        assert_eq!(planned.len(), 1);
        assert_eq!(
            planned[0].amount().minor_units(),
            2_500_000,
            "what was planned for each is planned for the result"
        );
    }

    #[test]
    fn a_month_reads_back_as_the_plan_against_what_the_group_cost() {
        let groups = grouped();
        let budgets = FakeBudgets::default();
        let rub = currency("RUB");
        ManageBudget::new(&budgets)
            .set(
                march(),
                "Еда вне дома",
                Money::from_minor_units(1_800_000, rub),
            )
            .expect("a budget");
        let store = FakeTransactionRepository::with_stored(vec![
            moved("Кафе", -610_000, "RUB"),
            moved("Рестораны", -800_000, "RUB"),
            moved("Такси", -300_000, "RUB"),
        ]);

        let month = ReadBudget::new(
            &budgets,
            &groups,
            &store,
            &FakeRates::default(),
            &FakeSettings::default(),
        )
        .of(march(), rub)
        .expect("readable");

        assert!(!month.converted, "roubles throughout");
        assert_eq!(month.lines.len(), 1, "one group, and only groups");
        let line = &month.lines[0];
        assert_eq!(line.group, "Еда вне дома");
        assert_eq!(
            line.spent.minor_units(),
            1_410_000,
            "both categories in the group, added up"
        );
        assert!(!line.is_over());
        // Taxi is in no group, so it is not a line — but it is not lost.
        assert_eq!(month.ungrouped.minor_units(), 300_000);
        assert_eq!(month.spent.minor_units(), 1_410_000);
        assert_eq!(month.planned.minor_units(), 1_800_000);
    }

    #[test]
    fn money_that_came_back_is_taken_off_what_the_group_cost() {
        let groups = grouped();
        let budgets = FakeBudgets::default();
        let rub = currency("RUB");
        ManageBudget::new(&budgets)
            .set(
                march(),
                "Еда вне дома",
                Money::from_minor_units(1_000_000, rub),
            )
            .expect("a budget");
        let store = FakeTransactionRepository::with_stored(vec![
            moved("Кафе", -1_000_000, "RUB"),
            // A friend settles their half of the bill.
            moved("Кафе", 100_000, "RUB"),
        ]);

        let month = ReadBudget::new(
            &budgets,
            &groups,
            &store,
            &FakeRates::default(),
            &FakeSettings::default(),
        )
        .of(march(), rub)
        .expect("readable");

        assert_eq!(
            month.lines[0].spent.minor_units(),
            900_000,
            "ten thousand out and one back is nine"
        );
        assert!(!month.lines[0].is_over(), "nine is under the ten planned");
    }

    #[test]
    fn a_group_that_took_back_more_than_it_spent_cost_less_than_nothing() {
        let groups = grouped();
        let budgets = FakeBudgets::default();
        let rub = currency("RUB");
        let store = FakeTransactionRepository::with_stored(vec![
            moved("Кафе", -100_000, "RUB"),
            moved("Кафе", 400_000, "RUB"),
        ]);

        let month = ReadBudget::new(
            &budgets,
            &groups,
            &store,
            &FakeRates::default(),
            &FakeSettings::default(),
        )
        .of(march(), rub)
        .expect("readable");

        assert_eq!(month.lines[0].spent.minor_units(), -300_000);
    }

    #[test]
    fn an_excluded_category_is_left_out_of_its_group_and_of_the_remainder() {
        let groups = grouped();
        let budgets = FakeBudgets::default();
        let settings = FakeSettings::default();
        settings
            .set_setting(BUDGET_EXCLUDE, Some("Рестораны\nТакси"))
            .expect("storable");
        let rub = currency("RUB");
        let store = FakeTransactionRepository::with_stored(vec![
            moved("Кафе", -610_000, "RUB"),
            moved("Рестораны", -800_000, "RUB"),
            moved("Такси", -300_000, "RUB"),
        ]);

        let month = ReadBudget::new(&budgets, &groups, &store, &FakeRates::default(), &settings)
            .of(march(), rub)
            .expect("readable");

        assert_eq!(
            month.lines[0].spent.minor_units(),
            610_000,
            "the cafés only"
        );
        assert_eq!(month.ungrouped.minor_units(), 0, "the taxi is excluded too");
    }

    #[test]
    fn a_plan_in_another_currency_is_converted_to_compare_and_says_so() {
        let groups = grouped();
        let budgets = FakeBudgets::default();
        ManageBudget::new(&budgets)
            .set(
                march(),
                "Еда вне дома",
                Money::from_minor_units(1_000_000, currency("RUB")),
            )
            .expect("a budget");
        let store = FakeTransactionRepository::with_stored(vec![moved("Кафе", -500_000, "RUB")]);

        let month = ReadBudget::new(
            &budgets,
            &groups,
            &store,
            &rates(),
            &FakeSettings::default(),
        )
        .of(march(), currency("EUR"))
        .expect("readable");

        assert!(month.converted);
        assert_eq!(month.on, Some(date!(2026 - 03 - 31)));
        let line = &month.lines[0];
        assert_eq!(
            line.planned,
            Some(Money::from_minor_units(1_000_000, currency("RUB"))),
            "the plan as typed survives"
        );
        assert_eq!(
            line.planned_converted,
            Some(Money::from_minor_units(10_000, currency("EUR")))
        );
        assert_eq!(line.spent.minor_units(), 5_000);
        assert_eq!(line.overrun(), Some(-0.5), "half the plan is still unspent");
    }

    #[test]
    fn going_over_is_what_the_page_leads_with() {
        let groups = FakeGroups::default();
        for (group, category) in [("Еда вне дома", "Кафе"), ("Дорога", "Такси")]
        {
            groups
                .assign(&CategoryGroup::new(group, category).expect("a membership"))
                .expect("storable");
        }
        let budgets = FakeBudgets::default();
        let rub = currency("RUB");
        let plan = ManageBudget::new(&budgets);
        plan.set(
            march(),
            "Еда вне дома",
            Money::from_minor_units(1_000_000, rub),
        )
        .expect("a budget");
        plan.set(march(), "Дорога", Money::from_minor_units(1_000_000, rub))
            .expect("a budget");
        let store = FakeTransactionRepository::with_stored(vec![
            moved("Кафе", -200_000, "RUB"),
            moved("Такси", -1_400_000, "RUB"),
        ]);

        let month = ReadBudget::new(
            &budgets,
            &groups,
            &store,
            &FakeRates::default(),
            &FakeSettings::default(),
        )
        .of(march(), rub)
        .expect("readable");

        assert_eq!(month.lines[0].group, "Дорога", "the one that is over");
        assert!(month.lines[0].is_over());
        assert!(!month.lines[1].is_over());
    }

    /// A group may be planned to *bring money in* — a shared flat somebody
    /// else pays their half of, a salary. Beating such a plan is the good
    /// outcome, and the page leads with trouble, so it must not float to the
    /// top the way an overspend does.
    #[test]
    fn beating_a_plan_to_be_paid_is_not_overspending() {
        let groups = FakeGroups::default();
        for (group, category) in [("Соседи", "Переводы от людей"), ("Дорога", "Такси")]
        {
            groups
                .assign(&CategoryGroup::new(group, category).expect("a membership"))
                .expect("storable");
        }
        let budgets = FakeBudgets::default();
        let rub = currency("RUB");
        let plan = ManageBudget::new(&budgets);
        // Expect to be paid 10 000, and be paid 20 000: twice the plan.
        plan.set(march(), "Соседи", Money::from_minor_units(-1_000_000, rub))
            .expect("a budget");
        // Expect to spend 10 000, and spend 11 000: a tenth over.
        plan.set(march(), "Дорога", Money::from_minor_units(1_000_000, rub))
            .expect("a budget");
        let store = FakeTransactionRepository::with_stored(vec![
            moved("Переводы от людей", 2_000_000, "RUB"),
            moved("Такси", -1_100_000, "RUB"),
        ]);

        let month = ReadBudget::new(
            &budgets,
            &groups,
            &store,
            &FakeRates::default(),
            &FakeSettings::default(),
        )
        .of(march(), rub)
        .expect("readable");

        assert_eq!(
            month.lines[0].group, "Дорога",
            "a tenth over the plan leads, not twice a plan to be paid"
        );
        assert!(month.lines[0].is_over());
        assert_eq!(month.lines[1].group, "Соседи");
        assert!(
            !month.lines[1].is_over(),
            "being paid more than expected is not overspending"
        );
        assert_eq!(
            month.lines[1].overrun(),
            Some(-1.0),
            "a whole plan's worth better than planned"
        );
    }

    #[test]
    fn copying_a_month_fills_the_gaps_and_leaves_decisions_alone() {
        let budgets = FakeBudgets::default();
        let manage = ManageBudget::new(&budgets);
        let rub = currency("RUB");
        let april = march().next();
        manage
            .set(
                march(),
                "Еда вне дома",
                Money::from_minor_units(1_000_000, rub),
            )
            .expect("a budget");
        manage
            .set(march(), "Дорога", Money::from_minor_units(500_000, rub))
            .expect("a budget");
        manage
            .set(april, "Дорога", Money::from_minor_units(900_000, rub))
            .expect("a budget");

        assert_eq!(manage.copy(march(), april).expect("copyable"), 1);

        let stored = budgets.budgets(april).expect("readable");
        assert_eq!(stored.len(), 2);
        let road = stored
            .iter()
            .find(|budget| budget.key() == "дорога")
            .expect("planned");
        assert_eq!(
            road.amount().minor_units(),
            900_000,
            "April's own figure stands; a copy fills gaps"
        );
    }

    #[test]
    fn a_renamed_category_keeps_its_place_in_its_group() {
        let groups = grouped();

        let moved = groups
            .regroup(&CategoryAlias::new("Кафе", "Кофейни").expect("an alias"))
            .expect("movable");

        assert_eq!(moved, 1);
        let grouping = Grouping::new(groups.groups().expect("readable"));
        assert_eq!(grouping.group_of("Кофейни"), Some("Еда вне дома"));
        assert_eq!(grouping.group_of("Кафе"), None);
    }

    /// The whole arithmetic of the profit chart, on one month: money in from
    /// the income groups, money out from every other, planned beside actual.
    ///
    /// The figure that matters is `actual_profit`. A group's cost is already
    /// signed, so counting the salary group on both sides of the subtraction
    /// would add 100 000 and subtract −100 000, giving 140 000 where the
    /// truth is 40 000 — a wrong answer no reader could catch, because it is
    /// a plausible number.
    #[test]
    fn profit_counts_an_income_group_on_one_side_of_the_subtraction_only() {
        let groups = FakeGroups::default();
        for (group, category) in [("Зарплата", "Оклад"), ("Еда вне дома", "Кафе")]
        {
            groups
                .assign(&CategoryGroup::new(group, category).expect("a membership"))
                .expect("storable");
        }
        let budgets = FakeBudgets::default();
        let rub = currency("RUB");
        let plan = ManageBudget::new(&budgets);
        plan.set(
            march(),
            "Еда вне дома",
            Money::from_minor_units(5_000_000, rub),
        )
        .expect("a budget");
        plan.expect_income(march(), Some(Money::from_minor_units(10_000_000, rub)))
            .expect("an expectation");
        let store = FakeTransactionRepository::with_stored(vec![
            moved("Оклад", 10_000_000, "RUB"),
            moved("Кафе", -6_000_000, "RUB"),
        ]);
        let settings = FakeSettings::default();
        settings
            .set_setting(INCOME_GROUPS, Some("Зарплата"))
            .expect("storable");

        let report = ReadBudget::new(&budgets, &groups, &store, &FakeRates::default(), &settings)
            .profit(march(), march(), rub)
            .expect("readable");

        assert_eq!(report.points.len(), 1);
        let point = &report.points[0];
        assert_eq!(point.planned_income.minor_units(), 10_000_000);
        assert_eq!(
            point.planned_spend.minor_units(),
            5_000_000,
            "the income group is not part of what was planned to be spent"
        );
        assert_eq!(point.planned_profit.minor_units(), 5_000_000);
        assert_eq!(point.actual_income.minor_units(), 10_000_000);
        assert_eq!(
            point.actual_spend.minor_units(),
            6_000_000,
            "only the groups that are not income groups"
        );
        assert_eq!(
            point.actual_profit.minor_units(),
            4_000_000,
            "ten thousand in, six out — not fourteen"
        );
        // The totals of one month are that month.
        assert_eq!(report.actual_profit, point.actual_profit);
        assert_eq!(report.planned_profit, point.planned_profit);
    }

    /// A group money arrives through has no business in a table of what
    /// things cost. Excluding its categories by hand is what people did
    /// before this, one category at a time.
    #[test]
    fn an_income_group_is_not_a_line_on_the_budget() {
        let groups = FakeGroups::default();
        for (group, category) in [("Зарплата", "Оклад"), ("Еда вне дома", "Кафе")]
        {
            groups
                .assign(&CategoryGroup::new(group, category).expect("a membership"))
                .expect("storable");
        }
        let budgets = FakeBudgets::default();
        let rub = currency("RUB");
        // Even a plan on an income group is left out: there is no row for it
        // to appear on.
        let plan = ManageBudget::new(&budgets);
        plan.set(
            march(),
            "Зарплата",
            Money::from_minor_units(-9_000_000, rub),
        )
        .expect("a budget");
        plan.set(
            march(),
            "Еда вне дома",
            Money::from_minor_units(5_000_000, rub),
        )
        .expect("a budget");
        let store = FakeTransactionRepository::with_stored(vec![
            moved("Оклад", 10_000_000, "RUB"),
            moved("Кафе", -6_000_000, "RUB"),
        ]);
        let settings = FakeSettings::default();
        settings
            .set_setting(INCOME_GROUPS, Some("Зарплата"))
            .expect("storable");

        let read = ReadBudget::new(&budgets, &groups, &store, &FakeRates::default(), &settings)
            .of(march(), rub)
            .expect("readable");

        let shown: Vec<&str> = read.lines.iter().map(|line| line.group.as_str()).collect();
        assert_eq!(shown, ["Еда вне дома"], "the salary group is not a line");
        assert_eq!(
            read.income.minor_units(),
            10_000_000,
            "what it brought in is kept, with the sign the right way up"
        );
        assert_eq!(read.spent.minor_units(), 6_000_000);
        assert_eq!(
            read.planned.minor_units(),
            5_000_000,
            "a plan on an income group counts for nothing"
        );
        assert_eq!(read.ungrouped.minor_units(), 0);
    }

    /// A month nobody planned is not a prediction of breaking even, and the
    /// chart has to be able to tell the two apart.
    #[test]
    fn a_month_with_no_plan_at_all_says_so_rather_than_predicting_zero() {
        let budgets = FakeBudgets::default();
        let rub = currency("RUB");
        let store = FakeTransactionRepository::with_stored(vec![moved("Кафе", -1_000, "RUB")]);

        let report = ReadBudget::new(
            &budgets,
            &grouped(),
            &store,
            &FakeRates::default(),
            &FakeSettings::default(),
        )
        .profit(march(), march(), rub)
        .expect("readable");

        assert!(!report.points[0].planned);
        assert_eq!(report.points[0].planned_profit.minor_units(), 0);
        assert_eq!(
            report.points[0].actual_profit.minor_units(),
            -1_000,
            "what happened is still reported"
        );
    }

    /// The run of months is inclusive at both ends and in order, so a chart
    /// drawn from it has an x axis it can trust.
    #[test]
    fn profit_covers_every_month_of_the_span_in_order() {
        let budgets = FakeBudgets::default();
        let rub = currency("RUB");

        let report = ReadBudget::new(
            &budgets,
            &FakeGroups::default(),
            &FakeTransactionRepository::new(),
            &FakeRates::default(),
            &FakeSettings::default(),
        )
        .profit(march(), march().next().next(), rub)
        .expect("readable");

        let months: Vec<String> = report
            .points
            .iter()
            .map(|point| point.month.to_string())
            .collect();
        assert_eq!(months, ["2026-03", "2026-04", "2026-05"]);
    }
}
