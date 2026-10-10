//! Terminal rendering of query results and import reports.
//!
//! Data goes to standard output as plain aligned text so it can be piped;
//! diagnostics go to standard error through `tracing`.

use bms_app::{
    CategoryOutcome, ImportReport, LabelGroup, Removal, Renaming, ReviewOutcome, RuleChange,
    SummaryReport, SummaryRow, VocabularyReport,
};
use bms_domain::{CategoryRule, Money, Transaction};

/// Gap between table columns.
const GUTTER: &str = "  ";

/// Shown when a column has no value for a row.
const BLANK: &str = "";

/// A cell holding only this marks a horizontal rule.
const RULE: &str = "-";

/// How a column's cells line up.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Align {
    /// Text columns.
    Left,
    /// Numeric columns.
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

/// Render transactions as an aligned table.
///
/// The original amount only earns a column when at least one row has one, so
/// single-currency histories stay narrow.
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

/// Render a summary as an aligned table, with the totals below a rule.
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
/// is not the case for a BankT import: those exports carry their own
/// categories.
pub fn print_categories(outcome: &CategoryOutcome) {
    let acted = outcome.assigned > 0
        || outcome.unified > 0
        || outcome.updated > 0
        || !outcome.learned.is_empty();
    if acted {
        println!(
            "categories: {} from the map, {} newly mapped, {} spelling(s) unified, \
             {} stored transaction(s) updated",
            outcome.assigned,
            outcome.learned.len(),
            outcome.unified,
            outcome.updated
        );
        for rule in &outcome.learned {
            println!("  mapped \"{}\" -> {}", rule.description(), rule.category());
        }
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
            "{} category label(s) from the bank need review: {}",
            outcome.unreviewed.len(),
            labels.join(", ")
        );
        tracing::warn!("  run: bms categories normalize");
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

/// Report the labels a review walk has not settled yet.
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
        "run `bms categories normalize` to work through {}",
        unreviewed.len()
    );
}

/// Report what a review walk decided.
pub fn print_review(outcome: &ReviewOutcome) {
    for category in &outcome.kept {
        println!("  kept \"{}\"", category.name());
    }
    for alias in &outcome.renamed {
        println!("  \"{}\" -> {}", alias.label(), alias.category());
    }
    for rule in &outcome.rules {
        println!(
            "  \"{}\" -> {} (by description)",
            rule.description(),
            rule.category()
        );
    }
    if outcome.is_empty() {
        println!("nothing to review");
    } else {
        println!(
            "reviewed {} label(s), {} stored transaction(s) updated",
            outcome.kept.len() + outcome.renamed.len(),
            outcome.updated
        );
    }
    if !outcome.skipped.is_empty() {
        tracing::warn!(
            "{} label(s) left for later: {}",
            outcome.skipped.len(),
            outcome.skipped.join(", ")
        );
    }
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

/// One summary row's cells.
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

/// Render a table, sizing every column to its widest cell.
///
/// Widths count characters rather than bytes, so Cyrillic labels line up.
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
        // Trailing padding on the last column would be invisible here but
        // noisy downstream, so each line is trimmed at the end.
        line.join(GUTTER).trim_end().to_owned()
    };

    let mut lines = Vec::with_capacity(rows.len() + 1);
    lines.push(format_row(&mut headers.iter().copied()));
    for row in rows {
        // A row of single dashes is a rule: stretch each cell to its column.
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

/// Pad `cell` to `width` characters on the requested side.
fn pad(cell: &str, width: usize, alignment: Align) -> String {
    let padding = " ".repeat(width.saturating_sub(cell.chars().count()));
    match alignment {
        Align::Left => format!("{cell}{padding}"),
        Align::Right => format!("{padding}{cell}"),
    }
}

#[cfg(test)]
mod tests {
    use bms_app::SummaryDimension;
    use bms_domain::{Currency, Source, Transaction};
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
            Source::sample(),
            datetime!(2026-08-11 18:45:00),
            Money::from_minor_units(-62_492, currency("RUB")),
            "Магазин 21",
        )
        .category(Some("Супермаркеты".to_owned()))
        .build();
        let foreign = Transaction::builder(
            Source::demo(),
            datetime!(2026-07-19 10:15:00),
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
            expense_minor: 62_492,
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
    fn a_categorisation_that_did_nothing_prints_nothing() {
        // Both branches are exercised for their absence of output; the test
        // fails only if either one panics.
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
