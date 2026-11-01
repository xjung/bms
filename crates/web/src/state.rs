//! Shared state, and the one way handlers are allowed to touch the database.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use bms_adapters::SqliteStore;
use time::{OffsetDateTime, UtcOffset};

use crate::error::AppError;

/// What every handler is given.
#[derive(Clone)]
pub struct AppState {
    store: Arc<SqliteStore>,
    database: Arc<PathBuf>,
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

    /// Run `work` against the store on a blocking thread, as one transaction.
    ///
    /// A use case that writes in several statements — releasing a row, or
    /// re-deciding the history after a rule changes — is one decision, and
    /// this makes it one write: everything the closure stores lands together
    /// or not at all. Reading stays on [`Self::query`], and so does loading
    /// rates, whose days are stored one at a time on purpose while the
    /// requests to the rate site happen between them.
    ///
    /// # Errors
    ///
    /// Returns whatever `work` returns, [`AppError::Task`] if the thread
    /// carrying it panicked, and [`AppError::Repository`] if the transaction
    /// itself cannot be begun or committed.
    pub async fn transact<T, F>(&self, work: F) -> Result<T, AppError>
    where
        F: FnOnce(&SqliteStore) -> Result<T, AppError> + Send + 'static,
        T: Send + 'static,
    {
        let store = Arc::clone(&self.store);
        tokio::task::spawn_blocking(move || store.transactionally(|tx| work(tx))).await?
    }
}
