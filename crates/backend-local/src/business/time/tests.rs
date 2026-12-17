//! Time tracking through the composed backends, with the clock and the process
//! under the test's control (FR-65..FR-68, NFR-M6-12): a timer survives a kill
//! of the process, recovery never counts time after now, a correction is
//! audited, and only the graphical interface applies time to a job. Every clock
//! here is a `FixedClock`; a "kill" drops the backend without stopping the
//! timer and opens the same profile again.

use std::path::Path;
use std::process::Command;
use std::sync::Arc;

use tempfile::TempDir;
use wl_application::ProfileCatalog;
use wl_backend_api::{
    AccessMode, ApplyTime, BackendError, CorrectTimeEntry, CrmBackend, DatasetAdmin, Execution,
    ExternalInterface, FieldReason, ItemPricing, JobId, JobView, NewClient, NewJob, NewUnit,
    Outcome, PageRequest, PartyKind, PolicyAdmin, PricingBackend, PricingMode, RateChoice,
    Recovery, RecoveryOutcome, SessionState, TimeAdmin, TimeBackend, TimeEntryQuery, TimerView,
    UnitKind, UserConfirmed, WorkBackend,
};
use wl_domain::{FixedClock, UtcTimestamp};
use wl_persistence::SqliteProfileCatalog;

use crate::{GuiBackend, LocalBackend};

fn at(hour: u32, minute: u32) -> UtcTimestamp {
    UtcTimestamp::parse_rfc3339(&format!("2026-03-02T{hour:02}:{minute:02}:00.000Z")).unwrap()
}

fn owner() -> Execution {
    Execution::Owner(UserConfirmed::by_owner())
}

struct World {
    dir: TempDir,
    clock: Arc<FixedClock>,
    gui: GuiBackend,
}

impl World {
    /// A profile with a dataset, the clock at 09:00.
    fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let clock = Arc::new(FixedClock::new(at(9, 0)));
        let gui = GuiBackend::initialize(dir.path(), clock.clone()).unwrap();
        gui.create_dataset(UserConfirmed::by_owner()).unwrap();
        Self { dir, clock, gui }
    }

    /// The process is killed and the profile opened again at `now`.
    fn kill_and_reopen(self, now: UtcTimestamp) -> Self {
        let Self { dir, clock, gui } = self;
        drop(gui);
        clock.set(now);
        let gui = GuiBackend::initialize(dir.path(), clock.clone()).unwrap();
        Self { dir, clock, gui }
    }

    fn external(&self, interface: ExternalInterface, mode: AccessMode) -> LocalBackend {
        let revision = self.gui.policy(interface).unwrap().revision;
        self.gui
            .set_policy(interface, mode, revision, true)
            .unwrap();
        let mut backend = LocalBackend::external(self.dir.path().into(), interface);
        backend.clock = self.clock.clone();
        backend
    }

    /// A job whose line is priced per `kind` unit, quantity 0.
    fn job(&self, kind: UnitKind) -> JobView {
        let client = self
            .gui
            .create_client(
                &NewClient {
                    kind: PartyKind::Client,
                    name: "Synthetic client".into(),
                    company: None,
                    salutation: None,
                    address: None,
                    country: None,
                    website: None,
                    application_info: None,
                    vat_id: None,
                    tax_code: None,
                    categories: Vec::new(),
                    notes: None,
                    locale: None,
                    emails: Vec::new(),
                    phones: Vec::new(),
                    currency: None,
                    minimum_fee: None,
                    invoice_threshold: None,
                    invoice_period: None,
                    payment_terms_days: None,
                },
                None,
            )
            .unwrap()
            .id;
        let Outcome::Applied(unit) = self
            .gui
            .create_unit(
                &NewUnit {
                    kind,
                    name: "Synthetic unit".into(),
                },
                None,
                owner(),
            )
            .unwrap()
        else {
            panic!("the owner applies");
        };
        let request = NewJob {
            client,
            project: None,
            contact: None,
            name: "Synthetic job".into(),
            client_reference: None,
            po_number: None,
            service_group: None,
            service: None,
            currency: Some("EUR".into()),
            pricing: ItemPricing {
                mode: PricingMode::PerUnit,
                unit: Some(unit.id),
                quantity: Some("0".into()),
                conversion: None,
                rate: RateChoice::Manual("60".into()),
            },
            assigned_at: None,
            deadline_at: None,
            work_notes: None,
            instructions: None,
            special_statuses: Vec::new(),
        };
        self.gui.create_job(&request, None).unwrap()
    }

    /// One value or column of the dataset, read by an independent SQLite.
    fn query(&self, sql: &str) -> Vec<String> {
        let active = SqliteProfileCatalog::new(self.dir.path())
            .active()
            .unwrap()
            .unwrap();
        let database = active.location.directory().join("business.sqlite");
        read(&database, sql)
    }
}

fn read(database: &Path, sql: &str) -> Vec<String> {
    let output = Command::new("sqlite3")
        .arg("-readonly")
        .args([database.as_os_str(), sql.as_ref()])
        .output()
        .expect("sqlite3");
    assert!(output.status.success(), "query failed: {output:?}");
    String::from_utf8(output.stdout)
        .unwrap()
        .lines()
        .map(str::to_owned)
        .collect()
}

fn running(gui: &GuiBackend, job: JobId) -> TimerView {
    gui.start_timer(job).unwrap()
}

#[test]
fn fr_other_02_kill_reopen() {
    let world = World::new();
    let job = world.job(UnitKind::Hours);
    let started = running(&world.gui, job.id);
    assert_eq!(started.state, SessionState::Running);

    // Killed without a stop; the app is opened again at 09:45.
    let world = world.kill_and_reopen(at(9, 45));
    let found = world.gui.active_timer().unwrap().expect("a session");
    assert_eq!(found.session, started.session);
    assert_eq!(found.state, SessionState::RecoveryRequired);
    assert_eq!(found.elapsed_seconds, 2700);

    // Nothing but the owner's choice moves a session in recovery.
    assert_eq!(
        world.gui.pause_timer(found.session, found.revision),
        Err(BackendError::TimerRecoveryRequired)
    );
    assert_eq!(
        world.gui.start_timer(job.id),
        Err(BackendError::TimerActive)
    );
    // A stop after now is refused and the session keeps waiting.
    assert_eq!(
        world
            .gui
            .recover_timer(found.session, Recovery::StopAt(at(9, 50)), found.revision),
        Err(BackendError::InvalidValue)
    );
    assert_eq!(
        world.gui.active_timer().unwrap().unwrap().state,
        SessionState::RecoveryRequired
    );

    let outcome = world
        .gui
        .recover_timer(found.session, Recovery::StopAt(at(9, 30)), found.revision)
        .unwrap();
    let RecoveryOutcome::Stopped(entry) = outcome else {
        panic!("a stop leaves an entry");
    };
    assert_eq!(entry.seconds, 1800);
    assert_eq!(entry.job, job.id);
    assert_eq!(world.gui.active_timer().unwrap(), None);
    // No timer operation changes the job: only an apply does.
    let after = world.gui.job(job.id).unwrap();
    assert_eq!(after.revision, job.revision);
    assert_eq!(after.pricing.quantity, "0");
}

#[test]
fn fr_other_02_keep_running_counts_the_time_away() {
    let world = World::new();
    let job = world.job(UnitKind::Hours);
    running(&world.gui, job.id);

    let world = world.kill_and_reopen(at(12, 0));
    let found = world.gui.active_timer().unwrap().unwrap();
    assert_eq!(found.elapsed_seconds, 3 * 3600);
    let outcome = world
        .gui
        .recover_timer(found.session, Recovery::KeepRunning, found.revision)
        .unwrap();
    let RecoveryOutcome::Running(timer) = outcome else {
        panic!("the timer keeps running");
    };
    assert_eq!(timer.state, SessionState::Running);
    assert_eq!(timer.elapsed_seconds, 3 * 3600);
}

#[test]
fn fr_other_02_a_paused_timer_is_not_recovered() {
    let world = World::new();
    let job = world.job(UnitKind::Hours);
    let started = running(&world.gui, job.id);
    world.clock.set(at(9, 10));
    let paused = world
        .gui
        .pause_timer(started.session, started.revision)
        .unwrap();

    let world = world.kill_and_reopen(at(11, 0));
    let found = world.gui.active_timer().unwrap().unwrap();
    assert_eq!(found.state, SessionState::Paused);
    assert_eq!(found.elapsed_seconds, 600);
    assert_eq!(found.revision, paused.revision);
}

#[test]
fn fr_other_02_a_stopped_timer_leaves_nothing_to_recover() {
    let world = World::new();
    let job = world.job(UnitKind::Hours);
    let started = running(&world.gui, job.id);
    world.clock.set(at(9, 20));
    world
        .gui
        .stop_timer(started.session, started.revision)
        .unwrap();

    let world = world.kill_and_reopen(at(10, 0));
    assert_eq!(world.gui.active_timer().unwrap(), None);
}

#[test]
fn fr_other_02_a_profile_without_a_dataset_still_opens() {
    let dir = tempfile::tempdir().unwrap();
    let clock = Arc::new(FixedClock::new(at(9, 0)));
    let gui = GuiBackend::initialize(dir.path(), clock).unwrap();
    assert!(gui.active_timer().is_err());
}

#[test]
fn fr_other_02_mcp_modes() {
    let world = World::new();
    let job = world.job(UnitKind::Hours);
    let mcp = world.external(ExternalInterface::Mcp, AccessMode::ReadOnly);

    assert_eq!(mcp.start_timer(job.id), Err(BackendError::AccessDenied));
    // Reading is allowed, and shows no timer.
    assert_eq!(mcp.active_timer(), Ok(None));

    let mcp = world.external(ExternalInterface::Mcp, AccessMode::ReadWrite);
    let started = mcp.start_timer(job.id).unwrap();
    assert_eq!(started.state, SessionState::Running);
    world.clock.set(at(9, 30));
    let entry = mcp.stop_timer(started.session, started.revision).unwrap();
    assert_eq!(entry.seconds, 1800);
    let page = mcp
        .list_time_entries(&TimeEntryQuery::default(), &PageRequest::default())
        .unwrap();
    assert_eq!(page.rows.len(), 1);
}

#[test]
fn fr_other_02_recover_and_apply_are_not_offered_outside() {
    use wl_backend_api::OperationId::{TimeEntryApply, TimeEntryCorrect, TimerRecover, TimerStart};
    let world = World::new();
    for interface in [ExternalInterface::Cli, ExternalInterface::Mcp] {
        let backend = world.external(interface, AccessMode::ReadWrite);
        let offered = backend.offered(interface).unwrap();
        assert!(offered.contains(&TimerStart), "{interface:?}");
        assert!(!offered.contains(&TimerRecover), "{interface:?}");
        assert!(!offered.contains(&TimeEntryApply), "{interface:?}");
        // The correction is the command line's, behind a confirmation.
        let expected = interface == ExternalInterface::Cli;
        assert_eq!(
            offered.contains(&TimeEntryCorrect),
            expected,
            "{interface:?}"
        );
    }
}

#[test]
fn fr_other_02_audit() {
    let world = World::new();
    let job = world.job(UnitKind::Hours);
    let started = running(&world.gui, job.id);
    world.clock.set(at(10, 0));
    let entry = world
        .gui
        .stop_timer(started.session, started.revision)
        .unwrap();
    assert_eq!(entry.seconds, 3600);
    let audits = |world: &World| {
        world.query("SELECT COUNT(*) FROM audit_event WHERE action = 'time_entry.correct'")
    };
    assert_eq!(audits(&world), ["0"]);

    let request = |reason: &str| CorrectTimeEntry {
        entry: entry.id,
        seconds: 3000,
        reason: reason.into(),
        expected_revision: entry.revision,
        execution: owner(),
    };
    // An empty reason is refused and leaves no trace.
    let refused = world.gui.correct_time_entry(&request("  "));
    assert!(matches!(
        refused,
        Err(BackendError::Validation(error)) if error.reason == FieldReason::Required
    ));
    assert_eq!(audits(&world), ["0"]);

    let Outcome::Applied(corrected) = world
        .gui
        .correct_time_entry(&request("forgot a pause"))
        .unwrap()
    else {
        panic!("the owner applies");
    };
    assert_eq!(corrected.seconds, 3000);
    assert_eq!(corrected.corrections, 1);
    assert_eq!(audits(&world), ["1"]);
    assert_eq!(
        world.query("SELECT old_seconds, new_seconds, reason FROM time_entry_correction"),
        ["3600|3000|forgot a pause"]
    );
    assert_eq!(
        world.query(
            "SELECT subject_id, outcome FROM audit_event WHERE action = 'time_entry.correct'"
        ),
        [format!("{}|succeeded", entry.id.0)]
    );
}

#[test]
fn fr_other_02_correction_from_the_command_line_needs_a_confirmation() {
    let world = World::new();
    let job = world.job(UnitKind::Hours);
    let started = running(&world.gui, job.id);
    world.clock.set(at(10, 0));
    let entry = world
        .gui
        .stop_timer(started.session, started.revision)
        .unwrap();
    let cli = world.external(ExternalInterface::Cli, AccessMode::ReadWrite);
    let request = |execution| CorrectTimeEntry {
        entry: entry.id,
        seconds: 3000,
        reason: "typo".into(),
        expected_revision: entry.revision,
        execution,
    };

    assert_eq!(
        cli.correct_time_entry(&request(Execution::Unconfirmed))
            .map(drop),
        Err(BackendError::ConfirmationRequired)
    );
    let Outcome::Planned(plan) = cli.correct_time_entry(&request(Execution::DryRun)).unwrap()
    else {
        panic!("a dry run plans");
    };
    let Outcome::Applied(corrected) = cli
        .correct_time_entry(&request(Execution::Confirm(plan.token)))
        .unwrap()
    else {
        panic!("a confirmed plan applies");
    };
    assert_eq!(corrected.seconds, 3000);
}

#[test]
fn fr_other_02_apply_is_the_only_change_to_a_job_quantity() {
    let world = World::new();
    let job = world.job(UnitKind::Hours);
    let started = running(&world.gui, job.id);
    world.clock.set(at(10, 30));
    let entry = world
        .gui
        .stop_timer(started.session, started.revision)
        .unwrap();
    assert_eq!(entry.seconds, 5400);
    assert_eq!(world.gui.job(job.id).unwrap().pricing.quantity, "0");

    let request = |revision, execution| ApplyTime {
        entry: entry.id,
        job_line: job.id,
        expected_job_revision: revision,
        execution,
    };
    assert_eq!(
        world
            .gui
            .apply_time(&request(job.revision + 5, Execution::DryRun))
            .map(drop),
        Err(BackendError::Conflict)
    );
    let Outcome::Planned(plan) = world
        .gui
        .apply_time(&request(job.revision, Execution::DryRun))
        .unwrap()
    else {
        panic!("a dry run plans");
    };
    assert_eq!(world.gui.job(job.id).unwrap().pricing.quantity, "0");
    let Outcome::Applied(done) = world
        .gui
        .apply_time(&request(job.revision, Execution::Confirm(plan.token)))
        .unwrap()
    else {
        panic!("a confirmed plan applies");
    };
    assert_eq!(done.pricing.quantity, "1.5");
}
