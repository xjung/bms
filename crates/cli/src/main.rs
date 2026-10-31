//! Driving adapter: the `bms` command line interface.
//!
//! This is the only place that knows both the application layer and the
//! concrete adapters. It parses arguments, wires the ports to their SQLite,
//! file system and terminal implementations, runs a use case and renders the
//! result.

mod cli;
mod output;
mod progress;

use std::path::Path;
use std::process::ExitCode;

use anyhow::{Context, Result};
use bms_adapters::{
    WorkbookXlsxParser, CardCsvParser, FileStatementReader, SheetXlsxParser, SqliteStore,
    WalletCsvParser,
};
use bms_app::{
    BackupDatabase, CategorizeTransactions, ImportStatements, ManageRules, ParserRegistry,
    QueryTransactions, ReviewCategories, SummaryQuery, TransactionRepository,
};
use bms_domain::Matching;
use clap::Parser;
use time::OffsetDateTime;
use tracing_subscriber::EnvFilter;

use crate::cli::{
    BackupArgs, CategoriesCommand, Cli, Command, ImportArgs, ListArgs, RulesCommand, SummaryArgs,
};
use crate::progress::TerminalProgress;

const DEFAULT_LOG: &str = "info";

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
    let store = SqliteStore::open(&cli.db)
        .with_context(|| format!("opening database `{}`", cli.db.display()))?;

    match cli.command {
        Command::Import(args) => import(&store, args),
        Command::List(args) => list(&store, args).map(|()| true),
        Command::Summary(args) => summary(&store, args).map(|()| true),
        Command::Categories(command) => categories(&store, command).map(|()| true),
        Command::Rules(command) => rules(&store, command).map(|()| true),
        Command::Backup(args) => backup(&store, &cli.db, args).map(|()| true),
    }
}

fn import(store: &SqliteStore, args: ImportArgs) -> Result<bool> {
    let reader = FileStatementReader::new();
    let parsers = ParserRegistry::new()
        .with(Box::new(WalletCsvParser::new()))
        .with(Box::new(CardCsvParser::new()))
        .with(Box::new(SheetXlsxParser::new()))
        .with(Box::new(WorkbookXlsxParser::new()));
    let progress = TerminalProgress::new();

    let categorize = CategorizeTransactions::new(store, store);

    let report = ImportStatements::new(&reader, &parsers, store, &progress)
        .with_categories(&categorize)
        .execute(args.source, &args.files)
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
            condition,
        } => {
            let change = manage
                .set(&description, &category, matching(condition))
                .with_context(|| format!("mapping `{description}` to `{category}`"))?;
            output::print_rule_change(&change);
        }
        RulesCommand::Remove {
            description,
            condition,
        } => {
            if manage
                .remove(&description, matching(condition))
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

const fn matching(condition: bool) -> Matching {
    if condition {
        Matching::Condition
    } else {
        Matching::Literal
    }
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
