//! Importing a statement the browser sent, through the same use case the
//! command line runs.
//!
//! [`bms_app::ImportStatements`] reads its files through the [`StatementReader`] port,
//! by path. An upload has no path, so this module implements that port over
//! the bytes that arrived: the "paths" are the names the browser gave, and
//! nothing is written to a temporary file to be forgotten about later.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use bms_app::{ReaderError, StatementReader};

/// Statements that arrived in one request, by the name the browser gave them.
#[derive(Debug, Default)]
pub struct UploadedStatements {
    /// File name to contents.
    files: HashMap<PathBuf, Vec<u8>>,
}

impl UploadedStatements {
    /// Keep one uploaded file.
    pub fn add(&mut self, name: PathBuf, bytes: Vec<u8>) {
        self.files.insert(name, bytes);
    }

    /// The names, which is what the use case is asked to import.
    #[must_use]
    pub fn names(&self) -> Vec<PathBuf> {
        let mut names: Vec<PathBuf> = self.files.keys().cloned().collect();
        names.sort();
        names
    }

    /// Whether anything was uploaded.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.files.is_empty()
    }
}

impl StatementReader for UploadedStatements {
    fn read(&self, path: &Path) -> Result<Vec<u8>, ReaderError> {
        let location = path.display().to_string();
        let bytes = self
            .files
            .get(path)
            .ok_or_else(|| ReaderError::Unavailable {
                location: location.clone(),
                detail: "the upload did not include this file".to_owned(),
            })?;
        if bytes.is_empty() {
            return Err(ReaderError::Empty(location));
        }
        Ok(bytes.clone())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_uploaded_file_is_read_back_by_its_name() {
        let mut uploaded = UploadedStatements::default();
        uploaded.add(PathBuf::from("statement.csv"), b"rows".to_vec());

        assert_eq!(uploaded.names(), [PathBuf::from("statement.csv")]);
        assert_eq!(
            uploaded.read(Path::new("statement.csv")).expect("readable"),
            b"rows"
        );
    }

    #[test]
    fn a_name_nobody_uploaded_is_unavailable_rather_than_empty() {
        let uploaded = UploadedStatements::default();

        let error = uploaded
            .read(Path::new("statement.csv"))
            .expect_err("nothing was uploaded");

        assert!(matches!(error, ReaderError::Unavailable { .. }));
        assert!(uploaded.is_empty());
    }

    #[test]
    fn an_empty_file_is_reported_as_empty() {
        let mut uploaded = UploadedStatements::default();
        uploaded.add(PathBuf::from("statement.csv"), Vec::new());

        let error = uploaded
            .read(Path::new("statement.csv"))
            .expect_err("an empty statement is unusable");

        assert!(matches!(error, ReaderError::Empty(_)));
    }
}
