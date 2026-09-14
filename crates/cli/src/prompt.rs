//! Terminal implementation of the [`CategoryPrompt`] port.

use std::io::{BufRead, IsTerminal, Write};

use bms_app::{
    CategoryAnswer, CategoryPrompt, CategoryRequest, LabelDecision, LabelReview, PromptError,
    RequestContext,
};
use bms_domain::{Money, Transaction};

/// Answer that leaves one description for later.
const SKIP: &str = "-";

/// Answers that stop the questions altogether.
const STOP: [&str; 3] = ["q", "quit", "!"];

/// Answers that approve a label as it stands.
const KEEP: [&str; 2] = ["k", "keep"];

/// Answers that ask about a label's descriptions one by one.
const SPLIT: [&str; 2] = ["s", "split"];

/// Asks on standard error, reads from standard input.
///
/// Questions go to standard error so a `bms import` whose output is piped
/// still shows them, and so they never mix into data on standard output.
#[derive(Debug, Clone, Copy, Default)]
pub struct TerminalCategoryPrompt;

impl TerminalCategoryPrompt {
    /// A ready to use prompt.
    #[must_use]
    pub const fn new() -> Self {
        Self
    }
}

impl CategoryPrompt for TerminalCategoryPrompt {
    /// Whether there is a terminal on the other end of standard input.
    fn is_available(&self) -> bool {
        std::io::stdin().is_terminal()
    }

    fn ask(&self, request: &CategoryRequest<'_>) -> Result<CategoryAnswer, PromptError> {
        match put(|out| write_question(out, request))? {
            // End of input: stop asking rather than spin on an empty reader.
            None => Ok(CategoryAnswer::StopAsking),
            Some(answer) => Ok(interpret(answer.trim(), request)),
        }
    }

    fn review(&self, review: &LabelReview<'_>) -> Result<LabelDecision, PromptError> {
        match put(|out| write_review(out, review))? {
            None => Ok(LabelDecision::StopAsking),
            Some(answer) => Ok(decide(answer.trim(), review)),
        }
    }
}

/// Write a question to standard error and read the answer from standard input.
///
/// Returns `None` at end of input.
///
/// # Errors
///
/// Returns [`PromptError`] if the terminal cannot be reached.
fn put(
    question: impl FnOnce(&mut dyn Write) -> std::io::Result<()>,
) -> Result<Option<String>, PromptError> {
    let mut error = std::io::stderr().lock();
    question(&mut error).map_err(unavailable)?;
    error.flush().map_err(unavailable)?;

    let mut answer = String::new();
    let read = std::io::stdin()
        .lock()
        .read_line(&mut answer)
        .map_err(unavailable)?;
    Ok((read > 0).then_some(answer))
}

/// Print the question: the transaction, the bank's wording, and the choices.
///
/// # Errors
///
/// Returns any error from writing to `out`.
fn write_question(out: &mut dyn Write, request: &CategoryRequest<'_>) -> std::io::Result<()> {
    writeln!(out)?;
    writeln!(out, "uncategorised: {}", request.description)?;
    writeln!(out, "  {}", context(&request.context))?;
    if let Some(suggestion) = request.suggestion {
        writeln!(out, "  the bank calls it: {suggestion}")?;
    }
    for (index, known) in request.known.iter().enumerate() {
        writeln!(out, "  {:>2}  {known}", index + 1)?;
    }

    let default = match request.suggestion {
        Some(suggestion) => format!("Enter for \"{suggestion}\""),
        None => format!("Enter or \"{SKIP}\" to skip"),
    };
    write!(
        out,
        "category [{} left] (number, new name, {default}, \"{}\" to stop): ",
        request.remaining, STOP[0]
    )
}

/// One line of context about what is being categorised.
fn context(context: &RequestContext<'_>) -> String {
    match context {
        RequestContext::Sample(transaction) => sample(transaction),
        RequestContext::Usage {
            transactions,
            totals,
        } => {
            let amounts: Vec<String> = totals.iter().map(Money::to_string).collect();
            let mut line = format!("{transactions} transaction(s)");
            if !amounts.is_empty() {
                line.push_str(&format!(", {}", amounts.join(", ")));
            }
            line
        }
    }
}

/// One line describing a single transaction.
fn sample(transaction: &Transaction) -> String {
    let mut line = format!(
        "{}  {}",
        bms_domain::datetime::format(transaction.occurred_at()),
        transaction.amount()
    );
    if let Some(original) = transaction.original_amount() {
        line.push_str(&format!(" ({original})"));
    }
    if let Some(city) = transaction.city() {
        line.push_str(&format!("  {city}"));
    }
    if let Some(mcc) = transaction.mcc() {
        line.push_str(&format!("  mcc {mcc}"));
    }
    line
}

/// Turn a typed line into an answer.
///
/// A number picks from the offered list, an empty line takes the bank's
/// wording when there is one, and anything else is a new category name. A
/// category that is literally a number can only be entered by picking it from
/// the list.
fn interpret(answer: &str, request: &CategoryRequest<'_>) -> CategoryAnswer {
    if answer.is_empty() {
        return match request.suggestion {
            Some(suggestion) => CategoryAnswer::Category(suggestion.to_owned()),
            None => CategoryAnswer::Skip,
        };
    }
    if answer == SKIP {
        return CategoryAnswer::Skip;
    }
    if STOP.iter().any(|stop| answer.eq_ignore_ascii_case(stop)) {
        return CategoryAnswer::StopAsking;
    }
    if let Ok(choice) = answer.parse::<usize>()
        && let Some(known) = choice
            .checked_sub(1)
            .and_then(|index| request.known.get(index))
    {
        return CategoryAnswer::Category((*known).to_owned());
    }
    CategoryAnswer::Category(answer.to_owned())
}

/// Print the question about one unreviewed label: how it is used, how it is
/// spelled, and what it could be merged into.
///
/// # Errors
///
/// Returns any error from writing to `out`.
fn write_review(out: &mut dyn Write, review: &LabelReview<'_>) -> std::io::Result<()> {
    let empty = String::new();
    let (label, variants) = review.spellings.split_first().unwrap_or((&empty, &[]));
    writeln!(out)?;
    write!(
        out,
        "label: {label}  ({} transaction(s)",
        review.transactions
    )?;
    if variants.is_empty() {
        writeln!(out, ")")?;
    } else {
        writeln!(out, ", also spelled: {})", variants.join(", "))?;
    }
    for (index, known) in review.known.iter().enumerate() {
        writeln!(out, "  {:>2}  {known}", index + 1)?;
    }
    write!(
        out,
        "label [{} left] (Enter to keep, number, new name, \"{}\" to split by description, \
         \"{SKIP}\" skip, \"{}\" to stop): ",
        review.remaining, SPLIT[0], STOP[0]
    )
}

/// Turn a typed line into a decision about a label.
///
/// An empty line keeps the label, since most bank labels are usable as they
/// stand; a number merges it into that category, and anything else renames it.
fn decide(answer: &str, review: &LabelReview<'_>) -> LabelDecision {
    if answer.is_empty() || KEEP.iter().any(|keep| answer.eq_ignore_ascii_case(keep)) {
        return LabelDecision::Keep;
    }
    if answer == SKIP {
        return LabelDecision::Skip;
    }
    if STOP.iter().any(|stop| answer.eq_ignore_ascii_case(stop)) {
        return LabelDecision::StopAsking;
    }
    if SPLIT.iter().any(|split| answer.eq_ignore_ascii_case(split)) {
        return LabelDecision::Split;
    }
    if let Ok(choice) = answer.parse::<usize>()
        && let Some(known) = choice
            .checked_sub(1)
            .and_then(|index| review.known.get(index))
    {
        return LabelDecision::Rename((*known).to_owned());
    }
    LabelDecision::Rename(answer.to_owned())
}

/// Wrap a failure to reach the terminal.
fn unavailable(error: std::io::Error) -> PromptError {
    PromptError::Unavailable(error.to_string())
}

#[cfg(test)]
mod tests {
    use bms_domain::{Currency, Money, Source};
    use time::macros::datetime;

    use super::*;

    fn currency(code: &str) -> Currency {
        Currency::new(code).expect("fixture currency is valid")
    }

    fn transaction() -> Transaction {
        Transaction::builder(
            Source::CardBank,
            datetime!(2026-07-19 10:15:00),
            Money::from_minor_units(-2000, currency("EUR")),
            "MARKETPAY*FRESH",
        )
        .original_amount(Some(Money::from_minor_units(-60_000_000, currency("VND"))))
        .city(Some("SOME CITY".to_owned()))
        .mcc(Some(bms_domain::Mcc::parse("9399").expect("valid code")))
        .build()
    }

    fn request<'a>(
        context: RequestContext<'a>,
        known: &'a [&'a str],
        suggestion: Option<&'a str>,
    ) -> CategoryRequest<'a> {
        CategoryRequest {
            description: "MARKETPAY*FRESH",
            suggestion,
            known,
            context,
            remaining: 2,
        }
    }

    fn review<'a>(spellings: &'a [String], known: &'a [&'a str]) -> LabelReview<'a> {
        LabelReview {
            spellings,
            transactions: 12,
            known,
            remaining: 3,
        }
    }

    #[test]
    fn a_number_picks_from_the_list() {
        let sample = transaction();
        let known = ["Кафе", "Путешествия"];
        let request = request(RequestContext::Sample(&sample), &known, None);

        assert_eq!(
            interpret("2", &request),
            CategoryAnswer::Category("Путешествия".to_owned())
        );
        // Out of range is a new name, not a silent mistake.
        assert_eq!(
            interpret("9", &request),
            CategoryAnswer::Category("9".to_owned())
        );
        assert_eq!(
            interpret("0", &request),
            CategoryAnswer::Category("0".to_owned())
        );
    }

    #[test]
    fn free_text_becomes_a_new_category() {
        let sample = transaction();
        let request = request(RequestContext::Sample(&sample), &[], None);
        assert_eq!(
            interpret("Подписки", &request),
            CategoryAnswer::Category("Подписки".to_owned())
        );
    }

    #[test]
    fn an_empty_line_takes_the_banks_wording_when_there_is_one() {
        let sample = transaction();
        let suggested = request(
            RequestContext::Sample(&sample),
            &[],
            Some("Безналичная оплата"),
        );
        assert_eq!(
            interpret("", &suggested),
            CategoryAnswer::Category("Безналичная оплата".to_owned())
        );
        assert_eq!(
            interpret("", &request(RequestContext::Sample(&sample), &[], None)),
            CategoryAnswer::Skip
        );
    }

    #[test]
    fn skipping_and_stopping_are_recognised() {
        let sample = transaction();
        let request = request(
            RequestContext::Sample(&sample),
            &[],
            Some("Безналичная оплата"),
        );
        assert_eq!(interpret("-", &request), CategoryAnswer::Skip);
        assert_eq!(interpret("q", &request), CategoryAnswer::StopAsking);
        assert_eq!(interpret("QUIT", &request), CategoryAnswer::StopAsking);
        assert_eq!(interpret("!", &request), CategoryAnswer::StopAsking);
    }

    #[test]
    fn the_question_shows_the_transaction_and_the_choices() {
        let sample = transaction();
        let known = ["Кафе", "Путешествия"];
        let mut written = Vec::new();

        write_question(
            &mut written,
            &request(
                RequestContext::Sample(&sample),
                &known,
                Some("Безналичная оплата"),
            ),
        )
        .expect("writing to a vector cannot fail");
        let question = String::from_utf8(written).expect("the question is utf-8");

        assert!(question.contains("uncategorised: MARKETPAY*FRESH"));
        assert!(question.contains("2026-07-19 00:18:36  -20.00 EUR (-600000.00 VND)"));
        assert!(question.contains("SOME CITY  mcc 9399"));
        assert!(question.contains("the bank calls it: Безналичная оплата"));
        assert!(question.contains("   1  Кафе"));
        assert!(question.contains("   2  Путешествия"));
        assert!(question.contains("[2 left]"));
    }

    #[test]
    fn a_review_question_shows_usage_instead_of_one_transaction() {
        let totals = [
            Money::from_minor_units(-270_000, currency("RUB")),
            Money::from_minor_units(-2000, currency("EUR")),
        ];
        let mut written = Vec::new();

        write_question(
            &mut written,
            &request(
                RequestContext::Usage {
                    transactions: 3,
                    totals: &totals,
                },
                &[],
                None,
            ),
        )
        .expect("writing to a vector cannot fail");
        let question = String::from_utf8(written).expect("the question is utf-8");

        assert!(question.contains("3 transaction(s), -2700.00 RUB, -20.00 EUR"));
        assert!(question.contains("Enter or \"-\" to skip"));
    }

    #[test]
    fn a_label_question_shows_every_spelling() {
        let spellings = ["Супермаркеты".to_owned(), "супермаркеты".to_owned()];
        let known = ["Продукты"];
        let mut written = Vec::new();

        write_review(&mut written, &review(&spellings, &known))
            .expect("writing to a vector cannot fail");
        let question = String::from_utf8(written).expect("the question is utf-8");

        assert!(question.contains("label: Супермаркеты  (12 transaction(s)"));
        assert!(question.contains("also spelled: супермаркеты)"));
        assert!(question.contains("   1  Продукты"));
        assert!(question.contains("[3 left]"));
        assert!(question.contains("Enter to keep"));
    }

    #[test]
    fn a_label_decision_defaults_to_keeping_it() {
        let spellings = ["Супермаркеты".to_owned()];
        let known = ["Продукты", "Кафе"];
        let review = review(&spellings, &known);

        assert_eq!(decide("", &review), LabelDecision::Keep);
        assert_eq!(decide("k", &review), LabelDecision::Keep);
        assert_eq!(decide("KEEP", &review), LabelDecision::Keep);
        assert_eq!(
            decide("1", &review),
            LabelDecision::Rename("Продукты".to_owned())
        );
        assert_eq!(
            decide("Еда", &review),
            LabelDecision::Rename("Еда".to_owned())
        );
        assert_eq!(decide("s", &review), LabelDecision::Split);
        assert_eq!(decide("split", &review), LabelDecision::Split);
        assert_eq!(decide("-", &review), LabelDecision::Skip);
        assert_eq!(decide("q", &review), LabelDecision::StopAsking);
        // A number nobody offered is a name, like any other text.
        assert_eq!(decide("9", &review), LabelDecision::Rename("9".to_owned()));
    }
}
