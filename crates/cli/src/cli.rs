//! Command line surface: arguments and their mapping onto application types.

use std::path::PathBuf;

use bms_app::{SummaryDimension, TransactionQuery};
use bms_domain::{Currency, Source, TransactionKind, datetime};
use clap::{Args, Parser, Subcommand, ValueEnum};
use time::macros::format_description;
use time::{Date, PrimitiveDateTime, Time};

/// `YYYY-MM-DD`, the preferred way to write a date on the command line.
const ISO_DATE: &[time::format_description::BorrowedFormatItem<'static>] =
    format_description!("[year]-[month]-[day]");

/// `DD.MM.YYYY`, accepted because it is how the statements themselves read.
const DOTTED_DATE: &[time::format_description::BorrowedFormatItem<'static>] =
    format_description!("[day].[month].[year]");

/// `DD/MM/YYYY`, accepted because it is what the page asks for.
const SLASHED_DATE: &[time::format_description::BorrowedFormatItem<'static>] =
    format_description!("[day]/[month]/[year]");

/// Last second of a day, so `--to` is inclusive when given as a bare date.
const END_OF_DAY: Time = match Time::from_hms(23, 59, 59) {
    Ok(time) => time,
    Err(_) => unreachable!(),
};

/// Import bank statements into a local SQLite budget database.
#[derive(Debug, Parser)]
#[command(name = "bms", version, about, long_about = None)]
pub struct Cli {
    /// Path of the SQLite database; it is created if missing.
    #[arg(
        long,
        global = true,
        env = "BMS_DB",
        default_value = "bms.db",
        value_name = "PATH"
    )]
    pub db: PathBuf,

    /// What to do.
    #[command(subcommand)]
    pub command: Command,
}

/// The available commands.
#[derive(Debug, Subcommand)]
pub enum Command {
    /// Load statement files into the database.
    Import(ImportArgs),
    /// Show stored transactions, newest first.
    List(ListArgs),
    /// Aggregate stored transactions.
    Summary(SummaryArgs),
    /// Inspect and review the approved category vocabulary.
    #[command(subcommand)]
    Categories(CategoriesCommand),
    /// Inspect and edit the description to category rules.
    #[command(subcommand)]
    Rules(RulesCommand),
    /// Copy the database to `bms_YYYYMMDD_HHMM.sqlite`.
    Backup(BackupArgs),
}

/// Arguments of `bms backup`.
#[derive(Debug, Args)]
pub struct BackupArgs {
    /// Directory to write the copy into; the database's own by default.
    #[arg(long, value_name = "DIR")]
    pub into: Option<PathBuf>,
}

/// Operations on the approved category vocabulary.
#[derive(Debug, Subcommand)]
pub enum CategoriesCommand {
    /// Show the approved categories, and what still needs reviewing.
    List,
    /// Work through every category label a bank supplied that you have not
    /// reviewed yet.
    Normalize,
    /// Rename an approved category, or map a bank label onto one.
    Rename {
        /// Approved category to rename, or label as the statement spelled it,
        /// matched ignoring case and spacing.
        from: String,
        /// Name it should have; an existing category is merged into, and a new
        /// one is created.
        to: String,
    },
    /// Forget an approved category and the labels onto it, or forget one
    /// label.
    ///
    /// No transaction is deleted: the labels stop resolving and
    /// `bms categories normalize` offers them again.
    Remove {
        /// Category or label to forget, matched ignoring case and spacing.
        name: String,
    },
}

/// Operations on the description to category rules.
#[derive(Debug, Subcommand)]
pub enum RulesCommand {
    /// Show every mapped description and condition.
    List,
    /// Map a description, or a condition, to a category, updating transactions
    /// already stored.
    Set {
        /// Description to match, ignoring case and spacing.
        description: String,
        /// Category to assign.
        category: String,
        /// Read it as a condition instead — a sentence about a transaction:
        /// `'description like "Uber\*.*" and amount > 200000'`.
        #[arg(short, long)]
        condition: bool,
    },
    /// Forget a description or a condition, leaving transactions as they are.
    Remove {
        /// Description to forget, ignoring case and spacing.
        description: String,
        /// Forget the condition spelled this way, rather than the description.
        #[arg(short, long)]
        condition: bool,
    },
}

/// Arguments of `bms import`.
#[derive(Debug, Args)]
pub struct ImportArgs {
    /// Bank that produced the files: `sample`, `demo`, `bank-s` or `demo-bank`.
    #[arg(short, long, value_name = "BANK", value_parser = parse_source)]
    pub source: Source,

    /// Statement files: `.csv` for BankT and BankA-Bank, `.xlsx` for BankS
    /// and BankB.
    #[arg(required = true, value_name = "FILE")]
    pub files: Vec<PathBuf>,

    /// Never ask about uncategorised descriptions; report them instead.
    ///
    /// Imports with no terminal on standard input behave this way anyway.
    #[arg(long)]
    pub no_prompt: bool,
}

/// Arguments of `bms list`.
#[derive(Debug, Args)]
pub struct ListArgs {
    /// Which transactions to show.
    #[command(flatten)]
    pub filter: FilterArgs,

    /// Maximum number of transactions to print.
    #[arg(long, default_value_t = 50, value_name = "N")]
    pub limit: usize,
}

/// Arguments of `bms summary`.
#[derive(Debug, Args)]
pub struct SummaryArgs {
    /// Dimension to group by.
    #[arg(short, long, value_enum, default_value_t = GroupByArg::Category)]
    pub group_by: GroupByArg,

    /// Which transactions to include.
    #[command(flatten)]
    pub filter: FilterArgs,
}

/// Filters shared by `list` and `summary`.
#[derive(Debug, Args)]
pub struct FilterArgs {
    /// Earliest operation date, e.g. `2026-07-01` or `01.07.2026`.
    #[arg(long, value_name = "DATE", value_parser = parse_start)]
    pub from: Option<PrimitiveDateTime>,

    /// Latest operation date, inclusive of the whole day.
    #[arg(long, value_name = "DATE", value_parser = parse_end)]
    pub to: Option<PrimitiveDateTime>,

    /// Only transactions from this bank, including one named by hand;
    /// repeatable, and a row from any of them is kept.
    #[arg(long, value_name = "BANK", value_parser = parse_source)]
    pub source: Vec<Source>,

    /// Only transactions with this category, matched ignoring case;
    /// repeatable.
    #[arg(long, value_name = "NAME")]
    pub category: Vec<String>,

    /// Only transactions whose category is in this budget group, matched
    /// ignoring case; repeatable.
    #[arg(long, value_name = "NAME")]
    pub group: Vec<String>,

    /// Only transactions in this currency, e.g. `EUR`; repeatable.
    #[arg(long, value_name = "CODE", value_parser = parse_currency)]
    pub currency: Vec<Currency>,

    /// Only income, or only expenses.
    #[arg(long, value_enum)]
    pub kind: Option<KindArg>,

    /// Leave out transactions whose description contains this; repeatable,
    /// and a row matching any of them is left out.
    #[arg(long = "exclude", value_name = "TEXT")]
    pub excluded: Vec<String>,

    /// Leave out transactions in this category; repeatable.
    #[arg(long = "exclude-category", value_name = "NAME")]
    pub excluded_categories: Vec<String>,

    /// Exclude what the bank leaves out of its analytics, such as transfers
    /// between your own accounts.
    #[arg(long)]
    pub analytics_only: bool,
}

impl FilterArgs {
    /// Map the filters onto a repository query.
    #[must_use]
    pub fn to_query(&self, limit: Option<usize>) -> TransactionQuery {
        TransactionQuery {
            from: self.from,
            to: self.to,
            sources: self.source.clone(),
            categories: self.category.clone(),
            groups: self.group.clone(),
            currencies: self.currency.clone(),
            kind: self.kind.map(TransactionKind::from),
            exclude_categories: self.excluded_categories.clone(),
            exclude_descriptions: self.excluded.clone(),
            analytics_only: self.analytics_only,
            limit,
        }
    }
}

/// Direction selector, mirroring [`TransactionKind`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum KindArg {
    /// Money arriving.
    Income,
    /// Money leaving.
    Expense,
}

impl From<KindArg> for TransactionKind {
    fn from(value: KindArg) -> Self {
        match value {
            KindArg::Income => Self::Income,
            KindArg::Expense => Self::Expense,
        }
    }
}

/// Grouping selector, mirroring [`SummaryDimension`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum GroupByArg {
    /// Group by category label.
    Category,
    /// Group by the budget group the category belongs to.
    Group,
    /// Group by calendar month.
    Month,
    /// Group by bank.
    Source,
}

impl From<GroupByArg> for SummaryDimension {
    fn from(value: GroupByArg) -> Self {
        match value {
            GroupByArg::Category => Self::Category,
            GroupByArg::Group => Self::Group,
            GroupByArg::Month => Self::Month,
            GroupByArg::Source => Self::Source,
        }
    }
}

/// Parse the name of a bank.
///
/// Any label is a source: `bms import` refuses one it has no parser for, but a
/// filter may well name a bank whose rows were added by hand.
///
/// # Errors
///
/// Returns a message if `text` is blank.
fn parse_source(text: &str) -> Result<Source, String> {
    Source::new(text).map_err(|error| error.to_string())
}

/// Parse a currency code.
///
/// # Errors
///
/// Returns a message if `text` is not a three letter code.
fn parse_currency(text: &str) -> Result<Currency, String> {
    Currency::new(text).map_err(|error| error.to_string())
}

/// Parse the lower bound of a period.
///
/// # Errors
///
/// Returns a message naming the accepted formats if `text` is not a date.
fn parse_start(text: &str) -> Result<PrimitiveDateTime, String> {
    parse_bound(text, Time::MIDNIGHT)
}

/// Parse the upper bound of a period, which covers the whole day given.
///
/// # Errors
///
/// Returns a message naming the accepted formats if `text` is not a date.
fn parse_end(text: &str) -> Result<PrimitiveDateTime, String> {
    parse_bound(text, END_OF_DAY)
}

/// Parse a date, or a full timestamp, into a period bound.
///
/// A bare date takes `default_time`, so `--from 2026-07-01 --to 2026-07-31`
/// selects the whole of July rather than stopping at midnight on the 31st.
///
/// # Errors
///
/// Returns a message naming the accepted formats if `text` is neither a date
/// nor a timestamp.
fn parse_bound(text: &str, default_time: Time) -> Result<PrimitiveDateTime, String> {
    let text = text.trim();
    let date = Date::parse(text, ISO_DATE)
        .or_else(|_| Date::parse(text, DOTTED_DATE))
        .or_else(|_| Date::parse(text, SLASHED_DATE));
    if let Ok(date) = date {
        return Ok(PrimitiveDateTime::new(date, default_time));
    }
    datetime::parse(text)
        .map_err(|error| error.to_string())
        .or_else(|_| bms_adapters::text::parse_datetime(text).map_err(|error| error.to_string()))
        .map_err(|_| {
            format!(
                "`{text}` is not a date; expected `YYYY-MM-DD`, `DD.MM.YYYY`, `DD/MM/YYYY`, \
                 or any of them followed by `HH:MM:SS`"
            )
        })
}

#[cfg(test)]
mod tests {
    use clap::CommandFactory;
    use time::macros::datetime;

    use super::*;

    #[test]
    fn arguments_are_well_formed() {
        Cli::command().debug_assert();
    }

    #[test]
    fn parses_every_date_spelling() {
        assert_eq!(parse_start("2026-07-01"), Ok(datetime!(2026-07-01 0:00:00)));
        assert_eq!(parse_start("01.07.2026"), Ok(datetime!(2026-07-01 0:00:00)));
        assert_eq!(parse_start("01/07/2026"), Ok(datetime!(2026-07-01 0:00:00)));
    }

    #[test]
    fn an_end_date_covers_the_whole_day() {
        assert_eq!(parse_end("2026-07-31"), Ok(datetime!(2026-07-31 23:59:59)));
    }

    #[test]
    fn keeps_an_explicit_time() {
        assert_eq!(
            parse_end("2026-07-31 12:00:00"),
            Ok(datetime!(2026-07-31 12:00:00))
        );
        assert_eq!(
            parse_start("31.07.2026 12:00:00"),
            Ok(datetime!(2026-07-31 12:00:00))
        );
    }

    #[test]
    fn rejects_nonsense_dates() {
        assert!(parse_start("yesterday").is_err());
        assert!(parse_start("2026-13-01").is_err());
    }

    #[test]
    fn filters_map_onto_a_query() {
        let cli = Cli::try_parse_from([
            "bms",
            "list",
            "--from",
            "2026-07-01",
            "--to",
            "2026-07-31",
            "--source",
            "demo",
            "--category",
            "Супермаркеты",
            "--currency",
            "rub",
            "--kind",
            "expense",
            "--exclude",
            "Между своими счетами",
            "--exclude",
            "Перевод",
            "--exclude-category",
            "Переводы",
            "--analytics-only",
            "--limit",
            "5",
        ])
        .expect("arguments are valid");

        let Command::List(args) = cli.command else {
            panic!("expected the list command")
        };
        let query = args.filter.to_query(Some(args.limit));

        assert_eq!(query.from, Some(datetime!(2026-07-01 0:00:00)));
        assert_eq!(query.to, Some(datetime!(2026-07-31 23:59:59)));
        assert_eq!(query.sources, vec![Source::demo()]);
        assert_eq!(query.categories, vec!["Супермаркеты".to_owned()]);
        assert_eq!(
            query
                .currencies
                .iter()
                .map(ToString::to_string)
                .collect::<Vec<_>>(),
            ["RUB"]
        );
        assert_eq!(query.kind, Some(TransactionKind::Expense));
        assert_eq!(
            query.exclude_descriptions,
            ["Между своими счетами", "Перевод"]
        );
        assert_eq!(query.exclude_categories, ["Переводы"]);
        assert!(query.analytics_only);
        assert_eq!(query.limit, Some(5));
        assert_eq!(cli.db, PathBuf::from("bms.db"));
    }

    #[test]
    fn category_commands_parse() {
        let cli = Cli::try_parse_from(["bms", "categories", "list"]).expect("valid");
        assert!(matches!(
            cli.command,
            Command::Categories(CategoriesCommand::List)
        ));

        let cli = Cli::try_parse_from(["bms", "categories", "normalize"]).expect("valid");
        assert!(matches!(
            cli.command,
            Command::Categories(CategoriesCommand::Normalize)
        ));

        let cli = Cli::try_parse_from(["bms", "categories", "rename", "Переводы", "Кафе"])
            .expect("valid");
        let Command::Categories(CategoriesCommand::Rename { from, to }) = cli.command else {
            panic!("expected the rename command")
        };
        assert_eq!((from.as_str(), to.as_str()), ("Переводы", "Кафе"));

        let cli = Cli::try_parse_from(["bms", "categories", "remove", "Долг"]).expect("valid");
        let Command::Categories(CategoriesCommand::Remove { name }) = cli.command else {
            panic!("expected the remove command")
        };
        assert_eq!(name, "Долг");

        assert!(Cli::try_parse_from(["bms", "categories", "rename", "Переводы"]).is_err());
        assert!(Cli::try_parse_from(["bms", "categories", "remove"]).is_err());
        assert!(Cli::try_parse_from(["bms", "categories"]).is_err());
    }

    #[test]
    fn rule_commands_parse() {
        let cli = Cli::try_parse_from(["bms", "rules", "list"]).expect("valid");
        assert!(matches!(cli.command, Command::Rules(RulesCommand::List)));

        let cli = Cli::try_parse_from(["bms", "rules", "set", "MARKETPAY", "Подписки"]).expect("valid");
        let Command::Rules(RulesCommand::Set {
            description,
            category,
            condition,
        }) = cli.command
        else {
            panic!("expected the set command")
        };
        assert_eq!((description.as_str(), category.as_str()), ("MARKETPAY", "Подписки"));
        assert!(!condition, "a description is taken literally unless asked");

        let written = r#"description like "Uber\*.*" and amount > 200000"#;
        let cli = Cli::try_parse_from(["bms", "rules", "set", "--condition", written, "Такси"])
            .expect("valid");
        let Command::Rules(RulesCommand::Set {
            description,
            condition,
            ..
        }) = cli.command
        else {
            panic!("expected the set command")
        };
        assert!(condition);
        assert_eq!(description, written, "kept exactly as it was typed");

        let cli = Cli::try_parse_from(["bms", "rules", "remove", "-c", written]).expect("valid");
        let Command::Rules(RulesCommand::Remove { condition, .. }) = cli.command else {
            panic!("expected the remove command")
        };
        assert!(condition);

        assert!(Cli::try_parse_from(["bms", "rules", "set", "MARKETPAY"]).is_err());
        assert!(Cli::try_parse_from(["bms", "rules"]).is_err());
    }

    #[test]
    fn import_requires_a_source_and_at_least_one_file() {
        assert!(Cli::try_parse_from(["bms", "import", "--source", "sample"]).is_err());
        assert!(Cli::try_parse_from(["bms", "import", "statement.csv"]).is_err());
        let cli = Cli::try_parse_from(["bms", "import", "-s", "sample", "a.csv", "b.csv"])
            .expect("arguments are valid");
        let Command::Import(args) = cli.command else {
            panic!("expected the import command")
        };
        assert_eq!(args.files.len(), 2);
        assert_eq!(args.source, Source::sample());
    }
}
