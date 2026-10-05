//! Keeping the database: copying it somewhere safe, and writing a row by hand.
//!
//! Neither of these is about reading a statement, and both are things a person
//! does deliberately rather than as part of an import, which is why they sit
//! apart from the import pipeline.

use std::path::{Path, PathBuf};

use bms_domain::{Category, Currency, Money, Source, Transaction, TransactionKind, Vocabulary};
use thiserror::Error;
use time::OffsetDateTime;
use time::macros::format_description;

use crate::ports::{
    BackupRepository, CategoryVocabularyRepository, RepositoryError, TransactionRepository,
};

/// `YYYYMMDD_HHMM`, which sorts chronologically in a file listing.
const STAMP: &[time::format_description::BorrowedFormatItem<'static>] =
    format_description!("[year][month][day]_[hour][minute]");

/// Failure to add a transaction by hand.
#[derive(Debug, Error)]
pub enum EntryError {
    /// A field was blank or not what it claims to be.
    #[error("{0}")]
    Invalid(String),
    /// The amount, the currency or the bank was not usable.
    #[error(transparent)]
    Domain(#[from] bms_domain::TransactionError),
    /// The category could not be approved.
    #[error(transparent)]
    Category(#[from] bms_domain::CategoryError),
    /// Storage failed.
    #[error(transparent)]
    Repository(#[from] RepositoryError),
}

/// Copy the database to a file named after the moment it was taken.
pub struct BackupDatabase<'a> {
    store: &'a dyn BackupRepository,
}

impl<'a> BackupDatabase<'a> {
    /// Wire the use case to its port.
    #[must_use]
    pub const fn new(store: &'a dyn BackupRepository) -> Self {
        Self { store }
    }

    /// Write a copy into `directory`, returning the file it wrote.
    ///
    /// The name is `bms_YYYYMMDD_HHMM.sqlite`, taken from `at`, so backups sort
    /// by age in a listing and two of them a minute apart never collide. Two in
    /// the same minute do, and the second one fails rather than overwriting the
    /// first: a backup that quietly replaced a backup would be worse than none.
    ///
    /// # Errors
    ///
    /// Returns [`RepositoryError`] if the copy cannot be written, which
    /// includes a file of that name already being there.
    pub fn write(&self, directory: &Path, at: OffsetDateTime) -> Result<PathBuf, RepositoryError> {
        let stamp = at
            .format(STAMP)
            .map_err(|error| RepositoryError::Backend(error.to_string()))?;
        let path = directory.join(format!("bms_{stamp}.sqlite"));
        self.store.backup(&path)?;
        Ok(path)
    }
}

/// One transaction as a person described it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    /// When it happened.
    pub occurred_at: time::PrimitiveDateTime,
    /// Where it came from: a bank, a wallet, a cash box.
    pub source: String,
    /// What it was, in the owner's own words.
    pub description: String,
    /// The category it counts as, if the person named one.
    pub category: Option<String>,
    /// Whether money arrived or left.
    pub kind: TransactionKind,
    /// How much, always written as a positive figure.
    pub amount: String,
    /// Currency of that figure.
    pub currency: String,
}

/// Add a transaction nobody's statement will ever carry.
///
/// Cash, a wallet, a bank with no export: the ledger is only honest if what it
/// is missing can be put in by hand. The row is built through the same domain
/// types an import uses, so it is fingerprinted, deduplicated and categorised
/// exactly like any other.
pub struct AddTransaction<'a> {
    transactions: &'a dyn TransactionRepository,
    vocabulary: &'a dyn CategoryVocabularyRepository,
}

impl<'a> AddTransaction<'a> {
    /// Wire the use case to its ports.
    #[must_use]
    pub const fn new(
        transactions: &'a dyn TransactionRepository,
        vocabulary: &'a dyn CategoryVocabularyRepository,
    ) -> Self {
        Self {
            transactions,
            vocabulary,
        }
    }

    /// Store `entry`, returning the transaction as it was written.
    ///
    /// The direction decides the sign, so the amount is typed once and
    /// positively; a category is resolved through the vocabulary and approved
    /// if it is new, as it is everywhere else.
    ///
    /// # Errors
    ///
    /// Returns [`EntryError`] if a field is blank or malformed, if the same
    /// transaction is already stored, or if storage fails.
    pub fn add(&self, entry: &Entry) -> Result<Transaction, EntryError> {
        let description = entry.description.trim();
        if description.is_empty() {
            return Err(EntryError::Invalid(
                "a transaction needs a description".to_owned(),
            ));
        }
        let source = Source::new(&entry.source)?;
        let currency = Currency::new(entry.currency.trim())
            .map_err(|error| EntryError::Invalid(error.to_string()))?;
        let amount = Money::parse(entry.amount.trim(), currency)
            .map_err(|error| EntryError::Invalid(error.to_string()))?;
        if amount.minor_units() == 0 {
            return Err(EntryError::Invalid(
                "a transaction needs an amount".to_owned(),
            ));
        }
        // The form asks for a positive figure and a direction; the sign is this
        // program's business, not the typist's.
        let amount = amount.with_negative(matches!(entry.kind, TransactionKind::Expense));

        let category = match entry
            .category
            .as_deref()
            .map(str::trim)
            .filter(|name| !name.is_empty())
        {
            Some(name) => Some(self.approve(name)?),
            None => None,
        };

        let transaction = Transaction::builder(source, entry.occurred_at, amount, description)
            .category(category)
            .build();
        let outcome = self
            .transactions
            .save_all(std::slice::from_ref(&transaction))?;
        if outcome.inserted == 0 {
            return Err(EntryError::Invalid(
                "this transaction is already stored".to_owned(),
            ));
        }
        Ok(transaction)
    }

    /// The approved spelling of `name`, approving it if it is new.
    ///
    /// # Errors
    ///
    /// Returns [`EntryError`] if the name is blank or cannot be stored.
    fn approve(&self, name: &str) -> Result<String, EntryError> {
        let mut vocabulary =
            Vocabulary::new(self.vocabulary.categories()?, self.vocabulary.aliases()?);
        if let Some(approved) = vocabulary.resolve(name) {
            return Ok(approved.to_owned());
        }
        let approved = vocabulary.approve(name)?;
        self.vocabulary.approve(&approved)?;
        Ok(Category::name(&approved).to_owned())
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use time::macros::{datetime, offset};

    use super::*;
    use crate::testing::{FakeTransactionRepository, FakeVocabulary, transaction};

    /// Backup store that remembers where it was asked to write.
    #[derive(Default)]
    struct FakeBackup {
        /// Paths it was given, in order.
        written: Mutex<Vec<PathBuf>>,
    }

    impl BackupRepository for FakeBackup {
        fn backup(&self, path: &Path) -> Result<(), RepositoryError> {
            self.written
                .lock()
                .expect("single threaded")
                .push(path.to_owned());
            Ok(())
        }
    }

    /// An entry with the fields a form would fill in.
    fn entry(kind: TransactionKind, amount: &str) -> Entry {
        Entry {
            occurred_at: datetime!(2026-10-03 0:00:00),
            source: "Наличные".to_owned(),
            description: "Рынок".to_owned(),
            category: Some("Продукты".to_owned()),
            kind,
            amount: amount.to_owned(),
            currency: "EUR".to_owned(),
        }
    }

    #[test]
    fn a_backup_is_named_for_the_minute_it_was_taken() {
        let store = FakeBackup::default();

        let written = BackupDatabase::new(&store)
            .write(
                Path::new("/tmp/bms"),
                datetime!(2026-10-05 09:07:30).assume_offset(offset!(+3)),
            )
            .expect("the copy is writable");

        assert_eq!(written, Path::new("/tmp/bms/bms_20261005_0907.sqlite"));
        assert_eq!(
            store.written.lock().expect("single threaded").as_slice(),
            [written]
        );
    }

    #[test]
    fn a_row_added_by_hand_takes_its_sign_from_the_direction() {
        let store = FakeTransactionRepository::new();
        let vocabulary = FakeVocabulary::default();
        let add = AddTransaction::new(&store, &vocabulary);

        let spent = add
            .add(&entry(TransactionKind::Expense, "12,50"))
            .expect("every field is filled");

        // The form asks for a positive figure; the direction decides the sign.
        assert_eq!(spent.amount().to_string(), "-12.50 EUR");
        assert_eq!(spent.source().as_str(), "наличные");
        assert_eq!(spent.description(), "Рынок");
        assert_eq!(spent.category(), Some("Продукты"));
        // The category was typed, so it is approved like any other answer.
        assert_eq!(
            vocabulary
                .categories()
                .expect("readable")
                .first()
                .map(|category| category.name().to_owned()),
            Some("Продукты".to_owned())
        );

        let earned = add
            .add(&Entry {
                description: "Возврат".to_owned(),
                ..entry(TransactionKind::Income, "12,50")
            })
            .expect("every field is filled");
        assert_eq!(earned.amount().to_string(), "12.50 EUR");
    }

    #[test]
    fn the_same_row_twice_is_refused_rather_than_doubled() {
        let store = FakeTransactionRepository::new();
        let vocabulary = FakeVocabulary::default();
        let add = AddTransaction::new(&store, &vocabulary);
        add.add(&entry(TransactionKind::Expense, "12,50"))
            .expect("the first one is new");

        let again = add
            .add(&entry(TransactionKind::Expense, "12,50"))
            .expect_err("the fingerprint is already stored");

        assert!(again.to_string().contains("already stored"));
        assert_eq!(store.stored().len(), 1);
    }

    #[test]
    fn a_row_with_nothing_in_it_is_refused() {
        let store = FakeTransactionRepository::with_stored(vec![transaction("Магазин 21", None)]);
        let vocabulary = FakeVocabulary::default();
        let add = AddTransaction::new(&store, &vocabulary);

        for broken in [
            Entry {
                description: "  ".to_owned(),
                ..entry(TransactionKind::Expense, "1,00")
            },
            Entry {
                source: " ".to_owned(),
                ..entry(TransactionKind::Expense, "1,00")
            },
            Entry {
                currency: "euro".to_owned(),
                ..entry(TransactionKind::Expense, "1,00")
            },
            entry(TransactionKind::Expense, "nothing"),
            entry(TransactionKind::Expense, "0,00"),
        ] {
            assert!(add.add(&broken).is_err(), "{broken:?} should be refused");
        }
        assert_eq!(store.stored().len(), 1, "nothing was written");
    }
}
