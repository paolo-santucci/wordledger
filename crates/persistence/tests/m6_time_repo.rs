//! Time tracking over a real store (FR-65..FR-68, NFR-M6-11, NFR-M6-12): the
//! timer survives a drop of the store, one session is live at a time, a
//! correction is audited and immutable, and applying time moves a job quantity
//! against its expected revision.

use std::fs;
use std::sync::Arc;

use wl_application::catalog::Catalog;
use wl_application::runner::UseCase;
use wl_application::time_tracking as time;
use wl_application::{
    AccessGate, Activation, AuditActor, DatasetFiles, DatasetLocation, DatasetOrigin, Grant,
    HeldLock, LockKind, NewDatasetInfo, ProfileCatalog, ProfileLock, crm, work,
};
use wl_backend_api::{
    ApplyTime, BackendError, CorrectTimeEntry, Execution, FieldId, ItemPricing, JobId, NewClient,
    NewJob, NewUnit, OperationId, Outcome, PageRequest, PartyKind, PricingMode, RateChoice,
    Recovery, RecoveryOutcome, Result, SessionState, TimeEntryQuery, UnitKind, UserConfirmed,
};
use wl_domain::{Clock, FixedClock, RecordId, UtcTimestamp};
use wl_persistence::{
    Sha256Fingerprinter, SqliteBusinessStore, SqliteDatasetFiles, SqliteLocalCalendar,
    SqliteProfileCatalog,
};

fn id(n: u8) -> RecordId {
    RecordId::from_bytes([n; 16])
}

fn at(hour: u32, minute: u32) -> UtcTimestamp {
    UtcTimestamp::parse_rfc3339(&format!("2027-03-01T{hour:02}:{minute:02}:00.000Z")).unwrap()
}

struct Unlocked;

impl ProfileLock for Unlocked {
    fn acquire(&self, _: LockKind) -> Result<HeldLock> {
        Ok(HeldLock::new(()))
    }
}

/// The owner, as the graphical interface is admitted.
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

struct Shared(Arc<FixedClock>);

impl Clock for Shared {
    fn now(&self) -> UtcTimestamp {
        self.0.now()
    }
}

/// Fresh identifiers, which differ between runs of the same profile.
struct Sequence(std::sync::atomic::AtomicU64);

impl wl_domain::IdSource for Sequence {
    fn next_id(&self) -> RecordId {
        let next = self.0.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        RecordId::from_bytes((u128::from(next) + 1_000).to_be_bytes())
    }
}

type Run = UseCase<SqliteBusinessStore, Unlocked, Owner, Sha256Fingerprinter>;

struct Profile {
    root: tempfile::TempDir,
    clock: Arc<FixedClock>,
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
            created_at: at(8, 0),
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
                activated_at: at(8, 0),
                replaced: None,
                staged_restore: None,
            })
            .unwrap();
        Self {
            root,
            clock: Arc::new(FixedClock::new(at(9, 0))),
        }
    }

    /// A runner over a store opened now, as a restarted process has one. Ids
    /// start from `first`, so two runs of one profile never collide.
    fn open(&self, first: u64) -> Run {
        let store = SqliteBusinessStore::registered(SqliteProfileCatalog::new(self.root.path()));
        UseCase::new(
            store,
            Unlocked,
            Owner,
            Sha256Fingerprinter,
            Box::new(Shared(Arc::clone(&self.clock))),
            Box::new(SqliteLocalCalendar),
            Box::new(Sequence(std::sync::atomic::AtomicU64::new(first))),
            AuditActor::Gui,
        )
    }

    fn database(&self) -> rusqlite::Connection {
        let path = self
            .root
            .path()
            .join("datasets")
            .join(id(1).to_string())
            .join("business.sqlite");
        rusqlite::Connection::open(path).unwrap()
    }

    fn count(&self, sql: &str) -> i64 {
        self.database()
            .query_row(sql, [], |row| row.get(0))
            .unwrap()
    }

    fn set_clock(&self, hour: u32, minute: u32) {
        self.clock.set(at(hour, minute));
    }
}

fn owner() -> Execution {
    Execution::Owner(UserConfirmed::by_owner())
}

fn applied<T>(outcome: Result<Outcome<T>>) -> T {
    match outcome.unwrap() {
        Outcome::Applied(done) => done,
        Outcome::Planned(_) => panic!("planned, not applied"),
    }
}

fn new_client() -> NewClient {
    NewClient {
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
        currency: Some("EUR".into()),
        minimum_fee: None,
        invoice_threshold: None,
        invoice_period: None,
        payment_terms_days: None,
    }
}

/// A job priced per unit of `kind` with a quantity of 0, at 60 EUR a unit.
fn job_of(run: &Run, kind: UnitKind) -> JobId {
    job_named(run, kind, "Synthetic client", "unit")
}

/// As [`job_of`], for a client and a unit with the given names.
fn job_named(run: &Run, kind: UnitKind, client: &str, unit: &str) -> JobId {
    let client = crm::create_client(
        run,
        &NewClient {
            name: client.into(),
            ..new_client()
        },
        None,
    )
    .unwrap()
    .id;
    let unit = applied(Catalog(run).create_unit(
        &NewUnit {
            kind,
            name: unit.into(),
        },
        None,
        owner(),
    ))
    .id;
    let request = NewJob {
        client,
        project: None,
        contact: None,
        name: "Synthetic job".into(),
        client_reference: None,
        po_number: None,
        service_group: None,
        service: None,
        currency: None,
        pricing: ItemPricing {
            mode: PricingMode::PerUnit,
            unit: Some(unit),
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
    work::create_job(run, &request, None).unwrap().id
}

fn page() -> PageRequest {
    PageRequest {
        limit: None,
        cursor: None,
    }
}

#[test]
fn fr_other_02_survives_kill() {
    let profile = Profile::new();
    let run = profile.open(1);
    let job = job_of(&run, UnitKind::Hours);

    // 09:00 start, 09:10 pause (600 s), 09:20 resume, then the process dies.
    let started = time::start_timer(&run, job).unwrap();
    profile.set_clock(9, 10);
    let paused = time::pause_timer(&run, started.session, started.revision).unwrap();
    assert_eq!(paused.elapsed_seconds, 600);
    profile.set_clock(9, 20);
    time::resume_timer(&run, paused.session, paused.revision).unwrap();
    drop(run);

    profile.set_clock(9, 45);
    let reopened = profile.open(5_000);
    let found = time::enter_recovery(&reopened).unwrap().expect("a session");
    assert_eq!(found.state, SessionState::RecoveryRequired);
    assert_eq!(found.elapsed_seconds, 600 + 25 * 60);
    assert!(!found.clock_went_back);
    assert_eq!(found.running_since, None);

    let read = time::active_timer(&reopened).unwrap().expect("a session");
    assert_eq!(read, found);
    // The completed interval is still there, closed at the pause.
    assert_eq!(
        profile.count("SELECT COUNT(*) FROM time_interval WHERE ended_at IS NOT NULL"),
        1
    );
    assert_eq!(profile.count("SELECT COUNT(*) FROM time_interval"), 2);

    // The 09:00-09:45 example: nothing completed is lost.
    let profile = Profile::new();
    let run = profile.open(1);
    let job = job_of(&run, UnitKind::Hours);
    time::start_timer(&run, job).unwrap();
    drop(run);
    profile.set_clock(9, 45);
    let reopened = profile.open(5_000);
    let found = time::enter_recovery(&reopened).unwrap().expect("a session");
    assert_eq!(found.state, SessionState::RecoveryRequired);
    assert_eq!(found.elapsed_seconds, 2700);
}

#[test]
fn fr_other_02_one_active() {
    let profile = Profile::new();
    let run = profile.open(1);
    let job = job_of(&run, UnitKind::Hours);
    let other = job_named(&run, UnitKind::Hours, "Other client", "other unit");

    assert_eq!(time::active_timer(&run), Ok(None));
    let nothing = |result: Result<_>| match result {
        Err(error) => error,
        Ok(_) => panic!("an action on no session succeeded"),
    };
    let ghost = wl_backend_api::TimeSessionId(id(77));
    assert_eq!(
        nothing(time::pause_timer(&run, ghost, 0).map(drop)),
        BackendError::TimerNotActive
    );
    assert_eq!(
        nothing(time::resume_timer(&run, ghost, 0).map(drop)),
        BackendError::TimerNotActive
    );
    assert_eq!(
        nothing(time::stop_timer(&run, ghost, 0).map(drop)),
        BackendError::TimerNotActive
    );

    let started = time::start_timer(&run, job).unwrap();
    assert_eq!(
        nothing(time::start_timer(&run, job).map(drop)),
        BackendError::TimerActive
    );
    assert_eq!(
        nothing(time::start_timer(&run, other).map(drop)),
        BackendError::TimerActive
    );
    assert_eq!(profile.count("SELECT COUNT(*) FROM time_session"), 1);
    // A timer that runs cannot be resumed.
    assert_eq!(
        nothing(time::resume_timer(&run, started.session, started.revision).map(drop)),
        BackendError::TimerNotActive
    );
    // A stale view of the session is a revision conflict.
    assert_eq!(
        nothing(time::pause_timer(&run, started.session, started.revision + 5).map(drop)),
        BackendError::Conflict
    );

    drop(run);
    profile.set_clock(9, 30);
    let reopened = profile.open(5_000);
    let found = time::enter_recovery(&reopened).unwrap().expect("a session");
    for refused in [
        time::pause_timer(&reopened, found.session, found.revision).map(drop),
        time::resume_timer(&reopened, found.session, found.revision).map(drop),
        time::stop_timer(&reopened, found.session, found.revision).map(drop),
    ] {
        assert_eq!(nothing(refused), BackendError::TimerRecoveryRequired);
    }
    assert_eq!(
        nothing(time::start_timer(&reopened, job).map(drop)),
        BackendError::TimerActive
    );
}

#[test]
fn fr_other_02_two_processes_one_wins() {
    let profile = Profile::new();
    let first = profile.open(1);
    let second = profile.open(2_000);
    let job = job_of(&first, UnitKind::Hours);
    let results = std::thread::scope(|scope| {
        let a = scope.spawn(|| time::start_timer(&first, job).map(drop));
        let b = scope.spawn(|| time::start_timer(&second, job).map(drop));
        [a.join().unwrap(), b.join().unwrap()]
    });
    let wins = results.iter().filter(|result| result.is_ok()).count();
    assert_eq!(wins, 1, "{results:?}");
    assert!(
        results.contains(&Err(BackendError::TimerActive)),
        "{results:?}"
    );
    assert_eq!(profile.count("SELECT COUNT(*) FROM time_session"), 1);
}

#[test]
fn fr_other_02_stop_makes_one_entry() {
    let profile = Profile::new();
    let run = profile.open(1);
    let job = job_of(&run, UnitKind::Hours);
    let started = time::start_timer(&run, job).unwrap();
    profile.set_clock(9, 30);
    let paused = time::pause_timer(&run, started.session, started.revision).unwrap();
    profile.set_clock(10, 0);
    let resumed = time::resume_timer(&run, paused.session, paused.revision).unwrap();
    assert_eq!(resumed.elapsed_seconds, 1800);
    profile.set_clock(10, 15);
    let entry = time::stop_timer(&run, resumed.session, resumed.revision).unwrap();
    assert_eq!(entry.seconds, 1800 + 900);
    assert_eq!(entry.job, job);
    assert!(!entry.applied);
    assert_eq!(time::active_timer(&run), Ok(None));
    assert_eq!(profile.count("SELECT COUNT(*) FROM time_entry"), 1);

    let listed = time::list_time_entries(&run, &TimeEntryQuery::default(), &page()).unwrap();
    assert_eq!(listed.rows, vec![entry.clone()]);
    let none = TimeEntryQuery {
        job: Some(JobId(id(99))),
        applied: None,
    };
    assert!(
        time::list_time_entries(&run, &none, &page())
            .unwrap()
            .rows
            .is_empty()
    );

    // The session is closed, so a new one may start.
    time::start_timer(&run, job).unwrap();
}

#[test]
fn fr_other_02_recovery_choices() {
    let run_after = |kept: bool| {
        let profile = Profile::new();
        let run = profile.open(1);
        let job = job_of(&run, UnitKind::Hours);
        time::start_timer(&run, job).unwrap();
        drop(run);
        profile.set_clock(12, 0);
        let reopened = profile.open(5_000);
        let found = time::enter_recovery(&reopened).unwrap().expect("a session");
        (profile, reopened, found, kept)
    };

    let (profile, run, found, _) = run_after(true);
    // A stop later than now is refused and changes nothing.
    assert_eq!(
        time::recover_timer(
            &run,
            found.session,
            Recovery::StopAt(at(12, 1)),
            found.revision
        ),
        Err(BackendError::InvalidValue)
    );
    assert_eq!(profile.count("SELECT COUNT(*) FROM time_entry"), 0);
    let stopped = time::recover_timer(
        &run,
        found.session,
        Recovery::StopAt(at(9, 30)),
        found.revision,
    )
    .unwrap();
    let RecoveryOutcome::Stopped(entry) = stopped else {
        panic!("expected a stopped entry");
    };
    assert_eq!(entry.seconds, 1800);

    let (_profile, run, found, _) = run_after(true);
    let kept =
        time::recover_timer(&run, found.session, Recovery::KeepRunning, found.revision).unwrap();
    let RecoveryOutcome::Running(view) = kept else {
        panic!("expected a running timer");
    };
    assert_eq!(view.state, SessionState::Running);
    assert_eq!(view.elapsed_seconds, 3 * 3600);

    // Nothing to recover from a timer that was not interrupted.
    assert_eq!(
        time::recover_timer(&run, view.session, Recovery::KeepRunning, view.revision),
        Err(BackendError::TimerNotActive)
    );
}

#[test]
fn fr_other_02_clock_went_back() {
    let profile = Profile::new();
    let run = profile.open(1);
    let job = job_of(&run, UnitKind::Hours);
    time::start_timer(&run, job).unwrap();
    drop(run);
    profile.set_clock(8, 30);
    let reopened = profile.open(5_000);
    let found = time::enter_recovery(&reopened).unwrap().expect("a session");
    assert_eq!(found.elapsed_seconds, 0);
    assert!(found.clock_went_back);
    // Stopping at a time before the start stores no negative time.
    let stopped = time::recover_timer(
        &reopened,
        found.session,
        Recovery::StopAt(at(8, 0)),
        found.revision,
    )
    .unwrap();
    let RecoveryOutcome::Stopped(entry) = stopped else {
        panic!("expected a stopped entry");
    };
    assert_eq!(entry.seconds, 0);
}

fn an_entry(
    profile: &Profile,
    run: &Run,
    job: JobId,
    seconds: u32,
) -> wl_backend_api::TimeEntryView {
    profile.set_clock(9, 0);
    let started = time::start_timer(run, job).unwrap();
    profile.clock.set(
        UtcTimestamp::from_unix_millis(at(9, 0).unix_millis() + i64::from(seconds) * 1000).unwrap(),
    );
    time::stop_timer(run, started.session, started.revision).unwrap()
}

#[test]
fn fr_other_02_correct_audited() {
    let profile = Profile::new();
    let run = profile.open(1);
    let job = job_of(&run, UnitKind::Hours);
    let entry = an_entry(&profile, &run, job, 3600);
    assert_eq!(entry.seconds, 3600);

    let request = |seconds, reason: &str, revision| CorrectTimeEntry {
        entry: entry.id,
        seconds,
        reason: reason.into(),
        expected_revision: revision,
        execution: owner(),
    };
    let audits = |profile: &Profile| {
        profile.count("SELECT COUNT(*) FROM audit_event WHERE action = 'time_entry.correct'")
    };
    let before = audits(&profile);

    // An empty reason is refused and writes nothing.
    assert!(matches!(
        time::correct_time_entry(&run, &request(3000, "  ", entry.revision)),
        Err(BackendError::Validation(_))
    ));
    assert_eq!(
        profile.count("SELECT COUNT(*) FROM time_entry_correction"),
        0
    );
    assert_eq!(audits(&profile), before);
    // A stale entry is a revision conflict.
    assert_eq!(
        time::correct_time_entry(&run, &request(3000, "typo", entry.revision + 4)).map(drop),
        Err(BackendError::Conflict)
    );

    let corrected = applied(time::correct_time_entry(
        &run,
        &request(3000, "forgot a pause", entry.revision),
    ));
    assert_eq!(corrected.seconds, 3000);
    assert_eq!(corrected.corrections, 1);
    assert_eq!(corrected.revision, entry.revision + 1);
    assert_eq!(audits(&profile), before + 1);

    let (old, new, reason): (i64, i64, String) = profile
        .database()
        .query_row(
            "SELECT old_seconds, new_seconds, reason FROM time_entry_correction",
            [],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        )
        .unwrap();
    assert_eq!((old, new, reason.as_str()), (3600, 3000, "forgot a pause"));

    // The correction cannot be rewritten or removed.
    let database = profile.database();
    assert!(
        database
            .execute("UPDATE time_entry_correction SET new_seconds = 1", [])
            .is_err()
    );
    assert!(
        database
            .execute("DELETE FROM time_entry_correction", [])
            .is_err()
    );

    // A dry run shows the plan and changes nothing.
    let mut dry = request(10, "again", corrected.revision);
    dry.execution = Execution::DryRun;
    assert!(matches!(
        time::correct_time_entry(&run, &dry),
        Ok(Outcome::Planned(_))
    ));
    assert_eq!(
        profile.count("SELECT COUNT(*) FROM time_entry_correction"),
        1
    );
}

#[test]
fn fr_other_02_apply() {
    let profile = Profile::new();
    let run = profile.open(1);
    let job = job_of(&run, UnitKind::Hours);
    let entry = an_entry(&profile, &run, job, 5400);
    let view = work::job(&run, job).unwrap();
    let quantity = |run: &Run| work::job(run, job).unwrap().pricing.quantity;
    assert_eq!(quantity(&run), "0");

    let request = |revision, execution| ApplyTime {
        entry: entry.id,
        job_line: job,
        expected_job_revision: revision,
        execution,
    };

    // A stale job revision is a revision conflict, in the plan and in the apply.
    assert_eq!(
        time::apply_time(&run, &request(view.revision + 9, Execution::DryRun)).map(drop),
        Err(BackendError::Conflict)
    );
    // Without a confirmation nothing happens.
    assert_eq!(
        time::apply_time(&run, &request(view.revision, Execution::Unconfirmed)).map(drop),
        Err(BackendError::ConfirmationRequired)
    );
    let Outcome::Planned(plan) =
        time::apply_time(&run, &request(view.revision, Execution::DryRun)).unwrap()
    else {
        panic!("a dry run plans");
    };
    assert_eq!(quantity(&run), "0");
    assert_eq!(
        profile.count("SELECT COUNT(*) FROM time_entry WHERE applied_at IS NOT NULL"),
        0
    );

    let done = applied(time::apply_time(
        &run,
        &request(view.revision, Execution::Confirm(plan.token.clone())),
    ));
    // 5,400 s is 1.50 hours; a quantity is stored without trailing zeros.
    assert_eq!(done.pricing.quantity, "1.5");
    assert_eq!(done.pricing.total.amount, "90.00");
    assert_eq!(done.revision, view.revision + 1);
    assert_eq!(quantity(&run), "1.5");
    let listed = time::list_time_entries(&run, &TimeEntryQuery::default(), &page()).unwrap();
    assert!(listed.rows[0].applied);
    assert_eq!(
        profile.count("SELECT COUNT(*) FROM audit_event WHERE action = 'time_entry.apply'"),
        2
    );

    // An entry is applied once.
    assert_eq!(
        time::apply_time(&run, &request(done.revision, Execution::DryRun)).map(drop),
        Err(BackendError::Rule(
            wl_backend_api::RuleViolation::InvalidTransition
        ))
    );
    assert_eq!(quantity(&run), "1.5");
}

#[test]
fn fr_other_02_apply_needs_a_time_unit() {
    let profile = Profile::new();
    let run = profile.open(1);
    let job = job_of(&run, UnitKind::Words);
    let entry = an_entry(&profile, &run, job, 5400);
    let view = work::job(&run, job).unwrap();
    let request = ApplyTime {
        entry: entry.id,
        job_line: job,
        expected_job_revision: view.revision,
        execution: Execution::DryRun,
    };
    assert_eq!(
        time::apply_time(&run, &request).map(drop),
        Err(BackendError::UnitNotTime)
    );
    assert_eq!(work::job(&run, job).unwrap().pricing.quantity, "0");
}
