//! Stored values this version may not recognise. They are kept byte for byte,
//! flagged for review and never written over.

use serde::{Deserialize, Serialize};

use crate::{CurrencyTable, DomainError, Money};

/// Stored text exactly as read, with no length bound and no normalization.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct RawCode(String);

impl RawCode {
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl From<&str> for RawCode {
    fn from(raw: &str) -> Self {
        Self(raw.to_owned())
    }
}

/// A closed set of stored codes. Matching is exact and case-sensitive.
pub trait CodeSet: Sized + Copy {
    fn parse_code(raw: &str) -> Option<Self>;
    fn code(self) -> &'static str;
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Coded<T: CodeSet> {
    Known(T),
    Unknown(RawCode),
}

impl<T: CodeSet> Coded<T> {
    pub fn from_stored(raw: &str) -> Self {
        T::parse_code(raw).map_or_else(|| Self::Unknown(raw.into()), Self::Known)
    }

    /// The text to write back.
    pub fn as_stored(&self) -> &str {
        match self {
            Self::Known(value) => value.code(),
            Self::Unknown(raw) => raw.as_str(),
        }
    }

    pub fn needs_review(&self) -> bool {
        matches!(self, Self::Unknown(_))
    }

    /// The gate every change to a coded field passes through.
    pub fn require_known(&self) -> Result<T, DomainError> {
        match self {
            Self::Known(value) => Ok(*value),
            Self::Unknown(_) => Err(DomainError::NeedsReview),
        }
    }
}

/// An amount read from storage, whose currency may not be in the table.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum StoredMoney {
    Known(Money),
    UnknownCurrency { raw: RawCode, minor: i64 },
}

impl StoredMoney {
    pub fn from_stored(currency: &str, minor: i64) -> Self {
        match CurrencyTable::builtin().get(currency) {
            Ok(currency) => Self::Known(Money::from_minor(currency, minor)),
            Err(_) => Self::UnknownCurrency {
                raw: currency.into(),
                minor,
            },
        }
    }

    pub fn needs_review(&self) -> bool {
        matches!(self, Self::UnknownCurrency { .. })
    }

    pub fn currency_code(&self) -> &str {
        match self {
            Self::Known(money) => money.currency_code(),
            Self::UnknownCurrency { raw, .. } => raw.as_str(),
        }
    }

    pub fn minor(&self) -> i64 {
        match self {
            Self::Known(money) => money.minor(),
            Self::UnknownCurrency { minor, .. } => *minor,
        }
    }
}

macro_rules! code_set {
    ($(#[$doc:meta])* $name:ident { $($variant:ident => $code:literal),+ }) => {
        $(#[$doc])*
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
        pub enum $name {
            $(#[serde(rename = $code)] $variant),+
        }

        impl CodeSet for $name {
            fn parse_code(raw: &str) -> Option<Self> {
                match raw {
                    $($code => Some(Self::$variant),)+
                    _ => None,
                }
            }

            fn code(self) -> &'static str {
                match self {
                    $(Self::$variant => $code),+
                }
            }
        }
    };
}

code_set!(JobStatus { Open => "open", Delivered => "delivered", Cancelled => "cancelled" });
code_set!(InvoiceStatus { Draft => "draft", Issued => "issued", Paid => "paid", Void => "void" });
code_set!(FeeKind { Bank => "bank", Card => "card", Other => "other" });
code_set!(PartyKind { Client => "client", Prospect => "prospect" });
code_set!(QuoteStatus {
    Unknown => "unknown",
    Received => "received",
    Corrected => "corrected",
    Accepted => "accepted",
    Rejected => "rejected"
});
code_set!(PricingMode { PerUnit => "per_unit", Flat => "flat", Free => "free" });
code_set!(
    /// Where a rate came from. `Legacy` marks a rate derived from a schema-3 job.
    PriceSource {
        Client => "client",
        General => "general",
        Manual => "manual",
        None => "none",
        Legacy => "legacy"
    }
);
code_set!(UnitKind {
    Words => "words",
    Hours => "hours",
    Pages => "pages",
    Flat => "flat",
    Custom => "custom"
});
code_set!(WorkflowMode { Project => "project", Independent => "independent", Mixed => "mixed" });
code_set!(MinimumFeeScope { Job => "job", Invoice => "invoice" });
code_set!(InvoicePeriod { Monthly => "monthly", Quarterly => "quarterly", Yearly => "yearly" });
code_set!(HistoryKind { Note => "note", FollowUp => "follow_up" });
code_set!(ChannelKind { Email => "email", Phone => "phone" });
code_set!(
    /// The stored status of a project, and the status shown for any work.
    WorkStatus { Open => "open", Completed => "completed", Cancelled => "cancelled" }
);

impl From<JobStatus> for WorkStatus {
    fn from(status: JobStatus) -> Self {
        match status {
            JobStatus::Open => Self::Open,
            JobStatus::Delivered => Self::Completed,
            JobStatus::Cancelled => Self::Cancelled,
        }
    }
}
