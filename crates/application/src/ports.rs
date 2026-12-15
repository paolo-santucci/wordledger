use wl_backend_api::{BackendError, FieldId, OperationId, Result, Serialize, StagedRestoreId};
use wl_domain::{DatasetSummary, FixtureBatch, HumanCode, KnownValueProbe, UtcTimestamp};

use crate::documents::{BlobTx, FactsTx, IssueJournalTx, IssuerTx, RenditionTx};
use crate::files::{FileEntryTx, FolderTx, FsOperationTx, IncidentTx};
use crate::templates::TemplateTx;
use crate::{
    AuditActor, AuditEntry, AuditSeq, BatchTx, CashTx, CreditTx, CrmTx, FinanceReportTx,
    IdempotencyTx, InvoiceTx, LedgerTx, LegacyFinanceTx, NumberingTx, PricingTx, QuoteTx, RateTx,
    ReferenceTx, SettingsTx, WorkTx,
};

/// The demo row as persisted: its revision carries no dataset epoch.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StoredDemo {
    pub value: i64,
    pub revision: i64,
}

/// The series a human code is allocated from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CodeSeries {
    Client,
    Job,
    Invoice,
    Payment,
    Project,
    Quote,
    CreditNote,
    Refund,
    Batch,
}

impl CodeSeries {
    /// The stored series name.
    pub fn name(self) -> &'static str {
        match self {
            Self::Client => "client",
            Self::Job => "job",
            Self::Invoice => "invoice",
            Self::Payment => "payment",
            Self::Project => "project",
            Self::Quote => "quote",
            Self::CreditNote => "credit_note",
            Self::Refund => "refund",
            Self::Batch => "batch",
        }
    }
}

/// The business repository. The closure scope is the transaction.
pub trait BusinessStore: Send + Sync {
    type Tx<'a>: BusinessTx
        + ReferenceTx
        + CrmTx
        + PricingTx
        + WorkTx
        + QuoteTx
        + SettingsTx
        + IdempotencyTx
        + InvoiceTx
        + CreditTx
        + CashTx
        + LedgerTx
        + NumberingTx
        + RateTx
        + FinanceReportTx
        + BatchTx
        + LegacyFinanceTx
        + DocumentStoreTx
    where
        Self: 'a;

    /// Runs `work` over committed data only.
    fn read<T>(&self, work: impl FnOnce(&mut Self::Tx<'_>) -> Result<T>) -> Result<T>;

    /// Runs `work` in an exclusive-writer transaction, committing only if it
    /// returns `Ok`.
    fn write<T>(&self, work: impl FnOnce(&mut Self::Tx<'_>) -> Result<T>) -> Result<T>;
}

/// The document, template and file ports of one transaction.
pub trait DocumentStoreTx:
    BlobTx
    + IssuerTx
    + FactsTx
    + RenditionTx
    + IssueJournalTx
    + TemplateTx
    + FolderTx
    + FileEntryTx
    + FsOperationTx
    + IncidentTx
{
}

impl<T> DocumentStoreTx for T where
    T: BlobTx
        + IssuerTx
        + FactsTx
        + RenditionTx
        + IssueJournalTx
        + TemplateTx
        + FolderTx
        + FileEntryTx
        + FsOperationTx
        + IncidentTx
{
}

/// Operations available inside one business transaction.
pub trait BusinessTx {
    /// Epoch of the active dataset.
    fn epoch(&mut self) -> Result<u32>;
    fn demo(&mut self) -> Result<StoredDemo>;
    fn store_demo(&mut self, demo: StoredDemo) -> Result<()>;
    /// Records `entry` in this transaction, so it commits or rolls back with it.
    fn append_audit(&mut self, entry: AuditEntry) -> Result<AuditSeq>;

    // The record operations fail closed in a store that does not keep records.

    /// The next code of `series`, never one committed before. It appends its own
    /// audit row, stamped with `at` and `actor`.
    fn allocate_code(
        &mut self,
        _series: CodeSeries,
        _at: UtcTimestamp,
        _actor: AuditActor,
    ) -> Result<HumanCode> {
        Err(BackendError::Storage)
    }
    /// Exact counts and totals of everything stored.
    fn summary(&mut self) -> Result<DatasetSummary> {
        Err(BackendError::Storage)
    }
    /// The stored text of one value, or `None` if there is no such record or the
    /// value is absent.
    fn known_value(&mut self, _probe: &KnownValueProbe) -> Result<Option<String>> {
        Err(BackendError::Storage)
    }
    /// Loads all of `batch`, or nothing, into an empty synthetic dataset, which
    /// takes the batch lineage. It appends the `fixture.seed` audit row itself.
    fn bulk_load(
        &mut self,
        _batch: &FixtureBatch,
        _at: UtcTimestamp,
        _actor: AuditActor,
    ) -> Result<()> {
        Err(BackendError::Storage)
    }
}

/// What the gate established about the caller it admitted.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Grant {
    /// Revision of the policy the decision rests on; `None` for the owner and
    /// diagnostics, whom no policy restricts.
    pub policy_revision: Option<i64>,
}

/// Authorization checkpoint around one use case.
pub trait AccessGate: Send + Sync {
    /// Runs `action` only if the caller may run `op` and write every one of
    /// `fields`, and keeps that decision in force until `action` returns.
    fn guarded<T>(
        &self,
        op: OperationId,
        fields: &[FieldId],
        action: impl FnOnce(Grant) -> Result<T>,
    ) -> Result<T>;
}

/// Identifies a payload by its content, so that a confirmation or a repeated
/// request can be matched to what was first seen.
pub trait Fingerprinter: Send + Sync {
    /// 64 lowercase hex digits, equal for equal content in any key order.
    fn of<T: Serialize + ?Sized>(&self, value: &T) -> Result<String>;
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LockKind {
    MaintenanceExclusive,
    DatasetShared,
    DatasetExclusive,
    /// Exclusive, on one staged restore, by the process reviewing it.
    StagingReview(StagedRestoreId),
}

/// An acquired profile lock, released on drop.
pub struct HeldLock {
    _guard: Box<dyn Send>,
}

impl HeldLock {
    pub fn new(guard: impl Send + 'static) -> Self {
        Self {
            _guard: Box::new(guard),
        }
    }
}

pub trait ProfileLock: Send + Sync {
    fn acquire(&self, kind: LockKind) -> Result<HeldLock>;
}

#[cfg(test)]
mod tests {
    use super::CodeSeries;

    #[test]
    fn the_finance_series_have_their_stored_names() {
        assert_eq!(CodeSeries::CreditNote.name(), "credit_note");
        assert_eq!(CodeSeries::Refund.name(), "refund");
        assert_eq!(CodeSeries::Batch.name(), "batch");
    }
}
