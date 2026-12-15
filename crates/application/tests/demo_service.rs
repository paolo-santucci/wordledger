#[path = "support/no_documents.rs"]
mod no_documents;

#[macro_use]
#[path = "support/unused_ports.rs"]
mod unused_ports;

use std::sync::{Arc, Mutex};
use wl_application::{
    AccessGate, AuditActor, AuditEntry, AuditSeq, BusinessStore, BusinessTx, DemoService, Grant,
    HeldLock, LockKind, ProfileLock, StoredDemo,
};
use wl_backend_api::{BackendError, DemoRecord, FieldId, OperationId, Result};
use wl_domain::{FixedClock, UtcTimestamp};

/// Shared state of the three fake ports, so their calls land in one ordered log.
#[derive(Default)]
struct World {
    log: Vec<&'static str>,
    committed: (i64, i64),
    locked: bool,
    deny: bool,
    busy: bool,
    fail_after_write: bool,
    epoch: u32,
}

#[derive(Clone)]
struct Fake(Arc<Mutex<World>>);

impl Fake {
    fn stored(value: i64, revision: i64) -> Self {
        Self(Arc::new(Mutex::new(World {
            committed: (value, revision),
            ..World::default()
        })))
    }
    fn with<T>(&self, change: impl FnOnce(&mut World) -> T) -> T {
        change(&mut self.0.lock().unwrap())
    }
    fn record(&self, event: &'static str) {
        self.with(|world| world.log.push(event));
    }
    fn take_log(&self) -> Vec<&'static str> {
        self.with(|world| std::mem::take(&mut world.log))
    }
    fn committed(&self) -> (i64, i64) {
        self.with(|world| world.committed)
    }
    fn service(&self) -> DemoService<Fake, Fake, Fake> {
        let now = UtcTimestamp::parse_rfc3339("2026-12-12T10:00:00.000Z").unwrap();
        DemoService::new(
            self.clone(),
            self.clone(),
            self.clone(),
            Box::new(FixedClock::new(now)),
            AuditActor::Gui,
        )
    }
}

struct FakeTx {
    fake: Fake,
    staged: (i64, i64),
}

no_documents::no_document_store!(FakeTx);

impl BusinessTx for FakeTx {
    fn epoch(&mut self) -> Result<u32> {
        Ok(self.fake.with(|world| world.epoch))
    }
    fn demo(&mut self) -> Result<StoredDemo> {
        self.fake.record("demo");
        let (value, revision) = self.staged;
        Ok(StoredDemo { value, revision })
    }
    fn store_demo(&mut self, demo: StoredDemo) -> Result<()> {
        self.fake.record("store_demo");
        self.staged = (demo.value, demo.revision);
        if self.fake.with(|world| world.fail_after_write) {
            return Err(BackendError::Storage);
        }
        Ok(())
    }
    fn append_audit(&mut self, _entry: AuditEntry) -> Result<AuditSeq> {
        self.fake.record("audit");
        Ok(AuditSeq(1))
    }
}

unused_ports!(FakeTx);

impl BusinessStore for Fake {
    type Tx<'a> = FakeTx;

    fn read<T>(&self, work: impl FnOnce(&mut FakeTx) -> Result<T>) -> Result<T> {
        self.record("begin_read");
        work(&mut FakeTx {
            fake: self.clone(),
            staged: self.committed(),
        })
    }
    fn write<T>(&self, work: impl FnOnce(&mut FakeTx) -> Result<T>) -> Result<T> {
        self.record("begin");
        let mut tx = FakeTx {
            fake: self.clone(),
            staged: self.committed(),
        };
        let output = work(&mut tx)?;
        self.record("commit");
        self.with(|world| world.committed = tx.staged);
        Ok(output)
    }
}

struct Release(Fake);
impl Drop for Release {
    fn drop(&mut self) {
        self.0.with(|world| world.locked = false);
        self.0.record("release");
    }
}

impl ProfileLock for Fake {
    fn acquire(&self, kind: LockKind) -> Result<HeldLock> {
        assert_eq!(kind, LockKind::DatasetShared);
        if self.with(|world| world.busy || std::mem::replace(&mut world.locked, true)) {
            return Err(BackendError::Storage);
        }
        self.record("lock");
        Ok(HeldLock::new(Release(self.clone())))
    }
}

impl AccessGate for Fake {
    fn guarded<T>(
        &self,
        op: OperationId,
        fields: &[FieldId],
        action: impl FnOnce(Grant) -> Result<T>,
    ) -> Result<T> {
        assert!(fields.is_empty(), "the demo operations take no field");
        self.record(match op {
            OperationId::DemoRead => "gate_read",
            OperationId::DemoIncrement => "gate",
            _ => "gate_other",
        });
        if self.with(|world| world.deny) {
            return Err(BackendError::AccessDenied);
        }
        action(Grant {
            policy_revision: None,
        })
    }
}

#[test]
fn increment_commits_once_inside_lock_and_gate() {
    let fake = Fake::stored(7, 3);
    let record = fake.service().increment(3).unwrap();
    assert_eq!(
        record,
        DemoRecord {
            value: 8,
            revision: 4
        }
    );
    assert_eq!(
        fake.take_log(),
        [
            "lock",
            "gate",
            "begin",
            "demo",
            "store_demo",
            "audit",
            "commit",
            "release"
        ]
    );
    assert_eq!(fake.committed(), (8, 4));
}

#[test]
fn read_returns_the_stored_record_under_the_read_capability() {
    let fake = Fake::stored(7, 3);
    assert_eq!(
        fake.service().read().unwrap(),
        DemoRecord {
            value: 7,
            revision: 3
        }
    );
    assert_eq!(
        fake.take_log(),
        ["lock", "gate_read", "begin_read", "demo", "release"]
    );
}

#[test]
fn stale_revision_is_a_conflict_without_commit() {
    let fake = Fake::stored(7, 3);
    assert!(matches!(
        fake.service().increment(2),
        Err(BackendError::Conflict)
    ));
    assert_eq!(
        fake.take_log(),
        ["lock", "gate", "begin", "demo", "release"]
    );
    assert_eq!(fake.committed(), (7, 3));
}

#[test]
fn denied_gate_never_opens_a_transaction() {
    let fake = Fake::stored(7, 3);
    fake.with(|world| world.deny = true);
    assert!(matches!(
        fake.service().increment(3),
        Err(BackendError::AccessDenied)
    ));
    assert_eq!(fake.take_log(), ["lock", "gate", "release"]);
}

#[test]
fn lock_failure_is_returned_before_gate_and_store() {
    let fake = Fake::stored(7, 3);
    fake.with(|world| world.busy = true);
    assert!(matches!(
        fake.service().increment(3),
        Err(BackendError::Storage)
    ));
    assert!(fake.take_log().is_empty());
}

#[test]
fn failure_after_the_first_write_commits_nothing_and_releases_the_lock() {
    let fake = Fake::stored(7, 3);
    fake.with(|world| world.fail_after_write = true);
    assert!(matches!(
        fake.service().increment(3),
        Err(BackendError::Storage)
    ));
    assert_eq!(
        fake.take_log(),
        ["lock", "gate", "begin", "demo", "store_demo", "release"]
    );
    assert_eq!(fake.committed(), (7, 3));

    fake.with(|world| world.fail_after_write = false);
    assert_eq!(fake.service().increment(3).unwrap().revision, 4);
}

#[test]
fn overflowing_counters_are_refused_without_a_write() {
    for (value, revision) in [(i64::MAX, 0), (0, i64::MAX)] {
        let fake = Fake::stored(value, revision);
        assert!(matches!(
            fake.service().increment(revision),
            Err(BackendError::InvalidValue)
        ));
        assert!(!fake.take_log().contains(&"store_demo"));
    }
}

const LAST_STORED: i64 = (1 << 32) - 1;
const LAST_EPOCH: u32 = (1 << 20) - 1;

fn in_epoch(epoch: u32, stored: i64) -> Fake {
    let fake = Fake::stored(7, stored);
    fake.with(|world| world.epoch = epoch);
    fake
}

#[test]
fn epoch_zero_exposes_the_stored_revision() {
    assert_eq!(in_epoch(0, 3).service().read().unwrap().revision, 3);
}

#[test]
fn the_largest_exposed_revision_stays_below_two_to_the_53() {
    let exposed = in_epoch(LAST_EPOCH, LAST_STORED)
        .service()
        .read()
        .unwrap()
        .revision;
    assert_eq!(exposed, (i64::from(LAST_EPOCH) << 32) | LAST_STORED);
    assert!(exposed < 1 << 53);
}

#[test]
fn increment_accepts_and_returns_the_exposed_revision_of_its_epoch() {
    let fake = in_epoch(2, 3);
    let record = fake.service().increment((2 << 32) | 3).unwrap();
    assert_eq!(record.revision, (2 << 32) | 4);
    assert_eq!(fake.committed(), (8, 4), "the store keeps no epoch");
}

#[test]
fn a_revision_of_another_epoch_with_equal_low_bits_is_a_conflict() {
    let fake = in_epoch(1, 3);
    for stale in [3, (2 << 32) | 3] {
        assert!(matches!(
            fake.service().increment(stale),
            Err(BackendError::Conflict)
        ));
    }
    assert_eq!(fake.committed(), (7, 3));
}

#[test]
fn revisions_outside_the_encodable_range_are_refused() {
    for (epoch, stored) in [(0, LAST_STORED + 1), (LAST_EPOCH + 1, 0), (0, -1)] {
        assert!(matches!(
            in_epoch(epoch, stored).service().read(),
            Err(BackendError::InvalidValue)
        ));
    }
}

#[test]
fn an_increment_never_stores_a_revision_of_two_to_the_32() {
    let fake = in_epoch(0, LAST_STORED);
    assert!(matches!(
        fake.service().increment(LAST_STORED),
        Err(BackendError::InvalidValue)
    ));
    assert_eq!(fake.committed(), (7, LAST_STORED));
}
