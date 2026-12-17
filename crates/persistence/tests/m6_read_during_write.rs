//! FR-UX-05, NFR-M6-01: a list read is served on its own connection while a
//! write transaction is open. Under WAL a reader sees the last commit and never
//! waits for the writer, so the grid can page while a long write runs.

use std::{
    fs,
    sync::mpsc::{channel, sync_channel},
    thread,
    time::{Duration, Instant},
};

use wl_application::{
    Activation, AuditActor, BusinessStore, BusinessTx, DatasetFiles, DatasetLocation,
    DatasetOrigin, NewDatasetInfo, ProfileCatalog, StoredDemo, WorkTx,
};
use wl_backend_api::JobQuery;
use wl_domain::{RecordId, UtcTimestamp};
use wl_persistence::{SqliteBusinessStore, SqliteDatasetFiles, SqliteProfileCatalog};

const READS: usize = 100;
const PAGE: u16 = 51;
const BUDGET: Duration = Duration::from_millis(500);

fn id(n: u8) -> RecordId {
    RecordId::from_bytes([n; 16])
}

fn at() -> UtcTimestamp {
    UtcTimestamp::parse_rfc3339("2027-03-01T10:00:00.000Z").unwrap()
}

/// A registered, active, synthetic dataset.
fn profile(root: &std::path::Path) -> SqliteBusinessStore {
    let catalog = SqliteProfileCatalog::new(root);
    catalog.prepare().unwrap();
    let location = DatasetLocation::new(root.join("datasets").join(id(1).to_string()));
    fs::create_dir_all(location.directory()).unwrap();
    let info = NewDatasetInfo {
        lineage_id: id(200),
        synthetic: true,
        created_at: at(),
        created_by_version: "9.9.9".into(),
        actor: AuditActor::Gui,
    };
    SqliteDatasetFiles.create(&location, info).unwrap();
    catalog
        .register_and_activate(Activation {
            instance: id(1),
            location,
            lineage_id: id(200),
            synthetic: true,
            origin: DatasetOrigin::Created,
            epoch: 1,
            activated_at: at(),
            replaced: None,
            staged_restore: None,
        })
        .unwrap();
    SqliteBusinessStore::registered(SqliteProfileCatalog::new(root))
}

/// The seam of OQ-42: a write transaction that has changed a row and is held
/// open until told to commit.
struct HeldWrite {
    release: std::sync::mpsc::Sender<()>,
    writer: thread::JoinHandle<()>,
}

impl HeldWrite {
    fn open(store: &'static SqliteBusinessStore) -> Self {
        let (release, wait) = channel::<()>();
        let (ready, opened) = sync_channel::<()>(0);
        let writer = thread::spawn(move || {
            store
                .write(|tx| {
                    let demo = tx.demo()?;
                    tx.store_demo(StoredDemo {
                        value: demo.value + 1,
                        revision: demo.revision + 1,
                    })?;
                    ready.send(()).unwrap();
                    // A closed channel also ends the hold, so a failed test
                    // never leaves the writer waiting.
                    let _ = wait.recv();
                    Ok(())
                })
                .unwrap();
        });
        opened.recv().unwrap();
        Self { release, writer }
    }

    fn commit(self) {
        self.release.send(()).unwrap();
        self.writer.join().unwrap();
    }
}

#[test]
fn fr_ux_05_read_during_write() {
    let root = tempfile::tempdir().unwrap();
    // The writer thread needs the store for 'static; the test owns it for its
    // whole length, so leaking one small value is the simplest sound way.
    let store: &'static SqliteBusinessStore = Box::leak(Box::new(profile(root.path())));
    let before = store.read(|tx| tx.demo()).unwrap();

    let held = HeldWrite::open(store);
    let mut times = Vec::with_capacity(READS);
    for _ in 0..READS {
        let started = Instant::now();
        let page = store
            .read(|tx| tx.list_jobs(&JobQuery::default(), None, PAGE))
            .unwrap();
        times.push(started.elapsed());
        assert!(page.len() <= usize::from(PAGE));
    }
    // The reader sees the last commit, not the open transaction.
    assert_eq!(
        store.read(|tx| tx.demo()).unwrap().revision,
        before.revision
    );
    held.commit();

    times.sort_unstable();
    let p95 = times[(READS * 95).div_ceil(100) - 1];
    println!(
        "job.list during an open write: p95 {p95:?}, max {:?}",
        times[READS - 1]
    );
    assert!(p95 < BUDGET, "p95 {p95:?}");
    // Once the write commits, the next read sees it.
    let after = store.read(|tx| tx.demo()).unwrap();
    assert_eq!(after.revision, before.revision + 1);
}
