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

#![cfg_attr(windows, windows_subsystem = "windows")]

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

    const FOLDER: &str = "bms";

    const DATABASE: &str = "bms.sqlite";

    const SHAPE: &str = "window.txt";

    const PROFILE: &str = "webview";

    const PORT: &str = "port.txt";

    const THEME: &str = "theme.txt";

    const STARTING: Duration = Duration::from_secs(20);

    pub fn run() -> Result<()> {
        let offset = UtcOffset::current_local_offset().unwrap_or(UtcOffset::UTC);

        let database = database()?;
        if let Some(folder) = database.parent() {
            fs::create_dir_all(folder).with_context(|| format!("creating {}", folder.display()))?;
        }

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
        if remembered.is_none() {
            let _ = port::write(&noted, port);
        }
        window::show(&format!("http://127.0.0.1:{port}/"), &kept)
    }

    fn started(listening: &Receiver<Result<u16, String>>) -> Result<u16> {
        match listening.recv_timeout(STARTING) {
            Ok(Ok(port)) => Ok(port),
            Ok(Err(reason)) => bail!(reason),
            Err(_) => bail!(
                "the server did not start within {} seconds",
                STARTING.as_secs()
            ),
        }
    }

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
                    let _ = says.send(Ok(port));

                    bms_web::serve(listener, state).await.context("serving")
                })
            });
        if let Err(error) = outcome {
            let _ = says.send(Err(format!("{error:#}")));
        }
    }

    async fn listen(remembered: Option<u16>) -> std::io::Result<tokio::net::TcpListener> {
        let loopback = |port| SocketAddr::from((Ipv4Addr::LOCALHOST, port));
        if let Some(port) = remembered
            && let Ok(listener) = tokio::net::TcpListener::bind(loopback(port)).await
        {
            return Ok(listener);
        }
        tokio::net::TcpListener::bind(loopback(0)).await
    }

    fn database() -> Result<PathBuf> {
        if let Some(named) = arguments::database(env::args().skip(1)) {
            return Ok(named);
        }
        let local =
            env::var("LOCALAPPDATA").context("Windows did not say where LOCALAPPDATA is")?;
        Ok(Path::new(&local).join(FOLDER).join(DATABASE))
    }

    pub fn complain(error: &anyhow::Error) {
        rfd::MessageDialog::new()
            .set_level(rfd::MessageLevel::Error)
            .set_title("bms")
            .set_description(format!("{error:#}"))
            .show();
    }
}

#[cfg(windows)]
fn main() {
    if let Err(error) = desktop::run() {
        desktop::complain(&error);
        std::process::exit(1);
    }
}

#[cfg(not(windows))]
fn main() {
    eprintln!(
        "bms-desktop is the Windows front door for bms; on this machine, run the \
         server directly:\n    bms-web --db bms.sqlite"
    );
}
