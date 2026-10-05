//! The import use case: read statement files, parse them, store the result.

use std::path::{Path, PathBuf};

use bms_domain::Source;
use rayon::prelude::*;
use thiserror::Error;

use crate::categorize::{CategorizationError, CategorizeTransactions, CategoryOutcome};
use crate::ports::{
    ParseError, ParsedStatement, ProgressReporter, ReaderError, RepositoryError, SaveOutcome,
    SkippedRecord, StatementParser, StatementReader, TransactionRepository,
};

/// Why a single statement file could not be imported.
#[derive(Debug, Error)]
pub enum StatementError {
    /// The bytes could not be obtained.
    #[error(transparent)]
    Read(#[from] ReaderError),
    /// The bytes could not be parsed.
    #[error(transparent)]
    Parse(#[from] ParseError),
}

/// Why an import could not run at all.
#[derive(Debug, Error)]
pub enum ImportError {
    /// No statement parser is registered for the requested bank.
    #[error("no parser registered for source `{0}`")]
    MissingParser(Source),
    /// The request listed no files.
    #[error("no statement files were given")]
    NoInput,
    /// Storing the parsed transactions failed.
    #[error(transparent)]
    Repository(#[from] RepositoryError),
    /// Assigning categories failed.
    #[error(transparent)]
    Categorization(#[from] CategorizationError),
}

/// What one statement file contributed.
#[derive(Debug)]
pub struct FileReport {
    /// The file that was read.
    pub path: PathBuf,
    /// Transactions parsed, or the failure that stopped the file.
    pub outcome: Result<StatementSummary, StatementError>,
}

/// Per-file parse statistics.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct StatementSummary {
    /// Number of transactions handed to storage.
    pub parsed: usize,
    /// Records recognised but unusable.
    pub skipped: Vec<SkippedRecord>,
}

/// Outcome of a whole import run.
#[derive(Debug)]
pub struct ImportReport {
    /// One entry per input file, in the order given.
    pub files: Vec<FileReport>,
    /// Transactions newly written to storage.
    pub inserted: usize,
    /// Transactions already present, skipped as duplicates.
    pub duplicates: usize,
    /// What categorisation did, when it ran.
    pub categories: Option<CategoryOutcome>,
}

impl ImportReport {
    /// Files that failed to load.
    pub fn failures(&self) -> impl Iterator<Item = (&Path, &StatementError)> {
        self.files.iter().filter_map(|file| match &file.outcome {
            Ok(_) => None,
            Err(error) => Some((file.path.as_path(), error)),
        })
    }

    /// Records skipped across every file.
    pub fn skipped(&self) -> impl Iterator<Item = (&Path, &SkippedRecord)> {
        self.files.iter().flat_map(|file| {
            // `Result::iter` yields the `Ok` value zero or one times, which
            // drops failed files without a match arm.
            file.outcome
                .iter()
                .flat_map(|summary| summary.skipped.iter())
                .map(move |record| (file.path.as_path(), record))
        })
    }

    /// Whether every file was loaded without error.
    #[must_use]
    pub fn is_complete(&self) -> bool {
        self.failures().next().is_none()
    }
}

/// The statement parsers available to an import, one per bank.
///
/// Registered at wiring time by the driving adapter, which is the only place
/// that knows the concrete parser types.
#[derive(Default)]
pub struct ParserRegistry {
    parsers: Vec<Box<dyn StatementParser>>,
}

impl ParserRegistry {
    /// An empty registry.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Register `parser`, replacing any parser for the same source.
    #[must_use]
    pub fn with(mut self, parser: Box<dyn StatementParser>) -> Self {
        let source = parser.source();
        self.parsers.retain(|existing| existing.source() != source);
        self.parsers.push(parser);
        self
    }

    /// The parser for `source`, if one is registered.
    #[must_use]
    pub fn get(&self, source: &Source) -> Option<&dyn StatementParser> {
        // Linear search over a handful of parsers beats hashing a short key.
        self.parsers
            .iter()
            .find(|parser| &parser.source() == source)
            .map(Box::as_ref)
    }
}

/// Import statement files into the transaction store.
///
/// Files are read and parsed in parallel ([`rayon`]) because parsing is CPU
/// bound and independent per file, then written in a single repository call so
/// the whole run is one storage transaction.
pub struct ImportStatements<'a> {
    reader: &'a dyn StatementReader,
    parsers: &'a ParserRegistry,
    repository: &'a dyn TransactionRepository,
    progress: &'a dyn ProgressReporter,
    categories: Option<&'a CategorizeTransactions<'a>>,
}

impl<'a> ImportStatements<'a> {
    /// Wire the use case to its ports.
    #[must_use]
    pub fn new(
        reader: &'a dyn StatementReader,
        parsers: &'a ParserRegistry,
        repository: &'a dyn TransactionRepository,
        progress: &'a dyn ProgressReporter,
    ) -> Self {
        Self {
            reader,
            parsers,
            repository,
            progress,
            categories: None,
        }
    }

    /// Categorise parsed transactions before storing them.
    ///
    /// Without this, categories are whatever the statements themselves
    /// carried, which for BankA-Bank exports is nothing.
    #[must_use]
    pub const fn with_categories(mut self, categories: &'a CategorizeTransactions<'a>) -> Self {
        self.categories = Some(categories);
        self
    }

    /// Import every file in `paths` as a statement of `source`.
    ///
    /// A file that cannot be read or parsed does not abort the run: its error
    /// is recorded in the returned [`ImportReport`] and the remaining files are
    /// still imported.
    ///
    /// # Arguments
    ///
    /// * `source` - the bank whose parser should be used
    /// * `paths` - statement files to import
    ///
    /// # Errors
    ///
    /// Returns [`ImportError::NoInput`] for an empty `paths`,
    /// [`ImportError::MissingParser`] if no parser handles `source`, and
    /// [`ImportError::Repository`] if storing the batch fails.
    pub fn execute(&self, source: Source, paths: &[PathBuf]) -> Result<ImportReport, ImportError> {
        if paths.is_empty() {
            return Err(ImportError::NoInput);
        }
        let parser = self
            .parsers
            .get(&source)
            .ok_or_else(|| ImportError::MissingParser(source.clone()))?;

        self.progress
            .start(paths.len() as u64, &format!("parsing {source} statements"));
        let parsed: Vec<(PathBuf, Result<ParsedStatement, StatementError>)> = paths
            .par_iter()
            .map(|path| {
                let outcome = self.load(parser, path);
                self.progress.advance(&path.display().to_string());
                (path.clone(), outcome)
            })
            .collect();
        self.progress
            .finish(&format!("parsed {} file(s)", paths.len()));

        // Collect into one batch so storage sees a single atomic write.
        let total: usize = parsed
            .iter()
            .map(|(_, outcome)| {
                outcome
                    .as_ref()
                    .map_or(0, |parsed| parsed.transactions.len())
            })
            .sum();
        let mut batch = Vec::with_capacity(total);
        let mut files = Vec::with_capacity(parsed.len());
        for (path, outcome) in parsed {
            let outcome = outcome.map(|parsed| {
                let summary = StatementSummary {
                    parsed: parsed.transactions.len(),
                    skipped: parsed.skipped,
                };
                batch.extend(parsed.transactions);
                summary
            });
            files.push(FileReport { path, outcome });
        }

        // Categorisation may ask questions on the terminal, so it runs between
        // the two progress bars rather than under one.
        let categories = match self.categories {
            Some(categorize) => Some(categorize.apply(&mut batch)?),
            None => None,
        };

        self.progress
            .start(batch.len() as u64, "storing transactions");
        let SaveOutcome {
            inserted,
            duplicates,
        } = self.repository.save_all(&batch)?;
        self.progress
            .finish(&format!("stored {inserted} new transaction(s)"));

        Ok(ImportReport {
            files,
            inserted,
            duplicates,
            categories,
        })
    }

    /// Read and parse a single file.
    ///
    /// # Errors
    ///
    /// Returns [`StatementError`] if the file cannot be read or parsed.
    fn load(
        &self,
        parser: &dyn StatementParser,
        path: &Path,
    ) -> Result<ParsedStatement, StatementError> {
        let bytes = self.reader.read(path)?;
        Ok(parser.parse(&bytes)?)
    }
}

#[cfg(test)]
mod tests {
    use bms_domain::{Currency, Money, Transaction};
    use time::macros::datetime;

    use super::*;
    use crate::ports::{ParsedStatement, SilentProgress, TransactionQuery};
    use crate::testing::FakeTransactionRepository;

    /// Reader backed by an in-memory map from path to bytes.
    struct StubReader(Vec<(PathBuf, Vec<u8>)>);

    impl StatementReader for StubReader {
        fn read(&self, path: &Path) -> Result<Vec<u8>, ReaderError> {
            self.0
                .iter()
                .find(|(candidate, _)| candidate == path)
                .map(|(_, bytes)| bytes.clone())
                .ok_or_else(|| ReaderError::Unavailable {
                    location: path.display().to_string(),
                    detail: "not stubbed".to_owned(),
                })
        }
    }

    /// Parser that emits one transaction per byte of input.
    struct StubParser(Source);

    impl StatementParser for StubParser {
        fn source(&self) -> Source {
            self.0.clone()
        }

        fn parse(&self, bytes: &[u8]) -> Result<ParsedStatement, ParseError> {
            if bytes.first() == Some(&b'!') {
                return Err(ParseError::Empty);
            }
            let currency = Currency::new("EUR").expect("valid code");
            let transactions = bytes
                .iter()
                .map(|byte| {
                    Transaction::builder(
                        self.0.clone(),
                        datetime!(2026-07-18 9:52:26),
                        Money::from_minor_units(i64::from(*byte), currency),
                        format!("row {byte}"),
                    )
                    .build()
                })
                .collect();
            Ok(ParsedStatement {
                transactions,
                skipped: vec![SkippedRecord::new("junk", "stub skip")],
            })
        }
    }

    fn registry() -> ParserRegistry {
        ParserRegistry::new().with(Box::new(StubParser(Source::sample())))
    }

    #[test]
    fn imports_every_file_into_one_batch() {
        let reader = StubReader(vec![
            (PathBuf::from("a.csv"), b"ab".to_vec()),
            (PathBuf::from("b.csv"), b"c".to_vec()),
        ]);
        let repository = FakeTransactionRepository::new();
        let parsers = registry();
        let import = ImportStatements::new(&reader, &parsers, &repository, &SilentProgress);

        let report = import
            .execute(
                Source::sample(),
                &[PathBuf::from("a.csv"), PathBuf::from("b.csv")],
            )
            .expect("stubs succeed");

        assert_eq!(report.inserted, 3);
        assert_eq!(report.duplicates, 0);
        assert!(report.is_complete());
        assert_eq!(report.skipped().count(), 2);
        assert!(report.categories.is_none(), "no categoriser was configured");
        assert_eq!(repository.stored().len(), 3);
    }

    #[test]
    fn re_importing_reports_duplicates() {
        let reader = StubReader(vec![(PathBuf::from("a.csv"), b"ab".to_vec())]);
        let repository = FakeTransactionRepository::new();
        let parsers = registry();
        let import = ImportStatements::new(&reader, &parsers, &repository, &SilentProgress);

        let first = import
            .execute(Source::sample(), &[PathBuf::from("a.csv")])
            .expect("first run");
        let second = import
            .execute(Source::sample(), &[PathBuf::from("a.csv")])
            .expect("second run");

        assert_eq!((first.inserted, first.duplicates), (2, 0));
        assert_eq!((second.inserted, second.duplicates), (0, 2));
    }

    #[test]
    fn a_failing_file_does_not_stop_the_others() {
        let reader = StubReader(vec![
            (PathBuf::from("good.csv"), b"a".to_vec()),
            (PathBuf::from("bad.csv"), b"!".to_vec()),
        ]);
        let repository = FakeTransactionRepository::new();
        let parsers = registry();
        let import = ImportStatements::new(&reader, &parsers, &repository, &SilentProgress);

        let report = import
            .execute(
                Source::sample(),
                &[
                    PathBuf::from("good.csv"),
                    PathBuf::from("bad.csv"),
                    PathBuf::from("missing.csv"),
                ],
            )
            .expect("run completes");

        assert_eq!(report.inserted, 1);
        assert!(!report.is_complete());
        let failures: Vec<_> = report.failures().map(|(path, _)| path.to_owned()).collect();
        assert_eq!(
            failures,
            vec![PathBuf::from("bad.csv"), PathBuf::from("missing.csv")]
        );
    }

    #[test]
    fn rejects_empty_input_and_unknown_sources() {
        let reader = StubReader(Vec::new());
        let repository = FakeTransactionRepository::new();
        let parsers = registry();
        let import = ImportStatements::new(&reader, &parsers, &repository, &SilentProgress);

        assert!(matches!(
            import.execute(Source::sample(), &[]),
            Err(ImportError::NoInput)
        ));
        assert!(matches!(
            import.execute(Source::demo(), &[PathBuf::from("a.txt")]),
            Err(ImportError::MissingParser(source)) if source == Source::demo()
        ));
    }

    #[test]
    fn categories_are_assigned_before_storing() {
        use crate::categorize::CategorizeTransactions;
        use crate::ports::CategoryAnswer;
        use crate::testing::{FakeRuleRepository, FakeVocabulary, ScriptedPrompt};

        let reader = StubReader(vec![(PathBuf::from("a.csv"), b"a".to_vec())]);
        let repository = FakeTransactionRepository::new();
        let rules = FakeRuleRepository::default();
        let vocabulary = FakeVocabulary::default();
        let prompt = ScriptedPrompt::new(vec![CategoryAnswer::Category("Кафе".to_owned())]);
        let categorize = CategorizeTransactions::new(&rules, &vocabulary, &repository, &prompt);
        let parsers = registry();
        let import = ImportStatements::new(&reader, &parsers, &repository, &SilentProgress)
            .with_categories(&categorize);

        let report = import
            .execute(Source::sample(), &[PathBuf::from("a.csv")])
            .expect("stubs succeed");

        let categories = report.categories.expect("the categoriser ran");
        assert_eq!(categories.learned.len(), 1);
        assert!(categories.is_complete());
        // The category is stored with the transaction, not applied afterwards.
        assert_eq!(repository.stored()[0].category(), Some("Кафе"));
        assert!(
            repository
                .list(&TransactionQuery::default())
                .expect("listable")[0]
                .category()
                .is_some()
        );
    }
}
