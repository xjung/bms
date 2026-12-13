//! Driving adapter: the `bms` command line interface.
//!
//! This is the only place that knows both the application layer and the
//! concrete adapters. It parses arguments, wires the ports to their SQLite,
//! file system and terminal implementations, runs a use case and renders the
//! result.

mod cli;
mod mcp;
mod output;
mod progress;

use std::path::Path;
use std::process::ExitCode;

use anyhow::{Context, Result, anyhow};
use bms_adapters::{CurrencyApi, FileStatementReader, SqliteStore, UniversalCsvParser};
use bms_app::{
    ApproximateTotal, BackupDatabase, BudgetRepository, BudgetsError, CategorizeTransactions,
    ImportPlan, ImportStatements, LoadRates, ManageRules, QueryTransactions, ReadBudget,
    ReviewCategories, SummaryDimension, SummaryQuery, TransactionQuery, TransactionRepository,
};
use bms_domain::{Currency, Month};
use clap::Parser;
use time::{Date, OffsetDateTime};
use tracing_subscriber::EnvFilter;

use crate::cli::{
    BackupArgs, BudgetArgs, CategoriesCommand, Cli, Command, ImportArgs, ListArgs, ProfitArgs,
    RatesCommand, RulesCommand, SummaryArgs,
};
use crate::progress::TerminalProgress;

const DEFAULT_LOG: &str = "info";

const MOST_MONTHS: u32 = 60;

fn main() -> ExitCode {
    init_tracing();
    match run() {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::FAILURE,
        Err(error) => {
            tracing::error!("{error:#}");
            ExitCode::FAILURE
        }
    }
}

fn run() -> Result<bool> {
    let cli = Cli::parse();
    // The MCP session serves an assistant, not a terminal: it answers
    // questions about the program and checks statement files, and must not
    // open the database the way every other command here does.
    if let Command::Mcp = &cli.command {
        return mcp::serve();
    }
    if let Some(folder) = cli.db.parent() {
        std::fs::create_dir_all(folder)
            .with_context(|| format!("creating {}", folder.display()))?;
    }
    let store = SqliteStore::open(&cli.db)
        .with_context(|| format!("opening database `{}`", cli.db.display()))?;

    match cli.command {
        Command::Import(args) => store.transactionally(|tx| import(tx, args)),
        Command::List(args) => list(&store, args).map(|()| true),
        Command::Summary(args) => summary(&store, args).map(|()| true),
        Command::Categories(command) => {
            store.transactionally(|tx| categories(tx, command).map(|()| true))
        }
        Command::Rules(command) => store.transactionally(|tx| rules(tx, command).map(|()| true)),
        Command::Backup(args) => backup(&store, &cli.db, args).map(|()| true),
        Command::Budget(args) => budget(&store, args).map(|()| true),
        Command::Profit(args) => profit(&store, args).map(|()| true),
        Command::Rates(command) => rates(&store, command).map(|()| true),
        Command::Mcp => unreachable!("the MCP session returns before the store opens"),
    }
}

fn import(store: &SqliteStore, args: ImportArgs) -> Result<bool> {
    let reader = FileStatementReader::new();
    let parser = UniversalCsvParser::new();
    let progress = TerminalProgress::new();

    let categorize = CategorizeTransactions::new(store, store);

    let mut plan = ImportPlan::identity();
    if let Some(source) = args.source {
        plan = plan.with_source(source);
    }

    let report = ImportStatements::new(&reader, &parser, store, &progress)
        .with_categories(&categorize)
        .execute(&plan, &args.files)
        .context("importing statements")?;

    output::print_import(&report);
    Ok(report.is_complete())
}

fn list(repository: &dyn TransactionRepository, args: ListArgs) -> Result<()> {
    let query = args.filter.to_query(Some(args.limit));
    let transactions = QueryTransactions::new(repository)
        .list(&query)
        .context("listing transactions")?;
    output::print_transactions(&transactions);
    Ok(())
}

fn summary(repository: &dyn TransactionRepository, args: SummaryArgs) -> Result<()> {
    let query = SummaryQuery {
        filter: args.filter.to_query(None),
        group_by: args.group_by.into(),
    };
    let report = QueryTransactions::new(repository)
        .summarize(&query)
        .context("summarising transactions")?;
    output::print_summary(&report);
    Ok(())
}

fn budget(store: &SqliteStore, args: BudgetArgs) -> Result<()> {
    let month = args.month.unwrap_or_else(|| Month::of(today()));
    let currency = ApproximateTotal::chosen(store)
        .context("reading the chosen currency")?
        .ok_or(BudgetsError::NoCurrency)
        .context("reading the month's budget")?;
    let reported = ReadBudget::new(store, store, store, store, store)
        .of(month, currency)
        .context("reading the month's budget")?;
    let expected = store
        .income(month)
        .context("reading what the month was expected to bring in")?;
    output::print_budget(&reported, expected);
    Ok(())
}

fn profit(store: &SqliteStore, args: ProfitArgs) -> Result<()> {
    let first = args.from.unwrap_or_else(|| Month::of(today()));
    let months = args.months.clamp(1, MOST_MONTHS);
    let mut last = first;
    for _ in 1..months {
        last = last.next();
    }
    let currency = ApproximateTotal::chosen(store)
        .context("reading the chosen currency")?
        .ok_or(BudgetsError::NoCurrency)
        .context("reading the profit series")?;
    let report = ReadBudget::new(store, store, store, store, store)
        .profit(first, last, currency)
        .context("reading the profit series")?;
    output::print_profit(&report);
    Ok(())
}

fn rates(store: &SqliteStore, command: RatesCommand) -> Result<()> {
    let RatesCommand::Load { from, to } = command;
    let Some(base) = ApproximateTotal::chosen(store).context("reading the chosen currency")? else {
        return Err(anyhow!(
            "choose a main currency first; rates are read against it"
        ));
    };
    let quotes = rate_currencies(store, base)?;
    let load = LoadRates::new(&CurrencyApi::new(), store)
        .run(base, &quotes, from, to)
        .context("reading the rates")?;
    output::print_rate_load(&load);
    Ok(())
}

fn rate_currencies(store: &SqliteStore, base: Currency) -> Result<Vec<Currency>> {
    let report = QueryTransactions::new(store)
        .summarize(&SummaryQuery {
            filter: TransactionQuery::default(),
            group_by: SummaryDimension::Source,
        })
        .context("reading the currencies in store")?;
    let mut quotes: Vec<Currency> = report.totals.iter().map(|row| row.currency).collect();
    if !quotes.contains(&base) {
        quotes.push(base);
    }
    Ok(quotes)
}

fn categories(store: &SqliteStore, command: CategoriesCommand) -> Result<()> {
    let review = ReviewCategories::new(store, store, store, store);
    match command {
        CategoriesCommand::List => {
            output::print_vocabulary(&review.report().context("reading the vocabulary")?);
        }
        CategoriesCommand::Rename { from, to } => {
            let renaming = review
                .rename(&from, &to)
                .with_context(|| format!("renaming `{from}` to `{to}`"))?;
            output::print_renaming(&renaming);
        }
        CategoriesCommand::Remove { name } => {
            let removal = review
                .remove(&name)
                .with_context(|| format!("forgetting `{name}`"))?;
            output::print_removal(&name, &removal);
        }
    }
    Ok(())
}

fn rules(store: &SqliteStore, command: RulesCommand) -> Result<()> {
    let manage = ManageRules::new(store, store, store);
    match command {
        RulesCommand::List => {
            output::print_rules(&manage.list().context("reading the category rules")?);
        }
        RulesCommand::Set {
            description,
            category,
        } => {
            let change = manage
                .set(&description, &category)
                .with_context(|| format!("mapping `{description}` to `{category}`"))?;
            output::print_rule_change(&change);
        }
        RulesCommand::Remove { description } => {
            if manage
                .remove(&description)
                .context("editing the category rules")?
            {
                println!("forgot \"{description}\"");
            } else {
                println!("no rule for \"{description}\"");
            }
        }
    }
    Ok(())
}

fn backup(store: &SqliteStore, database: &Path, args: BackupArgs) -> Result<()> {
    let directory = args
        .into
        .unwrap_or_else(|| database.parent().unwrap_or(Path::new(".")).to_owned());
    let now = OffsetDateTime::now_local().unwrap_or_else(|_| OffsetDateTime::now_utc());
    let written = BackupDatabase::new(store)
        .write(&directory, now)
        .with_context(|| format!("writing a backup into `{}`", directory.display()))?;
    println!("{}", written.display());
    Ok(())
}

fn today() -> Date {
    OffsetDateTime::now_local()
        .unwrap_or_else(|_| OffsetDateTime::now_utc())
        .date()
}

fn init_tracing() {
    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new(DEFAULT_LOG)),
        )
        .with_target(false)
        .without_time()
        .with_writer(std::io::stderr)
        .init();
}
