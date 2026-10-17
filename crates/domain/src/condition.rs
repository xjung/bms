//! The little language a rule can be written in.
//!
//! A rule is normally one description. Where that is too narrow, it can
//! instead be a *condition*: a sentence about a transaction, which the rule
//! applies to every transaction the sentence is true of.
//!
//! ```text
//! description like "Uber\*.*" and amount in (5000, 10000, 20000)
//! description like "Uber\*.*" and amount > 200000 and currency = VND
//! bank = sample and category = "Переводы" or mcc in (4121, 5814)
//! ```
//!
//! Called a condition rather than a statement, which is what the account owner
//! calls it, because in this program a statement is the thing a bank exports
//! and [`crate`]'s readers are full of the word already.
//!
//! The grammar, in full:
//!
//! ```text
//! condition  := any
//! any        := all ( "or" all )*
//! all        := term ( "and" term )*
//! term       := "(" any ")" | test
//! test       := field operator value
//! operator   := "=" | "!=" | "<" | "<=" | ">" | ">=" | "like"
//!             | "in" | "not" "in"
//! value      := word | '"' text '"' | number | "(" value ( "," value )* ")"
//! ```
//!
//! `and` binds tighter than `or`, as it does in every other language that has
//! both; parentheses override that. Keywords and field names are matched
//! without regard to case.
//!
//! Three decisions worth knowing, because each one could sensibly have gone
//! the other way:
//!
//! * **Text is compared through [`label_key`]**, as every other label in this
//!   program is, so `category = продукты` finds `Продукты`. The one exception
//!   is `like`, whose value is a regular expression and whose case folding is
//!   the regex engine's own. It is still a whole-value comparison, like the
//!   operators beside it: `description like "Uber"` is that description and
//!   no other, and catching a word wherever it sits is `".*Uber.*"`.
//! * **`amount` is a magnitude in the currency the operation was made in** —
//!   `5000` for a row the bank printed as `- 5000.00 VND`, whatever that came
//!   to in the account's euros. Which way the money went is `direction`.
//! * **A field the transaction has not got matches nothing.** A row with no
//!   city satisfies neither `city = Москва` nor `city != Москва`: there is no
//!   city to compare, and inventing an answer would be worse than giving none.

use core::fmt;

use regex::{Regex, RegexBuilder};
use thiserror::Error;

use crate::label_key;
use crate::money::{Currency, parse_minor_units};
use crate::transaction::{Mcc, Transaction, TransactionKind};

/// Why a condition could not be read.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum ConditionError {
    /// The condition is blank.
    #[error("a condition cannot be empty")]
    Empty,
    /// A word was expected and something else arrived.
    #[error("expected {expected} at `{found}`")]
    Expected {
        /// What the parser was looking for.
        expected: &'static str,
        /// What it found instead, or the end of the condition.
        found: String,
    },
    /// The condition names a field this program does not keep.
    #[error("`{0}` is not something a transaction has; try {names}", names = Field::NAMES)]
    UnknownField(String),
    /// The operator does not apply to that field.
    #[error("`{operator}` cannot be used on `{field}`, which holds {holds}")]
    WrongOperator {
        /// The operator as written.
        operator: String,
        /// The field it was applied to.
        field: Field,
        /// What that field holds: text, or a number.
        holds: &'static str,
    },
    /// A number was expected and the value is not one.
    #[error("`{value}` is not a number, and `{field}` holds one")]
    NotANumber {
        /// The field being compared.
        field: Field,
        /// The value as written.
        value: String,
    },
    /// A `like` value is not a regular expression.
    #[error("`{pattern}` is not a pattern: {detail}")]
    InvalidPattern {
        /// The expression as written.
        pattern: String,
        /// What the regular expression engine objected to.
        detail: String,
    },
    /// There is more text after the condition ends.
    #[error("`{0}` is left over at the end")]
    Trailing(String),
}

/// Something a transaction holds that a condition can name.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Field {
    /// The merchant or counterparty.
    Description,
    /// The magnitude of the amount, in the operation's own currency.
    Amount,
    /// The currency the operation was made in.
    Currency,
    /// The bank the row came from.
    Bank,
    /// The label the bank put on the row, where it puts one.
    Category,
    /// The bank's own word for the kind of operation.
    Type,
    /// Where the operation happened.
    City,
    /// The merchant category code.
    Mcc,
    /// `income` or `expense`.
    Direction,
}

impl Field {
    /// Every field, as a sentence for an error message.
    const NAMES: &'static str =
        "description, amount, currency, bank, category, type, city, mcc, direction";

    /// The field a name stands for.
    fn parse(name: &str) -> Option<Self> {
        Some(match label_key(name).as_str() {
            "description" => Self::Description,
            "amount" => Self::Amount,
            "currency" => Self::Currency,
            "bank" => Self::Bank,
            "category" => Self::Category,
            "type" => Self::Type,
            "city" => Self::City,
            "mcc" => Self::Mcc,
            "direction" => Self::Direction,
            _ => return None,
        })
    }

    /// The name this field is written under.
    const fn as_str(self) -> &'static str {
        match self {
            Self::Description => "description",
            Self::Amount => "amount",
            Self::Currency => "currency",
            Self::Bank => "bank",
            Self::Category => "category",
            Self::Type => "type",
            Self::City => "city",
            Self::Mcc => "mcc",
            Self::Direction => "direction",
        }
    }

    /// Whether the field holds a number rather than text.
    const fn is_number(self) -> bool {
        matches!(self, Self::Amount | Self::Mcc)
    }
}

impl fmt::Display for Field {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// How two numbers are compared.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Compare {
    Equal,
    NotEqual,
    Less,
    AtMost,
    Greater,
    AtLeast,
}

impl Compare {
    /// Whether `left` stands in this relation to `right`.
    const fn holds(self, left: i64, right: i64) -> bool {
        match self {
            Self::Equal => left == right,
            Self::NotEqual => left != right,
            Self::Less => left < right,
            Self::AtMost => left <= right,
            Self::Greater => left > right,
            Self::AtLeast => left >= right,
        }
    }
}

/// One comparison, with everything it needs already resolved.
///
/// The field's kind decides which of these a test can be, so a condition that
/// parses is a condition that can be evaluated — there is no way to reach
/// `description > 5` at matching time.
#[derive(Debug, Clone)]
enum Test {
    /// Text equal to one of these, or to none of them.
    TextIs {
        field: Field,
        /// Folded by [`label_key`], as the transaction's own text will be.
        values: Vec<String>,
        negated: bool,
    },
    /// Text a regular expression covers.
    TextLike { field: Field, pattern: Pattern },
    /// A number standing in some relation to another.
    NumberIs {
        field: Field,
        compare: Compare,
        value: i64,
    },
    /// A number among these, or among none of them.
    NumberIn {
        field: Field,
        values: Vec<i64>,
        negated: bool,
    },
}

/// How much one test narrows what a condition can be true of.
///
/// These are the weights behind [`Condition::strength`], and the order they
/// stand in is the whole of the idea: naming a value is stricter than naming a
/// few, which is stricter than naming a shape, which is stricter than naming a
/// bound. Ruling one value out narrows almost nothing, and scores nothing.
mod strength {
    /// `=`: one value, and no other will do.
    pub(super) const EXACT: u32 = 4;
    /// `in`: one of a few named values.
    pub(super) const AMONG: u32 = 3;
    /// `like`: a shape, which any number of values may have.
    pub(super) const SHAPE: u32 = 2;
    /// `<`, `<=`, `>`, `>=`: an open-ended range.
    pub(super) const BOUND: u32 = 1;
    /// `!=`, `not in`: everything but a few values.
    pub(super) const EXCEPT: u32 = 0;
}

impl Test {
    /// How much this test narrows what the condition covers.
    fn strength(&self) -> u32 {
        match self {
            Self::TextIs {
                values, negated, ..
            } => {
                if *negated {
                    strength::EXCEPT
                } else if values.len() == 1 {
                    strength::EXACT
                } else {
                    strength::AMONG
                }
            }
            Self::TextLike { .. } => strength::SHAPE,
            Self::NumberIs { compare, .. } => match compare {
                Compare::Equal => strength::EXACT,
                Compare::NotEqual => strength::EXCEPT,
                Compare::Less | Compare::AtMost | Compare::Greater | Compare::AtLeast => {
                    strength::BOUND
                }
            },
            Self::NumberIn {
                values, negated, ..
            } => {
                if *negated {
                    strength::EXCEPT
                } else if values.len() == 1 {
                    strength::EXACT
                } else {
                    strength::AMONG
                }
            }
        }
    }

    /// Whether the test holds of `facts`.
    fn holds(&self, facts: &Facts<'_>) -> bool {
        match self {
            Self::TextIs {
                field,
                values,
                negated,
            } => facts.text(*field).is_some_and(|text| {
                let key = label_key(text);
                values.contains(&key) != *negated
            }),
            Self::TextLike { field, pattern } => facts
                .text(*field)
                .is_some_and(|text| pattern.is_match(text)),
            Self::NumberIs {
                field,
                compare,
                value,
            } => facts
                .number(*field)
                .is_some_and(|number| compare.holds(number, *value)),
            Self::NumberIn {
                field,
                values,
                negated,
            } => facts
                .number(*field)
                .is_some_and(|number| values.contains(&number) != *negated),
        }
    }
}

/// A condition, parsed and ready to be asked of a transaction.
#[derive(Debug, Clone)]
pub struct Condition(Expression);

/// The tree a condition parses into.
#[derive(Debug, Clone)]
enum Expression {
    /// True when any branch is.
    Any(Vec<Expression>),
    /// True when every branch is.
    All(Vec<Expression>),
    /// A single comparison.
    One(Test),
}

impl Expression {
    /// Whether the expression holds of `facts`.
    fn holds(&self, facts: &Facts<'_>) -> bool {
        match self {
            Self::Any(branches) => branches.iter().any(|branch| branch.holds(facts)),
            Self::All(branches) => branches.iter().all(|branch| branch.holds(facts)),
            Self::One(test) => test.holds(facts),
        }
    }

    /// How strict the expression is.
    ///
    /// `and` adds its branches up, because every one of them has to hold and
    /// each therefore narrows the result further. `or` takes the *least* of
    /// its branches, because a transaction only has to satisfy one of them: a
    /// sentence with an alternative is exactly as loose as its loosest way of
    /// being true. That is also what makes `and` beat `or` without a rule
    /// saying so.
    fn strength(&self) -> u32 {
        match self {
            // An empty `or` cannot be parsed, so the fallback is unreachable;
            // `unwrap_or_default` is how a total function says so without an
            // `expect` that could never fire.
            Self::Any(branches) => branches
                .iter()
                .map(Self::strength)
                .min()
                .unwrap_or_default(),
            Self::All(branches) => branches.iter().map(Self::strength).sum(),
            Self::One(test) => test.strength(),
        }
    }
}

impl Condition {
    /// Read a condition.
    ///
    /// # Errors
    ///
    /// Returns [`ConditionError`] naming the first thing that did not make
    /// sense, so a person can see which word to fix.
    ///
    /// # Examples
    ///
    /// ```
    /// use bms_domain::Condition;
    /// let condition = Condition::parse(r#"description like "Uber\*" and amount > 100"#)?;
    /// # Ok::<(), bms_domain::ConditionError>(())
    /// ```
    pub fn parse(text: &str) -> Result<Self, ConditionError> {
        let tokens = tokenise(text)?;
        if tokens.is_empty() {
            return Err(ConditionError::Empty);
        }
        let mut parser = Parser { tokens, at: 0 };
        let expression = parser.any()?;
        match parser.peek() {
            Some(token) => Err(ConditionError::Trailing(token.to_string())),
            None => Ok(Self(expression)),
        }
    }

    /// Whether the condition is true of `facts`.
    #[must_use]
    pub fn matches(&self, facts: &Facts<'_>) -> bool {
        self.0.holds(facts)
    }

    /// How strict the condition is: the higher, the fewer transactions it can
    /// be true of, and the more other conditions it beats.
    ///
    /// Two conditions covering the same transaction have to be told apart, and
    /// this is how. Each test scores by how much it narrows things — naming a
    /// value beats naming a few, which beats naming a shape, which beats
    /// naming a bound — `and` adds its tests up and `or` takes its loosest
    /// branch. So a sentence with more tests usually wins, and between two
    /// with the same number the one that pins a value down wins.
    ///
    /// The number itself means nothing outside a comparison; only the order it
    /// puts conditions in is part of the contract.
    ///
    /// # Examples
    ///
    /// ```
    /// use bms_domain::Condition;
    /// let fare = Condition::parse(r#"description like "Uber\*" and amount > 200000"#)?;
    /// let tip = Condition::parse(r#"description like "Uber\*" and amount in (5000, 10000)"#)?;
    /// let any = Condition::parse(r#"description like "Uber\*""#)?;
    ///
    /// // Naming the amounts beats bounding them, and both beat the bare name.
    /// assert!(tip.strength() > fare.strength());
    /// assert!(fare.strength() > any.strength());
    /// # Ok::<(), bms_domain::ConditionError>(())
    /// ```
    #[must_use]
    pub fn strength(&self) -> u32 {
        self.0.strength()
    }
}

/// What a condition is asked about.
///
/// Borrowed rather than owned, and separate from [`Transaction`], because the
/// same question is asked in two places: of a transaction being imported, and
/// of a row already in the database, where there are columns rather than a
/// transaction. One evaluator, two callers.
#[derive(Debug, Clone, Copy)]
pub struct Facts<'a> {
    /// The merchant or counterparty.
    pub description: &'a str,
    /// Magnitude of the amount in minor units of [`Self::currency`].
    pub amount_minor: i64,
    /// The currency the operation was made in.
    ///
    /// Held as a [`Currency`] rather than as text because [`crate::Money`]
    /// hands its currency over by value: there is no `&str` inside a
    /// transaction to borrow, and a `String` here would be an allocation per
    /// row.
    pub currency: Currency,
    /// The bank the row came from.
    pub bank: &'a str,
    /// The label the bank put on the row.
    pub category: Option<&'a str>,
    /// The bank's own word for the kind of operation.
    pub operation_type: Option<&'a str>,
    /// Where the operation happened.
    pub city: Option<&'a str>,
    /// The merchant category code.
    pub mcc: Option<u16>,
    /// Whether the money arrived rather than left.
    pub income: bool,
}

impl<'a> Facts<'a> {
    /// What a condition may ask about `transaction`.
    ///
    /// The amount is the one the merchant charged, in the currency they
    /// charged it in — the account's conversion of it is not what a person
    /// writing `amount in (5000, 10000)` has in mind.
    #[must_use]
    pub fn of(transaction: &'a Transaction) -> Self {
        let charged = transaction
            .original_amount()
            .unwrap_or_else(|| transaction.amount());
        Self {
            description: transaction.description(),
            amount_minor: charged.minor_units().saturating_abs(),
            currency: charged.currency(),
            bank: transaction.source().as_str(),
            category: transaction.category(),
            operation_type: transaction.operation_type(),
            city: transaction.city(),
            mcc: transaction.mcc().map(Mcc::get),
            income: matches!(transaction.kind(), TransactionKind::Income),
        }
    }

    /// The text of a field, where it holds text and the row has one.
    fn text(&self, field: Field) -> Option<&str> {
        match field {
            Field::Description => Some(self.description),
            Field::Currency => Some(self.currency.as_str()),
            Field::Bank => Some(self.bank),
            Field::Category => self.category,
            Field::Type => self.operation_type,
            Field::City => self.city,
            Field::Direction => Some(if self.income { "income" } else { "expense" }),
            Field::Amount | Field::Mcc => None,
        }
    }

    /// The number of a field, where it holds one and the row has it.
    fn number(&self, field: Field) -> Option<i64> {
        match field {
            Field::Amount => Some(self.amount_minor),
            Field::Mcc => self.mcc.map(i64::from),
            _ => None,
        }
    }
}

/// A compiled `like` expression.
///
/// Case insensitive, and **anchored**: the pattern has to describe the whole
/// value, not merely occur somewhere inside it. `city like "Hanoi"` is the
/// city of Hanoi and nothing else; to catch a word wherever it appears, say
/// so — `description like ".*Hanoi.*"`.
///
/// Anchored because `like` sits beside `=` and `in`, which both compare a
/// whole value, and an operator that quietly meant something else would be a
/// trap. It also makes the pattern readable left to right: `т*М` is a run of
/// `т` and then `М`, which is what it looks like, rather than that sequence
/// hidden anywhere in a longer description.
#[derive(Debug, Clone)]
struct Pattern(Regex);

impl Pattern {
    /// Compile `expression`, anchored to both ends.
    ///
    /// The group around it is not decoration: `^a|b$` would read as "starts
    /// with `a`, or ends with `b`", so an alternation has to be enclosed
    /// before the anchors go on. `dot_matches_new_line` so that `.` is any
    /// character at all, which is what `.` is documented as and what an
    /// anchored `.*` has to be to mean "anything".
    fn new(expression: &str) -> Result<Self, ConditionError> {
        RegexBuilder::new(&format!("^(?:{expression})$"))
            .case_insensitive(true)
            .dot_matches_new_line(true)
            .build()
            .map(Self)
            // The expression as it was written, not as it was wrapped: a
            // person who typed `(` wants to read about `(`.
            .map_err(|error| ConditionError::InvalidPattern {
                pattern: expression.to_owned(),
                detail: error.to_string(),
            })
    }

    /// Whether the pattern describes the whole of `text`.
    fn is_match(&self, text: &str) -> bool {
        self.0.is_match(text)
    }
}

/// One piece of a condition.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Token {
    /// A bare word: a field, a keyword, or a value written without quotes.
    Word(String),
    /// A quoted value, with its quotes removed.
    Text(String),
    /// Anything that is not a word: an operator, a bracket, a comma.
    Symbol(String),
}

impl fmt::Display for Token {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Word(text) | Self::Symbol(text) => f.write_str(text),
            Self::Text(text) => write!(f, "\"{text}\""),
        }
    }
}

/// Split a condition into tokens.
///
/// # Errors
///
/// Returns [`ConditionError::Expected`] for a quoted value nobody closed.
fn tokenise(text: &str) -> Result<Vec<Token>, ConditionError> {
    let mut tokens = Vec::new();
    let mut characters = text.chars().peekable();
    while let Some(character) = characters.next() {
        match character {
            _ if character.is_whitespace() => {}
            '"' | '\'' => {
                let quote = character;
                let mut value = String::new();
                loop {
                    match characters.next() {
                        // A backslash keeps the next character as it stands,
                        // so a pattern may hold a quote of its own.
                        Some('\\') => match characters.next() {
                            // Anything but the quote keeps its backslash:
                            // `\*` and `\d` belong to the pattern, not here.
                            Some(escaped) if escaped == quote => value.push(escaped),
                            Some(escaped) => {
                                value.push('\\');
                                value.push(escaped);
                            }
                            None => break,
                        },
                        Some(end) if end == quote => break,
                        Some(other) => value.push(other),
                        None => {
                            return Err(ConditionError::Expected {
                                expected: "a closing quote",
                                found: value,
                            });
                        }
                    }
                }
                tokens.push(Token::Text(value));
            }
            '(' | ')' | ',' => tokens.push(Token::Symbol(character.to_string())),
            '=' | '<' | '>' | '!' => {
                let mut symbol = character.to_string();
                if characters.peek() == Some(&'=') {
                    symbol.push(characters.next().unwrap_or('='));
                }
                tokens.push(Token::Symbol(symbol));
            }
            _ => {
                let mut word = character.to_string();
                while let Some(next) = characters.peek() {
                    if next.is_whitespace() || "(),=<>!\"'".contains(*next) {
                        break;
                    }
                    word.push(*next);
                    characters.next();
                }
                tokens.push(Token::Word(word));
            }
        }
    }
    Ok(tokens)
}

/// Recursive descent over the tokens.
struct Parser {
    tokens: Vec<Token>,
    at: usize,
}

impl Parser {
    /// The token under the cursor.
    fn peek(&self) -> Option<&Token> {
        self.tokens.get(self.at)
    }

    /// Take the token under the cursor.
    fn next(&mut self) -> Option<Token> {
        let token = self.tokens.get(self.at).cloned();
        self.at += usize::from(token.is_some());
        token
    }

    /// Whether the cursor is on this keyword, and step over it if so.
    fn keyword(&mut self, word: &str) -> bool {
        let found = matches!(self.peek(), Some(Token::Word(found))
            if found.eq_ignore_ascii_case(word));
        self.at += usize::from(found);
        found
    }

    /// Whether the cursor is on this symbol, and step over it if so.
    fn symbol(&mut self, symbol: &str) -> bool {
        let found = matches!(self.peek(), Some(Token::Symbol(found)) if found == symbol);
        self.at += usize::from(found);
        found
    }

    /// What the cursor is on, for an error message.
    fn here(&self) -> String {
        self.peek()
            .map_or_else(|| "the end".to_owned(), ToString::to_string)
    }

    /// `all ( "or" all )*`
    fn any(&mut self) -> Result<Expression, ConditionError> {
        let mut branches = vec![self.all()?];
        while self.keyword("or") {
            branches.push(self.all()?);
        }
        Ok(if branches.len() == 1 {
            branches.remove(0)
        } else {
            Expression::Any(branches)
        })
    }

    /// `term ( "and" term )*`
    fn all(&mut self) -> Result<Expression, ConditionError> {
        let mut branches = vec![self.term()?];
        while self.keyword("and") {
            branches.push(self.term()?);
        }
        Ok(if branches.len() == 1 {
            branches.remove(0)
        } else {
            Expression::All(branches)
        })
    }

    /// `"(" any ")" | test`
    fn term(&mut self) -> Result<Expression, ConditionError> {
        if self.symbol("(") {
            let inner = self.any()?;
            if !self.symbol(")") {
                return Err(ConditionError::Expected {
                    expected: "a closing bracket",
                    found: self.here(),
                });
            }
            return Ok(inner);
        }
        self.test().map(Expression::One)
    }

    /// `field operator value`
    fn test(&mut self) -> Result<Test, ConditionError> {
        let name = match self.next() {
            Some(Token::Word(name)) => name,
            other => {
                return Err(ConditionError::Expected {
                    expected: "a field name",
                    found: other.map_or_else(|| "the end".to_owned(), |token| token.to_string()),
                });
            }
        };
        let field = Field::parse(&name).ok_or(ConditionError::UnknownField(name))?;

        // `not in` is two words; everything else is one token.
        if self.keyword("not") {
            return if self.keyword("in") {
                self.membership(field, true)
            } else {
                Err(ConditionError::Expected {
                    expected: "`in` after `not`",
                    found: self.here(),
                })
            };
        }
        if self.keyword("in") {
            return self.membership(field, false);
        }
        if self.keyword("like") {
            return self.like(field);
        }

        let operator = match self.next() {
            Some(Token::Symbol(symbol)) => symbol,
            other => {
                return Err(ConditionError::Expected {
                    expected: "an operator",
                    found: other.map_or_else(|| "the end".to_owned(), |token| token.to_string()),
                });
            }
        };
        self.comparison(field, &operator)
    }

    /// `field ("=" | "!=" | "<" | "<=" | ">" | ">=") value`
    fn comparison(&mut self, field: Field, operator: &str) -> Result<Test, ConditionError> {
        let compare = match operator {
            "=" => Compare::Equal,
            "!=" => Compare::NotEqual,
            "<" => Compare::Less,
            "<=" => Compare::AtMost,
            ">" => Compare::Greater,
            ">=" => Compare::AtLeast,
            _ => {
                return Err(ConditionError::Expected {
                    expected: "an operator",
                    found: operator.to_owned(),
                });
            }
        };
        let value = self.value()?;

        if field.is_number() {
            return Ok(Test::NumberIs {
                field,
                compare,
                value: number(field, &value)?,
            });
        }
        match compare {
            Compare::Equal | Compare::NotEqual => Ok(Test::TextIs {
                field,
                values: vec![label_key(&value)],
                negated: compare == Compare::NotEqual,
            }),
            // Text has no order worth comparing: `city > Москва` is a
            // question about the alphabet, not about money.
            _ => Err(ConditionError::WrongOperator {
                operator: operator.to_owned(),
                field,
                holds: "text",
            }),
        }
    }

    /// `field ["not"] "in" "(" value ( "," value )* ")"`
    fn membership(&mut self, field: Field, negated: bool) -> Result<Test, ConditionError> {
        if !self.symbol("(") {
            return Err(ConditionError::Expected {
                expected: "a bracketed list",
                found: self.here(),
            });
        }
        let mut values = vec![self.value()?];
        while self.symbol(",") {
            values.push(self.value()?);
        }
        if !self.symbol(")") {
            return Err(ConditionError::Expected {
                expected: "a closing bracket",
                found: self.here(),
            });
        }

        if field.is_number() {
            let values = values
                .iter()
                .map(|value| number(field, value))
                .collect::<Result<_, _>>()?;
            return Ok(Test::NumberIn {
                field,
                values,
                negated,
            });
        }
        Ok(Test::TextIs {
            field,
            values: values.iter().map(|value| label_key(value)).collect(),
            negated,
        })
    }

    /// `field "like" pattern`
    fn like(&mut self, field: Field) -> Result<Test, ConditionError> {
        if field.is_number() {
            return Err(ConditionError::WrongOperator {
                operator: "like".to_owned(),
                field,
                holds: "a number",
            });
        }
        let pattern = Pattern::new(&self.value()?)?;
        Ok(Test::TextLike { field, pattern })
    }

    /// One value: a bare word or a quoted one.
    fn value(&mut self) -> Result<String, ConditionError> {
        match self.next() {
            Some(Token::Word(word)) => Ok(word),
            Some(Token::Text(text)) => Ok(text),
            other => Err(ConditionError::Expected {
                expected: "a value",
                found: other.map_or_else(|| "the end".to_owned(), |token| token.to_string()),
            }),
        }
    }
}

/// Read a value as the number its field holds.
///
/// An amount is money, and is read the way money is read everywhere else, so
/// `1 234,56` and `1234.56` are the same figure. A merchant category code is a
/// plain four digit number.
fn number(field: Field, value: &str) -> Result<i64, ConditionError> {
    let not_a_number = || ConditionError::NotANumber {
        field,
        value: value.to_owned(),
    };
    match field {
        Field::Amount => parse_minor_units(value).map_err(|_| not_a_number()),
        _ => value.parse().map_err(|_| not_a_number()),
    }
}

#[cfg(test)]
mod tests {
    use time::macros::datetime;

    use super::*;
    use crate::money::Money;
    use crate::transaction::Source;

    /// A Uber ride in dong, settled in euro, as BankA reports one.
    fn ride() -> Transaction {
        let vnd = Currency::new("VND").expect("valid code");
        let eur = Currency::new("EUR").expect("valid code");
        Transaction::builder(
            Source::demo(),
            datetime!(2026-09-11 9:30:00),
            Money::from_minor_units(-1565, eur),
            "Uber* TRIP-3355",
        )
        .original_amount(Some(Money::from_minor_units(-25_000_000, vnd)))
        .city(Some("SOME CITY".to_owned()))
        .mcc(Some(Mcc::parse("4121").expect("valid code")))
        .operation_type(Some("Безналичная оплата".to_owned()))
        .build()
    }

    /// Whether `condition` holds of `transaction`.
    fn holds(condition: &str, transaction: &Transaction) -> bool {
        Condition::parse(condition)
            .unwrap_or_else(|error| panic!("`{condition}`: {error}"))
            .matches(&Facts::of(transaction))
    }

    #[test]
    fn the_amount_is_what_the_merchant_charged_not_what_the_account_paid() {
        let ride = ride();

        // 250000.00 VND charged; 15.00 EUR taken from the account.
        assert!(holds("amount = 250000", &ride));
        assert!(holds("amount > 200000", &ride));
        assert!(holds("currency = VND", &ride));
        assert!(
            !holds("amount = 15.00", &ride),
            "that is the account's figure"
        );
        // A magnitude: the sign lives in `direction`.
        assert!(!holds("amount < 0", &ride));
        assert!(holds("direction = expense", &ride));
        assert!(!holds("direction = income", &ride));
    }

    #[test]
    fn the_examples_from_the_request_do_what_they_say() {
        let ride = ride();
        let tip = Transaction::builder(
            Source::demo(),
            datetime!(2026-09-11 9:31:00),
            Money::from_minor_units(-17, Currency::new("EUR").expect("valid code")),
            "Uber* TRIP-3355",
        )
        .original_amount(Some(Money::from_minor_units(
            -500_000,
            Currency::new("VND").expect("valid code"),
        )))
        .build();

        let tips = r#"description like "Uber\*.*" and amount in (5000, 10000, 20000)"#;
        let rides = r#"description like "Uber\*.*" and amount > 200000"#;

        assert!(holds(tips, &tip), "a 5000 dong tip");
        assert!(!holds(tips, &ride), "a 250000 dong ride is not a tip");
        assert!(holds(rides, &ride));
        assert!(!holds(rides, &tip));
    }

    #[test]
    fn and_binds_tighter_than_or_unless_brackets_say_otherwise() {
        let ride = ride();

        // Without brackets this reads as `(mcc = 5814 and amount > 1) or
        // city = "SOME CITY"`, which the ride satisfies through the city.
        assert!(holds(
            r#"mcc = 5814 and amount > 1 or city = "SOME CITY""#,
            &ride
        ));
        // With them it does not: the ride's code is 4121.
        assert!(!holds(
            r#"mcc = 5814 and (amount > 1 or city = "SOME CITY")"#,
            &ride
        ));
    }

    #[test]
    fn text_is_compared_the_way_every_other_label_is() {
        let ride = ride();

        // Folded: case and `ё` are not what tells two labels apart.
        assert!(holds("city = \"some city\"", &ride));
        assert!(holds("type = \"БЕЗНАЛИЧНАЯ ОПЛАТА\"", &ride));
        assert!(holds("bank = BankA", &ride));
        // `like` is a regular expression, and brings its own folding.
        assert!(holds(r#"description like "uber\*.*""#, &ride));
        assert!(!holds(r#"description like "^Uber$""#, &ride));
    }

    #[test]
    fn membership_reads_both_ways() {
        let ride = ride();

        assert!(holds("mcc in (4121, 5814)", &ride));
        assert!(!holds("mcc not in (4121, 5814)", &ride));
        assert!(holds("mcc not in (5411)", &ride));
        assert!(holds("currency in (VND, THB)", &ride));
        assert!(holds(r#"description not in ("Рынок", "Кофе")"#, &ride));
    }

    #[test]
    fn a_field_the_transaction_has_not_got_matches_nothing() {
        let bare = Transaction::builder(
            Source::sample(),
            datetime!(2026-09-11 9:30:00),
            Money::from_minor_units(-100, Currency::new("RUB").expect("valid code")),
            "Рынок",
        )
        .build();

        // Neither the test nor its opposite: there is no city to compare, and
        // answering either way would be inventing one.
        assert!(!holds("city = Москва", &bare));
        assert!(!holds("city != Москва", &bare));
        assert!(!holds("mcc > 0", &bare));
        assert!(!holds("category = Продукты", &bare));
        // What it does have still answers.
        assert!(holds("description = Рынок", &bare));
        assert!(holds("currency = RUB and amount = 1", &bare));
    }

    #[test]
    fn an_amount_is_read_the_way_money_is_read_everywhere_else() {
        let ride = ride();

        assert!(holds("amount = 250000.00", &ride));
        assert!(holds("amount = \"250 000,00\"", &ride));
        assert!(holds("amount >= 250000 and amount <= 250000", &ride));
        assert!(holds("amount != 250001", &ride));
    }

    #[test]
    fn a_condition_nobody_could_act_on_is_refused_with_the_word_that_broke_it() {
        let refused = |condition: &str| {
            Condition::parse(condition).expect_err(&format!("`{condition}` should be refused"))
        };

        assert_eq!(refused("  "), ConditionError::Empty);
        assert!(matches!(
            refused("colour = red"),
            ConditionError::UnknownField(field) if field == "colour"
        ));
        assert!(matches!(
            refused("city > Москва"),
            ConditionError::WrongOperator { .. }
        ));
        assert!(matches!(
            refused("amount like 5"),
            ConditionError::WrongOperator { .. }
        ));
        assert!(matches!(
            refused("amount > lots"),
            ConditionError::NotANumber { .. }
        ));
        assert!(matches!(
            refused(r#"description like "Uber\*(""#),
            ConditionError::InvalidPattern { .. }
        ));
        assert!(matches!(
            refused("description = Рынок and"),
            ConditionError::Expected { .. }
        ));
        assert!(matches!(
            refused("description = Рынок Кофе"),
            ConditionError::Trailing(_)
        ));
        assert!(matches!(
            refused("(description = Рынок"),
            ConditionError::Expected { .. }
        ));
        assert!(matches!(
            refused("mcc not 4121"),
            ConditionError::Expected { .. }
        ));
        // The message names the field and what it holds, so the fix is plain.
        assert!(
            refused("city > Москва")
                .to_string()
                .contains("which holds text"),
            "{}",
            refused("city > Москва")
        );
    }

    #[test]
    fn a_quoted_value_may_hold_the_quote_that_ends_it() {
        let shop = Transaction::builder(
            Source::sample(),
            datetime!(2026-09-11 9:30:00),
            Money::from_minor_units(-100, Currency::new("RUB").expect("valid code")),
            r#"Кафе "Пушкин""#,
        )
        .build();

        assert!(holds(r#"description = "Кафе \"Пушкин\"""#, &shop));
        // A backslash before anything else belongs to the pattern, so the
        // escapes a regular expression needs survive being quoted.
        assert!(holds(r#"description like "Кафе \"Пушкин\"""#, &shop));
        assert!(holds(r#"description like "Каф\w.*""#, &shop));
    }

    /// Whether `pattern` describes `description` whole.
    fn like(pattern: &str, description: &str) -> bool {
        let row = Transaction::builder(
            Source::sample(),
            datetime!(2026-09-11 9:30:00),
            Money::from_minor_units(-100, Currency::new("RUB").expect("valid code")),
            description,
        )
        .build();
        holds(&format!(r#"description like "{pattern}""#), &row)
    }

    #[test]
    fn a_pattern_describes_the_whole_value_not_a_part_of_it() {
        // `т*` is a run of `т`, possibly empty, and then `М` — and that is
        // the whole description or it is not a match. Unanchored, `т*М`
        // would have caught every description with an `М` anywhere in it,
        // which is nearly all of them.
        assert!(like("т*М", "М"));
        assert!(like("т*М", "тМ"));
        assert!(like("т*М", "ттМ"));
        assert!(!like("т*М", "Москва"));
        assert!(!like("т*М", "тМт"));
        assert!(!like("т*М", "от тМ до"));

        // Saying "anywhere" is still available, and now has to be said.
        assert!(like(".*т*М.*", "Москва"));
        assert!(like(".*т*М.*", "от тМ до"));
    }

    #[test]
    fn an_alternation_is_anchored_as_a_whole() {
        // The wrapping is what makes this true: anchors applied without a
        // group would read as "starts with Uber, or ends with Bolt".
        assert!(like("Uber|Bolt", "Uber"));
        assert!(like("Uber|Bolt", "Bolt"));
        assert!(!like("Uber|Bolt", "Uber* TRI"));
        assert!(!like("Uber|Bolt", "a Bolt ride"));
    }

    #[test]
    fn a_pattern_of_dots_covers_any_character_at_all() {
        // `.` is documented to a reader as "any one character", so it has to
        // be one — a description holding a line break included.
        assert!(like(".*", "anything at all"));
        assert!(like(".*", "two\nlines"));
        assert!(like("...", "abc"));
        assert!(!like("...", "abcd"));
    }

    #[test]
    fn anchors_a_person_writes_themselves_still_read() {
        // Redundant, but somebody will write them and they must not break
        // the wrapping.
        assert!(like("^Uber$", "Uber"));
        assert!(!like("^Uber$", "Uber* TRI"));
        assert!(like("^Uber.*$", "Uber* TRI"));
    }

    /// How strict `condition` is.
    fn strength(condition: &str) -> u32 {
        Condition::parse(condition)
            .unwrap_or_else(|error| panic!("`{condition}`: {error}"))
            .strength()
    }

    #[test]
    fn naming_a_value_is_stricter_than_bounding_it() {
        // The order of the whole idea, from the one row a value can name to
        // the everything a negation leaves in.
        assert!(strength("amount = 5000") > strength("amount in (5000, 10000)"));
        assert!(strength("amount in (5000, 10000)") > strength(r#"description like "Uber""#));
        assert!(strength(r#"description like "Uber""#) > strength("amount > 5000"));
        assert!(strength("amount > 5000") > strength("amount != 5000"));

        // A set of one names a value as surely as `=` does.
        assert_eq!(strength("amount in (5000)"), strength("amount = 5000"));
        // And the four bounds are one another's equals.
        assert_eq!(strength("amount >= 1"), strength("amount < 1"));
    }

    #[test]
    fn every_test_added_makes_a_condition_stricter() {
        let bare = r#"description like "Uber\*.*""#;
        let bounded = r#"description like "Uber\*.*" and amount > 200000"#;
        let named = r#"description like "Uber\*.*" and amount in (5000, 10000, 20000)"#;

        // The fallback is the loosest, and of the two that narrow it further
        // the one naming amounts outright beats the one bounding them.
        assert!(strength(named) > strength(bounded));
        assert!(strength(bounded) > strength(bare));
    }

    #[test]
    fn an_alternative_is_as_loose_as_its_loosest_branch() {
        // `or` cannot make a condition stricter than the easiest way of
        // satisfying it, which is what makes `and` beat `or` with no rule
        // saying so.
        assert_eq!(
            strength("amount = 5000 or amount > 1"),
            strength("amount > 1"),
            "the bound is the easy way in"
        );
        assert!(strength("amount = 5000 and amount > 1") > strength("amount = 5000 or amount > 1"));

        // Which is how a sentence written to catch everything loses to a
        // short one that names a value, however few words it has.
        assert!(
            strength("mcc = 4121")
                > strength(r#"amount > 0 or amount < 0 or description like ".*""#)
        );
    }

    #[test]
    fn a_rule_naming_the_exact_amount_beats_one_naming_a_range() {
        // The case that decided these weights: a 210000 dong fare is covered
        // by both, and the sentence that knows the figure is the one meant.
        let exact = r#"description like "Uber\*.*" and amount in (50000, 210000)"#;
        let range = r#"description like "Uber\*.*" and amount > 200000"#;

        assert!(strength(exact) > strength(range));
    }
}
