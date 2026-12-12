use super::*;
use std::{
    fs,
    io::{BufRead, BufReader, Write},
    process::{Child, Command, Stdio},
    sync::mpsc,
    thread,
    time::{Duration, Instant},
};
use wl_application::{
    AuditAction, AuditEntry, BusinessStore, BusinessTx, CopyRecord, DatasetFiles, DatasetLocation,
    Publisher, SealedArchive, SnapshotInfo, StoredDemo,
};
use wl_backend_api::{
    AddDestination, BackupAdmin, BackupRunId, BackupTrigger, CopyFailure, CopyStatus, DatasetState,
    DestinationKind, FieldId, OperationId, OperationStage, RunOutcome, UpgradeReport,
};
use wl_persistence::SqliteDatasetFiles;

const CHILD_ACTION: &str = "WL_AUTHORIZATION_TEST_ACTION";
const CHILD_ROOT: &str = "WL_AUTHORIZATION_TEST_ROOT";
const ACKNOWLEDGED: &str = "ACK ";
const KILL_ITERATIONS: i64 = 100;
/// Audit rows of a new dataset: its creation.
const CREATION_AUDITS: i64 = 1;

fn wait_for<T>(mut probe: impl FnMut() -> Option<T>) -> T {
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        if let Some(result) = probe() {
            return result;
        }
        assert!(Instant::now() < deadline, "test subprocess timed out");
        thread::sleep(Duration::from_millis(10));
    }
}

pub(crate) struct TestChild(Child);

impl TestChild {
    fn spawn(root: &Path, action: &str) -> Self {
        Self::launch(root, action, Stdio::null())
    }

    fn launch(root: &Path, action: &str, stdout: Stdio) -> Self {
        Self(
            Command::new(std::env::current_exe().unwrap())
                .args(["--exact", "process_tests::child_operation", "--nocapture"])
                .env(CHILD_ACTION, action)
                .env(CHILD_ROOT, root)
                .stdin(Stdio::null())
                .stdout(stdout)
                .spawn()
                .unwrap(),
        )
    }

    /// Runs `action` until it acknowledges, returns what it printed and kills it.
    pub(crate) fn kill_after_acknowledgement(root: &Path, action: &str) -> String {
        let mut child = Self::launch(root, action, Stdio::piped());
        let output = BufReader::new(child.0.stdout.take().unwrap());
        let (sender, receiver) = mpsc::channel();
        thread::spawn(move || {
            let acknowledged = output
                .lines()
                .map_while(std::io::Result::ok)
                .find_map(|line| line.strip_prefix(ACKNOWLEDGED).map(str::to_owned));
            let _ = sender.send(acknowledged);
        });
        let acknowledged = receiver.recv_timeout(Duration::from_secs(10));
        child.kill();
        acknowledged
            .expect("no acknowledgement in time")
            .expect("child ended without acknowledging")
    }

    fn kill(&mut self) {
        self.0.kill().unwrap();
        assert!(!self.0.wait().unwrap().success());
    }

    fn finish(&mut self) {
        let status = wait_for(|| self.0.try_wait().unwrap());
        assert!(status.success(), "child operation failed: {status}");
    }
}

impl Drop for TestChild {
    fn drop(&mut self) {
        if matches!(self.0.try_wait(), Ok(None)) {
            let _ = self.0.kill();
        }
        let _ = self.0.wait();
    }
}

/// Holds the real authorization guard open until the parent releases it.
struct HoldingGate {
    inner: CallerGate,
    root: PathBuf,
}
impl AccessGate for HoldingGate {
    fn guarded<T>(
        &self,
        op: OperationId,
        fields: &[FieldId],
        action: impl FnOnce(Grant) -> Result<T>,
    ) -> Result<T> {
        self.inner.guarded(op, fields, |grant| {
            fs::write(self.root.join("guard-held"), []).unwrap();
            wait_for(|| self.root.join("commit-now").exists().then_some(()));
            action(grant)
        })
    }
}

fn gui_with_dataset(root: &Path) -> GuiBackend {
    let gui = GuiBackend::initialize(root, Arc::new(SystemClock)).unwrap();
    gui.create_dataset(UserConfirmed::by_owner()).unwrap();
    gui
}

/// Confirms creation once the parent has started both contenders.
fn create_when_released(root: &Path) {
    let gui = GuiBackend::initialize(root, Arc::new(SystemClock)).unwrap();
    wait_for(|| root.join("create-now").exists().then_some(()));
    match gui.create_dataset(UserConfirmed::by_owner()) {
        Ok(_) => fs::write(root.join(format!("created-{}", std::process::id())), []).unwrap(),
        Err(BackendError::InvalidValue | BackendError::Busy) => {}
        Err(error) => panic!("unexpected refusal: {error}"),
    }
}

#[test]
fn two_processes_confirming_creation_yield_one_dataset() {
    let directory = tempfile::tempdir().unwrap();
    let root = directory.path();
    GuiBackend::initialize(root, Arc::new(SystemClock)).unwrap();
    let mut first = TestChild::spawn(root, "create");
    let mut second = TestChild::spawn(root, "create");
    fs::write(root.join("create-now"), []).unwrap();
    first.finish();
    second.finish();

    let winners = fs::read_dir(root)
        .unwrap()
        .filter(|entry| {
            let name = entry.as_ref().unwrap().file_name();
            name.to_string_lossy().starts_with("created-")
        })
        .count();
    assert_eq!(winners, 1);
    assert_eq!(fs::read_dir(root.join("datasets")).unwrap().count(), 1);
}

// The dispatcher and its synchronization hooks are compiled only into the Rust
// test executable. No shipped adapter can run these fixture commands.
#[test]
fn child_operation() {
    let Ok(action) = std::env::var(CHILD_ACTION) else {
        return;
    };
    let root = PathBuf::from(std::env::var_os(CHILD_ROOT).unwrap());
    match action.as_str() {
        "hold-write" => {
            let cli = LocalBackend::external(root.clone(), ExternalInterface::Cli);
            let gate = HoldingGate {
                inner: cli.gate(),
                root: root.clone(),
            };
            let result = DemoService::new(
                cli.store(),
                cli.locks().unwrap(),
                gate,
                Box::new(SystemClock),
                AuditActor::Cli,
            )
            .increment(0);
            assert_eq!(
                result.unwrap(),
                DemoRecord {
                    value: 1,
                    revision: 1
                }
            );
        }
        "read-mcp" => {
            let mcp = LocalBackend::external(root, ExternalInterface::Mcp);
            assert_eq!(
                mcp.read_demo().unwrap(),
                DemoRecord {
                    value: 0,
                    revision: 0
                }
            );
        }
        "denied-write" => {
            let cli = LocalBackend::external(root, ExternalInterface::Cli);
            assert!(matches!(
                cli.increment_demo(1),
                Err(BackendError::AccessDenied)
            ));
        }
        "create" => create_when_released(&root),
        "commit-then-wait" => commit_then_wait(&root),
        "write-then-wait" => write_without_committing(&root),
        "hold-maintenance" => hold_maintenance(&root),
        "loop-shared" => loop_shared_holders(&root),
        "upgrade-pause-at-snapshotted" => upgrade_until(&root, OperationStage::Migrating),
        "upgrade-pause-at-migrated" => upgrade_until(&root, OperationStage::Activating),
        "backup-hang-while-publishing" => hang_while_publishing(&root),
        "restore-hang-promoted" => crate::restore_kill_tests::hang_activation(&root, false),
        "restore-hang-committed" => crate::restore_kill_tests::hang_activation(&root, true),
        "restore-hang-activated" => crate::recovery_audit_tests::hang_after_registry_commit(&root),
        "backup-hang-published" => crate::recovery_audit_tests::hang_after_publishing(&root),
        _ => panic!("unknown test subprocess action"),
    }
}

#[test]
fn restrictive_acknowledgement_waits_for_an_external_mutation_in_another_process() {
    let directory = tempfile::tempdir().unwrap();
    let root = directory.path();
    let gui = gui_with_dataset(root);
    let cli = ExternalInterface::Cli;
    let allowed = gui.set_policy(cli, AccessMode::ReadWrite, 0, true).unwrap();
    gui.set_policy(ExternalInterface::Mcp, AccessMode::ReadOnly, 0, true)
        .unwrap();

    let mut writer = TestChild::spawn(root, "hold-write");
    wait_for(|| root.join("guard-held").exists().then_some(()));
    assert_eq!(gui.read_demo().unwrap().revision, 0);
    TestChild::spawn(root, "read-mcp").finish();

    thread::scope(|scope| {
        let (started_tx, started_rx) = mpsc::channel();
        let (ack_tx, ack_rx) = mpsc::channel();
        let gui = &gui;
        scope.spawn(move || {
            started_tx.send(()).unwrap();
            let result = gui.set_policy(cli, AccessMode::ReadOnly, allowed.revision, false);
            ack_tx.send((result, gui.read_demo())).unwrap();
        });
        started_rx.recv_timeout(Duration::from_secs(2)).unwrap();
        assert!(matches!(
            ack_rx.recv_timeout(Duration::from_millis(150)),
            Err(mpsc::RecvTimeoutError::Timeout)
        ));
        fs::write(root.join("commit-now"), []).unwrap();
        let (policy, record_at_ack) = ack_rx.recv_timeout(Duration::from_secs(5)).unwrap();
        assert_eq!(policy.unwrap().mode, AccessMode::ReadOnly);
        assert_eq!(record_at_ack.unwrap().revision, 1);
    });

    writer.finish();
    TestChild::spawn(root, "denied-write").finish();
    assert_eq!(gui.read_demo().unwrap().revision, 1);
}

#[test]
fn terminating_the_process_holding_authorization_releases_its_guard() {
    let directory = tempfile::tempdir().unwrap();
    let root = directory.path();
    let gui = gui_with_dataset(root);
    let cli = ExternalInterface::Cli;
    let allowed = gui.set_policy(cli, AccessMode::ReadWrite, 0, true).unwrap();
    let mut writer = TestChild::spawn(root, "hold-write");
    wait_for(|| root.join("guard-held").exists().then_some(()));

    writer.0.kill().unwrap();
    assert!(!writer.0.wait().unwrap().success());
    gui.set_policy(cli, AccessMode::Disabled, allowed.revision, false)
        .unwrap();
    TestChild::spawn(root, "denied-write").finish();
    assert_eq!(
        gui.read_demo().unwrap(),
        DemoRecord {
            value: 0,
            revision: 0
        }
    );
}

#[test]
fn restrictive_update_times_out_without_acknowledging_a_change() {
    let directory = tempfile::tempdir().unwrap();
    let root = directory.path();
    let gui = gui_with_dataset(root);
    let cli = ExternalInterface::Cli;
    let allowed = gui.set_policy(cli, AccessMode::ReadWrite, 0, true).unwrap();
    let writer = TestChild::spawn(root, "hold-write");
    wait_for(|| root.join("guard-held").exists().then_some(()));

    let start = Instant::now();
    let result = gui.set_policy(cli, AccessMode::Disabled, allowed.revision, false);
    assert!(matches!(result, Err(BackendError::Storage)));
    assert!(start.elapsed() < Duration::from_secs(8));
    assert_eq!(gui.policy(cli).unwrap(), allowed);
    drop(writer);
}

/// Tells the parent how far this child got, then waits to be killed.
pub(crate) fn acknowledge_and_wait(text: &str) -> ! {
    let mut stdout = std::io::stdout().lock();
    // The test harness leaves its own line unterminated.
    writeln!(stdout, "\n{ACKNOWLEDGED}{text}").unwrap();
    stdout.flush().unwrap();
    thread::sleep(Duration::from_secs(30));
    std::process::exit(1);
}

fn commit_then_wait(root: &Path) {
    let gui = GuiBackend::initialize(root, Arc::new(SystemClock)).unwrap();
    let current = gui.read_demo().unwrap();
    let updated = gui.increment_demo(current.revision).unwrap();
    acknowledge_and_wait(&updated.revision.to_string());
}

fn write_without_committing(root: &Path) {
    let store = SqliteBusinessStore::registered(SqliteProfileCatalog::new(root));
    let _ = store.write(|tx| -> Result<()> {
        tx.store_demo(StoredDemo {
            value: 999,
            revision: 999,
        })?;
        tx.append_audit(AuditEntry::succeeded(
            SystemClock.now(),
            AuditActor::Gui,
            AuditAction::DemoIncrement,
        ))?;
        acknowledge_and_wait("uncommitted");
    });
}

fn hold_maintenance(root: &Path) {
    let locks = ProfileLayout::open(root, Arc::new(SystemClock))
        .unwrap()
        .locks();
    let _maintenance = locks.acquire(LockKind::MaintenanceExclusive).unwrap();
    let _dataset = locks.acquire(LockKind::DatasetExclusive).unwrap();
    acknowledge_and_wait("held");
}

/// Overlapping shared holders, as a script calling the CLI in a loop would be.
fn loop_shared_holders(root: &Path) {
    let locks = ProfileLayout::open(root, Arc::new(SystemClock))
        .unwrap()
        .locks();
    let deadline = Instant::now() + Duration::from_secs(30);
    let mut held = locks.try_acquire(LockKind::DatasetShared).unwrap();
    fs::write(root.join("looping"), []).unwrap();
    while Instant::now() < deadline {
        thread::sleep(Duration::from_millis(5));
        if let Ok(Some(next)) = locks.try_acquire(LockKind::DatasetShared) {
            held = Some(next);
        }
    }
    drop(held);
}

/// A progress observer: the only place a running operation can be held still.
struct OnStage<F>(F);
impl<F: Fn(OperationStage) + Send + Sync> ProgressSink for OnStage<F> {
    fn stage(&self, stage: OperationStage) {
        (self.0)(stage)
    }
}

fn upgrade(gui: &GuiBackend, progress: &dyn ProgressSink) -> Result<UpgradeReport> {
    gui.upgrade_dataset(UserConfirmed::by_owner(), progress, &CancelToken::default())
}

fn upgrade_until(root: &Path, pause_at: OperationStage) {
    let gui = GuiBackend::initialize(root, Arc::new(SystemClock)).unwrap();
    let pause = OnStage(move |stage| {
        if stage == pause_at {
            acknowledge_and_wait("paused");
        }
    });
    let _ = upgrade(&gui, &pause);
}

fn active_dataset(root: &Path) -> DatasetLocation {
    let active = SqliteProfileCatalog::new(root).active().unwrap();
    active.expect("an active dataset").location
}

/// Full integrity check of a consistent copy of the active dataset.
fn verified_snapshot(root: &Path) -> SnapshotInfo {
    let scratch = tempfile::tempdir().unwrap();
    let target = scratch.path().join("copy.sqlite");
    SqliteDatasetFiles
        .snapshot(&active_dataset(root), &target)
        .unwrap();
    SqliteDatasetFiles.verify_snapshot(&target).unwrap()
}

fn audit_rows(root: &Path) -> i64 {
    verified_snapshot(root).audit_seq.expect("an audit cut").0
}

#[test]
fn no_acknowledged_write_is_lost_when_the_writer_is_killed() {
    let directory = tempfile::tempdir().unwrap();
    let root = directory.path();
    let gui = gui_with_dataset(root);
    let mut iterations = 0;

    for expected in 1..=KILL_ITERATIONS {
        let acknowledged = TestChild::kill_after_acknowledgement(root, "commit-then-wait");

        assert_eq!(acknowledged, expected.to_string());
        let reopened = gui.read_demo().unwrap();
        assert_eq!((reopened.value, reopened.revision), (expected, expected));
        assert_eq!(audit_rows(root), CREATION_AUDITS + expected);
        iterations += 1;
    }

    assert!(iterations >= 100, "only {iterations} iterations");
}

#[test]
fn a_kill_inside_a_transaction_leaves_no_partial_row_or_audit() {
    let directory = tempfile::tempdir().unwrap();
    let root = directory.path();
    let gui = gui_with_dataset(root);

    TestChild::kill_after_acknowledgement(root, "write-then-wait");

    let reopened = gui.read_demo().unwrap();
    assert_eq!((reopened.value, reopened.revision), (0, 0));
    assert_eq!(audit_rows(root), CREATION_AUDITS);
    assert_eq!(gui.increment_demo(0).unwrap().value, 1);
}

#[test]
fn a_maintenance_holder_in_another_process_is_busy_until_it_dies() {
    let directory = tempfile::tempdir().unwrap();
    let root = directory.path();
    let gui = gui_with_dataset(root);
    let revision = gui.policy(ExternalInterface::Cli).unwrap().revision;
    gui.set_policy(
        ExternalInterface::Cli,
        AccessMode::ReadWrite,
        revision,
        true,
    )
    .unwrap();
    let cli = LocalBackend::external(root.into(), ExternalInterface::Cli);
    let mut holder = TestChild::launch(root, "hold-maintenance", Stdio::piped());
    let mut output = BufReader::new(holder.0.stdout.take().unwrap()).lines();
    assert!(output.any(|line| line.unwrap().starts_with(ACKNOWLEDGED)));

    let start = Instant::now();
    assert_eq!(cli.increment_demo(0), Err(BackendError::Busy));
    assert!(start.elapsed() < Duration::from_secs(5));
    assert_eq!(
        gui.create_dataset(UserConfirmed::by_owner()),
        Err(BackendError::Busy)
    );

    holder.kill();
    assert_eq!(cli.increment_demo(0).unwrap().value, 1);
}

#[test]
fn a_second_maintenance_call_is_busy_and_the_first_completes() {
    let directory = tempfile::tempdir().unwrap();
    let root = directory.path();
    fs::write(root.join("business.sqlite"), M1_STORE).unwrap();
    let gui = GuiBackend::initialize(root, Arc::new(SystemClock)).unwrap();
    let second_refusal = OnStage(|stage| {
        if stage == OperationStage::Migrating {
            assert_eq!(
                gui.create_dataset(UserConfirmed::by_owner()),
                Err(BackendError::Busy)
            );
        }
    });

    let report = upgrade(&gui, &second_refusal).unwrap();

    assert_eq!((report.from, report.to), (1, SUPPORTED_SCHEMA));
}

#[test]
fn a_loop_of_shared_holders_cannot_hang_maintenance() {
    let directory = tempfile::tempdir().unwrap();
    let root = directory.path();
    fs::write(root.join("business.sqlite"), M1_STORE).unwrap();
    let gui = GuiBackend::initialize(root, Arc::new(SystemClock)).unwrap();
    let _reader = TestChild::spawn(root, "loop-shared");
    wait_for(|| root.join("looping").exists().then_some(()));

    let start = Instant::now();
    let outcome = upgrade(&gui, &OnStage(|_| {}));

    assert!(start.elapsed() < Duration::from_secs(5));
    assert_eq!(outcome.map(|report| report.to), Err(BackendError::Busy));
}

/// The dataset is as before the upgrade, and confirming again completes it.
fn assert_upgrade_can_be_retried(root: &Path) {
    let gui = GuiBackend::initialize(root, Arc::new(SystemClock)).unwrap();
    assert_eq!(
        gui.dataset_status().unwrap().state,
        DatasetState::UpgradeRequired {
            found: 1,
            legacy_layout: true
        }
    );
    assert_eq!(fs::read(root.join("business.sqlite")).unwrap(), M1_STORE);

    upgrade(&gui, &OnStage(|_| {})).unwrap();

    assert_eq!(
        gui.dataset_status().unwrap().state,
        DatasetState::Ready {
            schema: SUPPORTED_SCHEMA
        }
    );
    let adopted = gui.read_demo().unwrap();
    assert_eq!((adopted.value, adopted.revision), (0, 0));
}

#[test]
fn a_killed_upgrade_leaves_the_old_dataset_and_can_be_retried() {
    for action in ["upgrade-pause-at-snapshotted", "upgrade-pause-at-migrated"] {
        let directory = tempfile::tempdir().unwrap();
        let root = directory.path();
        fs::write(root.join("business.sqlite"), M1_STORE).unwrap();

        TestChild::kill_after_acknowledgement(root, action);

        assert_upgrade_can_be_retried(root);
    }
}

#[cfg(unix)]
fn set_mode(path: &Path, mode: u32) {
    use std::os::unix::fs::PermissionsExt;
    fs::set_permissions(path, fs::Permissions::from_mode(mode)).unwrap();
}

/// Makes the legacy store unreadable once the upgrade reaches `stage`, after
/// the profile layout has restored the owner's permissions.
#[cfg(unix)]
fn upgrade_denied_at(root: &Path, stage: OperationStage) -> Result<UpgradeReport> {
    let legacy = root.join("business.sqlite");
    fs::write(&legacy, M1_STORE).unwrap();
    let gui = GuiBackend::initialize(root, Arc::new(SystemClock)).unwrap();
    let deny = OnStage(|reached| {
        if reached == stage {
            set_mode(&legacy, 0o000);
        }
    });
    let outcome = upgrade(&gui, &deny);
    set_mode(&legacy, 0o600);
    outcome
}

#[cfg(unix)]
#[test]
fn a_denied_snapshot_stops_the_upgrade_before_any_migration() {
    let directory = tempfile::tempdir().unwrap();
    let root = directory.path();

    let outcome = upgrade_denied_at(root, OperationStage::PreOperationBackup);

    assert_eq!(outcome, Err(BackendError::PreOperationBackupFailed));
    assert!(!root.join("datasets").exists());
    assert_upgrade_can_be_retried(root);
}

#[cfg(unix)]
#[test]
fn a_denied_copy_after_the_snapshot_keeps_it_and_the_old_dataset() {
    let directory = tempfile::tempdir().unwrap();
    let root = directory.path();

    let outcome = upgrade_denied_at(root, OperationStage::Migrating);

    assert_eq!(outcome, Err(BackendError::PermissionDenied));
    assert_eq!(fs::read_dir(root.join("protection")).unwrap().count(), 1);
    assert_upgrade_can_be_retried(root);
}

#[test]
fn a_restrictive_policy_change_commits_during_a_slow_migration() {
    let directory = tempfile::tempdir().unwrap();
    let root = directory.path();
    fs::write(root.join("business.sqlite"), M1_STORE).unwrap();
    let gui = GuiBackend::initialize(root, Arc::new(SystemClock)).unwrap();
    let interface = ExternalInterface::Cli;
    let allowed = gui
        .set_policy(interface, AccessMode::ReadWrite, 0, true)
        .unwrap();
    let cli = LocalBackend::external(root.into(), interface);
    let other = ExternalInterface::Mcp;
    gui.set_policy(other, AccessMode::ReadOnly, 0, true)
        .unwrap();
    let mcp = LocalBackend::external(root.into(), other);
    let slowed = OnStage(|stage| {
        if stage != OperationStage::Migrating {
            return;
        }
        let start = Instant::now();
        gui.set_policy(interface, AccessMode::Disabled, allowed.revision, false)
            .unwrap();
        assert!(start.elapsed() < Duration::from_secs(3));
        // Refused by policy before the lock is asked for (AD-12); a caller that
        // is still allowed finds the dataset busy.
        assert_eq!(cli.increment_demo(0), Err(BackendError::AccessDenied));
        assert_eq!(mcp.read_demo(), Err(BackendError::Busy));
    });

    upgrade(&gui, &slowed).unwrap();

    assert_eq!(cli.read_demo(), Err(BackendError::AccessDenied));
    assert_eq!(cli.increment_demo(0), Err(BackendError::AccessDenied));
}

/// Writes what a publication leaves half way, acknowledges and waits.
struct HangingPublisher;

impl Publisher for HangingPublisher {
    fn publish(
        &self,
        _: &SealedArchive,
        destination: &Path,
        run: BackupRunId,
    ) -> Result<CopyRecord> {
        let partial = destination.join(format!(".wordlegger-partial-{}.tmp", run.0));
        fs::write(partial, b"half").unwrap();
        println!("\n{ACKNOWLEDGED}publishing");
        std::io::stdout().flush().unwrap();
        loop {
            thread::sleep(Duration::from_secs(1));
        }
    }

    fn prune(&self, _: &Path, _: &CopyRecord, _: &[CopyRecord]) -> Result<Vec<CopyRecord>> {
        Ok(Vec::new())
    }
}

fn hang_while_publishing(root: &Path) {
    let gui = GuiBackend::initialize(root, Arc::new(SystemClock)).unwrap();
    let backups = gui
        .0
        .backups_with(wl_backup::ZipAgeCodec::new(SystemClock), HangingPublisher)
        .unwrap();
    let _ = backups.run_backup(BackupTrigger::Manual, &Silent, &CancelToken::default());
}

struct Silent;
impl ProgressSink for Silent {
    fn stage(&self, _: OperationStage) {}
}

#[test]
fn a_kill_during_a_partial_write_is_reported_interrupted_at_the_next_start() {
    let directory = tempfile::tempdir().unwrap();
    let root = directory.path().join("profile");
    let destination = directory.path().join("destination");
    fs::create_dir(&destination).unwrap();
    let gui = gui_with_dataset(&root);
    gui.add_destination(AddDestination {
        label: "disk".to_owned(),
        path: destination.clone(),
        kind: DestinationKind::External,
        separate_storage: UserConfirmed::by_owner(),
    })
    .unwrap();
    let revision = gui.backup_overview().unwrap().settings.revision;
    gui.set_plaintext(UserConfirmed::by_owner(), revision)
        .unwrap();
    gui.run_backup(BackupTrigger::Manual, &Silent, &CancelToken::default())
        .unwrap();

    TestChild::kill_after_acknowledgement(&root, "backup-hang-while-publishing");
    assert_eq!(fs::read_dir(&destination).unwrap().count(), 2);
    let gui = GuiBackend::initialize(&root, Arc::new(SystemClock)).unwrap();

    let run = gui.backup_overview().unwrap().last_run.unwrap();
    assert_eq!(run.outcome, RunOutcome::Failed);
    assert_eq!(
        run.copies[0].copy,
        CopyStatus::Failed(CopyFailure::Interrupted)
    );
    assert_eq!(fs::read_dir(&destination).unwrap().count(), 1);
    assert_eq!(fs::read_dir(root.join("staging")).unwrap().count(), 0);
}
