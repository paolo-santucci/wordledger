//! The time requests, run on the worker thread. `TimeAdmin` (recovery and
//! apply) is the owner's side of the records. Every answer names the jobs it
//! mentions, so the views never read a second record.

use wl_backend_api::{
    ApplyTime, BackendError, CorrectTimeEntry, Cursor, Execution, JobId, JobQuery, JobView,
    Outcome, PageRequest, PlanToken, Recovery, TimeAdmin, TimeBackend, TimeEntryId, TimeEntryQuery,
    TimeEntryView, TimeSessionId, TimerView, UnitKind, UserConfirmed, WorkBackend, WorkStatus,
};

use crate::messages::Failure;

/// The session that is not stopped, with the name of its job.
#[derive(Debug, Clone)]
pub struct Active {
    pub timer: TimerView,
    pub job: String,
}

/// A recorded entry with the name of its job.
#[derive(Debug, Clone)]
pub struct Listed {
    pub entry: TimeEntryView,
    pub job: String,
}

/// An open job a timer can start on.
#[derive(Debug, Clone)]
pub struct JobChoice {
    pub id: JobId,
    pub label: String,
}

#[derive(Debug)]
pub struct Overview {
    pub timer: Option<Active>,
    pub jobs: Vec<JobChoice>,
    pub entries: Vec<Listed>,
    pub next: Option<Cursor>,
}

/// What the owner is asked to confirm when time is applied to a job line.
#[derive(Debug, Clone)]
pub struct Preview {
    pub entry: TimeEntryView,
    pub job: String,
    /// The job revision the confirmation is bound to.
    pub job_revision: i64,
    /// The quantity of the line now.
    pub current: String,
    /// The hours the entry adds, to two decimals, for an hours line.
    pub added: Option<String>,
    pub token: PlanToken,
}

/// The line after the time was added.
#[derive(Debug, Clone)]
pub struct Applied {
    pub job: String,
    pub quantity: String,
}

#[derive(Debug, Clone)]
pub struct Correction {
    pub entry: TimeEntryId,
    pub revision: i64,
    pub seconds: u64,
    pub reason: String,
}

/// Sent only after the owner confirmed the dry run (C51).
#[derive(Debug, Clone)]
pub struct Application {
    pub entry: TimeEntryId,
    pub job: JobId,
    pub expected_job_revision: i64,
    pub token: PlanToken,
}

/// What the views ask for.
#[derive(Debug)]
pub enum Request {
    Overview,
    /// The next page of entries.
    Entries(Cursor),
    Start(JobId),
    Pause(TimeSessionId, i64),
    Resume(TimeSessionId, i64),
    Stop(TimeSessionId, i64),
    Recover(TimeSessionId, i64, Recovery),
    Correct(Box<Correction>),
    /// The dry run of applying an entry to its job line.
    Preview(Box<TimeEntryView>),
    Apply(Box<Application>),
}

/// What the backend answered.
#[derive(Debug)]
pub enum Reply {
    Overview(Box<Overview>),
    Entries(Vec<Listed>, Option<Cursor>),
    Preview(Box<Preview>),
    Applied(Box<Applied>),
    /// A change was made; the views read the timer again.
    Done,
}

/// Whether the request only reads, which sends it to the read lane. A new
/// request that is not named here takes the write lane.
pub fn is_read(request: &Request) -> bool {
    matches!(request, Request::Overview | Request::Entries(_))
}

pub fn handle(
    backend: &(impl TimeBackend + WorkBackend),
    owner: &impl TimeAdmin,
    request: Request,
) -> Result<Reply, Failure> {
    Ok(match request {
        Request::Overview => Reply::Overview(Box::new(overview(backend)?)),
        Request::Entries(cursor) => {
            let (rows, next) = entries(backend, Some(cursor))?;
            Reply::Entries(rows, next)
        }
        Request::Start(job) => done(backend.start_timer(job))?,
        Request::Pause(id, revision) => done(backend.pause_timer(id, revision))?,
        Request::Resume(id, revision) => done(backend.resume_timer(id, revision))?,
        Request::Stop(id, revision) => done(backend.stop_timer(id, revision))?,
        Request::Recover(id, revision, choice) => done(owner.recover_timer(id, choice, revision))?,
        Request::Correct(correction) => correct(backend, *correction)?,
        Request::Preview(entry) => Reply::Preview(Box::new(preview(backend, owner, *entry)?)),
        Request::Apply(application) => Reply::Applied(Box::new(apply(owner, *application)?)),
    })
}

fn done<T>(result: wl_backend_api::Result<T>) -> wl_backend_api::Result<Reply> {
    result.map(|_| Reply::Done)
}

/// Each job is read once per answer.
struct Names<'a, B> {
    backend: &'a B,
    known: Vec<(JobId, String)>,
}

impl<'a, B: WorkBackend> Names<'a, B> {
    fn new(backend: &'a B) -> Self {
        Self {
            backend,
            known: Vec::new(),
        }
    }

    fn of(&mut self, id: JobId) -> wl_backend_api::Result<String> {
        if let Some((_, name)) = self.known.iter().find(|(known, _)| *known == id) {
            return Ok(name.clone());
        }
        let job = self.backend.job(id)?;
        let name = label(&job.code, &job.name);
        self.known.push((id, name.clone()));
        Ok(name)
    }
}

fn label(code: &str, name: &str) -> String {
    format!("{code} · {name}")
}

fn overview(backend: &(impl TimeBackend + WorkBackend)) -> wl_backend_api::Result<Overview> {
    let mut names = Names::new(backend);
    let timer = match backend.active_timer()? {
        Some(timer) => Some(Active {
            job: names.of(timer.job)?,
            timer,
        }),
        None => None,
    };
    let open = JobQuery {
        status: Some(WorkStatus::Open),
        ..JobQuery::default()
    };
    let page = backend.list_jobs(&open, &PageRequest::default())?;
    let jobs = page
        .rows
        .into_iter()
        .map(|row| JobChoice {
            id: row.id,
            label: label(&row.code, &row.name),
        })
        .collect();
    let (entries, next) = listed(backend, &mut names, None)?;
    Ok(Overview {
        timer,
        jobs,
        entries,
        next,
    })
}

fn entries(
    backend: &(impl TimeBackend + WorkBackend),
    cursor: Option<Cursor>,
) -> wl_backend_api::Result<(Vec<Listed>, Option<Cursor>)> {
    listed(backend, &mut Names::new(backend), cursor)
}

fn listed<B: TimeBackend + WorkBackend>(
    backend: &B,
    names: &mut Names<'_, B>,
    cursor: Option<Cursor>,
) -> wl_backend_api::Result<(Vec<Listed>, Option<Cursor>)> {
    let page = PageRequest {
        limit: None,
        cursor,
    };
    let page = backend.list_time_entries(&TimeEntryQuery::default(), &page)?;
    let mut rows = Vec::with_capacity(page.rows.len());
    for entry in page.rows {
        rows.push(Listed {
            job: names.of(entry.job)?,
            entry,
        });
    }
    Ok((rows, page.next))
}

fn correct(backend: &impl TimeBackend, correction: Correction) -> wl_backend_api::Result<Reply> {
    let request = CorrectTimeEntry {
        entry: correction.entry,
        seconds: correction.seconds,
        reason: correction.reason,
        expected_revision: correction.revision,
        execution: Execution::Owner(UserConfirmed::by_owner()),
    };
    match backend.correct_time_entry(&request)? {
        Outcome::Applied(_) => Ok(Reply::Done),
        // A plan in place of the change wrote nothing.
        Outcome::Planned(_) => Err(BackendError::ConfirmationRequired),
    }
}

fn preview(
    backend: &impl WorkBackend,
    owner: &impl TimeAdmin,
    entry: TimeEntryView,
) -> wl_backend_api::Result<Preview> {
    let job = backend.job(entry.job)?;
    let request = ApplyTime {
        entry: entry.id,
        job_line: entry.job,
        expected_job_revision: job.revision,
        execution: Execution::DryRun,
    };
    let Outcome::Planned(plan) = owner.apply_time(&request)? else {
        // A dry run that changed the job broke its contract.
        return Err(BackendError::InvalidValue);
    };
    Ok(Preview {
        added: added_hours(&job, entry.seconds),
        job: label(&job.code, &job.name),
        job_revision: job.revision,
        current: job.pricing.quantity,
        token: plan.token,
        entry,
    })
}

fn apply(owner: &impl TimeAdmin, application: Application) -> wl_backend_api::Result<Applied> {
    let request = ApplyTime {
        entry: application.entry,
        job_line: application.job,
        expected_job_revision: application.expected_job_revision,
        execution: Execution::Confirm(application.token),
    };
    match owner.apply_time(&request)? {
        Outcome::Applied(job) => Ok(Applied {
            job: label(&job.code, &job.name),
            quantity: job.pricing.quantity,
        }),
        Outcome::Planned(_) => Err(BackendError::ConfirmationRequired),
    }
}

const SECONDS_PER_HOUR: u128 = 3_600;

/// Hours to two decimals, rounded half up, as the backend rounds the quantity
/// of a line; only an hours line takes time.
// The plan names the records and the consequence, not the quantity (spec 5.1.4
// shows a typed plan the contract does not carry), so the preview states it.
fn added_hours(job: &JobView, seconds: u64) -> Option<String> {
    let unit = job.pricing.unit.as_ref()?;
    if unit.kind.value != Some(UnitKind::Hours) {
        return None;
    }
    Some(hours_text(seconds))
}

pub(super) fn hours_text(seconds: u64) -> String {
    let hundredths = (u128::from(seconds) * 200 + SECONDS_PER_HOUR) / (2 * SECONDS_PER_HOUR);
    format!("{}.{:02}", hundredths / 100, hundredths % 100)
}
