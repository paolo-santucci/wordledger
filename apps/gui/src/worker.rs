//! The thread that owns the backend. Commands are serialized here, so nothing
//! blocks drawing. A backup run has its own long-job thread, and the folder,
//! file, template and document calls have a second serialized one, so that a
//! rescan or a render does not hold the records back.

/// How often the schedule is looked at. Whether a run is due is the backend's
/// answer.
const CHECK_EVERY: Duration = Duration::from_secs(60);

/// The longest a policy change waits for the operation holding the policy; a
/// batch holds it for its at most 500 items.
const REVOCATION_WAIT: Duration = Duration::from_secs(120);

use std::sync::atomic::AtomicBool;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::thread;
use std::time::{Duration, Instant};

use wl_backend_api::{
    AccessMode, Backend, BackendError, BackupAdmin, BackupTrigger, BusinessBackend,
    BusinessSettingsAdmin, CancelToken, CopyAsideReport, DatasetAdmin, DatasetState, DatasetStatus,
    DocumentBackend, DocumentSettingsAdmin, ExternalInterface, FileAdmin, FileBackend,
    FinanceSettingsAdmin, FolderSettingsAdmin, FormatRegion, KnowledgeAdmin, Language,
    MigrationAdmin, OperationStage, PolicyAdmin, PolicyRecord, PreferenceAdmin, PreviewPages,
    PreviewRequest, ProgressSink, ProposalAdmin, RescanReport, RescanScope, RestoreAdmin,
    SearchAdmin, TemplateAdmin, TemplateBackend, ThemeMode, TimeAdmin, UserConfirmed, ViewAdmin,
};

use crate::backup::{BackupEvent, Request};
use crate::backup_worker::Jobs;
use crate::features::settings::{
    base_currency, documents as validator, folders, issuer, numbering,
};
use crate::features::{
    accounts, batch, calendar, catalog, clients, credit_notes, dashboard, documents, files,
    invoices, jobs, knowledge, migration, payments, prices, projects, proposals, quotes, rates,
    refunds, search, settings, templates, time, transfer,
};
use crate::forms::records::DraftId;
use crate::messages::Failure;
use crate::restore::{Request as RestoreRequest, RestoreEvent};
use crate::startup::Completion;

/// The complete state the main window renders. The worker re-reads it after
/// every command, so a revision conflict simply produces a newer snapshot.
pub struct Snapshot {
    pub cli: Result<PolicyRecord, Failure>,
    pub mcp: Result<PolicyRecord, Failure>,
}

/// Outcome of the command that produced the snapshot. `None` means the
/// snapshot came from initial load or a successful read-only action.
#[derive(Clone, Copy)]
pub enum Notice {
    Saved,
    PolicyConflict,
    Failed(Failure),
}

/// Names one request of one view, so that a late reply can be told apart.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RequestTag {
    pub view: &'static str,
    pub seq: u64,
    /// The open record that asked, when it was not the view (FR-40).
    pub draft: Option<DraftId>,
}

/// Numbers the requests of one window; a number is never used twice.
#[derive(Default)]
pub struct Tags(u64);

impl Tags {
    pub fn next(&mut self, view: &'static str) -> RequestTag {
        self.0 += 1;
        RequestTag {
            view,
            seq: self.0,
            draft: None,
        }
    }

    /// A request of one open record: its reply is delivered to that record.
    pub fn next_record(&mut self, view: &'static str, draft: DraftId) -> RequestTag {
        RequestTag {
            draft: Some(draft),
            ..self.next(view)
        }
    }
}

/// Folders, files, templates and documents: what runs on the second thread.
pub trait Library:
    FileBackend
    + FileAdmin
    + FolderSettingsAdmin
    + TemplateBackend
    + TemplateAdmin
    + DocumentBackend
    + DocumentSettingsAdmin
    + Sync
{
}

impl<T> Library for T where
    T: FileBackend
        + FileAdmin
        + FolderSettingsAdmin
        + TemplateBackend
        + TemplateAdmin
        + DocumentBackend
        + DocumentSettingsAdmin
        + Sync
{
}

/// What only the owner's window does besides the external contract: the
/// settings, the proposal decisions, the migration signoff, the saved views, and the maintenance of
/// the search index, the timer, and the knowledgebase.
pub trait OwnerSide:
    BusinessSettingsAdmin
    + FinanceSettingsAdmin
    + ProposalAdmin
    + MigrationAdmin
    + ViewAdmin
    + SearchAdmin
    + TimeAdmin
    + KnowledgeAdmin
{
}

impl<T> OwnerSide for T where
    T: BusinessSettingsAdmin
        + FinanceSettingsAdmin
        + ProposalAdmin
        + MigrationAdmin
        + ViewAdmin
        + SearchAdmin
        + TimeAdmin
        + KnowledgeAdmin
{
}

/// The business contract as the features reach it: the external one, the
/// settings only the owner changes and the library.
pub struct Records<'a, B, A, D> {
    pub business: &'a B,
    pub settings: &'a A,
    pub library: &'a D,
}

impl<B, A, D> Clone for Records<'_, B, A, D> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<B, A, D> Copy for Records<'_, B, A, D> {}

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
    Files(RequestTag, files::worker::Request),
    Templates(RequestTag, templates::worker::Request),
    Documents(RequestTag, documents::worker::Request),
    Proposals(RequestTag, proposals::worker::Request),
    #[allow(dead_code, reason = "TASK-78 sends the first request of the module")]
    Dashboard(RequestTag, dashboard::worker::Request),
    #[allow(dead_code, reason = "TASK-79 sends the first request of the module")]
    Search(RequestTag, search::worker::Request),
    #[allow(dead_code, reason = "TASK-80 sends the first request of the module")]
    Calendar(RequestTag, calendar::worker::Request),
    #[allow(dead_code, reason = "TASK-81 sends the first request of the module")]
    Time(RequestTag, time::worker::Request),
    #[allow(dead_code, reason = "TASK-82 sends the first request of the module")]
    Knowledge(RequestTag, knowledge::worker::Request),
    #[allow(dead_code, reason = "TASK-83 sends the first request of the module")]
    Transfer(RequestTag, transfer::worker::Request),
    Migration(RequestTag, migration::worker::Request),
    Folders(RequestTag, folders::Request),
    Issuer(RequestTag, issuer::Request),
    DocumentSettings(RequestTag, validator::Request),
    /// The window hands these two to the preview thread; the channel to the
    /// backend worker never carries them.
    Preview(RequestTag, Box<PreviewRequest>),
    CancelPreview,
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
    /// Stores the interface language through the preference store (FR-49).
    SetLanguage(Language),
    /// Stores the regional number and date format, apart from the language.
    SetFormatRegion(FormatRegion),
    /// Stores the colour theme (FR-34).
    SetTheme(ThemeMode),
}

/// What the preference store answered to a choice.
pub enum Preference {
    Language(Language, Result<(), Failure>),
    FormatRegion(FormatRegion, Result<(), Failure>),
    Theme(ThemeMode, Result<(), Failure>),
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
    Files(RequestTag, Result<files::worker::Reply, Failure>),
    Templates(RequestTag, Result<templates::worker::Reply, Failure>),
    Documents(RequestTag, Result<documents::worker::Reply, Failure>),
    Proposals(RequestTag, Result<proposals::worker::Reply, Failure>),
    Dashboard(RequestTag, Result<dashboard::worker::Reply, Failure>),
    Search(RequestTag, Result<search::worker::Reply, Failure>),
    Calendar(RequestTag, Result<calendar::worker::Reply, Failure>),
    Time(RequestTag, Result<time::worker::Reply, Failure>),
    Knowledge(RequestTag, Result<knowledge::worker::Reply, Failure>),
    Transfer(RequestTag, Result<transfer::worker::Reply, Failure>),
    Migration(RequestTag, Result<migration::worker::Reply, Failure>),
    Folders(RequestTag, Result<folders::Reply, Failure>),
    Issuer(RequestTag, Result<issuer::Reply, Failure>),
    DocumentSettings(RequestTag, Result<validator::Reply, Failure>),
    Preview(RequestTag, Result<PreviewPages, Failure>),
    /// The start-up rescan of the Business root.
    Rescanned(Result<RescanReport, Failure>),
    /// A record was saved, but its folders could not be created.
    FolderNotCreated(Failure),
    /// The preference store answered a choice of the owner.
    Preference(Preference),
    Loaded {
        generation: u64,
        language: Option<Language>,
        /// The stored regional format; absent when the store cannot tell.
        format_region: Option<FormatRegion>,
        /// The stored colour theme; absent when the store cannot tell.
        theme: Option<ThemeMode>,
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
pub fn run<B, R, A, D>(
    backend: &B,
    records: Records<'_, R, A, D>,
    generation: u64,
    commands: &Receiver<Command>,
    emit: &Emit,
) where
    B: Backend + PolicyAdmin + DatasetAdmin + PreferenceAdmin + BackupAdmin + RestoreAdmin,
    R: BusinessBackend,
    A: OwnerSide,
    D: Library,
{
    run_every(backend, records, generation, commands, emit, CHECK_EVERY);
}

fn run_every<B, R, A, D>(
    backend: &B,
    records: Records<'_, R, A, D>,
    generation: u64,
    commands: &Receiver<Command>,
    emit: &Emit,
    every: Duration,
) where
    B: Backend + PolicyAdmin + DatasetAdmin + PreferenceAdmin + BackupAdmin + RestoreAdmin,
    R: BusinessBackend,
    A: OwnerSide,
    D: Library,
{
    let status = backend.dataset_status().map_err(Failure::from);
    let ready = is_ready(&status);
    emit(Event::Loaded {
        generation,
        language: backend.language().ok(),
        format_region: backend.format_region().ok(),
        theme: backend.theme().ok(),
        status,
    });
    if ready {
        send_state(backend, emit, None);
    }
    let running = AtomicBool::new(false);
    // Stops a long call of the second thread once nobody listens any more.
    let abandoned = CancelToken::default();
    thread::scope(|scope| {
        let (lane, queued) = mpsc::channel();
        let (library, cancel) = (records.library, &abandoned);
        scope.spawn(move || serve_lane(library, emit, &queued, cancel));
        if ready {
            queue(&lane, Slow::Rescan);
        }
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
                    if execute(&jobs, command) && due.is_none() {
                        queue(&lane, Slow::Rescan);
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
        abandoned.cancel();
    });
}

/// One call of the second thread, in the order it was asked for.
enum Slow {
    /// The start-up rescan (OQ-19).
    Rescan,
}

fn queue(lane: &Sender<Slow>, call: Slow) {
    // The thread ends early only by a panic, which the scope passes on.
    if lane.send(call).is_err() {
        eprintln!("The library thread has stopped.");
    }
}

fn serve_lane(library: &impl Library, emit: &Emit, queued: &Receiver<Slow>, cancel: &CancelToken) {
    for call in queued {
        match call {
            Slow::Rescan => rescan(library, emit, cancel),
        }
    }
}

/// Without a Business root there is nothing to scan.
fn rescan(library: &impl Library, emit: &Emit, cancel: &CancelToken) {
    let result = match library.folder_settings() {
        Ok(settings) if settings.root.is_none() => return,
        Ok(_) => library.files_rescan(RescanScope::All, cancel),
        Err(error) => Err(error),
    };
    emit(Event::Rescanned(result.map_err(Failure::from)));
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
fn execute<B>(jobs: &Jobs<'_, '_, B>, command: Command) -> bool
where
    B: Backend + PolicyAdmin + DatasetAdmin + PreferenceAdmin + BackupAdmin + RestoreAdmin,
{
    let (backend, emit) = (jobs.backend, jobs.emit);
    match command {
        // The window runs these as jobs of the executor.
        Command::Clients(..)
        | Command::Catalog(..)
        | Command::Prices(..)
        | Command::Projects(..)
        | Command::Jobs(..)
        | Command::Quotes(..)
        | Command::Invoices(..)
        | Command::CreditNotes(..)
        | Command::Payments(..)
        | Command::Refunds(..)
        | Command::Batch(..)
        | Command::Accounts(..)
        | Command::Settings(..)
        | Command::Rates(..)
        | Command::Numbering(..)
        | Command::BaseCurrency(..)
        | Command::Files(..)
        | Command::Templates(..)
        | Command::Documents(..)
        | Command::Proposals(..)
        | Command::Dashboard(..)
        | Command::Search(..)
        | Command::Calendar(..)
        | Command::Time(..)
        | Command::Knowledge(..)
        | Command::Transfer(..)
        | Command::Migration(..)
        | Command::Folders(..)
        | Command::Issuer(..)
        | Command::DocumentSettings(..) => {}
        // The window keeps these for the preview thread.
        Command::Preview(..) | Command::CancelPreview => {}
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
        Command::SetLanguage(language) => {
            let result = backend.set_language(language).map_err(Failure::from);
            emit(Event::Preference(Preference::Language(language, result)));
        }
        Command::SetFormatRegion(region) => {
            let result = backend.set_format_region(region).map_err(Failure::from);
            emit(Event::Preference(Preference::FormatRegion(region, result)));
        }
        Command::SetTheme(theme) => {
            let result = backend.set_theme(theme).map_err(Failure::from);
            emit(Event::Preference(Preference::Theme(theme, result)));
        }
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
    use wl_backend_api::{DemoRecord, FolderSettingsView, NewClient, PartyKind, RootView};

    /// Records which dataset operations the worker asked for.
    struct FakeOwner {
        state: Mutex<DatasetState>,
        calls: Mutex<Vec<&'static str>>,
        overviews: AtomicUsize,
        /// The first overview, counted from zero, that says a run is overdue.
        overdue_from: usize,
        /// Policy writes that find the store held before one gets through.
        policy_held: AtomicUsize,
        /// The preference store of the profile.
        language: Mutex<Language>,
        region: Mutex<wl_backend_api::FormatRegion>,
        theme: Mutex<ThemeMode>,
        /// The theme can be neither read nor written.
        theme_fails: bool,
    }

    impl FakeOwner {
        fn new(state: DatasetState) -> Self {
            Self {
                state: Mutex::new(state),
                calls: Mutex::default(),
                overviews: AtomicUsize::new(0),
                overdue_from: usize::MAX,
                policy_held: AtomicUsize::new(0),
                language: Mutex::new(Language::default()),
                region: Mutex::new(wl_backend_api::FormatRegion::default()),
                theme: Mutex::default(),
                theme_fails: false,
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
            Ok(*self.language.lock().unwrap())
        }

        fn set_language(&self, language: Language) -> wl_backend_api::Result<()> {
            self.call("set_language");
            *self.language.lock().unwrap() = language;
            Ok(())
        }

        fn format_region(&self) -> wl_backend_api::Result<wl_backend_api::FormatRegion> {
            Ok(*self.region.lock().unwrap())
        }

        fn set_format_region(
            &self,
            region: wl_backend_api::FormatRegion,
        ) -> wl_backend_api::Result<()> {
            self.call("set_format_region");
            *self.region.lock().unwrap() = region;
            Ok(())
        }

        fn theme(&self) -> wl_backend_api::Result<ThemeMode> {
            if self.theme_fails {
                return Err(BackendError::Storage);
            }
            Ok(*self.theme.lock().unwrap())
        }

        fn set_theme(&self, theme: ThemeMode) -> wl_backend_api::Result<()> {
            self.call("set_theme");
            if self.theme_fails {
                return Err(BackendError::Storage);
            }
            *self.theme.lock().unwrap() = theme;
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

    impl ProposalAdmin for NoSettings {
        fn review_proposal(
            &self,
            _: wl_backend_api::ProposalId,
        ) -> wl_backend_api::Result<wl_backend_api::ProposalReview> {
            Err(BackendError::Unsupported)
        }

        fn approve_proposal(
            &self,
            _: wl_backend_api::ProposalId,
            _: i64,
        ) -> wl_backend_api::Result<wl_backend_api::ProposalView> {
            Err(BackendError::Unsupported)
        }

        fn reject_proposal(
            &self,
            _: wl_backend_api::ProposalId,
            _: i64,
        ) -> wl_backend_api::Result<wl_backend_api::ProposalView> {
            Err(BackendError::Unsupported)
        }

        fn execute_proposal(
            &self,
            _: wl_backend_api::ProposalId,
            _: i64,
            _: &wl_backend_api::CancelToken,
            _: &dyn wl_backend_api::ProgressSink,
        ) -> wl_backend_api::Result<wl_backend_api::ProposalOutcome> {
            Err(BackendError::Unsupported)
        }
    }

    impl MigrationAdmin for NoSettings {
        fn migration_signoff(
            &self,
            _: wl_backend_api::MigrationRunId,
            _: String,
            _: wl_backend_api::Signoff,
            _: UserConfirmed,
            _: &CancelToken,
            _: &dyn ProgressSink,
        ) -> wl_backend_api::Result<wl_backend_api::ActivationReport> {
            Err(BackendError::Unsupported)
        }

        fn migration_abandon(
            &self,
            _: wl_backend_api::MigrationRunId,
        ) -> wl_backend_api::Result<()> {
            Err(BackendError::Unsupported)
        }
    }

    impl wl_backend_api::ViewAdmin for NoSettings {
        fn list_views(
            &self,
            _: wl_backend_api::ModuleId,
            _: wl_backend_api::ViewKind,
        ) -> wl_backend_api::Result<Vec<wl_backend_api::SavedView>> {
            Err(BackendError::Unsupported)
        }

        fn save_view(
            &self,
            _: &wl_backend_api::SaveView,
        ) -> wl_backend_api::Result<wl_backend_api::SavedView> {
            Err(BackendError::Unsupported)
        }

        fn rename_view(
            &self,
            _: wl_backend_api::ViewId,
            _: String,
            _: i64,
        ) -> wl_backend_api::Result<wl_backend_api::SavedView> {
            Err(BackendError::Unsupported)
        }

        fn delete_view(&self, _: wl_backend_api::ViewId, _: i64) -> wl_backend_api::Result<()> {
            Err(BackendError::Unsupported)
        }
    }

    impl SearchAdmin for NoSettings {
        fn rebuild_search_index(
            &self,
            _: &CancelToken,
            _: &dyn ProgressSink,
        ) -> wl_backend_api::Result<wl_backend_api::RebuildReport> {
            Err(BackendError::Unsupported)
        }
    }

    impl TimeAdmin for NoSettings {
        fn recover_timer(
            &self,
            _: wl_backend_api::TimeSessionId,
            _: wl_backend_api::Recovery,
            _: i64,
        ) -> wl_backend_api::Result<wl_backend_api::RecoveryOutcome> {
            Err(BackendError::Unsupported)
        }

        fn apply_time(
            &self,
            _: &wl_backend_api::ApplyTime,
        ) -> wl_backend_api::Result<wl_backend_api::Outcome<wl_backend_api::JobView>> {
            Err(BackendError::Unsupported)
        }
    }

    impl KnowledgeAdmin for NoSettings {
        fn resolve_conflict(
            &self,
            _: wl_backend_api::ArticleId,
            _: wl_backend_api::Keep,
            _: i64,
        ) -> wl_backend_api::Result<wl_backend_api::ArticleView> {
            Err(BackendError::Unsupported)
        }

        fn attach(
            &self,
            _: wl_backend_api::ArticleId,
            _: &wl_backend_api::UserChosenPath,
            _: i64,
        ) -> wl_backend_api::Result<wl_backend_api::ArticleView> {
            Err(BackendError::Unsupported)
        }
    }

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

    fn records(business: &MockBackend) -> Records<'_, MockBackend, NoSettings, MockBackend> {
        Records {
            business,
            settings: &NoSettings,
            library: business,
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
            | Event::BaseCurrency(..)
            | Event::Files(..)
            | Event::Templates(..)
            | Event::Documents(..)
            | Event::Proposals(..)
            | Event::Dashboard(..)
            | Event::Search(..)
            | Event::Calendar(..)
            | Event::Time(..)
            | Event::Knowledge(..)
            | Event::Transfer(..)
            | Event::Migration(..)
            | Event::Folders(..)
            | Event::Issuer(..)
            | Event::DocumentSettings(..)
            | Event::Preview(..)
            | Event::Rescanned(..)
            | Event::FolderNotCreated(..) => "records",
            Event::Loaded { .. } => "loaded",
            Event::Preference(..) => "preference",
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

    fn folder_settings(root: bool, create: bool) -> FolderSettingsView {
        FolderSettingsView {
            root: root.then(|| RootView {
                path_display: "/synthetic/business".to_owned(),
                available: true,
            }),
            create_on_record_creation: create,
        }
    }

    fn new_client() -> NewClient {
        NewClient {
            kind: PartyKind::Client,
            name: "Synthetic Client".to_owned(),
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
            currency: Some("EUR".to_owned()),
            minimum_fee: None,
            invoice_threshold: None,
            invoice_period: None,
            payment_terms_days: None,
        }
    }

    /// Runs `commands` over a ready dataset and returns what was emitted.
    fn events_of(business: &MockBackend, commands: Vec<Command>) -> Vec<Event> {
        let (sender, receiver) = mpsc::channel();
        for command in commands {
            sender.send(command).unwrap();
        }
        drop(sender);
        let seen = std::sync::Arc::new(Mutex::new(Vec::new()));
        let log = std::sync::Arc::clone(&seen);
        run(&ready(), records(business), 7, &receiver, &move |event| {
            log.lock().unwrap().push(event);
        });
        std::mem::take(&mut *seen.lock().unwrap())
    }

    fn create_client() -> Command {
        let request = clients::worker::Request::Create(Box::new(new_client()));
        Command::Clients(Tags::default().next("client"), request)
    }

    fn asked(business: &MockBackend) -> Vec<&'static str> {
        business.calls().iter().map(|call| call.method).collect()
    }

    /// What a business job answers, over a mock that plays the library too.
    fn answers(business: &MockBackend, command: Command) -> Vec<Event> {
        crate::executor::business::run_business(records(business), command)
    }

    #[test]
    fn fr_file_01_a_created_record_gets_its_folders_when_the_owner_chose_so() {
        let business = MockBackend::new();
        business.queue("folder_settings", Ok(folder_settings(true, true)));

        let events = answers(&business, create_client());

        assert_eq!(asked(&business), ["folder_settings", "folders_ensure"]);
        let failed = events.iter().any(|event| {
            matches!(event, Event::FolderNotCreated(failure)
                if *failure == Failure::from(BackendError::Unsupported))
        });
        assert!(failed, "an unanswered ensure is reported, not swallowed");
        let saved = events
            .iter()
            .any(|event| matches!(event, Event::Clients(_, Ok(_))));
        assert!(saved, "the record is saved all the same");
    }

    #[test]
    fn fr_file_01_no_folder_is_created_when_the_owner_did_not_choose_so() {
        let business = MockBackend::new();
        business.queue("folder_settings", Ok(folder_settings(true, false)));

        answers(&business, create_client());

        assert_eq!(asked(&business), ["folder_settings"]);
    }

    #[test]
    fn fr_file_05_a_configured_root_is_rescanned_at_start_up() {
        let business = MockBackend::new();
        business.queue("folder_settings", Ok(folder_settings(true, false)));
        let report = RescanReport {
            new: Vec::new(),
            modified: Vec::new(),
            missing: Vec::new(),
            moved: Vec::new(),
        };
        business.queue("files_rescan", Ok(report));
        // The queued commands end the worker; the rescan still runs first.
        let events = events_of(&business, Vec::new());

        assert_eq!(asked(&business), ["folder_settings", "files_rescan"]);
        assert!(
            events
                .iter()
                .any(|event| matches!(event, Event::Rescanned(Ok(_))))
        );
    }

    #[test]
    fn nfr_m5_01_a_slow_file_request_does_not_hold_back_the_records() {
        // The library calls are jobs of the write lane like the records: a
        // folder request answers on its own, without the second thread.
        let business = MockBackend::new();
        business.queue("folder_settings", Ok(folder_settings(false, false)));
        let mut tags = Tags::default();
        let command = Command::Folders(tags.next("folders"), folders::Request::Settings);

        let events = answers(&business, command);

        assert!(
            events
                .iter()
                .any(|event| matches!(event, Event::Folders(..)))
        );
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
        assert_eq!(owner.calls(), ["manual"]);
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
        assert_eq!(owner.calls(), ["startup_overdue"]);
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
        assert_eq!(owner.calls(), ["scheduled"]);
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
        // No Business root, for the rescan of a ready or newly created dataset.
        for _ in 0..2 {
            business.queue("folder_settings", Ok(folder_settings(false, false)));
        }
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

    /// What the start reports of the preference store.
    fn started_with(owner: &FakeOwner) -> (Option<Language>, Option<wl_backend_api::FormatRegion>) {
        let (sender, receiver) = mpsc::channel();
        drop(sender);
        let seen = std::sync::Arc::new(Mutex::new((None, None)));
        let log = std::sync::Arc::clone(&seen);
        let business = MockBackend::new();
        for _ in 0..2 {
            business.queue("folder_settings", Ok(folder_settings(false, false)));
        }
        run(owner, records(&business), 0, &receiver, &move |event| {
            if let Event::Loaded {
                language,
                format_region,
                ..
            } = event
            {
                *log.lock().unwrap() = (language, format_region);
            }
        });
        std::mem::take(&mut *seen.lock().unwrap())
    }

    fn writes(owner: &FakeOwner) -> Vec<&'static str> {
        let all = owner.calls();
        all.into_iter()
            .filter(|call| call.starts_with("set_"))
            .collect()
    }

    #[test]
    fn fr_i18n_01_language_persisted() {
        let owner = ready();
        assert_eq!(started_with(&owner).0, Some(Language::It));

        let events = drive(&owner, vec![Command::SetLanguage(Language::En)]);

        assert_eq!(
            events
                .iter()
                .filter(|event| **event == "preference")
                .count(),
            1
        );
        assert_eq!(writes(&owner), ["set_language"]);
        // The same profile in a new session starts in English.
        assert_eq!(started_with(&owner).0, Some(Language::En));
    }

    #[test]
    fn fr_i18n_03_region_independent() {
        let owner = ready();

        let events = drive(
            &owner,
            vec![Command::SetFormatRegion(wl_backend_api::FormatRegion::EnGb)],
        );

        assert_eq!(
            events
                .iter()
                .filter(|event| **event == "preference")
                .count(),
            1
        );
        // Only the region is written: the language keeps its stored value.
        assert_eq!(writes(&owner), ["set_format_region"]);
        let (language, region) = started_with(&owner);
        assert_eq!(language, Some(Language::It));
        assert_eq!(region, Some(wl_backend_api::FormatRegion::EnGb));
    }

    type Answers = Vec<(ThemeMode, Result<(), Failure>)>;

    /// The theme reported at start and the answers of the preference store.
    fn theme_session(owner: &FakeOwner, commands: Vec<Command>) -> (Option<ThemeMode>, Answers) {
        let (sender, receiver) = mpsc::channel();
        for command in commands {
            sender.send(command).unwrap();
        }
        drop(sender);
        let seen = std::sync::Arc::new(Mutex::new((None, Vec::new())));
        let log = std::sync::Arc::clone(&seen);
        let business = MockBackend::new();
        for _ in 0..2 {
            business.queue("folder_settings", Ok(folder_settings(false, false)));
        }
        run(owner, records(&business), 0, &receiver, &move |event| {
            let mut log = log.lock().unwrap();
            match event {
                Event::Loaded { theme, .. } => log.0 = theme,
                Event::Preference(Preference::Theme(theme, stored)) => {
                    log.1.push((theme, stored));
                }
                _ => {}
            }
        });
        std::mem::take(&mut *seen.lock().unwrap())
    }

    #[test]
    fn fr_34_theme_persisted() {
        let owner = ready();
        assert_eq!(theme_session(&owner, Vec::new()).0, Some(ThemeMode::System));

        let (_, answers) = theme_session(&owner, vec![Command::SetTheme(ThemeMode::Dark)]);

        assert_eq!(answers, [(ThemeMode::Dark, Ok(()))]);
        assert_eq!(writes(&owner), ["set_theme"]);
        assert_eq!(theme_session(&owner, Vec::new()).0, Some(ThemeMode::Dark));
    }

    #[test]
    fn fr_34_a_refused_theme_is_reported_and_not_stored() {
        let mut owner = ready();
        owner.theme_fails = true;

        let (loaded, answers) = theme_session(&owner, vec![Command::SetTheme(ThemeMode::Dark)]);

        assert_eq!(loaded, None);
        let failure = Failure::Backend(BackendError::Storage);
        assert_eq!(answers, [(ThemeMode::Dark, Err(failure))]);
        assert_eq!(*owner.theme.lock().unwrap(), ThemeMode::System);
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
        assert_eq!(owner.calls(), ["create"]);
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
