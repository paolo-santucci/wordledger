//! Value types shared by requests and responses.

use serde::de::Deserializer;
use serde::ser::{Error as _, Serializer};
use serde::{Deserialize, Serialize};
use wl_domain::{CivilDate, RecordId};

use crate::{RateDirection, RateSource, RecordKind};

/// Text as a user types and reads it, for the graphical interface.
pub mod input {
    pub use wl_domain::input::{
        RegionalFormat, format_date, format_date_time, format_decimal, parse_date, parse_date_time,
        parse_decimal,
    };

    use crate::Language;

    /// The regional format follows the interface language.
    pub trait ForLanguage {
        fn for_language(language: Language) -> Self;
    }

    impl ForLanguage for RegionalFormat {
        fn for_language(language: Language) -> Self {
            match language {
                Language::It => Self::It,
                Language::En => Self::En,
            }
        }
    }
}

macro_rules! record_ids {
    ($($name:ident),+ $(,)?) => {
        $(
            #[derive(
                Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize,
            )]
            pub struct $name(pub RecordId);
        )+
    };
}

record_ids!(
    ClientId,
    ContactId,
    HistoryEntryId,
    ServiceGroupId,
    ServiceId,
    UnitId,
    UnitRatioId,
    PriceId,
    SpecialStatusId,
    ProjectId,
    JobId,
    QuoteId,
    QuoteItemId,
    InvoiceId,
    InvoiceLineId,
    CreditNoteId,
    PaymentId,
    RefundId,
    SettlementId,
    ExchangeRateId,
    NumberingId,
    BatchId,
    LegacyInvoiceId,
    LegacyPaymentId,
    RenditionId,
    TemplateId,
    TemplateVersionId,
    FileEntryId,
    FsOperationId,
    IncidentId,
    LegacySourceId,
);

/// A record named by another one, with the text a user knows it by.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RecordRef {
    pub kind: RecordKind,
    pub id: RecordId,
    pub code: Option<String>,
    /// The legal number, once one is allocated.
    pub number: Option<String>,
}

/// A figure that may be impossible to know. It is never shown as zero.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "state", content = "value", rename_all = "snake_case")]
pub enum Availability<T> {
    Available(T),
    Unavailable(UnavailableReason),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UnavailableReason {
    NetOnlyMovement,
    LegacyWithoutRate,
    NoValuationRate,
    UnknownCurrency,
    NotApplicable,
}

/// A rate as entered: base-currency units per one unit of the other currency.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RateInput {
    /// Decimal text above zero, with a scale of at most 12.
    pub rate: String,
    pub rate_on: CivilDate,
    pub catalogue_rate: Option<ExchangeRateId>,
}

/// The rate a document or movement was posted with.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct RateSnapshotView {
    pub currency: String,
    pub base_currency: String,
    pub rate: String,
    pub direction: RateDirection,
    pub rate_on: CivilDate,
    pub source: RateSource,
    pub catalogue_rate: Option<ExchangeRateId>,
}

/// Money as text, in the JSON shape of the domain's `Money`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Amount {
    pub currency: String,
    pub amount: String,
}

/// A stored code as shown to a client. A missing `value` is a code this
/// version does not know; the record is then read-only.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Coded<T> {
    pub value: Option<T>,
    pub code: String,
    pub needs_review: bool,
}

/// A change to a clearable field: an absent JSON field keeps the value, `null`
/// clears it and anything else replaces it.
///
/// Every field of this type needs
/// `#[serde(default, skip_serializing_if = "Patch::is_keep")]`. Without
/// `default` an absent field reads as `Clear`; serializing a `Keep` fails
/// rather than writing the `null` that means `Clear`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Patch<T> {
    #[default]
    Keep,
    Clear,
    Set(T),
}

impl<T> Patch<T> {
    pub fn is_keep(&self) -> bool {
        matches!(self, Self::Keep)
    }
}

impl<T: Serialize> Serialize for Patch<T> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match self {
            Self::Keep => Err(S::Error::custom("a kept field must be skipped")),
            Self::Clear => serializer.serialize_none(),
            Self::Set(value) => serializer.serialize_some(value),
        }
    }
}

impl<'de, T: Deserialize<'de>> Deserialize<'de> for Patch<T> {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        Option::<T>::deserialize(deserializer).map(|value| value.map_or(Self::Clear, Self::Set))
    }
}

/// An email address or telephone number as entered.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ChannelInput {
    pub value: String,
    pub label: Option<String>,
    pub primary: bool,
}
