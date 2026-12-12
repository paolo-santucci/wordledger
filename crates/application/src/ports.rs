use wl_backend_api::Result;
use wl_domain::Capability;

use crate::{AuditEntry, AuditSeq};

/// The demo row as persisted: its revision carries no dataset epoch.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StoredDemo {
    pub value: i64,
    pub revision: i64,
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
