//! Business commands as jobs.
//!
//! Every `Command` of a feature becomes one job: a read goes to the read
//! lane, anything else to the single write lane. The window owns the `Dispatch`
//! and takes the replies with `take` once the repaint hook has woken it; nothing
//! here waits. A job that is cancelled before it starts, that panics, or that
//! the lane has no room for is still answered with a failure reply for its own
//! view, so no view stays pending for ever.
//!
//! The backend reaches the jobs through `Runner`: the window cannot hold it,
//! because the worker thread opens it. The worker fills the `Slot` once the
//! backend is open, before it reports the dataset status.
//!
//! Latest-wins reads are not used yet: views of this window send several
//! different reads under one tag view, and each of them needs its reply.

use std::fmt;
use std::sync::{Arc, OnceLock};

use wl_backend_api::{
    BackendError, BusinessBackend, CancelToken, OperationStage, RecordId, RecordKind, RecordRef,
};

use super::{CancelOutcome, Event as JobEvent, Executor, JobContext, JobId, Outcome, Repaint};
use crate::features::settings::{
    base_currency, documents as validator, folders, issuer, numbering,
};
use crate::features::{
    accounts, batch, calendar, catalog, clients, credit_notes, dashboard, documents, files,
    invoices, jobs, knowledge, migration, payments, prices, projects, proposals, quotes, rates,
    refunds, search, settings, templates, time, transfer,
};
#[cfg(test)]
use crate::forms::records::DraftId;
use crate::messages::Failure;
use crate::worker::{Command, Event, Library, OwnerSide, Records, RequestTag};

/// What a reply is for: a view, or one open record of a view.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[cfg(test)]
pub enum TagTarget {
    View(&'static str),
    Record(DraftId),
}

impl RequestTag {
    #[cfg(test)]
    pub fn target(&self) -> TagTarget {
        match self.draft {
            Some(draft) => TagTarget::Record(draft),
            None => TagTarget::View(self.view),
        }
    }
}

/// The module a command belongs to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Family {
    Clients,
    Catalog,
    Prices,
    Projects,
    Jobs,
    Quotes,
    Invoices,
    CreditNotes,
    Payments,
    Refunds,
    Batch,
    Accounts,
    Settings,
    Rates,
    Numbering,
    BaseCurrency,
    Files,
    Templates,
    Documents,
    Proposals,
    Dashboard,
    Search,
    Calendar,
    Time,
    Knowledge,
    Transfer,
    Migration,
    Folders,
    Issuer,
    DocumentSettings,
}

impl Family {
    /// `None` for what the executor does not run. The match has no wildcard,
    /// so a new command is placed here before the crate builds.
    pub fn of(command: &Command) -> Option<(Self, RequestTag)> {
        Some(match command {
            Command::Clients(tag, _) => (Self::Clients, *tag),
            Command::Catalog(tag, _) => (Self::Catalog, *tag),
            Command::Prices(tag, _) => (Self::Prices, *tag),
            Command::Projects(tag, _) => (Self::Projects, *tag),
            Command::Jobs(tag, _) => (Self::Jobs, *tag),
            Command::Quotes(tag, _) => (Self::Quotes, *tag),
            Command::Invoices(tag, _) => (Self::Invoices, *tag),
            Command::CreditNotes(tag, _) => (Self::CreditNotes, *tag),
            Command::Payments(tag, _) => (Self::Payments, *tag),
            Command::Refunds(tag, _) => (Self::Refunds, *tag),
            Command::Batch(tag, _) => (Self::Batch, *tag),
            Command::Accounts(tag, _) => (Self::Accounts, *tag),
            Command::Settings(tag, _) => (Self::Settings, *tag),
            Command::Rates(tag, _) => (Self::Rates, *tag),
            Command::Numbering(tag, _) => (Self::Numbering, *tag),
            Command::BaseCurrency(tag, _) => (Self::BaseCurrency, *tag),
            Command::Files(tag, _) => (Self::Files, *tag),
            Command::Templates(tag, _) => (Self::Templates, *tag),
            Command::Documents(tag, _) => (Self::Documents, *tag),
            Command::Proposals(tag, _) => (Self::Proposals, *tag),
            Command::Dashboard(tag, _) => (Self::Dashboard, *tag),
            Command::Search(tag, _) => (Self::Search, *tag),
            Command::Calendar(tag, _) => (Self::Calendar, *tag),
            Command::Time(tag, _) => (Self::Time, *tag),
            Command::Knowledge(tag, _) => (Self::Knowledge, *tag),
            Command::Transfer(tag, _) => (Self::Transfer, *tag),
            Command::Migration(tag, _) => (Self::Migration, *tag),
            Command::Folders(tag, _) => (Self::Folders, *tag),
            Command::Issuer(tag, _) => (Self::Issuer, *tag),
            Command::DocumentSettings(tag, _) => (Self::DocumentSettings, *tag),
            Command::Preview(..)
            | Command::CancelPreview
            | Command::SetPolicy { .. }
            | Command::Create { .. }
            | Command::Upgrade { .. }
            | Command::Backup(_)
            | Command::CopyAside { .. }
            | Command::Restore(_)
            | Command::SetLanguage(_)
            | Command::SetFormatRegion(_)
            | Command::SetTheme(_) => return None,
        })
    }

    /// The reply of a job that produced none.
    fn failed(self, tag: RequestTag, failure: Failure) -> Event {
        match self {
            Self::Clients => Event::Clients(tag, Err(failure)),
            Self::Catalog => Event::Catalog(tag, Err(failure)),
            Self::Prices => Event::Prices(tag, Err(failure)),
            Self::Projects => Event::Projects(tag, Err(failure)),
            Self::Jobs => Event::Jobs(tag, Err(failure)),
            Self::Quotes => Event::Quotes(tag, Err(failure)),
            Self::Invoices => Event::Invoices(tag, Err(failure)),
            Self::CreditNotes => Event::CreditNotes(tag, Err(failure)),
            Self::Payments => Event::Payments(tag, Err(failure)),
            Self::Refunds => Event::Refunds(tag, Err(failure)),
            Self::Batch => Event::Batch(tag, Err(failure)),
            Self::Accounts => Event::Accounts(tag, Err(failure)),
            Self::Settings => Event::Settings(tag, Err(failure)),
            Self::Rates => Event::Rates(tag, Err(failure)),
            Self::Numbering => Event::Numbering(tag, Err(failure)),
            Self::BaseCurrency => Event::BaseCurrency(tag, Err(failure)),
            Self::Files => Event::Files(tag, Err(failure)),
            Self::Templates => Event::Templates(tag, Err(failure)),
            Self::Documents => Event::Documents(tag, Err(failure)),
            Self::Proposals => Event::Proposals(tag, Err(failure)),
            Self::Dashboard => Event::Dashboard(tag, Err(failure)),
            Self::Search => Event::Search(tag, Err(failure)),
            Self::Calendar => Event::Calendar(tag, Err(failure)),
            Self::Time => Event::Time(tag, Err(failure)),
            Self::Knowledge => Event::Knowledge(tag, Err(failure)),
            Self::Transfer => Event::Transfer(tag, Err(failure)),
            Self::Migration => Event::Migration(tag, Err(failure)),
            Self::Folders => Event::Folders(tag, Err(failure)),
            Self::Issuer => Event::Issuer(tag, Err(failure)),
            Self::DocumentSettings => Event::DocumentSettings(tag, Err(failure)),
        }
    }
}

/// Only what is known to change nothing goes to the read lane; every other
/// request, and any new one, takes the write lane.
fn is_read(command: &Command) -> bool {
    match command {
        Command::Clients(_, request) => {
            use clients::worker::Request::*;
            matches!(
                request,
                List(..)
                    | Client(..)
                    | Contacts(..)
                    | Choices(..)
                    | Contact(..)
                    | History(..)
                    | HistoryEntry(..)
            )
        }
        Command::Catalog(_, request) => {
            use catalog::worker::Request::*;
            matches!(request, List { .. } | Names | Current(..))
        }
        Command::Prices(_, request) => {
            use prices::worker::Request::*;
            matches!(
                request,
                List { .. } | Names | Clients { .. } | Current(..) | Resolve(..)
            )
        }
        Command::Projects(_, request) => {
            use projects::worker::Request::*;
            matches!(
                request,
                List(..) | Project(..) | Jobs(..) | Statuses | Clients { .. }
            )
        }
        Command::Jobs(_, request) => {
            use jobs::worker::Request::*;
            matches!(
                request,
                List { .. }
                    | Record(..)
                    | Refs
                    | Units
                    | Clients { .. }
                    | Currency(..)
                    | Projects { .. }
                    | Contacts { .. }
                    | Preview(..)
            )
        }
        Command::Quotes(_, request) => {
            use quotes::worker::Request::*;
            matches!(
                request,
                List { .. }
                    | Record(..)
                    | Refs
                    | Units
                    | Clients { .. }
                    | Contacts { .. }
                    | Currency(..)
                    | Preview(..)
                    | Workflow
            )
        }
        Command::Invoices(_, request) => {
            use invoices::worker::Request::*;
            matches!(
                request,
                List { .. } | Record(..) | Today | Clients { .. } | Currency(..) | Jobs { .. }
            )
        }
        Command::CreditNotes(_, request) => {
            use credit_notes::worker::Request::*;
            matches!(
                request,
                List { .. } | Record(..) | Today | Invoices { .. } | Invoice(..)
            )
        }
        Command::Payments(_, request) => {
            use payments::worker::Request::*;
            matches!(
                request,
                List { .. } | Record(..) | Today | Clients { .. } | Invoices { .. } | Revision(..)
            )
        }
        Command::Refunds(_, request) => {
            use refunds::worker::Request::*;
            matches!(
                request,
                List { .. } | Record(..) | Today | Clients { .. } | Credits { .. } | Revision(..)
            )
        }
        Command::Batch(_, request) => {
            use batch::worker::Request::*;
            matches!(
                request,
                Choices { .. } | Today | PreviewInvoices(..) | PreviewPayments(..) | Report(..)
            )
        }
        Command::Accounts(_, request) => !matches!(request, accounts::worker::Request::Export(..)),
        Command::Settings(_, request) => {
            use settings::worker::Request::*;
            matches!(request, Workflow | Statuses(..) | Current(..))
        }
        Command::Rates(_, request) => {
            use rates::worker::Request::*;
            matches!(request, Today | List(..))
        }
        Command::Numbering(_, request) => {
            use numbering::Request::*;
            matches!(request, List | Clients { .. })
        }
        Command::BaseCurrency(_, request) => matches!(request, base_currency::Request::Read),
        Command::Files(_, request) => {
            use files::worker::Request::*;
            matches!(
                request,
                Settings | Templates | List(..) | Detail(..) | Entries(..) | Incidents
            )
        }
        Command::Templates(_, request) => {
            use templates::worker::Request::*;
            matches!(
                request,
                List(..) | Get(..) | Defaults(..) | Choose { .. } | Variables(..) | Highlight(..)
            )
        }
        Command::Documents(_, request) => {
            use documents::worker::Request::*;
            matches!(request, Choices(..) | Renditions(..) | Rendition(..))
        }
        Command::Proposals(_, request) => {
            use proposals::worker::Request::*;
            matches!(request, List { .. } | Review(..))
        }
        Command::Dashboard(_, request) => dashboard::worker::is_read(request),
        Command::Search(_, request) => search::worker::is_read(request),
        Command::Calendar(_, request) => calendar::worker::is_read(request),
        Command::Time(_, request) => time::worker::is_read(request),
        Command::Knowledge(_, request) => knowledge::worker::is_read(request),
        Command::Transfer(_, request) => transfer::worker::is_read(request),
        Command::Migration(_, request) => migration::worker::is_read(request),
        Command::Folders(_, request) => {
            use folders::Request::*;
            matches!(request, Settings | Templates | Preview(..))
        }
        Command::Issuer(_, request) => matches!(request, issuer::Request::Get),
        Command::DocumentSettings(_, request) => matches!(request, validator::Request::Status),
        _ => false,
    }
}

/// What a job gives back: the replies for the window, and whether the job
/// stopped at a cancel request before its commit boundary.
#[derive(Default)]
pub struct Done {
    pub events: Vec<Event>,
    pub cancelled: bool,
}

impl Done {
    pub fn events(events: Vec<Event>) -> Self {
        Self {
            events,
            cancelled: false,
        }
    }

    #[cfg(test)]
    pub fn cancelled(events: Vec<Event>) -> Self {
        Self {
            events,
            cancelled: true,
        }
    }
}

/// Runs one business command on a lane thread.
pub trait Runner: Send + Sync {
    fn run(&self, command: Command, job: &JobContext) -> Done;
}

/// Filled by the worker thread once the backend is open.
pub type Slot = Arc<OnceLock<Arc<dyn Runner>>>;

/// The backend shared by the lanes: one object serves the external contract,
/// the owner's settings and the library.
pub struct Shared<T>(pub Arc<T>);

impl<T> Runner for Shared<T>
where
    T: BusinessBackend + OwnerSide + Library + Send + Sync,
{
    fn run(&self, command: Command, job: &JobContext) -> Done {
        let backend = &*self.0;
        let records = Records {
            business: backend,
            settings: backend,
            library: backend,
        };
        Done::events(run_cancellable(records, command, job.cancel()))
    }
}

/// [`run_cancellable`] for a test that never cancels.
#[cfg(test)]
pub fn run_business<R, A, D>(records: Records<'_, R, A, D>, command: Command) -> Vec<Event>
where
    R: BusinessBackend,
    A: OwnerSide,
    D: Library,
{
    run_cancellable(records, command, &CancelToken::default())
}

/// The reply of a business command, and the folder failure of a record it
/// created, when there is one. `cancel` reaches the operations that can stop.
fn run_cancellable<R, A, D>(
    records: Records<'_, R, A, D>,
    command: Command,
    cancel: &CancelToken,
) -> Vec<Event>
where
    R: BusinessBackend,
    A: OwnerSide,
    D: Library,
{
    let Records {
        business,
        settings: owner,
        library,
    } = records;
    let reply = |event| vec![event];
    match command {
        Command::Clients(tag, request) => {
            let creates = matches!(request, clients::worker::Request::Create(_));
            let result = clients::worker::handle(business, request);
            let folders = match &result {
                Ok(clients::worker::Reply::Client(view)) if creates => {
                    ensure(library, created(RecordKind::Client, view.id.0))
                }
                _ => None,
            };
            answer(Event::Clients(tag, result), folders)
        }
        Command::Catalog(tag, request) => reply(Event::Catalog(
            tag,
            catalog::worker::handle(business, request),
        )),
        Command::Prices(tag, request) => reply(Event::Prices(
            tag,
            prices::worker::handle(business, request),
        )),
        Command::Projects(tag, request) => {
            let creates = matches!(request, projects::worker::Request::Create(_));
            let result = projects::worker::handle(business, request);
            let folders = match &result {
                Ok(projects::worker::Reply::Saved(view)) if creates => {
                    ensure(library, created(RecordKind::Project, view.id.0))
                }
                _ => None,
            };
            answer(Event::Projects(tag, result), folders)
        }
        Command::Jobs(tag, request) => {
            use jobs::worker::{Reply, Request, Write};
            let creates = matches!(request, Request::Write(Write::Create(_)));
            let result = jobs::worker::handle(business, request);
            let folders = match &result {
                Ok(Reply::Saved(id)) if creates => ensure(library, created(RecordKind::Job, id.0)),
                _ => None,
            };
            answer(Event::Jobs(tag, result), folders)
        }
        Command::Quotes(tag, request) => reply(Event::Quotes(
            tag,
            quotes::worker::handle(business, request),
        )),
        Command::Invoices(tag, request) => reply(Event::Invoices(
            tag,
            invoices::worker::handle(business, request),
        )),
        Command::CreditNotes(tag, request) => reply(Event::CreditNotes(
            tag,
            credit_notes::worker::handle(business, request),
        )),
        Command::Payments(tag, request) => reply(Event::Payments(
            tag,
            payments::worker::handle(business, request),
        )),
        Command::Refunds(tag, request) => reply(Event::Refunds(
            tag,
            refunds::worker::handle(business, request),
        )),
        Command::Batch(tag, request) => {
            reply(Event::Batch(tag, batch::worker::handle(business, request)))
        }
        Command::Accounts(tag, request) => reply(Event::Accounts(
            tag,
            accounts::worker::handle(business, owner, request),
        )),
        Command::Settings(tag, request) => reply(Event::Settings(
            tag,
            settings::worker::handle(business, owner, request),
        )),
        Command::Rates(tag, request) => {
            reply(Event::Rates(tag, rates::worker::handle(business, request)))
        }
        Command::Numbering(tag, request) => reply(Event::Numbering(
            tag,
            numbering::handle(business, owner, request),
        )),
        Command::BaseCurrency(tag, request) => reply(Event::BaseCurrency(
            tag,
            base_currency::handle(owner, request),
        )),
        Command::Proposals(tag, request) => reply(Event::Proposals(
            tag,
            proposals::worker::handle(business, owner, request),
        )),
        Command::Dashboard(tag, request) => reply(Event::Dashboard(
            tag,
            dashboard::worker::handle(business, owner, request),
        )),
        Command::Search(tag, request) => reply(Event::Search(
            tag,
            search::worker::handle(business, owner, request, cancel),
        )),
        Command::Calendar(tag, request) => reply(Event::Calendar(
            tag,
            calendar::worker::handle(business, request),
        )),
        Command::Time(tag, request) => reply(Event::Time(
            tag,
            time::worker::handle(business, owner, request),
        )),
        Command::Knowledge(tag, request) => reply(Event::Knowledge(
            tag,
            knowledge::worker::handle(business, owner, request),
        )),
        Command::Transfer(tag, request) => reply(Event::Transfer(
            tag,
            transfer::worker::handle(business, library, request),
        )),
        Command::Migration(tag, request) => reply(Event::Migration(
            tag,
            migration::worker::handle(business, owner, request),
        )),
        Command::Files(tag, request) => {
            reply(Event::Files(tag, files::worker::handle(library, request)))
        }
        Command::Templates(tag, request) => reply(Event::Templates(
            tag,
            templates::worker::handle(library, request),
        )),
        Command::Documents(tag, request) => reply(Event::Documents(
            tag,
            documents::worker::handle(business, library, request),
        )),
        Command::Folders(tag, request) => {
            reply(Event::Folders(tag, folders::handle(library, request)))
        }
        Command::Issuer(tag, request) => {
            reply(Event::Issuer(tag, issuer::handle(library, request)))
        }
        Command::DocumentSettings(tag, request) => reply(Event::DocumentSettings(
            tag,
            validator::handle(library, request),
        )),
        // `Family::of` has none of the others: they never come here.
        _ => Vec::new(),
    }
}

fn answer(reply: Event, folders: Option<Event>) -> Vec<Event> {
    std::iter::once(reply).chain(folders).collect()
}

fn created(kind: RecordKind, id: RecordId) -> RecordRef {
    RecordRef {
        kind,
        id,
        code: None,
        number: None,
    }
}

/// OQ-21: the folders of a record just created, when the owner chose so. A
/// failure is reported; the record stays saved.
fn ensure(library: &impl Library, record: RecordRef) -> Option<Event> {
    let made =
        library
            .folder_settings()
            .and_then(|settings| match settings.create_on_record_creation {
                true => library.folders_ensure(record).map(|_| ()),
                false => Ok(()),
            });
    made.err()
        .map(|error| Event::FolderNotCreated(Failure::from(error)))
}

/// How a job ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum End {
    Done,
    Cancelled,
    Panicked,
}

/// What the window knows of one job: the view model of its progress.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JobView {
    pub id: JobId,
    pub family: Family,
    pub tag: RequestTag,
    /// In the order the job announced them.
    pub stages: Vec<OperationStage>,
    /// A cancel was asked for and the job has not answered yet.
    pub cancelling: bool,
    pub end: Option<End>,
}

#[derive(Default)]
pub struct Board {
    running: Vec<JobView>,
    last: Option<JobView>,
}

impl Board {
    pub fn running(&self) -> &[JobView] {
        &self.running
    }

    /// The job that ended last.
    #[cfg(test)]
    pub fn last(&self) -> Option<&JobView> {
        self.last.as_ref()
    }

    fn begin(&mut self, id: JobId, family: Family, tag: RequestTag) {
        self.running.push(JobView {
            id,
            family,
            tag,
            stages: Vec::new(),
            cancelling: false,
            end: None,
        });
    }

    fn job(&mut self, id: JobId) -> Option<&mut JobView> {
        self.running.iter_mut().find(|job| job.id == id)
    }

    fn end(&mut self, id: JobId, end: End) -> Option<JobView> {
        let at = self.running.iter().position(|job| job.id == id)?;
        let mut job = self.running.remove(at);
        job.end = Some(end);
        self.last = Some(job.clone());
        Some(job)
    }
}

/// Why a command was not queued.
pub enum Refused {
    /// The backend is not open: the worker thread has not published it.
    Unavailable,
    /// Not a business command: the window handles it elsewhere.
    Foreign(Box<Command>),
    /// The lane has no room; the view gets this failure as its reply.
    Rejected(Box<Event>),
}

impl fmt::Debug for Refused {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Unavailable => "Unavailable",
            Self::Foreign(_) => "Foreign",
            Self::Rejected(_) => "Rejected",
        })
    }
}

/// The window's side of the executor.
pub struct Dispatch {
    executor: Executor<Done>,
    runner: Slot,
    board: Board,
}

impl Dispatch {
    pub fn new(repaint: Repaint, runner: Slot) -> Self {
        Self {
            executor: Executor::new(repaint),
            runner,
            board: Board::default(),
        }
    }

    pub fn board(&self) -> &Board {
        &self.board
    }

    /// Queues the command as a job. Never waits.
    pub fn submit(&mut self, command: Command) -> Result<JobId, Refused> {
        let Some((family, tag)) = Family::of(&command) else {
            return Err(Refused::Foreign(Box::new(command)));
        };
        let Some(runner) = self.runner.get().cloned() else {
            return Err(Refused::Unavailable);
        };
        let read = is_read(&command);
        let job = move |context: &JobContext| runner.run(command, context);
        let queued = if read {
            self.executor.submit_read(None, job)
        } else {
            self.executor.submit_write(job)
        };
        let id = queued.map_err(|_| {
            Refused::Rejected(Box::new(
                family.failed(tag, Failure::from(BackendError::Busy)),
            ))
        })?;
        self.board.begin(id, family, tag);
        Ok(id)
    }

    /// Asks the job to stop. A job still queued is dropped and answered at
    /// once; one that runs stops at its next check, before its commit boundary.
    pub fn cancel(&mut self, id: JobId) -> CancelOutcome {
        let outcome = self.executor.cancel(id);
        if outcome == CancelOutcome::Requested
            && let Some(job) = self.board.job(id)
        {
            job.cancelling = true;
        }
        outcome
    }

    /// The replies that are ready, in the order the jobs finished. Never blocks.
    pub fn take(&mut self) -> Vec<Event> {
        let mut replies = Vec::new();
        while let Some(event) = self.executor.try_next() {
            match event {
                JobEvent::Progress { job, stage } => {
                    if let Some(view) = self.board.job(job) {
                        view.stages.push(stage);
                    }
                }
                JobEvent::Completed {
                    job,
                    outcome: Outcome::Done(done),
                } => {
                    let end = if done.cancelled {
                        End::Cancelled
                    } else {
                        End::Done
                    };
                    self.board.end(job, end);
                    replies.extend(done.events);
                }
                JobEvent::Completed {
                    job,
                    outcome: Outcome::Panicked,
                } => replies.extend(self.failed(job, End::Panicked, Failure::BackendUnavailable)),
                JobEvent::Cancelled { job } => {
                    let failure = Failure::from(BackendError::Cancelled);
                    replies.extend(self.failed(job, End::Cancelled, failure));
                }
            }
        }
        replies
    }

    fn failed(&mut self, id: JobId, end: End, failure: Failure) -> Option<Event> {
        let job = self.board.end(id, end)?;
        Some(job.family.failed(job.tag, failure))
    }

    /// For the headless window: waits until every job has answered.
    #[cfg(test)]
    pub fn settle(&mut self) -> Vec<Event> {
        let started = std::time::Instant::now();
        let mut replies = Vec::new();
        while !self.board.running().is_empty() {
            assert!(
                started.elapsed() < std::time::Duration::from_secs(10),
                "a job never answered"
            );
            replies.extend(self.take());
            std::thread::yield_now();
        }
        replies
    }
}

/// The headless window's runner: hands the command to the test that plays the
/// backend, and answers nothing itself.
#[cfg(test)]
pub struct Forward(pub std::sync::Mutex<std::sync::mpsc::Sender<Command>>);

#[cfg(test)]
impl Runner for Forward {
    fn run(&self, command: Command, _: &JobContext) -> Done {
        let _ = self
            .0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .send(command);
        Done::default()
    }
}
