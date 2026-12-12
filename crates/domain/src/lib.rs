use serde::{Deserialize, Serialize};

mod currency;
mod decimal;
mod decimal_string;
mod error;
mod fixtures;
mod identity;
mod money;
mod rounding;
mod summary;
mod time;
mod unknown;

pub use currency::{Currency, CurrencyCode, CurrencyTable};
pub use decimal::{ExactDecimal, Quantity, Rate};
pub use error::DomainError;
pub use fixtures::{
    AllocationRow, ClientRow, FileRow, FixtureBatch, FixtureSize, InvoiceLineRow, InvoiceRow,
    JobRow, KnownValueProbe, PaymentRow, ProbeEntity, ProbeField,
};
pub use identity::{HumanCode, IdSource, RecordId};
pub use money::Money;
pub use rounding::{apply_rate, convert, cumulative_share, extend};
pub use summary::{ColumnTotals, DatasetSummary, FileSummary, RecordCounts, TotalsByCurrency};
pub use time::{CivilDate, Clock, FixedClock, UtcTimestamp};
pub use unknown::{CodeSet, Coded, FeeKind, InvoiceStatus, JobStatus, RawCode, StoredMoney};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AccessMode {
    Disabled,
    ReadOnly,
    ReadWrite,
}
impl AccessMode {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Disabled => "disabled",
            Self::ReadOnly => "read_only",
            Self::ReadWrite => "read_write",
        }
    }
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "disabled" => Some(Self::Disabled),
            "read_only" => Some(Self::ReadOnly),
            "read_write" => Some(Self::ReadWrite),
            _ => None,
        }
    }
    pub fn rank(self) -> u8 {
        match self {
            Self::Disabled => 0,
            Self::ReadOnly => 1,
            Self::ReadWrite => 2,
        }
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ExternalInterface {
    Cli,
    Mcp,
}
impl ExternalInterface {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Cli => "cli",
            Self::Mcp => "mcp",
        }
    }
}
#[derive(Debug, Clone, Copy)]
pub enum Capability {
    Read,
    Write,
}
impl Capability {
    pub fn permitted(self, mode: AccessMode) -> bool {
        matches!(
            (self, mode),
            (Self::Read, AccessMode::ReadOnly | AccessMode::ReadWrite)
                | (Self::Write, AccessMode::ReadWrite)
        )
    }
}
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct DemoRecord {
    pub value: i64,
    pub revision: i64,
}

/// Effective interface policy plus its monotonically increasing revision.
/// Callers must pass `revision` back as the expected revision when changing a
/// policy so a stale read can never silently overwrite a newer decision (ABA).
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
pub struct PolicyRecord {
    pub interface: ExternalInterface,
    pub mode: AccessMode,
    pub revision: i64,
}

pub fn checked_increment(value: i64) -> Option<i64> {
    value.checked_add(1)
}

#[cfg(test)]
mod decimal_tests;
#[cfg(test)]
mod fixture_tests;
#[cfg(test)]
mod identity_tests;
#[cfg(test)]
mod money_tests;
#[cfg(test)]
mod property_tests;
#[cfg(test)]
mod time_tests;
#[cfg(test)]
mod value_tests;

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn permission_matrix() {
        for mode in [
            AccessMode::Disabled,
            AccessMode::ReadOnly,
            AccessMode::ReadWrite,
        ] {
            assert_eq!(
                Capability::Read.permitted(mode),
                mode != AccessMode::Disabled
            );
            assert_eq!(
                Capability::Write.permitted(mode),
                mode == AccessMode::ReadWrite
            );
        }
    }
}
