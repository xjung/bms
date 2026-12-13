//! Persistence adapters: the SQLite store, and where it lives by default.

pub mod sqlite;

pub use sqlite::SqliteStore;

use std::path::PathBuf;

/// Where the database lives when nobody names one: the operating system's
/// per-user data directory — `~/.local/share/bms/bms.sqlite` on Linux,
/// `%LOCALAPPDATA%\bms\bms.sqlite` on Windows, `~/Library/Application
/// Support/bms/bms.sqlite` on macOS — so every front door opens the same
/// file without being told. A machine that will not say where its data
/// directory is gets a `bms` folder in the working directory.
#[must_use]
pub fn default_database() -> PathBuf {
    let data = dirs::data_local_dir().unwrap_or_else(|| PathBuf::from("."));
    data.join("bms").join("bms.sqlite")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_default_is_a_bms_folder_holding_one_named_database() {
        let default = default_database();
        assert_eq!(
            default.file_name(),
            Some(std::ffi::OsStr::new("bms.sqlite"))
        );
        let folder = default.parent().expect("a file has a folder");
        assert_eq!(folder.file_name(), Some(std::ffi::OsStr::new("bms")));
    }
}
