use crate::{
    AccessGate, AuditAction, AuditActor, AuditEntry, BusinessStore, BusinessTx, LockKind,
    ProfileLock, StoredDemo, revision,
};
use wl_backend_api::{BackendError, DemoRecord, OperationId, Result};
use wl_domain::{Clock, checked_increment};

/// Demonstration use cases. Future financial rules belong in the domain, not adapters.
///
/// Each use case takes the dataset lock, passes the authorization gate and only
/// then opens a transaction; they are released in reverse order.
pub struct DemoService<S, L, G> {
    store: S,
    lock: L,
    gate: G,
    clock: Box<dyn Clock>,
    actor: AuditActor,
}

impl<S: BusinessStore, L: ProfileLock, G: AccessGate> DemoService<S, L, G> {
    /// `clock` and `actor` stamp the audit row of every write.
    pub fn new(store: S, lock: L, gate: G, clock: Box<dyn Clock>, actor: AuditActor) -> Self {
        Self {
            store,
            lock,
            gate,
            clock,
            actor,
        }
    }

    pub fn read(&self) -> Result<DemoRecord> {
        let _held = self.lock.acquire(LockKind::DatasetShared)?;
        self.gate.guarded(OperationId::DemoRead, &[], |_| {
            self.store.read(|tx| record(tx.epoch()?, tx.demo()?))
        })
    }

    pub fn increment(&self, expected_revision: i64) -> Result<DemoRecord> {
        let _held = self.lock.acquire(LockKind::DatasetShared)?;
        self.gate.guarded(OperationId::DemoIncrement, &[], |_| {
            self.store.write(|tx| {
                let epoch = tx.epoch()?;
                let next = next_demo(epoch, tx.demo()?, expected_revision)?;
                // Encoded before the write: an unencodable revision is never stored.
                let updated = record(epoch, next)?;
                tx.store_demo(next)?;
                tx.append_audit(AuditEntry::succeeded(
                    self.clock.now(),
                    self.actor,
                    AuditAction::DemoIncrement,
                ))?;
                Ok(updated)
            })
        })
    }
}

fn next_demo(epoch: u32, previous: StoredDemo, expected_revision: i64) -> Result<StoredDemo> {
    if revision::expose(epoch, previous.revision)? != expected_revision {
        return Err(BackendError::Conflict);
    }
    Ok(StoredDemo {
        value: checked_increment(previous.value).ok_or(BackendError::InvalidValue)?,
        revision: checked_increment(previous.revision).ok_or(BackendError::InvalidValue)?,
    })
}

fn record(epoch: u32, demo: StoredDemo) -> Result<DemoRecord> {
    Ok(DemoRecord {
        value: demo.value,
        revision: revision::expose(epoch, demo.revision)?,
    })
}
