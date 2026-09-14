//! File system adapter for the [`StatementReader`] port.

use std::path::Path;

use bms_app::{ReaderError, StatementReader};

/// Reads statements from the local file system.
#[derive(Debug, Clone, Copy, Default)]
pub struct FileStatementReader;

impl FileStatementReader {
    /// A ready to use reader.
    #[must_use]
    pub const fn new() -> Self {
        Self
    }
}

impl StatementReader for FileStatementReader {
    /// Read the whole file into memory.
    ///
    /// Statements are a few hundred kilobytes at most, so they are read in one
    /// call instead of streamed; both parsers need random access to the whole
    /// document anyway.
    fn read(&self, path: &Path) -> Result<Vec<u8>, ReaderError> {
        let bytes = std::fs::read(path).map_err(|error| ReaderError::Unavailable {
            location: path.display().to_string(),
            detail: error.to_string(),
        })?;
        if bytes.is_empty() {
            return Err(ReaderError::Empty(path.display().to_string()));
        }
        Ok(bytes)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reports_missing_and_empty_files() {
        let reader = FileStatementReader::new();
        let missing = reader.read(Path::new("does-not-exist.csv"));
        assert!(matches!(missing, Err(ReaderError::Unavailable { .. })));

        let empty = std::env::temp_dir().join("bms-empty-statement.csv");
        std::fs::write(&empty, b"").expect("the temporary directory is writable");
        assert!(matches!(reader.read(&empty), Err(ReaderError::Empty(_))));
        std::fs::remove_file(&empty).expect("the fixture was just created");
    }

    #[test]
    fn reads_bytes_verbatim() {
        let path = std::env::temp_dir().join("bms-statement.txt");
        std::fs::write(&path, [0xc8, 0xec, 0xff]).expect("the temporary directory is writable");
        assert_eq!(
            FileStatementReader::new()
                .read(&path)
                .expect("the file exists"),
            vec![0xc8, 0xec, 0xff]
        );
        std::fs::remove_file(&path).expect("the fixture was just created");
    }
}
