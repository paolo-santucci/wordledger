//! Value types shared by requests and responses.

use serde::de::Deserializer;
use serde::ser::{Error as _, Serializer};
use serde::{Deserialize, Serialize};
use wl_domain::RecordId;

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
);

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
