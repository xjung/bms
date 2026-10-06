//! Driving adapter: the server as a command.
//!
//! Nothing here decides anything about money, and nothing here decides what a
//! route does either: [`bms_web::router`] is the server, and this is one of the
//! two ways to run it.

use std::net::SocketAddr;
use std::path::PathBuf;

use anyhow::{Context, Result};
use bms_adapters::SqliteStore;
use bms_web::{AppState, router};
use clap::Parser;
use time::UtcOffset;
use tracing_subscriber::EnvFilter;

/// Default log level; raise it with `RUST_LOG=debug`.
const DEFAULT_LOG: &str = "info";

/// Serve the budget database over a local web interface.
#[derive(Debug, Parser)]
#[command(name = "bms-web", version, about, long_about = None)]
struct Cli {
    /// Path of the SQLite database; it is created if missing.
    #[arg(
        long,
        env = "BMS_DB",
        default_value = "bms.sqlite",
        value_name = "PATH"
    )]
    db: PathBuf,

    /// Address to listen on.
    ///
    /// The default is loopback on purpose: the database is a person's whole
    /// financial history and this server asks nobody who they are.
    #[arg(long, env = "BMS_ADDR", default_value = "127.0.0.1:8642")]
    addr: SocketAddr,
}

fn main() -> Result<()> {
    init_tracing();
    let cli = Cli::parse();
    // Read before the runtime exists: `time` will not read the time zone from
    // a program that already has threads, and a backup is named for the hour
    // a person took it.
    let offset = UtcOffset::current_local_offset().unwrap_or(UtcOffset::UTC);
    let store = SqliteStore::open(&cli.db)
        .with_context(|| format!("opening database `{}`", cli.db.display()))?;
    let state = AppState::new(store, cli.db.clone(), offset);

    tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .context("starting the runtime")?
        .block_on(serve(state, cli.addr))
}

/// Listen on `addr` until the terminal asks the server to stop.
///
/// # Errors
///
/// Returns an error if the address cannot be bound.
async fn serve(state: AppState, addr: SocketAddr) -> Result<()> {
    let listener = tokio::net::TcpListener::bind(addr)
        .await
        .with_context(|| format!("listening on {addr}"))?;
    tracing::info!("bms is at http://{addr}");

    axum::serve(listener, router(state))
        .with_graceful_shutdown(shutdown())
        .await
        .context("serving")
}

/// Resolve when the terminal asks the server to stop.
async fn shutdown() {
    let _ = tokio::signal::ctrl_c().await;
    tracing::info!("stopping");
}

/// Send diagnostics to standard error, as the command line does.
fn init_tracing() {
    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new(DEFAULT_LOG)),
        )
        .with_target(false)
        .with_writer(std::io::stderr)
        .init();
}
