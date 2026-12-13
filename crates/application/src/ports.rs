use wl_backend_api::{BackendError, Result, StagedRestoreId};
use wl_domain::{
    Capability, DatasetSummary, FixtureBatch, HumanCode, KnownValueProbe, UtcTimestamp,
};

use crate::{AuditActor, AuditEntry, AuditSeq};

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
}

impl CodeSeries {
    /// The stored series name.
    pub fn name(self) -> &'static str {
        match self {
            Self::Client => "client",
            Self::Job => "job",
            Self::Invoice => "invoice",
            Self::Payment => "payment",
        }
    }
}

/// The business repository. The closure scope is the transaction.
pub trait BusinessStore: Send + Sync {
    type Tx<'a>: BusinessTx
    where
        Self: 'a;

    /// Runs `work` over committed data only.
    fn read<T>(&self, work: impl FnOnce(&mut Self::Tx<'_>) -> Result<T>) -> Result<T>;

    /// Runs `work` in an exclusive-writer transaction, committing only if it
    /// returns `Ok`.
    fn write<T>(&self, work: impl FnOnce(&mut Self::Tx<'_>) -> Result<T>) -> Result<T>;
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

/// Authorization checkpoint around one use case.
pub trait AccessGate: Send + Sync {
    /// Runs `action` only if the caller holds `capability`, and keeps that
    /// decision in force until `action` returns.
    fn guarded<T>(&self, capability: Capability, action: impl FnOnce() -> Result<T>) -> Result<T>;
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
