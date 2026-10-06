//! bms for Windows: the server and the page in one window.
//!
//! One process. The server runs on a thread of its own, bound to a port the
//! operating system picks, and the window shows the page it serves. There is no
//! console, nothing to install, nothing left listening: closing the window ends
//! the program, and the program is the server.
//!
//! The database lives in `%LOCALAPPDATA%\bms`, and nothing is asked about it:
//! a program that holds one person's own records on one person's own machine
//! has somewhere obvious to put them. `--db <path>` uses another for a run.
//!
//! On anything but Windows this is a program that says so: the command line is
//! read and tested everywhere, because that is a decision, but a window is not
//! something a headless Linux box has.

// A window, not a console: a black box behind it was the whole complaint.
#![cfg_attr(windows, windows_subsystem = "windows")]

// The deciding is what the tests exercise, so it is built wherever they run;
// the rest exists only where it could do anything.
#[cfg(any(windows, test))]
mod arguments;
#[cfg(any(windows, test))]
mod geometry;
#[cfg(windows)]
mod window;

#[cfg(windows)]
mod desktop {
    use std::net::{Ipv4Addr, SocketAddr};
    use std::path::{Path, PathBuf};
    use std::sync::mpsc::{self, Receiver, Sender};
    use std::time::Duration;
    use std::{env, fs, thread};

    use anyhow::{Context, Result, bail};
    use bms_adapters::SqliteStore;
    use bms_web::AppState;
    use time::UtcOffset;

    use crate::{arguments, window};

    /// The folder this account's money lives in, under `%LOCALAPPDATA%`.
    ///
    /// Per user and always writable, and the backups land beside the database
    /// — which is why `Backup DB` on the page answers with the path it wrote.
    const FOLDER: &str = "bms";

    /// The database inside it.
    const DATABASE: &str = "bms.sqlite";

    /// Where the window's last size is written, beside the database.
    const SHAPE: &str = "window.txt";

    /// How long the window waits for the server to say which port it took.
    ///
    /// Opening a database and applying migrations is the slow part, and it is
    /// measured in milliseconds; this is the length of a failure nobody has
    /// thought of yet.
    const STARTING: Duration = Duration::from_secs(20);

    /// Run the program.
    ///
    /// # Errors
    ///
    /// Returns whatever stopped it from showing a window: a folder that cannot
    /// be made, a database that cannot be opened, a webview that will not start.
    pub fn run() -> Result<()> {
        // First, before any thread exists: `time` refuses to read the machine's
        // time zone from a program that already has threads, and a backup named
        // in UTC would be named for the wrong day half the evening.
        let offset = UtcOffset::current_local_offset().unwrap_or(UtcOffset::UTC);

        let database = database()?;
        if let Some(folder) = database.parent() {
            fs::create_dir_all(folder).with_context(|| format!("creating {}", folder.display()))?;
        }

        let (says, listening) = mpsc::channel();
        let serving = database.clone();
        thread::Builder::new()
            .name("bms-web".to_owned())
            .spawn(move || serve(&serving, offset, &says))
            .context("starting the server thread")?;

        let port = started(&listening)?;
        // Beside the database, because that is this program's folder — and
        // because a window size is worth exactly as much as the folder it was
        // remembered in.
        let shape = database.with_file_name(SHAPE);
        window::show(&format!("http://127.0.0.1:{port}/"), &shape)
    }

    /// Wait for the server to say which port it is answering on.
    fn started(listening: &Receiver<Result<u16, String>>) -> Result<u16> {
        match listening.recv_timeout(STARTING) {
            Ok(Ok(port)) => Ok(port),
            // The thread reached a failure and said what it was.
            Ok(Err(reason)) => bail!(reason),
            // It said nothing at all, which means it is gone: a panic, or a
            // runtime that would not start.
            Err(_) => bail!(
                "the server did not start within {} seconds",
                STARTING.as_secs()
            ),
        }
    }

    /// Serve `database` until the process ends, saying which port it took.
    ///
    /// Runs on its own thread with a runtime of its own, because rusqlite is
    /// synchronous and every request hands its work to `spawn_blocking`.
    fn serve(database: &Path, offset: UtcOffset, says: &Sender<Result<u16, String>>) {
        let outcome = tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .build()
            .context("starting the runtime")
            .and_then(|runtime| {
                runtime.block_on(async {
                    let store = SqliteStore::open(database)
                        .with_context(|| format!("opening {}", database.display()))?;
                    let state = AppState::new(store, database.to_path_buf(), offset);

                    // Port zero: the operating system knows which ports are
                    // free better than any search of ours, and nobody outside
                    // this program ever needs to know which one it picked.
                    let listener =
                        tokio::net::TcpListener::bind(SocketAddr::from((Ipv4Addr::LOCALHOST, 0)))
                            .await
                            .context("listening on loopback")?;
                    let port = listener.local_addr().context("asking for the port")?.port();
                    // Told before serving starts, so the window opens on a
                    // server that is already answering.
                    let _ = says.send(Ok(port));

                    bms_web::serve(listener, state).await.context("serving")
                })
            });
        if let Err(error) = outcome {
            let _ = says.send(Err(format!("{error:#}")));
        }
    }

    /// The database to open: the one named on the command line, or the one
    /// this account keeps.
    fn database() -> Result<PathBuf> {
        if let Some(named) = arguments::database(env::args().skip(1)) {
            return Ok(named);
        }
        let local =
            env::var("LOCALAPPDATA").context("Windows did not say where LOCALAPPDATA is")?;
        Ok(Path::new(&local).join(FOLDER).join(DATABASE))
    }

    /// Say what went wrong, where there is no console to say it in.
    pub fn complain(error: &anyhow::Error) {
        rfd::MessageDialog::new()
            .set_level(rfd::MessageLevel::Error)
            .set_title("bms")
            .set_description(format!("{error:#}"))
            .show();
    }
}

/// Open the window, or say why there is not one.
#[cfg(windows)]
fn main() {
    if let Err(error) = desktop::run() {
        desktop::complain(&error);
        std::process::exit(1);
    }
}

/// Say what this is, where it cannot be what it is.
#[cfg(not(windows))]
fn main() {
    eprintln!(
        "bms-desktop is the Windows front door for bms; on this machine, run the \
         server directly:\n    bms-web --db bms.sqlite"
    );
}
