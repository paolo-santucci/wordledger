//! Startup, creation, upgrade and adoption through the composed backends, over
//! real files in a temporary profile.

use super::*;
use std::{collections::BTreeMap, fs};
use wl_application::{BusinessStore, BusinessTx, StoredDemo};
use wl_backend_api::{
    CancelToken, CrmBackend, DamageReason, DatasetAdmin, DatasetState, Language, OperationStage,
    PreOperationBackup, PreferenceAdmin, ProgressSink, UserConfirmed,
};
use wl_domain::{FixedClock, UtcTimestamp};
use wl_platform::ProfileLayout;

const NOW: &str = "2001-02-03T04:05:06.007Z";

struct Quiet;
impl ProgressSink for Quiet {
    fn stage(&self, _stage: OperationStage) {}
}

fn fixed_clock() -> Arc<dyn Clock> {
    Arc::new(FixedClock::new(UtcTimestamp::parse_rfc3339(NOW).unwrap()))
}

fn open(root: &Path) -> GuiBackend {
    GuiBackend::initialize(root, fixed_clock()).unwrap()
}

/// The GUI plus both external interfaces, each allowed to read and write.
fn interfaces(root: &Path) -> (GuiBackend, [LocalBackend; 2]) {
    let gui = open(root);
    for interface in [ExternalInterface::Cli, ExternalInterface::Mcp] {
        let revision = gui.policy(interface).unwrap().revision;
        gui.set_policy(interface, AccessMode::ReadWrite, revision, true)
            .unwrap();
    }
    let external = [ExternalInterface::Cli, ExternalInterface::Mcp]
        .map(|interface| LocalBackend::external(root.into(), interface));
    (gui, external)
}

/// Every file of the profile that holds data, with its bytes.
fn business_files(root: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    let mut found = BTreeMap::new();
    let mut pending = vec![root.to_path_buf()];
    while let Some(directory) = pending.pop() {
        for entry in fs::read_dir(directory).unwrap() {
            let path = entry.unwrap().path();
            let name = path.file_name().unwrap().to_str().unwrap();
            if name == "access.sqlite" || name.ends_with(".lock") || name.ends_with("-shm") {
                continue;
            }
            if path.is_dir() {
                pending.push(path);
            } else {
                found.insert(path.clone(), fs::read(&path).unwrap());
            }
        }
    }
    found
}

fn datasets(root: &Path) -> Vec<PathBuf> {
    match fs::read_dir(root.join("datasets")) {
        Ok(entries) => entries.map(|entry| entry.unwrap().path()).collect(),
        Err(_) => Vec::new(),
    }
}

fn created(root: &Path) -> GuiBackend {
    let gui = open(root);
    gui.create_dataset(UserConfirmed::by_owner()).unwrap();
    gui
}

fn state(gui: &GuiBackend) -> DatasetState {
    gui.dataset_status().unwrap().state
}

fn refusals(backends: &[&dyn CrmBackend]) -> Vec<BackendError> {
    backends
        .iter()
        .flat_map(|backend| {
            [
                probe::read(*backend).unwrap_err(),
                probe::write(*backend).unwrap_err(),
            ]
        })
        .collect()
}

#[test]
fn an_absent_store_is_never_created_by_any_interface() {
    let directory = tempfile::tempdir().unwrap();
    let (gui, [cli, mcp]) = interfaces(directory.path());

    let errors = refusals(&[&gui, &cli, &mcp]);

    assert_eq!(errors, [BackendError::DatasetNotInitialized; 6]);
    assert_eq!(state(&gui), DatasetState::NotInitialized);
    assert_eq!(business_files(directory.path()), BTreeMap::new());
    assert!(!directory.path().join("datasets").exists());
}

#[test]
fn a_zero_length_store_is_never_modified_by_any_interface() {
    let directory = tempfile::tempdir().unwrap();
    fs::write(directory.path().join("business.sqlite"), b"").unwrap();
    let before = business_files(directory.path());
    let (gui, [cli, mcp]) = interfaces(directory.path());

    let errors = refusals(&[&gui, &cli, &mcp]);

    assert_eq!(errors, [BackendError::DatasetDamaged; 6]);
    assert_eq!(
        gui.create_dataset(UserConfirmed::by_owner()),
        Err(BackendError::DatasetDamaged)
    );
    assert_eq!(business_files(directory.path()), before);
}

#[test]
fn external_callers_create_nothing_in_a_profile_that_does_not_exist() {
    let directory = tempfile::tempdir().unwrap();
    let root = directory.path().join("never-opened");
    let cli = LocalBackend::external(root.clone(), ExternalInterface::Cli);

    assert_eq!(cli.read_demo(), Err(BackendError::AccessDenied));
    assert!(!root.exists());
}

#[test]
fn the_gui_opens_and_answers_on_every_bad_store() {
    let not_a_database: &[u8] = b"not a database";
    let damaged = |reason| DatasetState::Damaged(reason);
    let cases: [(&str, &[u8], DatasetState); 3] = [
        ("business.sqlite", b"", damaged(DamageReason::Truncated)),
        (
            "business.sqlite",
            not_a_database,
            damaged(DamageReason::NotSqlite),
        ),
        (
            "profile.sqlite",
            not_a_database,
            damaged(DamageReason::RegistryDamaged),
        ),
    ];
    for (file, content, expected) in cases {
        let directory = tempfile::tempdir().unwrap();
        fs::write(directory.path().join(file), content).unwrap();

        let gui = open(directory.path());

        assert_eq!(state(&gui), expected, "{file}");
        assert_eq!(gui.language(), Ok(Language::It), "{file}");
        assert_eq!(fs::read(directory.path().join(file)).unwrap(), content);
    }
}

#[test]
fn creation_is_explicit_and_happens_once() {
    let directory = tempfile::tempdir().unwrap();
    let (gui, [cli, _]) = interfaces(directory.path());

    let status = gui.create_dataset(UserConfirmed::by_owner()).unwrap();

    assert_eq!(status.state, DatasetState::Ready { schema: 7 });
    assert_eq!(
        cli.increment_demo(0),
        Ok(DemoRecord {
            value: 1,
            revision: 1
        })
    );
    assert_eq!(
        gui.create_dataset(UserConfirmed::by_owner()),
        Err(BackendError::InvalidValue)
    );
    assert_eq!(datasets(directory.path()).len(), 1);
}

#[cfg(unix)]
#[test]
fn database_files_are_owner_only() {
    use std::os::unix::fs::PermissionsExt;

    let directory = tempfile::tempdir().unwrap();
    created(directory.path());

    for path in business_files(directory.path()).keys() {
        let mode = fs::metadata(path).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o600, "{}", path.display());
    }
}

#[test]
fn a_held_maintenance_operation_makes_ordinary_ones_busy() {
    let directory = tempfile::tempdir().unwrap();
    let (gui, [cli, _]) = interfaces(directory.path());
    gui.create_dataset(UserConfirmed::by_owner()).unwrap();
    let locks = ProfileLayout::open(directory.path(), fixed_clock())
        .unwrap()
        .locks();
    let held = locks.acquire(LockKind::DatasetExclusive).unwrap();

    assert_eq!(cli.read_demo(), Err(BackendError::Busy));

    drop(held);
    assert!(cli.read_demo().is_ok());
}

#[test]
fn a_damaged_dataset_is_replaced_only_after_it_is_copied_aside() {
    let directory = tempfile::tempdir().unwrap();
    let gui = created(directory.path());
    let database = datasets(directory.path())[0].join("business.sqlite");
    fs::write(&database, b"not a database").unwrap();
    assert_eq!(
        gui.create_dataset(UserConfirmed::by_owner()),
        Err(BackendError::DatasetDamaged)
    );

    let copy = gui.copy_aside_damaged(&Quiet).unwrap();
    gui.create_dataset(UserConfirmed::by_owner()).unwrap();

    let quarantined = Path::new(&copy.location_display);
    assert!(quarantined.starts_with(directory.path().join("quarantine")));
    assert_eq!(
        fs::read(quarantined.join("business.sqlite")).unwrap(),
        b"not a database"
    );
    assert_eq!(state(&gui), DatasetState::Ready { schema: 7 });
    assert_eq!(fs::read(database).unwrap(), b"not a database");
    assert_eq!(datasets(directory.path()).len(), 2);
}

#[test]
fn a_damaged_registry_is_copied_aside_but_never_replaced() {
    let directory = tempfile::tempdir().unwrap();
    let gui = created(directory.path());
    let registry = directory.path().join("profile.sqlite");
    fs::write(&registry, b"not a database").unwrap();

    let copy = gui.copy_aside_damaged(&Quiet).unwrap();

    let copied = Path::new(&copy.location_display).join("profile.sqlite");
    assert_eq!(fs::read(copied).unwrap(), b"not a database");
    assert_eq!(
        gui.create_dataset(UserConfirmed::by_owner()),
        Err(BackendError::DatasetDamaged)
    );
    assert_eq!(datasets(directory.path()).len(), 1);
}

#[test]
fn a_healthy_dataset_is_not_copied_aside() {
    let directory = tempfile::tempdir().unwrap();
    let gui = created(directory.path());

    assert_eq!(
        gui.copy_aside_damaged(&Quiet),
        Err(BackendError::InvalidValue)
    );
}

#[test]
fn a_language_choice_does_not_initialize_the_dataset() {
    let directory = tempfile::tempdir().unwrap();
    let gui = open(directory.path());

    gui.set_language(Language::En).unwrap();

    assert_eq!(open(directory.path()).language(), Ok(Language::En));
    assert_eq!(state(&gui), DatasetState::NotInitialized);
}

#[test]
fn policy_changes_are_stamped_by_the_clock() {
    let directory = tempfile::tempdir().unwrap();
    interfaces(directory.path());

    let policy = fs::read(directory.path().join("access.sqlite")).unwrap();

    assert!(
        policy
            .windows(NOW.len())
            .any(|bytes| bytes == NOW.as_bytes())
    );
}

#[test]
fn startup_deletes_abandoned_staging_unless_maintenance_is_running() {
    let directory = tempfile::tempdir().unwrap();
    open(directory.path());
    let layout = ProfileLayout::open(directory.path(), fixed_clock()).unwrap();
    let staging = layout
        .new_staging(wl_domain::RecordId::from_bytes([5; 16]))
        .unwrap();
    let held = layout
        .locks()
        .acquire(LockKind::MaintenanceExclusive)
        .unwrap();

    open(directory.path());
    assert!(staging.exists());

    drop(held);
    open(directory.path());
    assert!(!staging.exists());
}

#[test]
fn startup_quarantines_dataset_directories_that_no_row_names() {
    let directory = tempfile::tempdir().unwrap();
    created(directory.path());
    let active = datasets(directory.path()).remove(0);
    let orphan = "0123456789abcdef0123456789abcdef";
    fs::create_dir(directory.path().join("datasets").join(orphan)).unwrap();

    open(directory.path());

    assert_eq!(datasets(directory.path()), [active]);
    let quarantined = format!("quarantine/orphan-{orphan}");
    assert!(directory.path().join(quarantined).is_dir());
}

#[test]
fn startup_leaves_dataset_directories_alone_under_a_damaged_registry() {
    let directory = tempfile::tempdir().unwrap();
    created(directory.path());
    let before = datasets(directory.path());
    fs::remove_file(directory.path().join("profile.sqlite")).unwrap();

    let gui = open(directory.path());

    assert_eq!(datasets(directory.path()), before);
    assert_eq!(
        state(&gui),
        DatasetState::Damaged(DamageReason::RegistryDamaged)
    );
}

/// An M1 store at value and revision 7 whose last commit is only in the WAL.
fn legacy_store(root: &Path) -> PathBuf {
    let path = root.join("business.sqlite");
    fs::write(&path, M1_STORE).unwrap();
    let store = SqliteBusinessStore::new(path.clone());
    // An open reader keeps the writer's close from checkpointing.
    store
        .read(|reader| {
            reader.demo()?;
            store.write(|tx| {
                tx.store_demo(StoredDemo {
                    value: 7,
                    revision: 7,
                })
            })
        })
        .unwrap();
    path
}

#[test]
fn an_unadopted_legacy_store_is_refused_and_left_alone() {
    let directory = tempfile::tempdir().unwrap();
    legacy_store(directory.path());
    let before = business_files(directory.path());
    let (gui, [cli, mcp]) = interfaces(directory.path());

    let errors = refusals(&[&gui, &cli, &mcp]);

    assert_eq!(errors, [BackendError::SchemaUpgradeRequired; 6]);
    assert_eq!(
        state(&gui),
        DatasetState::UpgradeRequired {
            found: 1,
            legacy_layout: true
        }
    );
    assert_eq!(business_files(directory.path()), before);
}

#[test]
fn adoption_snapshots_first_and_preserves_the_legacy_store() {
    let directory = tempfile::tempdir().unwrap();
    let root = directory.path();
    let legacy = legacy_store(root);
    let wal = root.join("business.sqlite-wal");
    let before = (fs::read(&legacy).unwrap(), fs::read(&wal).unwrap());
    assert!(!before.1.is_empty(), "the last commit must be in the WAL");
    let (gui, [cli, _]) = interfaces(root);

    let report = gui
        .upgrade_dataset(UserConfirmed::by_owner(), &Quiet, &CancelToken::default())
        .unwrap();

    assert_eq!((report.from, report.to), (1, 7));
    let PreOperationBackup::ProtectionSnapshot(snapshot) = report.pre_operation else {
        panic!("expected a protection snapshot");
    };
    assert!(Path::new(&snapshot.location_display).starts_with(root.join("protection")));
    assert_eq!(state(&gui), DatasetState::Ready { schema: 7 });
    assert_eq!(
        cli.read_demo(),
        Ok(DemoRecord {
            value: 7,
            revision: 7
        })
    );
    assert_eq!(cli.increment_demo(7).unwrap().value, 8);
    assert_eq!(
        (fs::read(&legacy).unwrap(), fs::read(&wal).unwrap()),
        before
    );
    let manifest = Path::new(&snapshot.location_display).with_file_name("snapshot.json");
    assert!(manifest.is_file(), "the snapshot is described beside it");
    let status = gui.dataset_status().unwrap();
    assert_eq!(status.pre_upgrade_backup, Some(snapshot));
}
