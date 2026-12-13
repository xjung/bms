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

const DEFAULT_LOG: &str = "info";

#[derive(Debug, Parser)]
#[command(name = "bms-web", version, about, long_about = None)]
struct Cli {
    /// Path of the SQLite database; it is created if missing, and kept in
    /// the system's data directory unless this says otherwise —
    /// `~/.local/share/bms/bms.sqlite` on Linux, `%LOCALAPPDATA%\bms\bms.sqlite`
    /// on Windows.
    #[arg(
        long,
        env = "BMS_DB",
        default_value_os_t = bms_adapters::default_database(),
        value_name = "PATH"
    )]
    db: PathBuf,

    #[arg(long, env = "BMS_ADDR", default_value = "127.0.0.1:8642")]
    addr: SocketAddr,
}

fn main() -> Result<()> {
    init_tracing();
    let cli = Cli::parse();
    if let Some(folder) = cli.db.parent() {
        std::fs::create_dir_all(folder)
            .with_context(|| format!("creating {}", folder.display()))?;
    }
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

async fn shutdown() {
    let _ = tokio::signal::ctrl_c().await;
    tracing::info!("stopping");
}

fn init_tracing() {
    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new(DEFAULT_LOG)),
        )
        .with_target(false)
        .with_writer(std::io::stderr)
        .init();
}
