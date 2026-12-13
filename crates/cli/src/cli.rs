//! Command line surface: arguments and their mapping onto application types.

use std::path::PathBuf;

use bms_app::{SummaryDimension, TransactionQuery};
use bms_domain::{Currency, Month, Source, TransactionKind, datetime};
use clap::{Args, Parser, Subcommand, ValueEnum};
use time::macros::format_description;
use time::{Date, PrimitiveDateTime, Time};

const ISO_DATE: &[time::format_description::BorrowedFormatItem<'static>] =
    format_description!("[year]-[month]-[day]");

const DOTTED_DATE: &[time::format_description::BorrowedFormatItem<'static>] =
    format_description!("[day].[month].[year]");

const SLASHED_DATE: &[time::format_description::BorrowedFormatItem<'static>] =
    format_description!("[day]/[month]/[year]");

const END_OF_DAY: Time = match Time::from_hms(23, 59, 59) {
    Ok(time) => time,
    Err(_) => unreachable!(),
};

/// Import bank statements into a local SQLite budget database.
#[derive(Debug, Parser)]
#[command(name = "bms", version, about, long_about = None)]
pub struct Cli {
    /// Path of the SQLite database; it is created if missing, and kept in
    /// the system's data directory unless this says otherwise —
    /// `~/.local/share/bms/bms.sqlite` on Linux, `%LOCALAPPDATA%\bms\bms.sqlite`
    /// on Windows.
    #[arg(
        long,
        global = true,
        env = "BMS_DB",
        default_value_os_t = bms_adapters::default_database(),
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
    /// Show a month's budget: the plan against what it cost.
    Budget(BudgetArgs),
    /// Profit month by month, planned beside actual.
    Profit(ProfitArgs),
    /// Read and keep the exchange rates reports convert with.
    #[command(subcommand)]
    Rates(RatesCommand),
    /// Speak the Model Context Protocol over standard input and output: the
    /// assistant's reference desk — the universal CSV format, the importer's
    /// own validator, and how to drive this CLI and `bms-web`.
    #[command(after_help = MCP_ONE_CALL)]
    Mcp,
}

/// The tail of `bms mcp --help`: how to say one call, for an assistant that
/// has never met this server. No handshake is owed for a one-off.
const MCP_ONE_CALL: &str = "One call is one line in, one line out:

  printf '%s\\n' '{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"tools/list\"}' | bms mcp

The tools introduce themselves, with the arguments each one takes.";

/// Arguments of `bms backup`.
#[derive(Debug, Args)]
pub struct BackupArgs {
    /// Directory to write the copy into; the database's own by default.
    #[arg(long, value_name = "DIR")]
    pub into: Option<PathBuf>,
}

/// Arguments of `bms budget`.
#[derive(Debug, Args)]
pub struct BudgetArgs {
    /// The month to read, as `YYYY-MM`; the current one by default.
    #[arg(value_name = "MONTH", value_parser = parse_month)]
    pub month: Option<Month>,
}

/// Arguments of `bms profit`.
#[derive(Debug, Args)]
pub struct ProfitArgs {
    /// The first month of the series, as `YYYY-MM`; the current one by
    /// default.
    #[arg(long, value_name = "MONTH", value_parser = parse_month)]
    pub from: Option<Month>,

    /// How many months the series covers; at most 60.
    #[arg(long, default_value_t = 12, value_name = "N")]
    pub months: u32,
}

/// Operations on exchange rates.
#[derive(Debug, Subcommand)]
pub enum RatesCommand {
    /// Read the rates covering a period and keep them: one reading a week,
    /// plus the period's last day.
    Load {
        /// First day of the period, e.g. `2026-09-01` or `01.09.2026`.
        #[arg(long, value_name = "DATE", value_parser = parse_day)]
        from: Date,

        /// Last day of the period, inclusive.
        #[arg(long, value_name = "DATE", value_parser = parse_day)]
        to: Date,
    },
}

/// Operations on the approved category vocabulary.
#[derive(Debug, Subcommand)]
pub enum CategoriesCommand {
    /// Show the approved categories, and what still needs reviewing.
    List,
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
    /// No transaction is deleted: the labels stop resolving and the next
    /// import reports them as unreviewed again.
    Remove {
        /// Category or label to forget, matched ignoring case and spacing.
        name: String,
    },
}

/// Operations on the condition-sentence rules.
#[derive(Debug, Subcommand)]
pub enum RulesCommand {
    /// Show every rule, as the sentence it was written as.
    List,
    /// Map a condition sentence to a category, updating transactions already
    /// stored. One merchant is `'description = "Uber* TRIP-4821"'`; a wider
    /// sentence is `'description like "Uber\*.*" and amount > 200000'`.
    Set {
        /// The condition sentence.
        description: String,
        /// Category to assign.
        category: String,
    },
    /// Forget the rule written as this sentence, leaving transactions as
    /// they are.
    Remove {
        /// The condition sentence to forget.
        description: String,
    },
}

/// Arguments of `bms import`.
#[derive(Debug, Args)]
pub struct ImportArgs {
    /// Source to record the rows under, e.g. `sample`; without it the files'
    /// own `source` column decides each row.
    #[arg(short, long, value_name = "SOURCE", value_parser = parse_source)]
    pub source: Option<Source>,

    /// Statement files in the universal CSV format: one written by a
    /// converting script, or exported and re-saved with the universal headers.
    #[arg(required = true, value_name = "FILE")]
    pub files: Vec<PathBuf>,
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

fn parse_source(text: &str) -> Result<Source, String> {
    Source::new(text).map_err(|error| error.to_string())
}

fn parse_currency(text: &str) -> Result<Currency, String> {
    Currency::new(text).map_err(|error| error.to_string())
}

fn parse_month(text: &str) -> Result<Month, String> {
    Month::parse(text).map_err(|error| error.to_string())
}

fn parse_day(text: &str) -> Result<Date, String> {
    let text = text.trim();
    Date::parse(text, ISO_DATE)
        .or_else(|_| Date::parse(text, DOTTED_DATE))
        .or_else(|_| Date::parse(text, SLASHED_DATE))
        .map_err(|_| {
            format!("`{text}` is not a date; expected `YYYY-MM-DD`, `DD.MM.YYYY` or `DD/MM/YYYY`")
        })
}

fn parse_start(text: &str) -> Result<PrimitiveDateTime, String> {
    parse_bound(text, Time::MIDNIGHT)
}

fn parse_end(text: &str) -> Result<PrimitiveDateTime, String> {
    parse_bound(text, END_OF_DAY)
}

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
    use time::macros::{date, datetime};

    use super::*;

    #[test]
    fn arguments_are_well_formed() {
        Cli::command().debug_assert();
    }

    #[test]
    fn the_mcp_help_shows_how_to_say_one_call() {
        use clap::CommandFactory as _;

        let mut command = Cli::command();
        let help = command
            .find_subcommand_mut("mcp")
            .expect("the mcp command exists")
            .render_help()
            .to_string();
        assert!(help.contains("tools/list"), "{help}");
        assert!(help.contains("printf"), "{help}");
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
        assert_eq!(
            query.sources,
            vec![Source::new("demo").expect("a labelled source")]
        );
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
        assert_eq!(query.exclude_categories, ["Переводы"]);
        assert!(query.analytics_only);
        assert_eq!(query.limit, Some(5));
        assert_eq!(
            cli.db,
            bms_adapters::default_database(),
            "the system's data directory holds the database unless a path is named"
        );
    }

    #[test]
    fn category_commands_parse() {
        let cli = Cli::try_parse_from(["bms", "categories", "list"]).expect("valid");
        assert!(matches!(
            cli.command,
            Command::Categories(CategoriesCommand::List)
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
        assert!(Cli::try_parse_from(["bms", "categories", "normalize"]).is_err());
        assert!(
            Cli::try_parse_from(["bms", "import", "-s", "sample", "--no-prompt", "a.csv"]).is_err()
        );
    }

    #[test]
    fn rule_commands_parse() {
        let cli = Cli::try_parse_from(["bms", "rules", "list"]).expect("valid");
        assert!(matches!(cli.command, Command::Rules(RulesCommand::List)));

        let written = r#"description like "Uber\*.*" and amount > 200000"#;
        let cli = Cli::try_parse_from(["bms", "rules", "set", written, "Такси"]).expect("valid");
        let Command::Rules(RulesCommand::Set {
            description,
            category,
        }) = cli.command
        else {
            panic!("expected the set command")
        };
        assert_eq!(
            (description.as_str(), category.as_str()),
            (written, "Такси")
        );

        let cli = Cli::try_parse_from(["bms", "rules", "remove", written]).expect("valid");
        let Command::Rules(RulesCommand::Remove { description, .. }) = cli.command else {
            panic!("expected the remove command")
        };
        assert_eq!(description, written, "kept exactly as it was typed");

        assert!(Cli::try_parse_from(["bms", "rules", "set", "MARKETPAY"]).is_err());
        assert!(Cli::try_parse_from(["bms", "rules"]).is_err());
    }

    #[test]
    fn import_takes_files_and_maybe_a_source() {
        assert!(Cli::try_parse_from(["bms", "import", "--source", "sample"]).is_err());
        let cli = Cli::try_parse_from(["bms", "import", "-s", "sample", "a.csv", "b.csv"])
            .expect("arguments are valid");
        let Command::Import(args) = cli.command else {
            panic!("expected the import command")
        };
        assert_eq!(args.files.len(), 2);
        assert_eq!(
            args.source,
            Some(Source::new("sample").expect("a labelled source"))
        );

        let cli = Cli::try_parse_from(["bms", "import", "universal.csv"]).expect("valid");
        let Command::Import(args) = cli.command else {
            panic!("expected the import command")
        };
        assert_eq!(args.source, None, "the file's own source column decides");
    }

    #[test]
    fn budget_reads_a_month_or_defaults_to_the_current_one() {
        let cli = Cli::try_parse_from(["bms", "budget"]).expect("valid");
        let Command::Budget(args) = cli.command else {
            panic!("expected the budget command")
        };
        assert_eq!(args.month, None);

        let cli = Cli::try_parse_from(["bms", "budget", "2026-03"]).expect("valid");
        let Command::Budget(args) = cli.command else {
            panic!("expected the budget command")
        };
        assert_eq!(args.month, Some(Month::parse("2026-03").expect("a month")));

        assert!(Cli::try_parse_from(["bms", "budget", "March"]).is_err());
        assert!(Cli::try_parse_from(["bms", "budget", "2026-03-01"]).is_err());
    }

    #[test]
    fn profit_covers_a_run_of_months_from_a_month() {
        let cli = Cli::try_parse_from(["bms", "profit"]).expect("valid");
        let Command::Profit(args) = cli.command else {
            panic!("expected the profit command")
        };
        assert_eq!(args.months, 12, "the run the page's chart opens with");
        assert_eq!(args.from, None);

        let cli = Cli::try_parse_from(["bms", "profit", "--from", "2026-01", "--months", "6"])
            .expect("valid");
        let Command::Profit(args) = cli.command else {
            panic!("expected the profit command")
        };
        assert_eq!(args.from, Some(Month::parse("2026-01").expect("a month")));
        assert_eq!(args.months, 6);

        assert!(Cli::try_parse_from(["bms", "profit", "--from", "January"]).is_err());
        assert!(Cli::try_parse_from(["bms", "profit", "--months", "many"]).is_err());
    }

    #[test]
    fn rate_loadings_need_a_whole_period() {
        let cli = Cli::try_parse_from([
            "bms",
            "rates",
            "load",
            "--from",
            "2026-09-01",
            "--to",
            "2026-09-30",
        ])
        .expect("valid");
        let Command::Rates(RatesCommand::Load { from, to }) = cli.command else {
            panic!("expected the rates command")
        };
        assert_eq!((from, to), (date!(2026 - 09 - 01), date!(2026 - 09 - 30)));

        let cli = Cli::try_parse_from([
            "bms",
            "rates",
            "load",
            "--from",
            "01.09.2026",
            "--to",
            "30/09/2026",
        ])
        .expect("valid");
        let Command::Rates(RatesCommand::Load { from, to }) = cli.command else {
            panic!("expected the rates command")
        };
        assert_eq!((from, to), (date!(2026 - 09 - 01), date!(2026 - 09 - 30)));

        assert!(Cli::try_parse_from(["bms", "rates"]).is_err());
        assert!(Cli::try_parse_from(["bms", "rates", "load", "--from", "2026-09-01"]).is_err());
        assert!(Cli::try_parse_from(["bms", "rates", "load", "--to", "2026-09-30"]).is_err());
        assert!(
            Cli::try_parse_from([
                "bms",
                "rates",
                "load",
                "--from",
                "Sept",
                "--to",
                "2026-09-30"
            ])
            .is_err()
        );
    }
}
