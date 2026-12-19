//! The structured-import run store of schema 7 through the application port only
//! (FR-74, NFR-M6-12): a keyed run, chunk-atomic row records, state moves and
//! the done-row lookup a retry skips by.

use std::fs;

use wl_application::transfer::{ImportRunStore, RowOutcome, RowResult, RunKey, RunState};
use wl_application::{
    Activation, AuditActor, DatasetFiles, DatasetLocation, DatasetOrigin, NewDatasetInfo,
    ProfileCatalog,
};
use wl_backend_api::{BackendError, ErrorCode, ImportRunId, ImportScenario};
use wl_domain::{RecordId, UtcTimestamp};
use wl_persistence::{SqliteBusinessStore, SqliteDatasetFiles, SqliteProfileCatalog};

fn id(n: u8) -> RecordId {
    RecordId::from_bytes([n; 16])
}

fn at() -> UtcTimestamp {
    UtcTimestamp::parse_rfc3339("2027-03-01T10:00:00.000Z").unwrap()
}

/// A run key: the lowercase hex SHA-256 the application derives from source and mapping.
fn key(n: u8) -> RunKey {
    RunKey(format!("{:02x}", n).repeat(32))
}

struct Profile {
    root: tempfile::TempDir,
    store: SqliteBusinessStore,
}

impl Profile {
    fn new() -> Self {
        let root = tempfile::tempdir().unwrap();
        let catalog = SqliteProfileCatalog::new(root.path());
        catalog.prepare().unwrap();
        let location = DatasetLocation::new(root.path().join("datasets").join(id(1).to_string()));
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
        let store = SqliteBusinessStore::registered(SqliteProfileCatalog::new(root.path()));
        Self { root, store }
    }

    /// A direct connection, for what the application cannot see.
    fn database(&self) -> rusqlite::Connection {
        let path = self
            .root
            .path()
            .join("datasets")
            .join(id(1).to_string())
            .join("business.sqlite");
        rusqlite::Connection::open(path).unwrap()
    }

    fn recorded(&self) -> i64 {
        self.database()
            .query_row("SELECT COUNT(*) FROM imp_row", [], |row| row.get(0))
            .unwrap()
    }
}

fn created(row: u64) -> RowOutcome {
    RowOutcome {
        row,
        result: RowResult::Created,
    }
}

fn rejected(row: u64, column: &str, code: &str) -> RowOutcome {
    RowOutcome {
        row,
        result: RowResult::Rejected {
            column: column.to_owned(),
            code: ErrorCode(code.to_owned()),
        },
    }
}

#[test]
fn fr_other_04_run_store() {
    let profile = Profile::new();
    let store = &profile.store;

    let run = store
        .begin(&key(1), ImportScenario::Clients, 500, at())
        .unwrap();
    let again = store
        .begin(&key(1), ImportScenario::Clients, 500, at())
        .unwrap();
    assert_eq!(again, run);
    assert_eq!(run.state, RunState::Running);

    // Rows 1..500 in one chunk, row 100 named twice so the 250th insert fails.
    let mut chunk: Vec<RowOutcome> = (1..=500).map(created).collect();
    chunk[249] = created(100);
    let failure = store.record(run.id, &chunk).unwrap_err();
    assert!(!matches!(failure, BackendError::NotFound), "{failure:?}");
    assert_eq!(profile.recorded(), 0, "a failed chunk leaves nothing");
    assert!(store.done_rows(run.id, 1, 500).unwrap().is_empty());

    // The same chunk, correct, commits whole.
    let chunk: Vec<RowOutcome> = (1..=500).map(created).collect();
    store.record(run.id, &chunk).unwrap();
    assert_eq!(profile.recorded(), 500);

    // imp_row can hold a row number, an outcome, a record reference and a code: no cell.
    let database = profile.database();
    let mut statement = database.prepare("PRAGMA table_info(imp_row)").unwrap();
    let columns: Vec<(String, String)> = statement
        .query_map([], |row| Ok((row.get(1)?, row.get(2)?)))
        .unwrap()
        .map(Result::unwrap)
        .collect();
    let expected = [
        ("run_id", "TEXT"),
        ("row_no", "INTEGER"),
        ("outcome", "TEXT"),
        ("record_kind", "TEXT"),
        ("record_id", "TEXT"),
        ("reason_code", "TEXT"),
    ];
    assert_eq!(
        columns,
        expected.map(|(name, kind)| (name.to_owned(), kind.to_owned())),
        "imp_row grew a column: check it cannot store a cell value"
    );
}

#[test]
fn a_run_records_rows_and_reports_done_and_rejected_ones() {
    let profile = Profile::new();
    let store = &profile.store;
    let run = store.begin(&key(2), ImportScenario::Jobs, 5, at()).unwrap();
    assert_eq!(store.get(run.id).unwrap(), run);
    assert_eq!((run.rows, run.created), (5, 0));

    store
        .record(
            run.id,
            &[
                created(1),
                rejected(2, "Amount | gross", "INVALID_VALUE"),
                created(4),
            ],
        )
        .unwrap();
    assert_eq!(store.done_rows(run.id, 2, 4).unwrap(), vec![2, 4]);
    assert_eq!(store.done_rows(run.id, 5, 5).unwrap(), Vec::<u64>::new());
    let problems = store.rejected(run.id).unwrap();
    assert_eq!(problems.len(), 1);
    assert_eq!(
        (
            problems[0].row,
            problems[0].column.as_str(),
            problems[0].code.0.as_str()
        ),
        (2, "Amount | gross", "INVALID_VALUE")
    );
    assert_eq!(store.get(run.id).unwrap().created, 2);

    // A row is recorded once, and only within the run's rows.
    assert!(store.record(run.id, &[created(1)]).is_err());
    assert!(store.record(run.id, &[created(6)]).is_err());
    assert!(store.record(run.id, &[created(0)]).is_err());
    assert_eq!(profile.recorded(), 3);
}

#[test]
fn a_run_moves_from_running_to_one_final_state() {
    let profile = Profile::new();
    let store = &profile.store;
    let run = store
        .begin(&key(3), ImportScenario::Contacts, 1, at())
        .unwrap();

    assert!(matches!(
        store.finish(run.id, RunState::Running),
        Err(BackendError::Rule(_))
    ));
    assert_eq!(
        store.finish(run.id, RunState::Done).unwrap().state,
        RunState::Done
    );
    // Finishing again the same way is harmless; another way is refused.
    assert_eq!(
        store.finish(run.id, RunState::Done).unwrap().state,
        RunState::Done
    );
    assert!(matches!(
        store.finish(run.id, RunState::Failed),
        Err(BackendError::Rule(_))
    ));
    // A finished run takes no more rows and a retry gets it back unchanged.
    assert!(matches!(
        store.record(run.id, &[created(1)]),
        Err(BackendError::Rule(_))
    ));
    assert_eq!(
        store
            .begin(&key(3), ImportScenario::Contacts, 1, at())
            .unwrap()
            .state,
        RunState::Done
    );
}

#[test]
fn a_failed_or_cancelled_run_resumes_on_the_same_key() {
    let profile = Profile::new();
    let store = &profile.store;
    for (n, state) in [(4, RunState::Failed), (5, RunState::Cancelled)] {
        let run = store
            .begin(&key(n), ImportScenario::Clients, 3, at())
            .unwrap();
        store.record(run.id, &[created(1)]).unwrap();
        store.finish(run.id, state).unwrap();

        let resumed = store
            .begin(&key(n), ImportScenario::Clients, 3, at())
            .unwrap();
        assert_eq!((resumed.id, resumed.state), (run.id, RunState::Running));
        assert_eq!(store.done_rows(run.id, 1, 3).unwrap(), vec![1]);
        store.record(run.id, &[created(2)]).unwrap();
    }
}

#[test]
fn an_unknown_run_is_not_found_and_a_malformed_key_is_refused() {
    let profile = Profile::new();
    let store = &profile.store;
    let ghost = ImportRunId(id(99));
    assert!(matches!(store.get(ghost), Err(BackendError::NotFound)));
    assert!(matches!(
        store.done_rows(ghost, 1, 2),
        Err(BackendError::NotFound)
    ));
    assert!(matches!(
        store.record(ghost, &[]),
        Err(BackendError::NotFound)
    ));
    assert!(matches!(
        store.finish(ghost, RunState::Done),
        Err(BackendError::NotFound)
    ));
    assert!(matches!(store.rejected(ghost), Err(BackendError::NotFound)));

    for bad in ["", "abc", &"G".repeat(64), &"A".repeat(64)] {
        let attempt = store.begin(&RunKey(bad.to_owned()), ImportScenario::Clients, 1, at());
        assert!(matches!(attempt, Err(BackendError::InvalidValue)), "{bad}");
    }
}
