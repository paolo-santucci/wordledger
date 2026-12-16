//! Folders and files through the composed backend (FR-07, FR-09, FR-10, AD-06):
//! journaled operations killed at every write step and recovered, and the
//! folders a relocation must refuse.

#[path = "support/failing_store.rs"]
#[allow(dead_code)]
mod failing_store;
#[path = "support/m5.rs"]
mod m5;

use std::{
    env, fs,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::Arc,
    thread,
    time::{Duration, Instant},
};

use failing_store::{FailingStore, Fault, Schedule};
use m5::{business_root, chosen, client, created, folder, isolated, profile_name};
use wl_application::{
    AccessGate, AuditActor, BusinessStore, Grant, HeldLock, LockKind, ProfileLock,
    documents::{BlobRef, BlobState, BlobStore},
    files::{DesktopPort, FsOperationTx, folders::FilePorts, operations},
    runner::UseCase,
};
use wl_backend_api::{
    AddDestination, Associate, AssociateMode, BackendError, BackupAdmin, BulkRename, CancelToken,
    DestinationKind, Execution, FieldId, FileAdmin, FileBackend, FileQuery, FolderKind,
    FolderTemplateInput, FsOperationKind, IdempotencyKey, IncidentQuery, OperationId, Outcome,
    PageRequest, PathRejection, RecordRef, RescanScope, Result, UserConfirmed,
};
use wl_backend_local::{GuiBackend, JsonSnapshots};
use wl_domain::{UtcTimestamp, files::FolderLanguage};
use wl_persistence::{
    Sha256Fingerprinter, SqliteBusinessStore, SqliteLocalCalendar, SqliteProfileCatalog,
};
use wl_platform::{Desktop, FilesystemPathPolicy, PlatformFilesystem, RandomIdSource, SystemClock};

const KILL_OP: &str = "WL_KILL_OP";
const KILL_STEP: &str = "WL_KILL_STEP";
const KILL_MARKER: &str = "WL_KILL_MARKER";
const KILL_TARGET: &str = "WL_KILL_TARGET";
/// No operation here has this many write steps.
const STEP_LIMIT: usize = 60;
const CONTENT: &str = "synthetic attachment\n";

// The journaled operations over a store that can be interrupted.

struct Unlocked;

impl ProfileLock for Unlocked {
    fn acquire(&self, _: LockKind) -> Result<HeldLock> {
        Ok(HeldLock::new(()))
    }
}

struct Owner;

impl AccessGate for Owner {
    fn guarded<T>(
        &self,
        _: OperationId,
        _: &[FieldId],
        action: impl FnOnce(Grant) -> Result<T>,
    ) -> Result<T> {
        action(Grant {
            policy_revision: None,
        })
    }
}

/// Journaled operations never read or write the content store.
struct NoBlobs;

impl BlobStore for NoBlobs {
    fn put(&self, _: &[u8]) -> Result<BlobRef> {
        unreachable!()
    }
    fn get(&self, _: &str) -> Result<Vec<u8>> {
        unreachable!()
    }
    fn state(&self, _: &str) -> Result<BlobState> {
        unreachable!()
    }
    fn stored_before(&self, _: UtcTimestamp) -> Result<Vec<BlobRef>> {
        unreachable!()
    }
    fn remove(&self, _: &str) -> Result<()> {
        unreachable!()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    Relocate,
    Rename,
}

/// Runs `kind` over the profile at `root`, stopping where `schedule` says.
fn run(root: &Path, kind: Kind, target: &Path, schedule: Schedule) -> Result<()> {
    let catalog = SqliteProfileCatalog::new(root);
    let store = SqliteBusinessStore::registered(SqliteProfileCatalog::new(root));
    let runner = UseCase::new(
        FailingStore::new(store, Arc::new(schedule)),
        Unlocked,
        Owner,
        Sha256Fingerprinter,
        Box::new(SystemClock),
        Box::new(SqliteLocalCalendar),
        Box::new(RandomIdSource),
        AuditActor::Gui,
    );
    let desktop = Arc::new(Desktop::new(root.join("test-outbox")));
    let filesystem = PlatformFilesystem::new(Arc::clone(&desktop) as Arc<dyn DesktopPort>);
    let policy = FilesystemPathPolicy::new(root)?;
    let ports = FilePorts {
        filesystem: &filesystem,
        desktop: desktop.as_ref(),
        settings: &catalog,
        blobs: &NoBlobs,
        policy: &policy,
        codec: &JsonSnapshots,
        language: FolderLanguage::En,
    };
    let owner = Execution::Owner(UserConfirmed::by_owner());
    let key = IdempotencyKey("m5-kill".into());
    let cancel = CancelToken::default();
    let applied = match kind {
        Kind::Relocate => {
            operations::relocate(&runner, &ports, &chosen(target), owner, &key, &cancel)?
        }
        Kind::Rename => {
            let request = BulkRename {
                kind: FolderKind::Client,
                name_pattern: "{name}".into(),
            };
            operations::bulk_rename(&runner, &ports, &request, owner, &key, &cancel)?
        }
    };
    assert!(matches!(applied, Outcome::Applied(_)));
    Ok(())
}

/// The process a test kills. It does nothing when the suite runs it.
#[test]
fn killed_files_operation() {
    let Ok(kind) = env::var(KILL_OP) else {
        return;
    };
    let kind = if kind == "relocate" {
        Kind::Relocate
    } else {
        Kind::Rename
    };
    let name = env::var(wl_platform::DEVELOPMENT_PROFILE_ENV).unwrap();
    let step = env::var(KILL_STEP).unwrap().parse().unwrap();
    let marker = env::var_os(KILL_MARKER).unwrap().into();
    let target = PathBuf::from(env::var_os(KILL_TARGET).unwrap());
    let schedule = Schedule::new(step, Fault::Hang(marker));
    run(&m5::root_of(&name), kind, &target, schedule).unwrap();
}

/// Kills `kind` on reaching write step `step`; false when it has no such step.
fn killed_at(profile: &str, kind: Kind, target: &Path, step: usize) -> bool {
    let scratch = tempfile::tempdir().unwrap();
    let marker = scratch.path().join("reached");
    let word = match kind {
        Kind::Relocate => "relocate",
        Kind::Rename => "rename",
    };
    let mut child = Command::new(env::current_exe().unwrap())
        .args(["--exact", "killed_files_operation", "--nocapture"])
        .env(KILL_OP, word)
        .env(KILL_STEP, step.to_string())
        .env(KILL_MARKER, &marker)
        .env(KILL_TARGET, target)
        .env(wl_platform::DEVELOPMENT_PROFILE_ENV, profile)
        .stdout(Stdio::null())
        .spawn()
        .unwrap();
    let deadline = Instant::now() + Duration::from_secs(60);
    loop {
        if marker.exists() {
            child.kill().unwrap();
            child.wait().unwrap();
            return true;
        }
        if let Some(status) = child.try_wait().unwrap() {
            assert!(status.success(), "step {step} failed");
            return false;
        }
        if Instant::now() >= deadline {
            let _ = child.kill();
            panic!("step {step} timed out");
        }
        thread::sleep(Duration::from_millis(2));
    }
}

/// One client with a folder and one copied file, and an empty target.
struct Scene {
    profile: String,
    record: RecordRef,
    root: PathBuf,
    target: PathBuf,
}

fn scene(work: &Path, role: &str) -> (GuiBackend, Scene) {
    let profile = profile_name(role);
    let gui = created(&profile);
    let work = folder(work, role);
    let record = client(&gui, "Synthetic Client");
    let root = business_root(&gui, &work);
    // Without the default subfolders a relocation has few steps to sweep.
    let bare = FolderTemplateInput {
        name_pattern: "{code} {name}".into(),
        subfolders: Vec::new(),
    };
    let saved = gui.folder_templates().unwrap();
    let revision = saved.iter().find(|one| one.kind == FolderKind::Client);
    gui.folder_template_save(
        FolderKind::Client,
        revision.and_then(|one| one.revision),
        &bare,
    )
    .unwrap();
    gui.folders_ensure(record.clone()).unwrap();
    let source = work.join("note.txt");
    fs::write(&source, CONTENT).unwrap();
    let copied = gui
        .files_associate(&Associate {
            record: record.clone(),
            sources: vec![chosen(&source)],
            mode: AssociateMode::Copy,
            include_content: false,
            subfolder: None,
            on_conflict: None,
        })
        .unwrap();
    assert_eq!(copied.applied.len(), 1, "{:?}", copied.conflicts);
    let scene = Scene {
        profile,
        record,
        root,
        target: folder(&work, "moved"),
    };
    (gui, scene)
}

fn every_file(below: &Path) -> Vec<PathBuf> {
    let mut found = Vec::new();
    let mut pending = vec![below.to_path_buf()];
    while let Some(directory) = pending.pop() {
        for entry in fs::read_dir(directory).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                pending.push(path);
            } else {
                found.push(path);
            }
        }
    }
    found
}

fn pending_operations(profile: &str) -> usize {
    let pending = m5::store(profile).read(|tx| tx.pending_fs_operations());
    // The planned clean-up of a finished relocation waits for the owner.
    let interrupted = pending.unwrap().into_iter();
    interrupted
        .filter(|one| one.kind != FsOperationKind::Cleanup)
        .count()
}

fn all_files() -> FileQuery {
    FileQuery {
        record: None,
        mode: None,
        state: None,
        page: PageRequest::default(),
    }
}

/// What AD-06 promises after recovery: nothing pending, and the root in use
/// holds the recorded file.
fn assert_recovered(gui: &GuiBackend, scene: &Scene, step: usize) {
    let catalog = SqliteProfileCatalog::new(m5::root_of(&scene.profile));
    let root = wl_application::files::ProfileSettings::business_root(&catalog)
        .unwrap()
        .unwrap();
    let rows = gui.files_list(&all_files()).unwrap().rows;
    assert_eq!(rows.len(), 1, "step {step}");
    let path = root.join(rows[0].relative_path.as_deref().unwrap());
    assert_eq!(fs::read_to_string(&path).unwrap(), CONTENT, "step {step}");
    assert!(gui.files_recover().unwrap().is_empty(), "step {step}");
    gui.folders_ensure(scene.record.clone()).unwrap();
    if root == scene.root {
        // Rolled back: nothing the journal made is left in the target.
        assert!(every_file(&scene.target).is_empty(), "step {step}");
    } else {
        // Switched: the originals wait for an explicit clean-up.
        assert_eq!(root, scene.target, "step {step}");
        assert_eq!(every_file(&scene.root).len(), 1, "step {step}");
    }
}

fn kill_matrix(work: &Path, kind: Kind) {
    for step in 1..STEP_LIMIT {
        let (gui, scene) = scene(work, &format!("{step}-{}", kind == Kind::Rename));
        drop(gui);
        if !killed_at(&scene.profile, kind, &scene.target, step) {
            assert!(step > 3, "too few write steps: {step}");
            return;
        }
        // Opening the profile is the start-up that recovers.
        let gui = GuiBackend::open_profile(&scene.profile).unwrap();
        assert_eq!(pending_operations(&scene.profile), 0, "step {step}");
        assert_recovered(&gui, &scene, step);
    }
    panic!("more write steps than {STEP_LIMIT}");
}

#[test]
fn fr_file_04_kill_matrix_recovers_a_relocation_at_start_up() {
    isolated(
        "fr_file_04_kill_matrix_recovers_a_relocation_at_start_up",
        |work| kill_matrix(work, Kind::Relocate),
    );
}

#[test]
fn fr_file_04_kill_matrix_recovers_a_bulk_rename_at_start_up() {
    isolated(
        "fr_file_04_kill_matrix_recovers_a_bulk_rename_at_start_up",
        |work| kill_matrix(work, Kind::Rename),
    );
}

#[test]
fn fr_file_04_an_interrupted_operation_is_recovered_before_the_next_files_operation() {
    isolated(
        "fr_file_04_an_interrupted_operation_is_recovered_before_the_next_files_operation",
        |work| {
            let (gui, scene) = scene(work, "live");
            // Killed at the first write step after the journal is committed. A
            // step that only fails is taken back at once, and leaves nothing.
            let journaled = (1..STEP_LIMIT).any(|step| {
                assert!(killed_at(
                    &scene.profile,
                    Kind::Relocate,
                    &scene.target,
                    step
                ));
                pending_operations(&scene.profile) == 1
            });
            assert!(journaled);

            // Another process holds the files lock: the operation may be live.
            let lock = fs::OpenOptions::new()
                .create(true)
                .truncate(false)
                .write(true)
                .open(m5::root_of(&scene.profile).join("files.lock"))
                .unwrap();
            lock.lock().unwrap();
            let busy = gui.files_recover();
            assert_eq!(busy.map(drop), Err(BackendError::FsOperationPending));
            let refused = gui.folders_ensure(scene.record.clone());
            assert_eq!(refused.map(drop), Err(BackendError::FsOperationPending));
            assert_eq!(pending_operations(&scene.profile), 1);
            drop(lock);

            gui.files_list(&all_files()).unwrap();
            assert_eq!(pending_operations(&scene.profile), 0);
            assert_recovered(&gui, &scene, 0);
        },
    );
}

#[test]
fn fr_file_04_a_root_inside_a_backup_destination_is_refused() {
    isolated(
        "fr_file_04_a_root_inside_a_backup_destination_is_refused",
        |work| {
            let profile = profile_name("destination");
            let gui = created(&profile);
            let copies = folder(work, "copies");
            gui.add_destination(AddDestination {
                label: "copies".into(),
                path: copies.clone(),
                kind: DestinationKind::Local,
                separate_storage: UserConfirmed::by_owner(),
            })
            .unwrap();
            let inside = folder(&copies, "inside");
            let refusal = Err(BackendError::DestinationRejected(
                PathRejection::InsideDestination,
            ));
            assert_eq!(gui.business_root_set(&chosen(&inside)).map(drop), refusal);
            assert_eq!(gui.business_root_set(&chosen(&copies)).map(drop), refusal);

            business_root(&gui, work);
            let plan = |target: &Path| {
                gui.relocation_run(
                    &chosen(target),
                    Execution::DryRun,
                    &IdempotencyKey("m5-destination".into()),
                    &CancelToken::default(),
                )
                .map(drop)
            };
            assert_eq!(plan(&inside), refusal);
            plan(&folder(work, "elsewhere")).unwrap();
        },
    );
}

#[test]
fn fr_file_01_folders_files_incidents_and_clean_up_run_through_the_backend() {
    isolated(
        "fr_file_01_folders_files_incidents_and_clean_up_run_through_the_backend",
        |work| {
            let (gui, scene) = scene(work, "round");
            assert!(!gui.folder_templates().unwrap().is_empty());
            let folders = gui.folders_get(scene.record.clone()).unwrap();
            assert!(folders.relative_path.is_some());
            let rows = gui.files_list(&all_files()).unwrap().rows;
            let view = gui.file_get(rows[0].id).unwrap();
            assert_eq!(view.row.name, "note.txt");
            let report = gui
                .files_rescan(RescanScope::All, &CancelToken::default())
                .unwrap();
            assert!(report.missing.is_empty(), "{report:?}");
            let incidents = gui.file_incidents(&IncidentQuery::default()).unwrap();
            assert!(incidents.rows.is_empty());
            gui.files_sweep_orphans().unwrap();

            let owner = || Execution::Owner(UserConfirmed::by_owner());
            let moved = gui
                .relocation_run(
                    &chosen(&scene.target),
                    owner(),
                    &IdempotencyKey("m5-move".into()),
                    &CancelToken::default(),
                )
                .unwrap();
            let Outcome::Applied(moved) = moved else {
                panic!("{moved:?}");
            };
            let cleaned = gui.relocation_cleanup(moved.id, owner()).unwrap();
            assert!(matches!(cleaned, Outcome::Applied(_)), "{cleaned:?}");
            gui.file_remove_reference(rows[0].id, rows[0].revision)
                .unwrap();
            assert!(gui.files_list(&all_files()).unwrap().rows.is_empty());
        },
    );
}
