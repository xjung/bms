//! The central domain entity: a single booked statement line.

use std::fmt;
use std::str::FromStr;

use thiserror::Error;
use time::PrimitiveDateTime;

use crate::category::label_key;
use crate::datetime;
use crate::money::Money;

/// Field separator used when hashing a transaction's identity.
///
/// ASCII unit separator cannot appear in statement text, so distinct field
/// layouts can never hash to the same bytes (`"ab" + "c"` vs `"a" + "bc"`).
const FIELD_SEPARATOR: u8 = 0x1f;

/// Errors raised when building domain values from statement data.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum TransactionError {
    /// A source with no name in it.
    ///
    /// The only way naming a source can fail. There is no such thing as an
    /// unknown one: a source is an open label, so anything a person writes is
    /// a source, and only an empty string is not.
    #[error("a source needs a name")]
    EmptySource,
    /// A direction that is neither income nor expense.
    #[error("`{0}` is not a direction; expected `income` or `expense`")]
    UnknownKind(String),
    /// A merchant category code was not a number of at most four digits.
    #[error("invalid merchant category code `{0}`")]
    InvalidMcc(String),
    /// A stored fingerprint was not 64 hexadecimal characters.
    #[error("invalid transaction fingerprint `{0}`")]
    InvalidFingerprint(String),
}

/// Where a transaction came from.
///
/// The banks with a parser are not the only answer: a row added by hand may
/// come from a wallet, a cash box or a bank this program cannot read yet, and
/// refusing to name it would push that fact into the description where no
/// filter could find it. So a source is any short label, folded the way every
/// other label in this program is, with the parsers' own names as constants.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Source(String);

impl Source {
    /// BankT (WalletT) `.csv` exports.
    pub const WALLET: &'static str = "sample";

    /// BankA-Bank `.csv` exports, converted from the bank's PDF.
    pub const BankA: &'static str = "demo";

    /// BankS `.xlsx` exports.
    pub const BANK_S: &'static str = "bank-s";

    /// BankB `.xlsx` exports.
    pub const BankB: &'static str = "demo-bank";

    /// The banks this build can parse, for CLI help and the page's filters.
    #[must_use]
    pub fn parsed() -> [Self; 4] {
        [Self::sample(), Self::demo(), Self::bank-s(), Self::demo-bank()]
    }

    /// BankT.
    #[must_use]
    pub fn sample() -> Self {
        Self(Self::WALLET.to_owned())
    }

    /// BankA-Bank.
    #[must_use]
    pub fn demo() -> Self {
        Self(Self::BankA.to_owned())
    }

    /// BankS.
    #[must_use]
    pub fn bank-s() -> Self {
        Self(Self::BANK_S.to_owned())
    }

    /// BankB.
    #[must_use]
    pub fn demo-bank() -> Self {
        Self(Self::BankB.to_owned())
    }

    /// Name a source.
    ///
    /// Spellings a person is likely to type for a parsed bank fold onto its
    /// constant, so `WalletT` and `sample` are one source rather than two.
    ///
    /// # Errors
    ///
    /// Returns [`TransactionError::EmptySource`] if `label` is blank.
    ///
    /// # Examples
    ///
    /// ```
    /// use bms_domain::Source;
    /// assert_eq!(Source::new("WalletT")?, Source::sample());
    /// assert_eq!(Source::new(" Wallet ")?.as_str(), "wallet");
    /// assert!(Source::new("  ").is_err());
    /// # Ok::<(), bms_domain::TransactionError>(())
    /// ```
    pub fn new(label: &str) -> Result<Self, TransactionError> {
        let folded = label_key(label);
        if folded.is_empty() {
            return Err(TransactionError::EmptySource);
        }
        Ok(Self(match folded.as_str() {
            "sample" | "wallet-t" => Self::WALLET.to_owned(),
            "demo-bank" | "demobank" => Self::BankA.to_owned(),
            "банк-с" | "банк-с" | "bank-s" => Self::BANK_S.to_owned(),
            "demo-bank bank" | "demo-bank" => Self::BankB.to_owned(),
            _ => folded,
        }))
    }

    /// The stable identifier used on the command line and in the database.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// Whether this is a bank the program has a parser for.
    #[must_use]
    pub fn is_parsed(&self) -> bool {
        matches!(
            self.0.as_str(),
            Self::WALLET | Self::BankA | Self::BANK_S | Self::BankB
        )
    }
}

impl fmt::Display for Source {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for Source {
    type Err = TransactionError;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        Self::new(value)
    }
}

/// Direction of a transaction, derived from the sign of its amount.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum TransactionKind {
    /// Money arriving in the account.
    Income,
    /// Money leaving the account.
    Expense,
}

impl TransactionKind {
    /// The identifier used in CLI output and query filters.
    #[must_use]
    pub const fn as_str(&self) -> &'static str {
        match self {
            Self::Income => "income",
            Self::Expense => "expense",
        }
    }
}

impl fmt::Display for TransactionKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for TransactionKind {
    type Err = TransactionError;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        match value.trim().to_ascii_lowercase().as_str() {
            "income" => Ok(Self::Income),
            "expense" => Ok(Self::Expense),
            _ => Err(TransactionError::UnknownKind(value.to_owned())),
        }
    }
}

/// A four digit ISO-18245 merchant category code.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Mcc(u16);

impl Mcc {
    /// Largest representable code; MCCs are four decimal digits.
    const MAX: u16 = 9999;

    /// Wrap a numeric category code.
    ///
    /// # Errors
    ///
    /// Returns [`TransactionError::InvalidMcc`] if `code` exceeds four digits.
    pub fn new(code: u16) -> Result<Self, TransactionError> {
        if code > Self::MAX {
            return Err(TransactionError::InvalidMcc(code.to_string()));
        }
        Ok(Self(code))
    }

    /// Parse a category code as printed in a statement, e.g. `6012`.
    ///
    /// # Errors
    ///
    /// Returns [`TransactionError::InvalidMcc`] for non-numeric or oversized
    /// input.
    pub fn parse(code: &str) -> Result<Self, TransactionError> {
        let trimmed = code.trim();
        trimmed
            .parse::<u16>()
            .map_err(|_| TransactionError::InvalidMcc(code.to_owned()))
            .and_then(Self::new)
    }

    /// The numeric code.
    ///
    /// Takes `self` by value: [`Mcc`] is `Copy`, so this also works as a
    /// function reference, e.g. `transaction.mcc().map(Mcc::get)`.
    #[must_use]
    pub const fn get(self) -> u16 {
        self.0
    }
}

impl fmt::Display for Mcc {
    /// Pads to four digits, preserving codes such as `0742`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:04}", self.0)
    }
}

/// Content-addressed identity of a transaction, used to make imports
/// idempotent.
///
/// Only the immutable facts of a statement line take part: source, account,
/// card, timestamp, both amounts and the description. Everything a later
/// import or a person may relabel (category, operation type, city, merchant
/// category code) is deliberately excluded, so re-exporting a re-categorised
/// statement updates rather than duplicates, and so adding a label to the
/// model never invalidates the fingerprints already stored.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Fingerprint(blake3::Hash);

impl Fingerprint {
    /// Hexadecimal form, as stored in the database.
    #[must_use]
    pub fn to_hex(&self) -> String {
        self.0.to_hex().to_string()
    }

    /// Read a fingerprint back from its hexadecimal form.
    ///
    /// # Errors
    ///
    /// Returns [`TransactionError::InvalidFingerprint`] if `hex` is not a
    /// 64 character hexadecimal string.
    pub fn from_hex(hex: &str) -> Result<Self, TransactionError> {
        blake3::Hash::from_hex(hex)
            .map(Self)
            .map_err(|_| TransactionError::InvalidFingerprint(hex.to_owned()))
    }
}

impl fmt::Display for Fingerprint {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.to_hex())
    }
}

/// A single transaction booked on an account.
///
/// Fields are private: a transaction is immutable once built, and its
/// [`Fingerprint`] is only valid for the values it was hashed from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Transaction {
    fingerprint: Fingerprint,
    source: Source,
    account: Option<String>,
    card: Option<String>,
    occurred_at: PrimitiveDateTime,
    booked_at: Option<PrimitiveDateTime>,
    amount: Money,
    original_amount: Option<Money>,
    description: String,
    operation_type: Option<String>,
    category: Option<String>,
    mcc: Option<Mcc>,
    city: Option<String>,
    include_in_analytics: bool,
    pinned: bool,
    manual: bool,
}

impl Transaction {
    /// Start building a transaction from the facts every statement provides.
    ///
    /// # Arguments
    ///
    /// * `source` - the bank the line was exported from
    /// * `occurred_at` - when the operation was performed
    /// * `amount` - signed amount in the account's own currency
    /// * `description` - merchant or counterparty text
    #[must_use]
    pub fn builder(
        source: Source,
        occurred_at: PrimitiveDateTime,
        amount: Money,
        description: impl Into<String>,
    ) -> TransactionBuilder {
        TransactionBuilder {
            source,
            occurred_at,
            amount,
            description: description.into(),
            account: None,
            card: None,
            booked_at: None,
            original_amount: None,
            operation_type: None,
            category: None,
            mcc: None,
            city: None,
            include_in_analytics: true,
            pinned: false,
            manual: false,
        }
    }

    /// Identity used for deduplication.
    #[must_use]
    pub const fn fingerprint(&self) -> &Fingerprint {
        &self.fingerprint
    }

    /// Where the line came from.
    #[must_use]
    pub fn source(&self) -> &Source {
        &self.source
    }

    /// Account name, when the statement names one.
    #[must_use]
    pub fn account(&self) -> Option<&str> {
        self.account.as_deref()
    }

    /// Masked card number, when the statement carries one.
    #[must_use]
    pub fn card(&self) -> Option<&str> {
        self.card.as_deref()
    }

    /// When the operation was performed.
    #[must_use]
    pub const fn occurred_at(&self) -> PrimitiveDateTime {
        self.occurred_at
    }

    /// When the operation was booked to the account, if reported separately.
    #[must_use]
    pub const fn booked_at(&self) -> Option<PrimitiveDateTime> {
        self.booked_at
    }

    /// Signed amount in the account's currency.
    #[must_use]
    pub const fn amount(&self) -> Money {
        self.amount
    }

    /// Signed amount in the currency the operation was made in, when it
    /// differs from the account currency.
    #[must_use]
    pub const fn original_amount(&self) -> Option<Money> {
        self.original_amount
    }

    /// Merchant or counterparty description.
    #[must_use]
    pub fn description(&self) -> &str {
        &self.description
    }

    /// The bank's own name for the kind of operation, when it reports one
    /// separately from the description, e.g. `Безналичная оплата`.
    ///
    /// This is the bank's wording, not a budget category: it is offered as a
    /// hint when a person is asked to categorise the transaction.
    #[must_use]
    pub fn operation_type(&self) -> Option<&str> {
        self.operation_type.as_deref()
    }

    /// Category label: the account owner's, where they have one, otherwise the
    /// bank's.
    #[must_use]
    pub fn category(&self) -> Option<&str> {
        self.category.as_deref()
    }

    /// Replace the category.
    ///
    /// Categorisation happens after parsing, from the learned category map or
    /// by asking the account owner. Re-labelling is safe: the category is not
    /// part of the [`Fingerprint`], so a re-categorised transaction keeps its
    /// identity and does not import twice.
    pub fn set_category(&mut self, category: Option<String>) {
        self.category = category;
    }

    /// Merchant category code.
    #[must_use]
    pub const fn mcc(&self) -> Option<Mcc> {
        self.mcc
    }

    /// City reported for the operation.
    #[must_use]
    pub fn city(&self) -> Option<&str> {
        self.city.as_deref()
    }

    /// Whether the bank counts this line towards spending analytics; `false`
    /// for rows such as transfers between the owner's own accounts.
    #[must_use]
    pub const fn include_in_analytics(&self) -> bool {
        self.include_in_analytics
    }

    /// Whether this transaction's category was set by hand on this row.
    ///
    /// A pinned row is the account owner saying "whatever the rule for this
    /// description decides, this one is different" — the same person, the same
    /// wording, two different reasons for the money. Rules leave it alone from
    /// then on; renaming the category it holds still moves it, because that is
    /// the same category under a new name rather than a new decision.
    #[must_use]
    pub const fn is_pinned(&self) -> bool {
        self.pinned
    }

    /// Mark the category as set by hand, or release it to the rules again.
    pub const fn set_pinned(&mut self, pinned: bool) {
        self.pinned = pinned;
    }

    /// Whether a person typed this transaction rather than a bank exporting it.
    ///
    /// It is the one thing that decides whether a row may be changed or taken
    /// out again: a row typed by hand can hold a typo and nothing else knows
    /// what it should have said, while a row that came from a statement is the
    /// bank's record of it, and the next import would write it back anyway.
    #[must_use]
    pub const fn is_manual(&self) -> bool {
        self.manual
    }

    /// Direction of the flow, derived from the amount's sign.
    ///
    /// A zero amount (for example a `0.00` deposit capitalisation) counts as
    /// income, since nothing left the account.
    #[must_use]
    pub const fn kind(&self) -> TransactionKind {
        if self.amount.is_negative() {
            TransactionKind::Expense
        } else {
            TransactionKind::Income
        }
    }
}

/// Incremental builder for [`Transaction`], which has more optional fields
/// than a constructor can carry legibly.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TransactionBuilder {
    source: Source,
    occurred_at: PrimitiveDateTime,
    amount: Money,
    description: String,
    account: Option<String>,
    card: Option<String>,
    booked_at: Option<PrimitiveDateTime>,
    original_amount: Option<Money>,
    operation_type: Option<String>,
    category: Option<String>,
    mcc: Option<Mcc>,
    city: Option<String>,
    include_in_analytics: bool,
    pinned: bool,
    manual: bool,
}

impl TransactionBuilder {
    /// Set the account name.
    #[must_use]
    pub fn account(mut self, account: Option<String>) -> Self {
        self.account = account;
        self
    }

    /// Set the masked card number.
    #[must_use]
    pub fn card(mut self, card: Option<String>) -> Self {
        self.card = card;
        self
    }

    /// Set the booking timestamp, when it differs from the operation time.
    #[must_use]
    pub const fn booked_at(mut self, booked_at: Option<PrimitiveDateTime>) -> Self {
        self.booked_at = booked_at;
        self
    }

    /// Set the amount in the operation's own currency.
    #[must_use]
    pub const fn original_amount(mut self, original_amount: Option<Money>) -> Self {
        self.original_amount = original_amount;
        self
    }

    /// Set the bank's name for the kind of operation.
    #[must_use]
    pub fn operation_type(mut self, operation_type: Option<String>) -> Self {
        self.operation_type = operation_type;
        self
    }

    /// Set the category label.
    #[must_use]
    pub fn category(mut self, category: Option<String>) -> Self {
        self.category = category;
        self
    }

    /// Set the merchant category code.
    #[must_use]
    pub const fn mcc(mut self, mcc: Option<Mcc>) -> Self {
        self.mcc = mcc;
        self
    }

    /// Set the city of the operation.
    #[must_use]
    pub fn city(mut self, city: Option<String>) -> Self {
        self.city = city;
        self
    }

    /// Set whether the line counts towards analytics.
    #[must_use]
    pub const fn include_in_analytics(mut self, include: bool) -> Self {
        self.include_in_analytics = include;
        self
    }

    /// Set whether the category was pinned by hand.
    ///
    /// Only storage sets this: a statement has no opinion about a decision the
    /// account owner made after the fact.
    #[must_use]
    pub const fn pinned(mut self, pinned: bool) -> Self {
        self.pinned = pinned;
        self
    }

    /// Set whether a person typed this transaction instead of a bank.
    ///
    /// Deliberately outside the [`Fingerprint`]: the same amount on the same
    /// day from the same account is the same transaction however it was
    /// written down, and a field added to the hash would invalidate every
    /// fingerprint already stored.
    #[must_use]
    pub const fn manual(mut self, manual: bool) -> Self {
        self.manual = manual;
        self
    }

    /// Finish the transaction, computing its [`Fingerprint`].
    #[must_use]
    pub fn build(self) -> Transaction {
        let fingerprint = self.fingerprint();
        Transaction {
            fingerprint,
            source: self.source,
            account: self.account,
            card: self.card,
            occurred_at: self.occurred_at,
            booked_at: self.booked_at,
            amount: self.amount,
            original_amount: self.original_amount,
            description: self.description,
            operation_type: self.operation_type,
            category: self.category,
            mcc: self.mcc,
            city: self.city,
            include_in_analytics: self.include_in_analytics,
            pinned: self.pinned,
            manual: self.manual,
        }
    }

    /// Hash the immutable identity of the transaction being built.
    fn fingerprint(&self) -> Fingerprint {
        let mut hasher = blake3::Hasher::new();
        let mut field = |bytes: &[u8]| {
            hasher.update(bytes);
            hasher.update(&[FIELD_SEPARATOR]);
        };

        field(self.source.as_str().as_bytes());
        field(self.account.as_deref().unwrap_or_default().as_bytes());
        field(self.card.as_deref().unwrap_or_default().as_bytes());
        field(datetime::format(self.occurred_at).as_bytes());
        field(&self.amount.minor_units().to_le_bytes());
        field(self.amount.currency().as_str().as_bytes());
        match self.original_amount {
            Some(original) => {
                field(&original.minor_units().to_le_bytes());
                field(original.currency().as_str().as_bytes());
            }
            None => {
                field(&[]);
                field(&[]);
            }
        }
        field(self.description.as_bytes());

        Fingerprint(hasher.finalize())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::money::Currency;
    use time::macros::datetime;

    fn builder() -> TransactionBuilder {
        let eur = Currency::new("EUR").expect("valid code");
        Transaction::builder(
            Source::demo(),
            datetime!(2026-07-18 9:52:26),
            Money::from_minor_units(5000, eur),
            "BankA-BANK P2P",
        )
    }

    #[test]
    fn kind_follows_the_sign() {
        let eur = Currency::new("EUR").expect("valid code");
        assert_eq!(builder().build().kind(), TransactionKind::Income);
        let expense = Transaction::builder(
            Source::sample(),
            datetime!(2026-08-11 18:45:00),
            Money::from_minor_units(-62_492, eur),
            "Monetka",
        )
        .build();
        assert_eq!(expense.kind(), TransactionKind::Expense);
    }

    #[test]
    fn fingerprint_is_stable_across_relabelling() {
        let plain = builder().build();
        let relabelled = builder()
            .category(Some("Transfers".to_owned()))
            .operation_type(Some("Зачисление на счет".to_owned()))
            .city(Some("REGION NORTH".to_owned()))
            .mcc(Some(Mcc::parse("6012").expect("valid code")))
            .include_in_analytics(false)
            .build();
        assert_eq!(plain.fingerprint(), relabelled.fingerprint());
    }

    #[test]
    fn fingerprint_separates_adjacent_fields() {
        // Without a field separator `account = "ab"` + `card = "c"` would hash
        // identically to `account = "a"` + `card = "bc"`.
        let left = builder()
            .account(Some("ab".to_owned()))
            .card(Some("c".to_owned()))
            .build();
        let right = builder()
            .account(Some("a".to_owned()))
            .card(Some("bc".to_owned()))
            .build();
        assert_ne!(left.fingerprint(), right.fingerprint());
    }

    #[test]
    fn fingerprint_tracks_amount_and_description() {
        let eur = Currency::new("EUR").expect("valid code");
        let baseline = builder().build();
        let other_amount = builder()
            .original_amount(Some(Money::from_minor_units(5000, eur)))
            .build();
        assert_ne!(baseline.fingerprint(), other_amount.fingerprint());
    }

    #[test]
    fn fingerprint_round_trips_through_hex() {
        let fingerprint = *builder().build().fingerprint();
        assert_eq!(
            Fingerprint::from_hex(&fingerprint.to_hex()),
            Ok(fingerprint)
        );
        assert!(Fingerprint::from_hex("not-hex").is_err());
    }

    #[test]
    fn categories_can_be_replaced_after_building() {
        let mut transaction = builder().category(Some("Зачисление".to_owned())).build();
        let identity = *transaction.fingerprint();

        transaction.set_category(Some("Подарки".to_owned()));

        assert_eq!(transaction.category(), Some("Подарки"));
        assert_eq!(
            *transaction.fingerprint(),
            identity,
            "identity survives relabelling"
        );
        transaction.set_category(None);
        assert_eq!(transaction.category(), None);
    }

    #[test]
    fn how_a_row_was_written_down_is_not_part_of_its_identity() {
        let imported = builder().build();
        let by_hand = builder().manual(true).pinned(true).build();

        assert!(!imported.is_manual(), "a parsed statement is not hand work");
        assert!(by_hand.is_manual());
        // The same money on the same day from the same account is the same
        // transaction however it was written down, so importing a statement
        // that covers a row typed by hand still recognises it as a duplicate.
        assert_eq!(imported.fingerprint(), by_hand.fingerprint());
    }

    #[test]
    fn sources_parse_from_user_spellings() {
        assert_eq!("BankT".parse::<Source>(), Ok(Source::sample()));
        assert_eq!("  demo ".parse::<Source>(), Ok(Source::demo()));
        assert_eq!("Банкбанк".parse::<Source>(), Ok(Source::bank-s()));
        assert_eq!("BankB Bank".parse::<Source>(), Ok(Source::demo-bank()));
        assert!(Source::parsed().iter().all(Source::is_parsed));

        // A bank with no parser is still a source: a row added by hand has to
        // be able to say where it came from.
        let other = "  Вклад ".parse::<Source>().expect("a filled name");
        assert_eq!(other.as_str(), "вклад");
        assert!(!other.is_parsed());
        assert_eq!("Cash".parse::<Source>(), "  cash  ".parse::<Source>());
    }

    #[test]
    fn the_two_ways_of_failing_say_which_one_happened() {
        // A source is an open label, so the only way to fail at naming one is
        // to name nothing. There is no list of expected banks to recite.
        assert_eq!("   ".parse::<Source>(), Err(TransactionError::EmptySource));
        assert_eq!(
            TransactionError::EmptySource.to_string(),
            "a source needs a name"
        );

        // A direction, on the other hand, is one of exactly two words, and
        // saying which two is the whole use of the message.
        assert_eq!(
            "sideways".parse::<TransactionKind>(),
            Err(TransactionError::UnknownKind("sideways".to_owned()))
        );
        assert_eq!(
            TransactionError::UnknownKind("sideways".to_owned()).to_string(),
            "`sideways` is not a direction; expected `income` or `expense`"
        );
    }

    #[test]
    fn mcc_is_validated_and_padded() {
        assert_eq!(Mcc::parse("0742").expect("valid").to_string(), "0742");
        assert_eq!(Mcc::parse("6012").expect("valid").get(), 6012);
        assert!(Mcc::parse("60120").is_err());
        assert!(Mcc::parse("-").is_err());
    }
}
