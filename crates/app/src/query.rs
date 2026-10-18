//! Read side use cases: listing transactions and summarising them.

use bms_domain::Transaction;

use crate::ports::{
    RepositoryError, SummaryDimension, SummaryQuery, SummaryRow, TransactionQuery,
    TransactionRepository,
};

/// A summary plus its per-currency totals.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SummaryReport {
    /// The dimension the rows are grouped by.
    pub group_by: SummaryDimension,
    /// Aggregated groups, as ordered by the repository.
    pub rows: Vec<SummaryRow>,
    /// One total per currency present in `rows`, in first-seen order.
    pub totals: Vec<SummaryRow>,
}

/// Query the transaction store.
pub struct QueryTransactions<'a> {
    repository: &'a dyn TransactionRepository,
}

impl<'a> QueryTransactions<'a> {
    /// Wire the use case to the repository port.
    #[must_use]
    pub const fn new(repository: &'a dyn TransactionRepository) -> Self {
        Self { repository }
    }

    /// List transactions matching `query`.
    ///
    /// # Errors
    ///
    /// Returns [`RepositoryError`] if storage fails or holds a corrupt row.
    pub fn list(&self, query: &TransactionQuery) -> Result<Vec<Transaction>, RepositoryError> {
        self.repository.list(query)
    }

    /// Summarise transactions and total them per currency.
    ///
    /// Currencies are never added together: each currency gets its own total
    /// row, labelled `total`.
    ///
    /// # Errors
    ///
    /// Returns [`RepositoryError`] if storage fails.
    pub fn summarize(&self, query: &SummaryQuery) -> Result<SummaryReport, RepositoryError> {
        let rows = self.repository.summarize(query)?;
        Ok(SummaryReport {
            group_by: query.group_by,
            totals: total_per_currency(&rows),
            rows,
        })
    }
}

/// Fold summary rows into one total per currency, preserving first-seen order.
fn total_per_currency(rows: &[SummaryRow]) -> Vec<SummaryRow> {
    let mut totals: Vec<SummaryRow> = Vec::new();
    for row in rows {
        match totals
            .iter_mut()
            .find(|total| total.currency == row.currency)
        {
            Some(total) => {
                total.income_minor += row.income_minor;
                total.expense_minor += row.expense_minor;
                total.count += row.count;
            }
            None => totals.push(SummaryRow {
                group: "total".to_owned(),
                ..row.clone()
            }),
        }
    }
    totals
}

#[cfg(test)]
mod tests {
    use bms_domain::Currency;

    use super::*;

    fn row(group: &str, currency: &str, income: i64, expense: i64) -> SummaryRow {
        SummaryRow {
            group: group.to_owned(),
            currency: Currency::new(currency).expect("valid code"),
            income_minor: income,
            expense_minor: expense,
            count: 1,
        }
    }

    #[test]
    fn totals_are_kept_per_currency() {
        let rows = vec![
            row("Groceries", "RUB", 0, 62_492),
            row("Salary", "RUB", 3_500_000, 0),
            row("Visa", "EUR", 0, 2000),
        ];

        let totals = total_per_currency(&rows);

        assert_eq!(totals.len(), 2);
        assert_eq!(totals[0].currency.as_str(), "RUB");
        assert_eq!(totals[0].income_minor, 3_500_000);
        assert_eq!(totals[0].expense_minor, 62_492);
        assert_eq!(totals[0].count, 2);
        assert_eq!(totals[1].currency.as_str(), "EUR");
        assert_eq!(totals[1].net_minor(), -2000);
    }

    #[test]
    fn empty_input_has_no_totals() {
        assert!(total_per_currency(&[]).is_empty());
    }

    /// Summarising by group asks the store to resolve a membership, which is
    /// a different question from any other dimension: the rest read a column
    /// off the row itself.
    #[test]
    fn a_report_by_group_follows_the_memberships() {
        use bms_domain::{Money, Source, Transaction};
        use time::macros::datetime;

        use crate::testing::FakeTransactionRepository;

        let eur = Currency::new("EUR").expect("valid code");
        let spent = |category: &str, minor: i64| {
            Transaction::builder(
                Source::sample(),
                datetime!(2026-07-19 10:00:00),
                Money::from_minor_units(minor, eur),
                format!("{category} {minor}"),
            )
            .category(Some(category.to_owned()))
            .build()
        };
        let store = FakeTransactionRepository::with_stored(vec![
            spent("Кафе", -1_000),
            spent("Рестораны", -4_000),
            spent("Такси", -800),
        ]);
        store.group(&[("Еда вне дома", "Кафе"), ("Еда вне дома", "Рестораны")]);

        let report = QueryTransactions::new(&store)
            .summarize(&SummaryQuery {
                filter: TransactionQuery::default(),
                group_by: SummaryDimension::Group,
            })
            .expect("readable");

        let food = report
            .rows
            .iter()
            .find(|row| row.group == "Еда вне дома")
            .expect("the two categories are one group");
        assert_eq!(food.expense_minor, 5_000);
        assert_eq!(food.count, 2);
        let rest = report
            .rows
            .iter()
            .find(|row| row.group == "(no group)")
            .expect("what belongs to no group is not dropped");
        assert_eq!(rest.expense_minor, 800);
    }
}
