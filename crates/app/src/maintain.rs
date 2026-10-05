//! Keeping the database: copying it somewhere safe, and the rows a person
//! writes, corrects or takes out by hand.
//!
//! None of this is about reading a statement, and all of it is something a
//! person does deliberately rather than as part of an import, which is why it
//! sits apart from the import pipeline.
//!
//! Only a row written here can be changed or removed again. A row that came
//! from a statement is the bank's record of what happened: correcting it would
//! change its [`bms_domain::Fingerprint`], so the next import of the same
//! statement would write the original back as a second row — and a ledger that
//! quietly doubles rows is worse than one that refuses an edit.

use std::path::{Path, PathBuf};

use bms_domain::{
    Category, Currency, Fingerprint, Money, Source, Transaction, TransactionKind, Vocabulary,
};
use thiserror::Error;
use time::OffsetDateTime;
use time::macros::format_description;

use crate::ports::{
    BackupRepository, CategoryVocabularyRepository, RepositoryError, TransactionRepository,
};

/// `YYYYMMDD_HHMM`, which sorts chronologically in a file listing.
const STAMP: &[time::format_description::BorrowedFormatItem<'static>] =
    format_description!("[year][month][day]_[hour][minute]");

/// Failure to write, change or remove a transaction by hand.
#[derive(Debug, Error)]
pub enum EntryError {
    /// A field was blank or not what it claims to be.
    #[error("{0}")]
    Invalid(String),
    /// Nothing is stored under the fingerprint that was named.
    #[error("no transaction is stored under `{0}`")]
    Unknown(String),
    /// The row came from a bank's export, so it is not ours to rewrite.
    #[error(
        "this transaction came from a statement; only one added by hand can be changed or removed"
    )]
    FromStatement,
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
/// exactly like any other — and marked as hand work, which is what makes it
/// correctable later by [`EditTransaction`].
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
        let transaction = compose(entry, approve(self.vocabulary, entry)?, false)?;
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
}

/// Correct a transaction written by hand, or take it out again.
///
/// A typo in a row nobody else recorded is only a typo if it can be fixed, and
/// a row typed twice is only a mistake if one of them can go. Both refuse to
/// touch a row that came from a statement: see the note at the top of this
/// module for why that is a feature.
pub struct EditTransaction<'a> {
    transactions: &'a dyn TransactionRepository,
    vocabulary: &'a dyn CategoryVocabularyRepository,
}

impl<'a> EditTransaction<'a> {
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

    /// Rewrite the row stored under `fingerprint` as `entry` describes it.
    ///
    /// Every field a person typed can be corrected, so the row's identity
    /// changes with it: what comes back is a new transaction in the old one's
    /// place, and the old fingerprint names nothing afterwards. A category set
    /// on the row by hand stays set on it, because correcting an amount is not
    /// a change of mind about what the money was for.
    ///
    /// # Errors
    ///
    /// Returns [`EntryError::Unknown`] if nothing is stored under that
    /// fingerprint, [`EntryError::FromStatement`] if the row came from a bank,
    /// [`EntryError::Invalid`] if a field is unusable or the correction would
    /// collide with another stored transaction, and [`EntryError::Repository`]
    /// if storage fails.
    pub fn change(&self, fingerprint: &str, entry: &Entry) -> Result<Transaction, EntryError> {
        let previous = self.by_hand(fingerprint)?;
        let transaction = compose(
            entry,
            approve(self.vocabulary, entry)?,
            previous.is_pinned(),
        )?;
        // Checked here rather than left to the store, so a collision reads as
        // something a person did and not as a database failure.
        if transaction.fingerprint() != previous.fingerprint()
            && self.transactions.find(transaction.fingerprint())?.is_some()
        {
            return Err(EntryError::Invalid(
                "another transaction is already stored with those details".to_owned(),
            ));
        }
        self.transactions
            .replace(previous.fingerprint(), &transaction)?;
        Ok(transaction)
    }

    /// Take the row stored under `fingerprint` out of the ledger.
    ///
    /// Returns the transaction that is gone, so a report can name it.
    ///
    /// # Errors
    ///
    /// Returns [`EntryError::Unknown`] if nothing is stored under that
    /// fingerprint, [`EntryError::FromStatement`] if the row came from a bank,
    /// and [`EntryError::Repository`] if storage fails.
    pub fn remove(&self, fingerprint: &str) -> Result<Transaction, EntryError> {
        let transaction = self.by_hand(fingerprint)?;
        self.transactions
            .remove_transaction(transaction.fingerprint())?;
        Ok(transaction)
    }

    /// The stored transaction `fingerprint` names, if it is ours to change.
    ///
    /// # Errors
    ///
    /// Returns [`EntryError`] if the fingerprint is not one, names nothing, or
    /// names a row a bank exported.
    fn by_hand(&self, fingerprint: &str) -> Result<Transaction, EntryError> {
        let identity = Fingerprint::from_hex(fingerprint)?;
        let stored = self
            .transactions
            .find(&identity)?
            .ok_or_else(|| EntryError::Unknown(fingerprint.to_owned()))?;
        if stored.is_manual() {
            Ok(stored)
        } else {
            Err(EntryError::FromStatement)
        }
    }
}

/// Build the transaction `entry` describes, with its category already approved.
///
/// Shared by writing a row and correcting one, so a correction is validated
/// exactly as the first version of it was.
///
/// # Errors
///
/// Returns [`EntryError::Invalid`] if a field is blank, if the amount is not a
/// number or is zero, and [`EntryError::Domain`] if the bank is not a name.
fn compose(
    entry: &Entry,
    category: Option<String>,
    pinned: bool,
) -> Result<Transaction, EntryError> {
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

    Ok(
        Transaction::builder(source, entry.occurred_at, amount, description)
            .category(category)
            .pinned(pinned)
            .manual(true)
            .build(),
    )
}

/// The approved spelling of the entry's category, approving a new name.
///
/// A category typed by a person is an approval in itself: only the labels
/// banks supply need reviewing.
///
/// # Errors
///
/// Returns [`EntryError`] if the name cannot be approved or stored.
fn approve(
    vocabulary: &dyn CategoryVocabularyRepository,
    entry: &Entry,
) -> Result<Option<String>, EntryError> {
    let Some(name) = entry
        .category
        .as_deref()
        .map(str::trim)
        .filter(|name| !name.is_empty())
    else {
        return Ok(None);
    };
    let mut known = Vocabulary::new(vocabulary.categories()?, vocabulary.aliases()?);
    if let Some(approved) = known.resolve(name) {
        return Ok(Some(approved.to_owned()));
    }
    let approved = known.approve(name)?;
    vocabulary.approve(&approved)?;
    Ok(Some(Category::name(&approved).to_owned()))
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
    fn a_row_added_by_hand_can_be_corrected_afterwards() {
        let store = FakeTransactionRepository::new();
        let vocabulary = FakeVocabulary::default();
        let written = AddTransaction::new(&store, &vocabulary)
            .add(&entry(TransactionKind::Expense, "12,50"))
            .expect("every field is filled");

        let corrected = EditTransaction::new(&store, &vocabulary)
            .change(
                &written.fingerprint().to_hex(),
                &Entry {
                    amount: "125,00".to_owned(),
                    description: "Рынок, зелень".to_owned(),
                    ..entry(TransactionKind::Expense, "125,00")
                },
            )
            .expect("the row was written by hand");

        assert_eq!(corrected.amount().to_string(), "-125.00 EUR");
        assert_eq!(corrected.description(), "Рынок, зелень");
        assert!(corrected.is_manual(), "it is still a row to correct");
        let stored = store.stored();
        assert_eq!(stored.len(), 1, "the row was replaced, not doubled");
        assert_eq!(stored[0].fingerprint(), corrected.fingerprint());
        // Correcting the amount changes what the transaction is, so the old
        // fingerprint names nothing afterwards.
        let gone = EditTransaction::new(&store, &vocabulary)
            .change(
                &written.fingerprint().to_hex(),
                &entry(TransactionKind::Expense, "1,00"),
            )
            .expect_err("the old identity is gone");
        assert!(matches!(gone, EntryError::Unknown(_)));
    }

    #[test]
    fn correcting_one_row_into_another_is_refused() {
        let store = FakeTransactionRepository::new();
        let vocabulary = FakeVocabulary::default();
        let add = AddTransaction::new(&store, &vocabulary);
        let first = add
            .add(&entry(TransactionKind::Expense, "12,50"))
            .expect("the first row is new");
        add.add(&Entry {
            description: "Кофе".to_owned(),
            ..entry(TransactionKind::Expense, "3,00")
        })
        .expect("the second row is new");

        let collision = EditTransaction::new(&store, &vocabulary)
            .change(
                &first.fingerprint().to_hex(),
                &Entry {
                    description: "Кофе".to_owned(),
                    ..entry(TransactionKind::Expense, "3,00")
                },
            )
            .expect_err("that is the other row");

        assert!(collision.to_string().contains("already stored"));
        assert_eq!(store.stored().len(), 2, "neither row was lost");
    }

    #[test]
    fn a_row_a_bank_exported_is_neither_changed_nor_removed() {
        let imported = transaction("Магазин 21", Some("Продукты"));
        let store = FakeTransactionRepository::with_stored(vec![imported.clone()]);
        let vocabulary = FakeVocabulary::default();
        let edit = EditTransaction::new(&store, &vocabulary);
        let fingerprint = imported.fingerprint().to_hex();

        let changed = edit
            .change(&fingerprint, &entry(TransactionKind::Expense, "1,00"))
            .expect_err("the bank's record is not ours to rewrite");
        let removed = edit
            .remove(&fingerprint)
            .expect_err("the next import would write it back anyway");

        assert!(matches!(changed, EntryError::FromStatement));
        assert!(matches!(removed, EntryError::FromStatement));
        assert!(changed.to_string().contains("came from a statement"));
        assert_eq!(store.stored(), vec![imported]);
    }

    #[test]
    fn a_row_added_by_hand_can_be_taken_back_out() {
        let store = FakeTransactionRepository::new();
        let vocabulary = FakeVocabulary::default();
        let written = AddTransaction::new(&store, &vocabulary)
            .add(&entry(TransactionKind::Expense, "12,50"))
            .expect("every field is filled");
        let edit = EditTransaction::new(&store, &vocabulary);

        let removed = edit
            .remove(&written.fingerprint().to_hex())
            .expect("the row was written by hand");

        assert_eq!(removed.description(), "Рынок");
        assert!(store.stored().is_empty());
        // A fingerprint that names nothing, and text that is not one at all.
        assert!(matches!(
            edit.remove(&written.fingerprint().to_hex()),
            Err(EntryError::Unknown(_))
        ));
        assert!(matches!(
            edit.remove("not-a-fingerprint"),
            Err(EntryError::Domain(_))
        ));
    }

    #[test]
    fn a_correction_keeps_a_category_that_was_set_on_the_row() {
        let store = FakeTransactionRepository::new();
        let vocabulary = FakeVocabulary::default();
        let written = AddTransaction::new(&store, &vocabulary)
            .add(&entry(TransactionKind::Expense, "12,50"))
            .expect("every field is filled");
        store
            .pin_category(written.fingerprint(), "Долг")
            .expect("the row is stored");

        let corrected = EditTransaction::new(&store, &vocabulary)
            .change(
                &written.fingerprint().to_hex(),
                &Entry {
                    category: Some("Долг".to_owned()),
                    ..entry(TransactionKind::Expense, "15,00")
                },
            )
            .expect("the row was written by hand");

        // Correcting the amount is not a change of mind about what the money
        // was for, so the rules still keep away from the row.
        assert!(corrected.is_pinned());
        assert_eq!(corrected.category(), Some("Долг"));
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
