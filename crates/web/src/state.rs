//! Shared state, and the one way handlers are allowed to touch the database.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use bms_adapters::SqliteStore;
use time::{OffsetDateTime, UtcOffset};

use crate::error::AppError;

/// What every handler is given.
#[derive(Clone)]
pub struct AppState {
    /// The store, shared by every request; `rusqlite` serialises access to it
    /// behind its own lock.
    store: Arc<SqliteStore>,
    /// Where that store lives, which is where a backup is written.
    database: Arc<PathBuf>,
    /// The time zone of the machine, read before any thread was spawned.
    ///
    /// `time` refuses to read it from a running multi-threaded program, and a
    /// backup named in UTC would be named for the wrong day half the evening.
    offset: UtcOffset,
}

impl AppState {
    /// Wire the state to an open store.
    #[must_use]
    pub fn new(store: SqliteStore, database: PathBuf, offset: UtcOffset) -> Self {
        Self {
            store: Arc::new(store),
            database: Arc::new(database),
            offset,
        }
    }

    /// The directory the database sits in.
    #[must_use]
    pub fn directory(&self) -> PathBuf {
        self.database
            .parent()
            .unwrap_or_else(|| Path::new("."))
            .to_owned()
    }

    /// Now, as the clock on this machine reads it.
    #[must_use]
    pub fn now(&self) -> OffsetDateTime {
        OffsetDateTime::now_utc().to_offset(self.offset)
    }

    /// Run `work` against the store on a blocking thread.
    ///
    /// SQLite is synchronous and the connection sits behind a mutex, so a
    /// query on the reactor would stall every other request for as long as it
    /// took. This is the only door to the store, so that cannot happen by
    /// accident.
    ///
    /// # Errors
    ///
    /// Returns whatever `work` returns, and [`AppError::Task`] if the thread
    /// carrying it panicked.
    pub async fn query<T, F>(&self, work: F) -> Result<T, AppError>
    where
        F: FnOnce(&SqliteStore) -> Result<T, AppError> + Send + 'static,
        T: Send + 'static,
    {
        let store = Arc::clone(&self.store);
        tokio::task::spawn_blocking(move || work(&store)).await?
    }
}
