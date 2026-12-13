//! Terminal rendering of query results and import reports.
//!
//! Data goes to standard output as plain aligned text so it can be piped;
//! diagnostics go to standard error through `tracing`.

use bms_app::{
    BudgetLine, BudgetMonth, CategoryOutcome, ImportReport, LabelGroup, ProfitReport, RateLoad,
    Removal, Renaming, RuleChange, SummaryReport, SummaryRow, VocabularyReport,
};
use bms_domain::{CategoryRule, Currency, Money, Transaction};

const GUTTER: &str = "  ";

const BLANK: &str = "";

const RULE: &str = "-";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Align {
    Left,
    Right,
}

/// Print stored transactions as a table, newest first.
pub fn print_transactions(transactions: &[Transaction]) {
    if transactions.is_empty() {
        println!("no transactions matched");
        return;
    }
    print!("{}", transaction_table(transactions));
    println!("{} transaction(s)", transactions.len());
}

fn transaction_table(transactions: &[Transaction]) -> String {
    let with_original = transactions
        .iter()
        .any(|row| row.original_amount().is_some());
    let mut headers = vec!["DATE", "SOURCE", "ACCOUNT", "AMOUNT"];
    let mut alignment = vec![Align::Left, Align::Left, Align::Left, Align::Right];
    if with_original {
        headers.push("ORIGINAL");
        alignment.push(Align::Right);
    }
    headers.extend(["CATEGORY", "DESCRIPTION"]);
    alignment.extend([Align::Left, Align::Left]);

    let rows: Vec<Vec<String>> = transactions
        .iter()
        .map(|transaction| {
            let mut cells = vec![
                bms_domain::datetime::format(transaction.occurred_at()),
                transaction.source().to_string(),
                transaction.account().unwrap_or(BLANK).to_owned(),
                transaction.amount().to_string(),
            ];
            if with_original {
                cells.push(
                    transaction
                        .original_amount()
                        .map(|money| money.to_string())
                        .unwrap_or_else(|| BLANK.to_owned()),
                );
            }
            cells.push(transaction.category().unwrap_or(BLANK).to_owned());
            cells.push(transaction.description().to_owned());
            cells
        })
        .collect();

    table(&headers, &rows, &alignment)
}

/// Print a summary and its per-currency totals.
pub fn print_summary(report: &SummaryReport) {
    if report.rows.is_empty() {
        println!("no transactions matched");
        return;
    }
    print!("{}", summary_table(report));
}

fn summary_table(report: &SummaryReport) -> String {
    let owned_headers = [
        &report.group_by.as_str().to_uppercase(),
        "CURRENCY",
        "INCOME",
        "EXPENSE",
        "NET",
        "COUNT",
    ]
    .map(String::from);
    let headers: Vec<&str> = owned_headers.iter().map(String::as_str).collect();
    let alignment = [
        Align::Left,
        Align::Left,
        Align::Right,
        Align::Right,
        Align::Right,
        Align::Right,
    ];

    let mut rows: Vec<Vec<String>> = report.rows.iter().map(summary_cells).collect();
    rows.push(vec![RULE.to_owned(); headers.len()]);
    rows.extend(report.totals.iter().map(summary_cells));

    table(&headers, &rows, &alignment)
}

/// Print a month's budget: each group's plan against what it cost.
///
/// `over` is how far past the plan the spending went, negative with that much
/// of it left; a plan typed in another currency keeps the figure as it was
/// typed, beside the one it is compared in.
pub fn print_budget(month: &BudgetMonth, expected: Option<Money>) {
    if !month.lines.is_empty() {
        print!("{}", budget_table(month));
    }
    println!("planned {}, spent {}", month.planned, month.spent);
    let expected = expected
        .map(|money| format!(" ({} expected)", money))
        .unwrap_or_default();
    println!("income groups brought in {}{expected}", month.income);
    println!("categories in no group cost {}", month.ungrouped);
    if let Some(on) = month.on {
        println!("converted at the rates of {on}");
    }
}

fn budget_table(month: &BudgetMonth) -> String {
    let as_typed = month.lines.iter().any(|line| {
        line.planned
            .is_some_and(|plan| plan.currency() != month.currency)
    });
    let with_missing = month.lines.iter().any(|line| !line.missing.is_empty());

    let mut headers = vec!["GROUP", "PLANNED", "SPENT", "OVER"];
    let mut alignment = vec![Align::Left, Align::Right, Align::Right, Align::Right];
    if as_typed {
        headers.push("AS TYPED");
        alignment.push(Align::Right);
    }
    if with_missing {
        headers.push("MISSING");
        alignment.push(Align::Left);
    }

    let rows: Vec<Vec<String>> = month
        .lines
        .iter()
        .map(|line| {
            let mut cells = vec![
                line.group.clone(),
                bare(line.planned_converted),
                format!("{:#}", line.spent),
                over(line),
            ];
            if as_typed {
                cells.push(
                    line.planned
                        .map_or_else(|| RULE.to_owned(), |plan| plan.to_string()),
                );
            }
            if with_missing {
                cells.push(codes(&line.missing));
            }
            cells
        })
        .collect();
    table(&headers, &rows, &alignment)
}

/// Print the profit series a month at a time, planned beside actual.
///
/// A month nobody planned shows a gap rather than a zero, which on a chart
/// would read as a prediction of breaking even.
pub fn print_profit(report: &ProfitReport) {
    print!("{}", profit_table(report));
    println!(
        "planned {} in, {} out, {} left",
        report.planned_income, report.planned_spend, report.planned_profit
    );
    println!(
        "actual {} in, {} out, {} left",
        report.actual_income, report.actual_spend, report.actual_profit
    );
    if report.converted {
        println!("converted at the nearest stored rates");
    }
}

fn profit_table(report: &ProfitReport) -> String {
    let rows: Vec<Vec<String>> = report
        .points
        .iter()
        .map(|point| {
            vec![
                point.month.to_string(),
                point
                    .planned
                    .then_some(format!("{:#}", point.planned_profit))
                    .unwrap_or_else(|| RULE.to_owned()),
                format!("{:#}", point.actual_profit),
            ]
        })
        .collect();
    table(
        &["MONTH", "PLANNED", "ACTUAL"],
        &rows,
        &[Align::Left, Align::Right, Align::Right],
    )
}

/// Report what one reading of the rates brought back.
pub fn print_rate_load(load: &RateLoad) {
    println!(
        "stored {} rate(s) over {} day(s), {} to {}, against {}",
        load.stored, load.days, load.from, load.to, load.base
    );
    if load.skipped > 0 {
        println!("{} day(s) the site had nothing for", load.skipped);
    }
}

fn bare(money: Option<Money>) -> String {
    money.map_or_else(|| RULE.to_owned(), |money| format!("{money:#}"))
}

fn over(line: &BudgetLine) -> String {
    line.planned_converted.map_or_else(
        || RULE.to_owned(),
        |planned| {
            let over = Money::from_minor_units(
                line.spent.minor_units() - planned.minor_units(),
                line.spent.currency(),
            );
            format!("{over:#}")
        },
    )
}

fn codes(currencies: &[Currency]) -> String {
    currencies
        .iter()
        .map(Currency::to_string)
        .collect::<Vec<_>>()
        .join(",")
}

/// Report what an import did, and warn about anything it could not use.
pub fn print_import(report: &ImportReport) {
    for file in &report.files {
        match &file.outcome {
            Ok(summary) => println!(
                "{}: {} transaction(s) parsed, {} record(s) skipped",
                file.path.display(),
                summary.parsed,
                summary.skipped.len()
            ),
            Err(error) => tracing::error!("{}: {error}", file.path.display()),
        }
    }
    for (path, record) in report.skipped() {
        tracing::warn!(
            "{}: skipped ({}): {}",
            path.display(),
            record.reason,
            record.raw
        );
    }
    println!(
        "imported {} new transaction(s), {} already stored",
        report.inserted, report.duplicates
    );
    if let Some(categories) = &report.categories {
        print_categories(categories);
    }
}

/// Report what categorisation did, and how to finish what it could not.
///
/// The counters are only worth a line when something actually happened, which
/// is not the case for a wallet import: those exports carry their own
/// categories.
pub fn print_categories(outcome: &CategoryOutcome) {
    let acted = outcome.assigned > 0 || outcome.unified > 0;
    if acted {
        println!(
            "categories: {} from the map, {} spelling(s) unified",
            outcome.assigned, outcome.unified
        );
    }
    if !outcome.unresolved.is_empty() {
        tracing::warn!(
            "{} description(s) have no category yet; map them with:",
            outcome.unresolved.len()
        );
        for description in &outcome.unresolved {
            tracing::warn!("  bms rules set \"{description}\" <CATEGORY>");
        }
    }
    if !outcome.unreviewed.is_empty() {
        let labels: Vec<String> = outcome
            .unreviewed
            .iter()
            .map(|label| format!("{} ({})", label.label, label.transactions))
            .collect();
        tracing::warn!(
            "{} category label(s) from the bank are not decided yet: {}",
            outcome.unreviewed.len(),
            labels.join(", ")
        );
        tracing::warn!("  settle one with: bms categories rename \"<LABEL>\" <CATEGORY>");
    }
}

/// Print the approved vocabulary and what is still waiting for a decision.
pub fn print_vocabulary(report: &VocabularyReport) {
    if report.categories.is_empty() {
        println!("no categories approved yet");
    } else {
        let rows: Vec<Vec<String>> = report
            .categories
            .iter()
            .map(|entry| {
                vec![
                    entry.category.name().to_owned(),
                    entry.transactions.to_string(),
                    entry.labels.to_string(),
                ]
            })
            .collect();
        print!(
            "{}",
            table(
                &["CATEGORY", "TRANSACTIONS", "LABELS"],
                &rows,
                &[Align::Left, Align::Right, Align::Right]
            )
        );
        println!("{} category(ies)", report.categories.len());
    }
    print_unreviewed(&report.unreviewed);
}

fn print_unreviewed(unreviewed: &[LabelGroup]) {
    if unreviewed.is_empty() {
        return;
    }
    println!();
    let rows: Vec<Vec<String>> = unreviewed
        .iter()
        .map(|group| {
            vec![
                group.label().to_owned(),
                group.transactions.to_string(),
                group
                    .spellings
                    .iter()
                    .skip(1)
                    .cloned()
                    .collect::<Vec<_>>()
                    .join(", "),
            ]
        })
        .collect();
    print!(
        "{}",
        table(
            &["NEEDS REVIEW", "TRANSACTIONS", "ALSO SPELLED"],
            &rows,
            &[Align::Left, Align::Right, Align::Left]
        )
    );
    println!(
        "settle one with `bms categories rename \"<LABEL>\" <CATEGORY>`, \
         or its descriptions with `bms rules set`"
    );
}

/// Report a rename, whether it moved a category or a bank label.
pub fn print_renaming(renaming: &Renaming) {
    match renaming {
        Renaming::Label(change) => println!(
            "\"{}\" counts as {} ({} stored transaction(s) updated)",
            change.alias.label(),
            change.alias.category(),
            change.updated
        ),
        Renaming::Category(rename) => {
            let (verb, preposition) = if rename.merged {
                ("merged", "into")
            } else {
                ("renamed", "to")
            };
            println!(
                "{verb} \"{}\" {preposition} {} ({} label(s), {} stored transaction(s), \
                 {} rule(s) updated)",
                rename.from.name(),
                rename.to.name(),
                rename.labels,
                rename.updated,
                rename.rules
            );
        }
    }
}

/// Report what a removal forgot, and what it left needing a decision.
pub fn print_removal(name: &str, removal: &Removal) {
    match removal {
        Removal::Category(removed) => {
            println!(
                "removed {}; {} label(s) stop resolving, {} transaction(s) need reviewing again",
                removed.category.name(),
                removed.labels.len(),
                removed.transactions
            );
            if !removed.rules.is_empty() {
                let descriptions: Vec<&str> = removed
                    .rules
                    .iter()
                    .map(CategoryRule::description)
                    .collect();
                tracing::warn!(
                    "{} rule(s) still assign it: {}",
                    removed.rules.len(),
                    descriptions.join(", ")
                );
                tracing::warn!("  forget one with: bms rules remove <DESCRIPTION>");
            }
        }
        Removal::Alias(alias) => println!(
            "forgot that \"{}\" counts as {}",
            alias.label(),
            alias.category()
        ),
        Removal::Unknown => println!("no category or label known as \"{name}\""),
    }
}

/// Print the category map.
///
/// The matching column only appears once a condition has been written, so a
/// map of plain descriptions stays as narrow as it was.
pub fn print_rules(rules: &[CategoryRule]) {
    if rules.is_empty() {
        println!("the category map is empty");
        return;
    }
    let with_conditions = rules.iter().any(CategoryRule::is_condition);
    let mut headers = vec!["DESCRIPTION", "CATEGORY"];
    let mut alignment = vec![Align::Left, Align::Left];
    if with_conditions {
        headers.push("MATCHES");
        alignment.push(Align::Left);
    }
    let rows: Vec<Vec<String>> = rules
        .iter()
        .map(|rule| {
            let mut cells = vec![rule.description().to_owned(), rule.category().to_owned()];
            if with_conditions {
                cells.push(rule.matches_by().as_str().to_owned());
            }
            cells
        })
        .collect();
    print!("{}", table(&headers, &rows, &alignment));
    println!("{} rule(s)", rules.len());
}

/// Report a rule that was just set.
pub fn print_rule_change(change: &RuleChange) {
    let what = if change.rule.is_condition() {
        "condition"
    } else {
        "mapped"
    };
    println!(
        "{what} \"{}\" -> {} ({} stored transaction(s) updated)",
        change.rule.description(),
        change.rule.category(),
        change.updated
    );
}

fn summary_cells(row: &SummaryRow) -> Vec<String> {
    let amount = |minor| format!("{:#}", Money::from_minor_units(minor, row.currency));
    vec![
        row.group.clone(),
        row.currency.to_string(),
        amount(row.income_minor),
        amount(row.expense_minor),
        amount(row.net_minor()),
        row.count.to_string(),
    ]
}

fn table(headers: &[&str], rows: &[Vec<String>], alignment: &[Align]) -> String {
    let widths: Vec<usize> = headers
        .iter()
        .enumerate()
        .map(|(column, header)| {
            rows.iter()
                .filter_map(|row| row.get(column))
                .map(|cell| cell.chars().count())
                .chain([header.chars().count()])
                .max()
                .unwrap_or_default()
        })
        .collect();

    let format_row = |cells: &mut dyn Iterator<Item = &str>| {
        let line: Vec<String> = cells
            .enumerate()
            .map(|(column, cell)| pad(cell, widths[column], alignment[column]))
            .collect();
        line.join(GUTTER).trim_end().to_owned()
    };

    let mut lines = Vec::with_capacity(rows.len() + 1);
    lines.push(format_row(&mut headers.iter().copied()));
    for row in rows {
        if row.iter().all(|cell| cell == RULE) {
            let rule: Vec<String> = widths.iter().map(|width| RULE.repeat(*width)).collect();
            lines.push(rule.join(GUTTER));
            continue;
        }
        lines.push(format_row(&mut row.iter().map(String::as_str)));
    }
    lines.push(String::new());
    lines.join("\n")
}

fn pad(cell: &str, width: usize, alignment: Align) -> String {
    let padding = " ".repeat(width.saturating_sub(cell.chars().count()));
    match alignment {
        Align::Left => format!("{cell}{padding}"),
        Align::Right => format!("{padding}{cell}"),
    }
}

#[cfg(test)]
mod tests {
    use bms_app::ProfitPoint;
    use bms_app::SummaryDimension;
    use bms_domain::{Currency, Month, Source, Transaction};
    use time::macros::datetime;

    use super::*;

    fn currency(code: &str) -> Currency {
        Currency::new(code).expect("fixture currency is valid")
    }

    #[test]
    fn columns_are_sized_to_their_widest_cell() {
        let rendered = table(
            &["NAME", "VALUE"],
            &[vec!["Супермаркеты".to_owned(), "-1.00".to_owned()]],
            &[Align::Left, Align::Right],
        );

        assert_eq!(rendered, "NAME          VALUE\nСупермаркеты  -1.00\n");
    }

    #[test]
    fn a_dash_row_becomes_a_rule() {
        let rendered = table(
            &["NAME", "VALUE"],
            &[
                vec!["-".to_owned(), "-".to_owned()],
                vec!["total".to_owned(), "2.00".to_owned()],
            ],
            &[Align::Left, Align::Right],
        );

        assert_eq!(rendered, "NAME   VALUE\n-----  -----\ntotal   2.00\n");
    }

    #[test]
    fn summary_cells_show_bare_amounts() {
        let row = SummaryRow {
            group: "Зарплата".to_owned(),
            currency: currency("RUB"),
            income_minor: 3_500_000,
            expense_minor: 0,
            count: 1,
        };

        assert_eq!(
            summary_cells(&row),
            vec!["Зарплата", "RUB", "35000.00", "0.00", "35000.00", "1"]
        );
    }

    #[test]
    fn transactions_gain_an_original_column_only_when_needed() {
        let plain = Transaction::builder(
            Source::new("sample").expect("a labelled source"),
            datetime!(2026-02-11 18:31:44),
            Money::from_minor_units(-60_000, currency("RUB")),
            "Магазин 21",
        )
        .category(Some("Супермаркеты".to_owned()))
        .build();
        let foreign = Transaction::builder(
            Source::new("demo").expect("a labelled source"),
            datetime!(2026-03-05 10:15:00),
            Money::from_minor_units(-2000, currency("EUR")),
            "MARKETPAY",
        )
        .original_amount(Some(Money::from_minor_units(-60_000_000, currency("VND"))))
        .build();

        let single = transaction_table(std::slice::from_ref(&plain));
        assert!(!single.contains("ORIGINAL"));
        assert!(single.contains("-600.00 RUB"));
        assert!(single.contains("Супермаркеты"));

        let mixed = transaction_table(&[plain, foreign]);
        assert!(mixed.contains("ORIGINAL"));
        assert!(mixed.contains("-600000.00 VND"));
    }

    #[test]
    fn a_summary_ends_with_its_totals() {
        let row = SummaryRow {
            group: "Супермаркеты".to_owned(),
            currency: currency("RUB"),
            income_minor: 0,
            expense_minor: 60_000,
            count: 1,
        };
        let report = SummaryReport {
            group_by: SummaryDimension::Category,
            rows: vec![row.clone()],
            totals: vec![SummaryRow {
                group: "total".to_owned(),
                ..row
            }],
        };

        let rendered = summary_table(&report);
        let lines: Vec<&str> = rendered.lines().collect();

        assert!(lines[0].starts_with("CATEGORY"));
        assert!(lines[2].starts_with("-----"));
        assert!(lines[3].starts_with("total"));
        assert!(lines[3].contains("-600.00"));
    }

    #[test]
    fn a_budget_line_shows_how_far_past_the_plan_it_went() {
        let rub = currency("RUB");
        let month = BudgetMonth {
            month: Month::parse("2026-03").expect("a month"),
            currency: rub,
            lines: vec![BudgetLine {
                group: "Еда вне дома".to_owned(),
                planned: Some(Money::from_minor_units(1_000_000, rub)),
                planned_converted: Some(Money::from_minor_units(1_000_000, rub)),
                spent: Money::from_minor_units(1_410_000, rub),
                missing: Vec::new(),
            }],
            planned: Money::from_minor_units(1_000_000, rub),
            spent: Money::from_minor_units(1_410_000, rub),
            income: Money::from_minor_units(9_000_000, rub),
            ungrouped: Money::from_minor_units(300_000, rub),
            on: None,
            converted: false,
        };

        let rendered = budget_table(&month);
        let lines: Vec<&str> = rendered.lines().collect();

        assert!(lines[0].starts_with("GROUP"));
        assert!(
            lines[1].contains("Еда вне дома"),
            "a group name of several words stays one cell"
        );
        let figures: Vec<&str> = lines[1].split_whitespace().collect();
        assert_eq!(
            &figures[figures.len() - 3..],
            &["10000.00", "14100.00", "4100.00"][..],
            "planned, spent, and past the plan by that much"
        );
        assert!(
            !rendered.contains("AS TYPED"),
            "the plan was typed in the main currency"
        );
        assert!(!rendered.contains("MISSING"));

        print_budget(&month, Some(Money::from_minor_units(8_000_000, rub)));
    }

    #[test]
    fn a_plan_typed_in_another_currency_keeps_its_figure_and_gaps_are_named() {
        let eur = currency("EUR");
        let rub = currency("RUB");
        let month = BudgetMonth {
            month: Month::parse("2026-03").expect("a month"),
            currency: eur,
            lines: vec![
                BudgetLine {
                    group: "Еда вне дома".to_owned(),
                    planned: Some(Money::from_minor_units(1_000_000, rub)),
                    planned_converted: Some(Money::from_minor_units(10_000, eur)),
                    spent: Money::from_minor_units(9_000, eur),
                    missing: Vec::new(),
                },
                BudgetLine {
                    group: "Дорога".to_owned(),
                    planned: Some(Money::from_minor_units(2_000_000, rub)),
                    planned_converted: None,
                    spent: Money::from_minor_units(0, eur),
                    missing: vec![currency("VND")],
                },
            ],
            planned: Money::from_minor_units(10_000, eur),
            spent: Money::from_minor_units(9_000, eur),
            income: Money::from_minor_units(0, eur),
            ungrouped: Money::from_minor_units(0, eur),
            on: Some(datetime!(2026-03-31 0:00:00).date()),
            converted: true,
        };

        let rendered = budget_table(&month);
        assert!(rendered.contains("AS TYPED"));
        assert!(rendered.contains("MISSING"));

        let food = rendered
            .lines()
            .find(|line| line.starts_with("Еда"))
            .expect("the planned line");
        assert!(food.contains("-10.00"), "a tenth of the plan left");
        assert!(food.contains("10000.00 RUB"), "the figure as it was typed");

        let road = rendered
            .lines()
            .find(|line| line.starts_with("Дорога"))
            .expect("the line no rate covers");
        assert_eq!(
            road.split_whitespace().collect::<Vec<_>>(),
            ["Дорога", "-", "0.00", "-", "20000.00", "RUB", "VND"],
            "no comparable plan, and the dong is named as missing"
        );
    }

    #[test]
    fn a_month_nobody_planned_leaves_a_gap_in_the_profit_series() {
        let rub = currency("RUB");
        let zero = Money::from_minor_units(0, rub);
        let report = ProfitReport {
            currency: rub,
            points: vec![
                ProfitPoint {
                    month: Month::parse("2026-03").expect("a month"),
                    planned_income: Money::from_minor_units(12_000_000, rub),
                    planned_spend: Money::from_minor_units(6_000_000, rub),
                    planned_profit: Money::from_minor_units(4_000_000, rub),
                    planned: true,
                    actual_income: Money::from_minor_units(9_000_000, rub),
                    actual_spend: Money::from_minor_units(6_500_000, rub),
                    actual_profit: Money::from_minor_units(2_500_000, rub),
                },
                ProfitPoint {
                    month: Month::parse("2026-04").expect("a month"),
                    planned_income: zero,
                    planned_spend: zero,
                    planned_profit: zero,
                    planned: false,
                    actual_income: zero,
                    actual_spend: Money::from_minor_units(1_000, rub),
                    actual_profit: Money::from_minor_units(-1_000, rub),
                },
            ],
            planned_income: Money::from_minor_units(12_000_000, rub),
            planned_spend: Money::from_minor_units(6_000_000, rub),
            planned_profit: Money::from_minor_units(4_000_000, rub),
            actual_income: Money::from_minor_units(9_000_000, rub),
            actual_spend: Money::from_minor_units(6_501_000, rub),
            actual_profit: Money::from_minor_units(2_499_000, rub),
            converted: false,
        };

        let rendered = profit_table(&report);
        let april = rendered
            .lines()
            .find(|line| line.starts_with("2026-04"))
            .expect("the unplanned month");

        assert_eq!(
            april.split_whitespace().collect::<Vec<_>>(),
            ["2026-04", "-", "-10.00"],
            "a gap, not a prediction of breaking even"
        );

        print_profit(&report);
    }

    #[test]
    fn a_categorisation_that_did_nothing_prints_nothing() {
        print_categories(&CategoryOutcome::default());
        print_categories(&CategoryOutcome {
            unresolved: vec!["MARKETPAY*FRESH".to_owned()],
            ..CategoryOutcome::default()
        });
    }

    #[test]
    fn summary_headers_name_the_dimension() {
        assert_eq!(SummaryDimension::Month.as_str().to_uppercase(), "MONTH");
    }
}
