//! The import use case: read statement files, parse them, store the result.

use std::path::{Path, PathBuf};

use rayon::prelude::*;
use thiserror::Error;

use crate::categorize::{CategorizationError, CategorizeTransactions, CategoryOutcome};
use crate::ports::{
    ImportPlan, ParseError, ParsedStatement, ProgressReporter, ReaderError, RepositoryError,
    SaveOutcome, SkippedRecord, StatementParser, StatementReader, TransactionRepository,
};

/// Settings key holding the sources an import may record rows under, one per
/// line, chosen in the Settings dialog.
pub const SOURCES: &str = "sources";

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
    /// The plan cannot import anything: a mandatory field is unmatched.
    #[error("{0}")]
    InvalidMapping(String),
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

/// Import statement files into the transaction store.
///
/// Files are read and parsed in parallel ([`rayon`]) because parsing is CPU
/// bound and independent per file, then written in a single repository call so
/// the whole run is one storage transaction.
pub struct ImportStatements<'a> {
    reader: &'a dyn StatementReader,
    parser: &'a dyn StatementParser,
    repository: &'a dyn TransactionRepository,
    progress: &'a dyn ProgressReporter,
    categories: Option<&'a CategorizeTransactions<'a>>,
}

impl<'a> ImportStatements<'a> {
    /// Wire the use case to its ports.
    #[must_use]
    pub fn new(
        reader: &'a dyn StatementReader,
        parser: &'a dyn StatementParser,
        repository: &'a dyn TransactionRepository,
        progress: &'a dyn ProgressReporter,
    ) -> Self {
        Self {
            reader,
            parser,
            repository,
            progress,
            categories: None,
        }
    }

    /// Categorise parsed transactions before storing them.
    ///
    /// Without this, categories are whatever the statements themselves
    /// carried, which for many exports is nothing.
    #[must_use]
    pub const fn with_categories(mut self, categories: &'a CategorizeTransactions<'a>) -> Self {
        self.categories = Some(categories);
        self
    }

    /// Import every file in `paths` under the mapping `plan` describes.
    ///
    /// A file that cannot be read or parsed does not abort the run: its error
    /// is recorded in the returned [`ImportReport`] and the remaining files are
    /// still imported.
    ///
    /// # Arguments
    ///
    /// * `plan` - which file column or constant fills each universal field
    /// * `paths` - statement files to import
    ///
    /// # Errors
    ///
    /// Returns [`ImportError::InvalidMapping`] when the plan leaves a
    /// mandatory field unmatched, [`ImportError::NoInput`] for an empty
    /// `paths`, and [`ImportError::Repository`] if storing the batch fails.
    pub fn execute(
        &self,
        plan: &ImportPlan,
        paths: &[PathBuf],
    ) -> Result<ImportReport, ImportError> {
        if paths.is_empty() {
            return Err(ImportError::NoInput);
        }
        plan.validate().map_err(ImportError::InvalidMapping)?;

        self.progress
            .start(paths.len() as u64, "parsing statements");
        let parsed: Vec<(PathBuf, Result<ParsedStatement, StatementError>)> = paths
            .par_iter()
            .map(|path| {
                let outcome = self.load(plan, path);
                self.progress.advance(&path.display().to_string());
                (path.clone(), outcome)
            })
            .collect();
        self.progress
            .finish(&format!("parsed {} file(s)", paths.len()));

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

    fn load(&self, plan: &ImportPlan, path: &Path) -> Result<ParsedStatement, StatementError> {
        let bytes = self.reader.read(path)?;
        Ok(self.parser.parse(plan, &bytes)?)
    }
}

#[cfg(test)]
mod tests {
    fn source(label: &str) -> Source {
        Source::new(label).expect("a labelled test source")
    }
    use std::collections::HashMap;

    use bms_domain::{Currency, Money, Source, Transaction};
    use time::macros::datetime;

    use super::*;
    use crate::ports::{
        Binding, Field, ImportPlan, ParsedStatement, SilentProgress, TransactionQuery,
    };
    use crate::testing::FakeTransactionRepository;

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

    struct StubParser(Source);

    impl StatementParser for StubParser {
        fn parse(&self, plan: &ImportPlan, bytes: &[u8]) -> Result<ParsedStatement, ParseError> {
            if bytes.first() == Some(&b'!') {
                return Err(ParseError::Empty);
            }
            let currency = Currency::new("EUR").expect("valid code");
            let transactions = bytes
                .iter()
                .map(|byte| {
                    Transaction::builder(
                        plan.source().cloned().unwrap_or_else(|| self.0.clone()),
                        datetime!(2026-03-05 9:42:26),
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

    fn plan() -> ImportPlan {
        ImportPlan::new(
            Some(source("sample")),
            HashMap::from([
                (Field::Amount, Binding::Column("sum".to_owned())),
                (Field::OccurredAt, Binding::Column("date".to_owned())),
            ]),
        )
    }

    #[test]
    fn imports_every_file_into_one_batch() {
        let reader = StubReader(vec![
            (PathBuf::from("a.csv"), b"ab".to_vec()),
            (PathBuf::from("b.csv"), b"c".to_vec()),
        ]);
        let repository = FakeTransactionRepository::new();
        let parser = StubParser(source("sample"));
        let import = ImportStatements::new(&reader, &parser, &repository, &SilentProgress);

        let report = import
            .execute(&plan(), &[PathBuf::from("a.csv"), PathBuf::from("b.csv")])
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
        let parser = StubParser(source("sample"));
        let import = ImportStatements::new(&reader, &parser, &repository, &SilentProgress);

        let first = import
            .execute(&plan(), &[PathBuf::from("a.csv")])
            .expect("first run");
        let second = import
            .execute(&plan(), &[PathBuf::from("a.csv")])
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
        let parser = StubParser(source("sample"));
        let import = ImportStatements::new(&reader, &parser, &repository, &SilentProgress);

        let report = import
            .execute(
                &plan(),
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
    fn rejects_empty_input_and_unmatched_plans() {
        let reader = StubReader(Vec::new());
        let repository = FakeTransactionRepository::new();
        let parser = StubParser(source("sample"));
        let import = ImportStatements::new(&reader, &parser, &repository, &SilentProgress);

        assert!(matches!(
            import.execute(&plan(), &[]),
            Err(ImportError::NoInput)
        ));
        let unmatched = ImportPlan::new(Some(source("demo")), HashMap::new());
        assert!(matches!(
            import.execute(&unmatched, &[PathBuf::from("a.txt")]),
            Err(ImportError::InvalidMapping(_))
        ));
    }

    #[test]
    fn categories_are_assigned_before_storing() {
        use bms_domain::CategoryRule;

        use crate::categorize::CategorizeTransactions;
        use crate::testing::{FakeRuleRepository, FakeVocabulary};

        let reader = StubReader(vec![(PathBuf::from("a.csv"), b"a".to_vec())]);
        let repository = FakeTransactionRepository::new();
        let rules = FakeRuleRepository::with_rules(vec![
            CategoryRule::new(r#"description = "row 97""#, "Кафе").expect("fixture rule is valid"),
        ]);
        let vocabulary = FakeVocabulary::default();
        let categorize = CategorizeTransactions::new(&rules, &vocabulary);
        let parser = StubParser(source("sample"));
        let import = ImportStatements::new(&reader, &parser, &repository, &SilentProgress)
            .with_categories(&categorize);

        let report = import
            .execute(&plan(), &[PathBuf::from("a.csv")])
            .expect("stubs succeed");

        let categories = report.categories.expect("the categoriser ran");
        assert_eq!(categories.assigned, 1);
        assert!(categories.is_complete());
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
