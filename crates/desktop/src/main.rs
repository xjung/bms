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
#[cfg(any(windows, test))]
mod port;
#[cfg(any(windows, test))]
mod theme;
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

    use crate::{arguments, port, window};

    /// The folder this account's money lives in, under `%LOCALAPPDATA%`.
    ///
    /// Per user and always writable, and the backups land beside the database
    /// — which is why `Backup DB` on the page answers with the path it wrote.
    const FOLDER: &str = "bms";

    /// The database inside it.
    const DATABASE: &str = "bms.sqlite";

    /// Where the window's last size is written, beside the database.
    const SHAPE: &str = "window.txt";

    /// Where the webview keeps its own files, beside the database.
    ///
    /// Cookies, caches, local storage: WebView2 writes these somewhere whatever
    /// it is told, and told nothing it writes them next to the executable.
    const PROFILE: &str = "webview";

    /// Where the port the server answered on is written, beside the database.
    ///
    /// What the page keeps in that profile — the theme, the filters it was last
    /// left under — belongs to an origin, and an origin is a scheme, a host and
    /// a port. So the port is remembered too, and asked for again next time;
    /// otherwise the files above are kept faithfully for a page that is a
    /// stranger every run.
    const PORT: &str = "port.txt";

    /// Where the theme the page was last in is written, beside the database.
    ///
    /// Not so the page can be told what to be — it remembers that itself — but
    /// so the window knows what colour to be during the second before there is
    /// a page in it at all.
    const THEME: &str = "theme.txt";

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

        // Beside the database, because that is this program's folder — and
        // because a window size is worth exactly as much as the folder it was
        // remembered in.
        let kept = window::Remembered {
            shape: &database.with_file_name(SHAPE),
            profile: &database.with_file_name(PROFILE),
            theme: &database.with_file_name(THEME),
        };
        let noted = database.with_file_name(PORT);

        let remembered = port::read(&noted);
        let (says, listening) = mpsc::channel();
        let serving = database.clone();
        thread::Builder::new()
            .name("bms-web".to_owned())
            .spawn(move || serve(&serving, remembered, offset, &says))
            .context("starting the server thread")?;

        let port = started(&listening)?;
        // Written down once, on the run that had nothing to ask for. A later
        // run that could not have the port it asked for — something else was
        // on it that minute — leaves the note alone rather than settling, so
        // the run after it asks for the same one again. A note that cannot be
        // written costs a page that has forgotten its theme, which is not worth
        // stopping a program over.
        if remembered.is_none() {
            let _ = port::write(&noted, port);
        }
        window::show(&format!("http://127.0.0.1:{port}/"), &kept)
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
    fn serve(
        database: &Path,
        remembered: Option<u16>,
        offset: UtcOffset,
        says: &Sender<Result<u16, String>>,
    ) {
        let outcome = tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .build()
            .context("starting the runtime")
            .and_then(|runtime| {
                runtime.block_on(async {
                    let store = SqliteStore::open(database)
                        .with_context(|| format!("opening {}", database.display()))?;
                    let state = AppState::new(store, database.to_path_buf(), offset);

                    let listener = listen(remembered).await.context("listening on loopback")?;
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

    /// Listen on loopback: on `remembered` if it is still free, and otherwise
    /// on whatever the operating system has.
    ///
    /// The first run has nothing remembered and takes port zero, because the
    /// operating system knows which ports are free better than any search of
    /// ours. Every run after it asks for that same port, so that the page keeps
    /// the origin — and with it the theme and the filters — it had last time.
    /// Asking is all it does: a port somebody else is on this minute is a run
    /// on another one, not a program that will not start.
    async fn listen(remembered: Option<u16>) -> std::io::Result<tokio::net::TcpListener> {
        let loopback = |port| SocketAddr::from((Ipv4Addr::LOCALHOST, port));
        if let Some(port) = remembered
            && let Ok(listener) = tokio::net::TcpListener::bind(loopback(port)).await
        {
            return Ok(listener);
        }
        tokio::net::TcpListener::bind(loopback(0)).await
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
