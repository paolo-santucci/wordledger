//! The thread that owns the backend. Commands are serialized here, so nothing
//! blocks drawing; only a backup run has its own long-job thread.

/// How often the schedule is looked at. Whether a run is due is the backend's
/// answer.
const CHECK_EVERY: Duration = Duration::from_secs(60);

/// The longest a policy change waits for the operation holding the policy; a
/// batch holds it for its at most 500 items.
const REVOCATION_WAIT: Duration = Duration::from_secs(120);

use std::sync::atomic::AtomicBool;
use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::thread;
use std::time::{Duration, Instant};

use wl_backend_api::{
    AccessMode, Backend, BackendError, BackupAdmin, BackupTrigger, BusinessBackend,
    BusinessSettingsAdmin, CancelToken, CopyAsideReport, DatasetAdmin, DatasetState, DatasetStatus,
    DemoRecord, ExternalInterface, FinanceSettingsAdmin, Language, OperationStage, PolicyAdmin,
    PolicyRecord, PreferenceAdmin, ProgressSink, RestoreAdmin, UserConfirmed,
};

use crate::backup::{BackupEvent, Request};
use crate::backup_worker::Jobs;
use crate::features::settings::{base_currency, numbering};
use crate::features::{
    accounts, batch, catalog, clients, credit_notes, invoices, jobs, payments, prices, projects,
    quotes, rates, refunds, settings,
};
use crate::messages::Failure;
use crate::restore::{Request as RestoreRequest, RestoreEvent};
use crate::startup::Completion;

/// The complete state the main window renders. The worker re-reads it after
/// every command, so a revision conflict simply produces a newer snapshot.
pub struct Snapshot {
    pub demo: Result<DemoRecord, Failure>,
    pub cli: Result<PolicyRecord, Failure>,
    pub mcp: Result<PolicyRecord, Failure>,
}

/// Outcome of the command that produced the snapshot. `None` means the
/// snapshot came from initial load or a successful read-only action.
#[derive(Clone, Copy)]
pub enum Notice {
    Saved,
    DemoConflict,
    PolicyConflict,
    Failed(Failure),
}

/// Names one request of one view, so that a late reply can be told apart.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RequestTag {
    pub view: &'static str,
    pub seq: u64,
}

/// Numbers the requests of one window; a number is never used twice.
#[derive(Default)]
pub struct Tags(u64);

impl Tags {
    pub fn next(&mut self, view: &'static str) -> RequestTag {
        self.0 += 1;
        RequestTag { view, seq: self.0 }
    }
}

/// The business contract as the features reach it: the external one and the
/// settings only the owner changes.
pub struct Records<'a, B, A> {
    pub business: &'a B,
    pub settings: &'a A,
}

impl<B, A> Clone for Records<'_, B, A> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<B, A> Copy for Records<'_, B, A> {}

#[allow(dead_code, reason = "no feature has a request to send yet")]
pub enum Command {
    Clients(RequestTag, clients::worker::Request),
    Catalog(RequestTag, catalog::worker::Request),
    Prices(RequestTag, prices::worker::Request),
    Projects(RequestTag, projects::worker::Request),
    Jobs(RequestTag, jobs::worker::Request),
    Quotes(RequestTag, quotes::worker::Request),
    Invoices(RequestTag, invoices::worker::Request),
    CreditNotes(RequestTag, credit_notes::worker::Request),
    Payments(RequestTag, payments::worker::Request),
    Refunds(RequestTag, refunds::worker::Request),
    Batch(RequestTag, batch::worker::Request),
    Accounts(RequestTag, accounts::worker::Request),
    Settings(RequestTag, settings::worker::Request),
    Rates(RequestTag, rates::worker::Request),
    Numbering(RequestTag, numbering::Request),
    BaseCurrency(RequestTag, base_currency::Request),
    Increment {
        expected_revision: i64,
    },
    SetPolicy {
        interface: ExternalInterface,
        desired: AccessMode,
        expected_revision: i64,
        confirmed: bool,
    },
    /// Sent only after the owner chose it on the confirmation screen.
    Create {
        generation: u64,
    },
    /// Sent only after the owner chose it on an upgrade screen.
    Upgrade {
        generation: u64,
        cancel: CancelToken,
    },
    Backup(Request),
    /// Sent only from a damaged-database screen.
    CopyAside {
        generation: u64,
    },
    /// Staging, activation and discard must reach the same backend instance.
    Restore(RestoreRequest),
}

pub enum Event {
    Clients(RequestTag, Result<clients::worker::Reply, Failure>),
    Catalog(RequestTag, Result<catalog::worker::Reply, Failure>),
    Prices(RequestTag, Result<prices::worker::Reply, Failure>),
    Projects(RequestTag, Result<projects::worker::Reply, Failure>),
    Jobs(RequestTag, Result<jobs::worker::Reply, Failure>),
    Quotes(RequestTag, Result<quotes::worker::Reply, Failure>),
    Invoices(RequestTag, Result<invoices::worker::Reply, Failure>),
    CreditNotes(RequestTag, Result<credit_notes::worker::Reply, Failure>),
    Payments(RequestTag, Result<payments::worker::Reply, Failure>),
    Refunds(RequestTag, Result<refunds::worker::Reply, Failure>),
    Batch(RequestTag, Result<batch::worker::Reply, Failure>),
    Accounts(RequestTag, Result<accounts::worker::Reply, Failure>),
    Settings(RequestTag, Result<settings::worker::Reply, Failure>),
    Rates(RequestTag, Result<rates::worker::Reply, Failure>),
    Numbering(RequestTag, Result<numbering::Reply, Failure>),
    BaseCurrency(RequestTag, Result<base_currency::Reply, Failure>),
    Loaded {
        generation: u64,
        language: Option<Language>,
        status: Result<DatasetStatus, Failure>,
    },
    Progress {
        generation: u64,
        stage: OperationStage,
    },
    Completed {
        generation: u64,
        completion: Completion,
    },
    State {
        snapshot: Snapshot,
        notice: Option<Notice>,
    },
    Backup(BackupEvent),
    CopiedAside {
        generation: u64,
        result: Result<CopyAsideReport, Failure>,
    },
    Restore(RestoreEvent),
}

/// Delivers an event to the UI thread.
pub type Emit = dyn Fn(Event) + Send + Sync;

struct Progress<'a> {
    generation: u64,
    emit: &'a Emit,
}

impl ProgressSink for Progress<'_> {
    fn stage(&self, stage: OperationStage) {
        (self.emit)(Event::Progress {
            generation: self.generation,
            stage,
        });
    }
}

/// Inspects the dataset, then serves commands until the UI goes away. Nothing
/// is created or migrated without the matching command, and a backup runs
/// unasked only when the backend says it is overdue.
pub fn run<B, R, A>(
    backend: &B,
    records: Records<'_, R, A>,
    generation: u64,
    commands: &Receiver<Command>,
    emit: &Emit,
) where
    B: Backend + PolicyAdmin + DatasetAdmin + PreferenceAdmin + BackupAdmin + RestoreAdmin,
    R: BusinessBackend,
    A: BusinessSettingsAdmin + FinanceSettingsAdmin,
{
    run_every(backend, records, generation, commands, emit, CHECK_EVERY);
}

fn run_every<B, R, A>(
    backend: &B,
    records: Records<'_, R, A>,
    generation: u64,
    commands: &Receiver<Command>,
    emit: &Emit,
    every: Duration,
) where
    B: Backend + PolicyAdmin + DatasetAdmin + PreferenceAdmin + BackupAdmin + RestoreAdmin,
    R: BusinessBackend,
    A: BusinessSettingsAdmin + FinanceSettingsAdmin,
{
    let status = backend.dataset_status().map_err(Failure::from);
    let ready = is_ready(&status);
    emit(Event::Loaded {
        generation,
        language: backend.language().ok(),
        status,
    });
    if ready {
        send_state(backend, emit, None);
    }
    let running = AtomicBool::new(false);
    thread::scope(|scope| {
        let jobs = Jobs {
            scope,
            backend,
            emit,
            running: &running,
        };
        // Set once the dataset can be backed up.
        let mut due = None;
        if ready {
            jobs.check(BackupTrigger::StartupOverdue);
            due = Some(Instant::now() + every);
        }
        loop {
            match next_command(commands, due) {
                Ok(command) => {
                    if execute(&jobs, records, command) && due.is_none() {
                        jobs.check(BackupTrigger::StartupOverdue);
                        due = Some(Instant::now() + every);
                    }
                }
                Err(RecvTimeoutError::Timeout) => {
                    jobs.check(BackupTrigger::Scheduled);
                    due = Some(Instant::now() + every);
                }
                Err(RecvTimeoutError::Disconnected) => break,
            }
        }
    });
}

/// Waits for a command, no longer than until the next schedule check.
fn next_command(
    commands: &Receiver<Command>,
    due: Option<Instant>,
) -> Result<Command, RecvTimeoutError> {
    match due {
        Some(due) => commands.recv_timeout(due.saturating_duration_since(Instant::now())),
        None => commands.recv().map_err(|_| RecvTimeoutError::Disconnected),
    }
}

/// `true` when the command left a ready dataset behind.
fn execute<B, R, A>(jobs: &Jobs<'_, '_, B>, records: Records<'_, R, A>, command: Command) -> bool
where
    B: Backend + PolicyAdmin + DatasetAdmin + BackupAdmin + RestoreAdmin,
    R: BusinessBackend,
    A: BusinessSettingsAdmin + FinanceSettingsAdmin,
{
    let (backend, emit) = (jobs.backend, jobs.emit);
    let Records {
        business,
        settings: owner,
    } = records;
    match command {
        Command::Clients(tag, request) => {
            emit(Event::Clients(
                tag,
                clients::worker::handle(business, request),
            ));
        }
        Command::Catalog(tag, request) => {
            emit(Event::Catalog(
                tag,
                catalog::worker::handle(business, request),
            ));
        }
        Command::Prices(tag, request) => {
            emit(Event::Prices(
                tag,
                prices::worker::handle(business, request),
            ));
        }
        Command::Projects(tag, request) => {
            emit(Event::Projects(
                tag,
                projects::worker::handle(business, request),
            ));
        }
        Command::Jobs(tag, request) => {
            emit(Event::Jobs(tag, jobs::worker::handle(business, request)));
        }
        Command::Quotes(tag, request) => {
            emit(Event::Quotes(
                tag,
                quotes::worker::handle(business, request),
            ));
        }
        Command::Invoices(tag, request) => {
            emit(Event::Invoices(
                tag,
                invoices::worker::handle(business, request),
            ));
        }
        Command::CreditNotes(tag, request) => {
            emit(Event::CreditNotes(
                tag,
                credit_notes::worker::handle(business, request),
            ));
        }
        Command::Payments(tag, request) => {
            emit(Event::Payments(
                tag,
                payments::worker::handle(business, request),
            ));
        }
        Command::Refunds(tag, request) => {
            emit(Event::Refunds(
                tag,
                refunds::worker::handle(business, request),
            ));
        }
        Command::Batch(tag, request) => {
            emit(Event::Batch(tag, batch::worker::handle(business, request)));
        }
        Command::Accounts(tag, request) => {
            let reply = accounts::worker::handle(business, owner, request);
            emit(Event::Accounts(tag, reply));
        }
        Command::Settings(tag, request) => {
            let reply = settings::worker::handle(business, owner, request);
            emit(Event::Settings(tag, reply));
        }
        Command::Rates(tag, request) => {
            emit(Event::Rates(tag, rates::worker::handle(business, request)));
        }
        Command::Numbering(tag, request) => {
            let reply = numbering::handle(business, owner, request);
            emit(Event::Numbering(tag, reply));
        }
        Command::BaseCurrency(tag, request) => {
            let reply = base_currency::handle(owner, request);
            emit(Event::BaseCurrency(tag, reply));
        }
        Command::Increment { expected_revision } => {
            let notice = match backend.increment_demo(expected_revision) {
                Ok(_) => None,
                Err(BackendError::Conflict) => Some(Notice::DemoConflict),
                Err(error) => Some(Notice::Failed(Failure::from(error))),
            };
            send_state(backend, emit, notice);
        }
        Command::SetPolicy {
            interface,
            desired,
            expected_revision,
            confirmed,
        } => {
            let change = || backend.set_policy(interface, desired, expected_revision, confirmed);
            let notice = match while_held(change) {
                Ok(_) => Some(Notice::Saved),
                Err(BackendError::Conflict) => Some(Notice::PolicyConflict),
                Err(error) => Some(Notice::Failed(Failure::from(error))),
            };
            send_state(backend, emit, notice);
        }
        Command::Create { generation } => {
            let error = backend.create_dataset(UserConfirmed::by_owner()).err();
            return finish(backend, generation, error, emit);
        }
        Command::Upgrade { generation, cancel } => {
            let progress = Progress { generation, emit };
            let error = backend
                .upgrade_dataset(UserConfirmed::by_owner(), &progress, &cancel)
                .err();
            return finish(backend, generation, error, emit);
        }
        Command::Backup(request) => jobs.execute(request),
        Command::CopyAside { generation } => {
            let progress = Progress { generation, emit };
            let result = backend.copy_aside_damaged(&progress).map_err(Failure::from);
            emit(Event::CopiedAside { generation, result });
        }
        Command::Restore(request) => restore(backend, request, emit),
    }
    false
}

struct RestoreProgress<'a>(&'a Emit);

impl ProgressSink for RestoreProgress<'_> {
    fn stage(&self, stage: OperationStage) {
        (self.0)(Event::Restore(RestoreEvent::Stage(stage)));
    }
}

fn restore<B: RestoreAdmin>(backend: &B, request: RestoreRequest, emit: &Emit) {
    let progress = RestoreProgress(emit);
    let event = match request {
        RestoreRequest::Stage { request, cancel } => RestoreEvent::Staged(
            backend
                .stage_restore(request, &progress, &cancel)
                .map(Box::new)
                .map_err(Failure::from),
        ),
        RestoreRequest::Activate(id) => RestoreEvent::Activated(
            backend
                .activate_restore(id, UserConfirmed::by_owner(), &progress)
                .map(Box::new)
                .map_err(Failure::from),
        ),
        RestoreRequest::Discard(id) => {
            RestoreEvent::Discarded(backend.discard_staged(id).map_err(Failure::from))
        }
    };
    emit(Event::Restore(event));
}

/// Ends a job with a fresh inspection: only that proves what the data is now.
fn finish<B>(backend: &B, generation: u64, error: Option<BackendError>, emit: &Emit) -> bool
where
    B: Backend + PolicyAdmin + DatasetAdmin,
{
    let status = backend.dataset_status().map_err(Failure::from);
    let ready = is_ready(&status);
    emit(Event::Completed {
        generation,
        completion: Completion {
            status,
            error: error.map(Failure::from),
        },
    });
    if ready {
        send_state(backend, emit, None);
    }
    ready
}

fn is_ready(status: &Result<DatasetStatus, Failure>) -> bool {
    matches!(
        status,
        Ok(DatasetStatus {
            state: DatasetState::Ready { .. },
            ..
        })
    )
}

/// Repeats a policy change while an operation of an external interface holds
/// the policy: a revocation waits for a running batch, then applies (EC-10).
/// Each attempt waits in the store first; after `REVOCATION_WAIT` the change is
/// reported as not made.
fn while_held<T>(change: impl Fn() -> wl_backend_api::Result<T>) -> wl_backend_api::Result<T> {
    let deadline = Instant::now() + REVOCATION_WAIT;
    loop {
        match change() {
            Err(BackendError::Busy) if Instant::now() < deadline => {}
            answer => return answer,
        }
    }
}

fn send_state<B: Backend + PolicyAdmin>(backend: &B, emit: &Emit, notice: Option<Notice>) {
    let policy = |interface| backend.policy(interface).map_err(Failure::from);
    emit(Event::State {
        snapshot: Snapshot {
            demo: backend.read_demo().map_err(Failure::from),
            cli: policy(ExternalInterface::Cli),
            mcp: policy(ExternalInterface::Mcp),
        },
        notice,
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::backup::tests::{overview, report};
    use crate::startup::tests::{LEGACY, status};
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::{Mutex, mpsc};
    use wl_backend_api::{
        ActivationReport, AddDestination, BackupHealth, BackupOverview, BackupRunReport,
        BackupSettingsView, BackupTrigger, DestinationId, DestinationStatus, NewSpecialStatus,
        RecordId, SpecialStatusId, SpecialStatusPatch, SpecialStatusView, StageRestore,
        StagedRestore, StagedRestoreId, UpgradeReport, WorkflowMode, WorkflowView,
        mock::MockBackend,
    };
    use wl_backend_api::{
        BaseCurrencyView, ExportRequest, ExportSaved, NumberingId, NumberingInput, NumberingView,
    };

    /// Records which dataset operations the worker asked for.
    struct FakeOwner {
        state: Mutex<DatasetState>,
        calls: Mutex<Vec<&'static str>>,
        overviews: AtomicUsize,
        /// The first overview, counted from zero, that says a run is overdue.
        overdue_from: usize,
        /// Policy writes that find the store held before one gets through.
        policy_held: AtomicUsize,
    }

    impl FakeOwner {
        fn new(state: DatasetState) -> Self {
            Self {
                state: Mutex::new(state),
                calls: Mutex::default(),
                overviews: AtomicUsize::new(0),
                overdue_from: usize::MAX,
                policy_held: AtomicUsize::new(0),
            }
        }

        fn calls(&self) -> Vec<&'static str> {
            self.calls.lock().unwrap().clone()
        }

        fn call(&self, name: &'static str) {
            self.calls.lock().unwrap().push(name);
        }
    }

    impl DatasetAdmin for FakeOwner {
        fn dataset_status(&self) -> wl_backend_api::Result<DatasetStatus> {
            Ok(status(*self.state.lock().unwrap()))
        }

        fn create_dataset(&self, _: UserConfirmed) -> wl_backend_api::Result<DatasetStatus> {
            self.call("create");
            *self.state.lock().unwrap() = DatasetState::Ready { schema: 3 };
            self.dataset_status()
        }

        fn upgrade_dataset(
            &self,
            _: UserConfirmed,
            progress: &dyn ProgressSink,
            cancel: &CancelToken,
        ) -> wl_backend_api::Result<UpgradeReport> {
            self.call("upgrade");
            progress.stage(OperationStage::Snapshotting);
            assert!(cancel.is_cancelled());
            Err(BackendError::Cancelled)
        }

        fn copy_aside_damaged(
            &self,
            _: &dyn ProgressSink,
        ) -> wl_backend_api::Result<CopyAsideReport> {
            self.call("copy");
            Err(BackendError::Storage)
        }
    }

    impl PreferenceAdmin for FakeOwner {
        fn language(&self) -> wl_backend_api::Result<Language> {
            Ok(Language::En)
        }

        fn set_language(&self, _: Language) -> wl_backend_api::Result<()> {
            self.call("set_language");
            Ok(())
        }
    }

    impl Backend for FakeOwner {
        fn read_demo(&self) -> wl_backend_api::Result<DemoRecord> {
            self.call("read");
            Err(BackendError::Storage)
        }

        fn increment_demo(&self, _: i64) -> wl_backend_api::Result<DemoRecord> {
            Err(BackendError::Storage)
        }
    }

    impl PolicyAdmin for FakeOwner {
        fn policy(&self, _: ExternalInterface) -> wl_backend_api::Result<PolicyRecord> {
            Err(BackendError::Storage)
        }

        fn set_policy(
            &self,
            interface: ExternalInterface,
            mode: AccessMode,
            revision: i64,
            _: bool,
        ) -> wl_backend_api::Result<PolicyRecord> {
            self.call("set_policy");
            let held = self.policy_held.load(Ordering::SeqCst);
            if held > 0 {
                self.policy_held.store(held - 1, Ordering::SeqCst);
                return Err(BackendError::Busy);
            }
            Ok(PolicyRecord {
                interface,
                mode,
                revision: revision + 1,
            })
        }
    }

    impl BackupAdmin for FakeOwner {
        fn backup_overview(&self) -> wl_backend_api::Result<BackupOverview> {
            let mut overview = overview(BackupHealth::NeverVerified);
            let calls = self.overviews.fetch_add(1, Ordering::SeqCst);
            overview.overdue = calls >= self.overdue_from;
            Ok(overview)
        }

        fn add_destination(&self, _: AddDestination) -> wl_backend_api::Result<DestinationStatus> {
            Err(BackendError::Storage)
        }

        fn remove_destination(&self, _: DestinationId, _: i64) -> wl_backend_api::Result<()> {
            Err(BackendError::Storage)
        }

        fn generate_identity(
            &self,
            _: PathBuf,
            _: i64,
        ) -> wl_backend_api::Result<BackupSettingsView> {
            Err(BackendError::Storage)
        }

        fn set_recipient(&self, _: String, _: i64) -> wl_backend_api::Result<BackupSettingsView> {
            Err(BackendError::RecipientInvalid)
        }

        fn set_plaintext(
            &self,
            _: UserConfirmed,
            _: i64,
        ) -> wl_backend_api::Result<BackupSettingsView> {
            Err(BackendError::Storage)
        }

        fn set_schedule(&self, _: u16, _: i64) -> wl_backend_api::Result<BackupSettingsView> {
            Err(BackendError::Storage)
        }

        fn defer_onboarding(&self) -> wl_backend_api::Result<BackupSettingsView> {
            Ok(BackupSettingsView::default())
        }

        fn run_backup(
            &self,
            trigger: BackupTrigger,
            progress: &dyn ProgressSink,
            _: &CancelToken,
        ) -> wl_backend_api::Result<BackupRunReport> {
            self.call(match trigger {
                BackupTrigger::Manual => "manual",
                BackupTrigger::Scheduled => "scheduled",
                BackupTrigger::StartupOverdue => "startup_overdue",
                BackupTrigger::PreOperation => "pre_operation",
            });
            progress.stage(OperationStage::Snapshotting);
            Ok(report())
        }
    }

    impl RestoreAdmin for FakeOwner {
        fn stage_restore(
            &self,
            _: StageRestore,
            progress: &dyn ProgressSink,
            _: &CancelToken,
        ) -> wl_backend_api::Result<StagedRestore> {
            self.call("stage");
            progress.stage(OperationStage::Decrypting);
            Ok(*crate::restore::tests::staged())
        }

        fn activate_restore(
            &self,
            _: StagedRestoreId,
            _: UserConfirmed,
            _: &dyn ProgressSink,
        ) -> wl_backend_api::Result<ActivationReport> {
            self.call("activate");
            Err(BackendError::Busy)
        }

        fn discard_staged(&self, _: StagedRestoreId) -> wl_backend_api::Result<()> {
            self.call("discard");
            Ok(())
        }
    }

    #[test]
    fn copy_aside_and_restore_requests_reach_the_backend_and_report_back() {
        let owner = FakeOwner::new(LEGACY);
        let id = StagedRestoreId(RecordId::from_bytes([3; 16]));
        let request = StageRestore {
            archive: PathBuf::from("/synthetic/archive.zip"),
            identity: None,
        };
        let cancel = CancelToken::default();
        let events = drive(
            &owner,
            vec![
                Command::CopyAside { generation: 8 },
                Command::Restore(RestoreRequest::Stage { request, cancel }),
                Command::Restore(RestoreRequest::Activate(id)),
                Command::Restore(RestoreRequest::Discard(id)),
            ],
        );
        assert_eq!(
            events,
            [
                "loaded",
                "copied",
                "stage",
                "staged",
                "activated",
                "discarded"
            ]
        );
        assert_eq!(owner.calls(), ["copy", "stage", "activate", "discard"]);
    }

    /// No settings request exists for the worker to make yet.
    struct NoSettings;

    impl FinanceSettingsAdmin for NoSettings {
        fn define_numbering(&self, _: &NumberingInput) -> wl_backend_api::Result<NumberingView> {
            Err(BackendError::Unsupported)
        }

        fn update_numbering(
            &self,
            _: NumberingId,
            _: i64,
            _: &NumberingInput,
        ) -> wl_backend_api::Result<NumberingView> {
            Err(BackendError::Unsupported)
        }

        fn archive_numbering(
            &self,
            _: NumberingId,
            _: i64,
        ) -> wl_backend_api::Result<NumberingView> {
            Err(BackendError::Unsupported)
        }

        fn set_next_number(
            &self,
            _: NumberingId,
            _: i64,
            _: &str,
            _: u64,
        ) -> wl_backend_api::Result<NumberingView> {
            Err(BackendError::Unsupported)
        }

        fn base_currency(&self) -> wl_backend_api::Result<BaseCurrencyView> {
            Err(BackendError::Unsupported)
        }

        fn set_base_currency(&self, _: &str, _: i64) -> wl_backend_api::Result<BaseCurrencyView> {
            Err(BackendError::Unsupported)
        }

        fn save_export(
            &self,
            _: &ExportRequest,
            _: &std::path::Path,
        ) -> wl_backend_api::Result<ExportSaved> {
            Err(BackendError::Unsupported)
        }
    }

    impl BusinessSettingsAdmin for NoSettings {
        fn set_workflow_mode(
            &self,
            _: WorkflowMode,
            _: i64,
        ) -> wl_backend_api::Result<WorkflowView> {
            Err(BackendError::Unsupported)
        }

        fn define_special_status(
            &self,
            _: &NewSpecialStatus,
        ) -> wl_backend_api::Result<SpecialStatusView> {
            Err(BackendError::Unsupported)
        }

        fn update_special_status(
            &self,
            _: SpecialStatusId,
            _: i64,
            _: &SpecialStatusPatch,
        ) -> wl_backend_api::Result<SpecialStatusView> {
            Err(BackendError::Unsupported)
        }

        fn archive_special_status(
            &self,
            _: SpecialStatusId,
            _: i64,
        ) -> wl_backend_api::Result<SpecialStatusView> {
            Err(BackendError::Unsupported)
        }
    }

    fn records(business: &MockBackend) -> Records<'_, MockBackend, NoSettings> {
        Records {
            business,
            settings: &NoSettings,
        }
    }

    fn name(event: &Event) -> &'static str {
        match event {
            Event::Clients(..)
            | Event::Catalog(..)
            | Event::Prices(..)
            | Event::Projects(..)
            | Event::Jobs(..)
            | Event::Quotes(..)
            | Event::Invoices(..)
            | Event::Payments(..)
            | Event::Refunds(..)
            | Event::Batch(..)
            | Event::Accounts(..)
            | Event::CreditNotes(..)
            | Event::Settings(..)
            | Event::Rates(..)
            | Event::Numbering(..)
            | Event::BaseCurrency(..) => "records",
            Event::Loaded { .. } => "loaded",
            Event::Progress { .. } => "progress",
            Event::Completed { .. } => "completed",
            Event::State { .. } => "state",
            Event::Backup(BackupEvent::Overview(_)) => "overview",
            Event::Backup(BackupEvent::Saved(_, Ok(()))) => "saved",
            Event::Backup(BackupEvent::Saved(..)) => "refused",
            Event::Backup(BackupEvent::Started(_)) => "started",
            Event::Backup(BackupEvent::Stage(_)) => "stage",
            Event::Backup(BackupEvent::Finished(_)) => "finished",
            Event::CopiedAside { .. } => "copied",
            Event::Restore(RestoreEvent::Stage(_)) => "stage",
            Event::Restore(RestoreEvent::Staged(_)) => "staged",
            Event::Restore(RestoreEvent::Activated(_)) => "activated",
            Event::Restore(RestoreEvent::Discarded(_)) => "discarded",
        }
    }

    fn ready() -> FakeOwner {
        FakeOwner::new(DatasetState::Ready { schema: 3 })
    }

    #[test]
    fn a_manual_backup_reports_its_stages_end_and_new_status() {
        let owner = ready();
        let events = drive(&owner, vec![Command::Backup(Request::Run)]);
        assert_eq!(
            events,
            [
                "loaded", "state", "overview", "started", "stage", "finished", "overview"
            ]
        );
        assert_eq!(owner.calls(), ["read", "manual"]);
    }

    #[test]
    fn a_refused_change_reports_why_and_reads_the_settings_again() {
        let owner = ready();
        let request = Request::UsePublicKey {
            recipient: "not a key".to_owned(),
            revision: 7,
        };
        let events = drive(&owner, vec![Command::Backup(request)]);
        assert_eq!(events[3..], ["refused", "overview"]);
    }

    #[test]
    fn an_overdue_backup_runs_at_startup() {
        let mut owner = ready();
        owner.overdue_from = 0;
        drive(&owner, Vec::new());
        assert_eq!(owner.calls(), ["read", "startup_overdue"]);
    }

    #[test]
    fn a_backup_that_becomes_due_runs_at_a_later_check() {
        let mut owner = ready();
        owner.overdue_from = 2;
        let (sender, receiver) = mpsc::channel::<Command>();
        let sender = Mutex::new(Some(sender));
        run_every(
            &owner,
            records(&MockBackend::new()),
            7,
            &receiver,
            &move |event| {
                if matches!(event, Event::Backup(BackupEvent::Finished(_))) {
                    sender.lock().unwrap().take();
                }
            },
            Duration::from_millis(5),
        );
        assert_eq!(owner.calls(), ["read", "scheduled"]);
    }

    #[test]
    fn nothing_is_backed_up_before_the_dataset_is_ready() {
        let mut owner = FakeOwner::new(LEGACY);
        owner.overdue_from = 0;
        assert_eq!(drive(&owner, Vec::new()), ["loaded"]);
    }

    fn drive(owner: &FakeOwner, commands: Vec<Command>) -> Vec<&'static str> {
        let (sender, receiver) = mpsc::channel();
        for command in commands {
            sender.send(command).unwrap();
        }
        drop(sender);
        let seen = std::sync::Arc::new(Mutex::new(Vec::new()));
        let log = std::sync::Arc::clone(&seen);
        let business = MockBackend::new();
        run(owner, records(&business), 7, &receiver, &move |event| {
            if let Event::Loaded { generation, .. } = &event {
                assert_eq!(*generation, 7);
            }
            if let Event::Progress { generation, .. } | Event::Completed { generation, .. } = &event
            {
                assert_eq!(*generation, 8);
            }
            log.lock().unwrap().push(name(&event));
        });
        std::mem::take(&mut *seen.lock().unwrap())
    }

    /// EC-10: a revocation waits for the running batch, then applies.
    #[test]
    fn a_policy_change_waits_for_an_operation_that_holds_the_policy() {
        let owner = FakeOwner::new(DatasetState::Ready { schema: 3 });
        owner.policy_held.store(2, Ordering::SeqCst);
        let (sender, receiver) = mpsc::channel();
        sender
            .send(Command::SetPolicy {
                interface: ExternalInterface::Cli,
                desired: AccessMode::Disabled,
                expected_revision: 1,
                confirmed: false,
            })
            .unwrap();
        drop(sender);
        let notices = std::sync::Arc::new(Mutex::new(Vec::new()));
        let seen = std::sync::Arc::clone(&notices);
        let business = MockBackend::new();

        run(&owner, records(&business), 7, &receiver, &move |event| {
            if let Event::State {
                notice: Some(notice),
                ..
            } = event
            {
                seen.lock().unwrap().push(matches!(notice, Notice::Saved));
            }
        });

        assert_eq!(*notices.lock().unwrap(), [true]);
        let attempts = owner
            .calls()
            .into_iter()
            .filter(|&call| call == "set_policy");
        assert_eq!(attempts.count(), 3);
    }

    #[test]
    fn a_missing_dataset_is_never_created_without_a_confirmation() {
        let owner = FakeOwner::new(DatasetState::NotInitialized);
        assert_eq!(drive(&owner, Vec::new()), ["loaded"]);
        assert!(owner.calls().is_empty());
    }

    #[test]
    fn a_confirmed_creation_runs_once_and_then_opens_the_main_window() {
        let owner = FakeOwner::new(DatasetState::NotInitialized);
        let events = drive(&owner, vec![Command::Create { generation: 8 }]);
        assert_eq!(events, ["loaded", "completed", "state", "overview"]);
        assert_eq!(owner.calls(), ["create", "read"]);
    }

    #[test]
    fn an_upgrade_reports_stages_and_receives_the_cancel_request() {
        let owner = FakeOwner::new(LEGACY);
        let cancel = CancelToken::default();
        cancel.cancel();
        let events = drive(
            &owner,
            vec![Command::Upgrade {
                generation: 8,
                cancel,
            }],
        );
        assert_eq!(events, ["loaded", "progress", "completed"]);
        assert_eq!(owner.calls(), ["upgrade"]);
    }
}
