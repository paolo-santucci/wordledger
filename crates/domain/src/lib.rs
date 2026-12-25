use serde::{Deserialize, Serialize};

mod currency;
mod decimal;
mod decimal_string;
mod error;
pub mod files;
mod fixtures;
mod identity;
mod imported;
pub mod input;
pub mod locale_parse;
mod money;
mod price;
pub mod proposal;
mod rounding;
pub mod search_text;
mod summary;
mod time;
pub mod timer;
#[macro_use]
mod unknown;
// Declared after `unknown`: its code sets use that module's `code_set!`.
pub mod finance;

pub use currency::{Currency, CurrencyCode, CurrencyTable};
pub use decimal::{ExactDecimal, Quantity, Rate};
pub use error::{DomainError, ValueError};
pub use fixtures::{
    AllocationRow, BusinessRows, ClientCategoryRow, ClientDetailRow, ClientHistoryRow, ClientRow,
    ContactRow, ConversionRow, FileRow, FinBankFeeRow, FinBatchItemRow, FinBatchRunRow,
    FinCashReversalRow, FinCashRow, FinComponentRow, FinCreditNoteIssueRow, FinCreditNoteLineRow,
    FinCreditNoteRow, FinDocumentNumberRow, FinExchangeRateRow, FinInvoiceIssueRow,
    FinInvoiceLineRow, FinInvoiceRow, FinJobBillingRow, FinNumberingCounterRow,
    FinNumberingSequenceRow, FinPostingRow, FinRateSnapshotRow, FinReversalRow,
    FinSettlementLegRow, FinSettlementRow, FinShareAdjustmentRow, FinVoidRow, FinanceRows,
    FixtureBatch, FixtureSize, IdempotencyRow, InvoiceLineRow, InvoiceRow, IssuerRow, JobDetailRow,
    JobRow, KnownValueProbe, MembershipChangeRow, PartyChannelRow, PaymentRow, PriceRow,
    PricingRow, ProbeEntity, ProbeField, ProjectRow, QuoteItemRow, QuoteRow, ServiceGroupRow,
    ServiceRow, SpecialStatusLink, SpecialStatusRow, UnitRatioRow, UnitRow, UnitSnapshotRow,
};
pub use identity::{HumanCode, IdSource, RecordId};
pub use imported::{ImportedClientRow, ImportedNoteRow, ImportedRecords};
pub use money::Money;
pub use price::{UnitPrice, price_flat, price_item};
pub use rounding::{apply_rate, convert, cumulative_share, extend};
pub use summary::{ColumnTotals, DatasetSummary, FileSummary, RecordCounts, TotalsByCurrency};
pub use time::{CivilDate, CivilDateTime, Clock, FixedClock, UtcTimestamp};
pub use unknown::{
    ChannelKind, CodeSet, Coded, FeeKind, HistoryKind, InvoicePeriod, InvoiceStatus, JobStatus,
    MinimumFeeScope, PartyKind, PriceSource, PricingMode, QuoteStatus, RawCode, StoredMoney,
    UnitKind, WorkStatus, WorkflowMode,
};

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
mod code_set_tests;
#[cfg(test)]
mod decimal_tests;
#[cfg(test)]
mod fixture_tests;
#[cfg(test)]
mod identity_tests;
#[cfg(test)]
mod input_tests;
#[cfg(test)]
mod money_tests;
#[cfg(test)]
mod price_tests;
#[cfg(test)]
mod property_tests;
#[cfg(test)]
mod time_tests;
#[cfg(test)]
mod value_tests;
