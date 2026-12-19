//! The use cases of time tracking over the runner.

use wl_backend_api::{
    ApplyTime, BackendError, Consequence, ConsequenceCode, CorrectTimeEntry, FieldId, ItemPricing,
    JobId, JobView, OperationId, Outcome, Page, PageRequest, PlannedRecord, RateChoice, RecordKind,
    Recovery, RecoveryOutcome, Result, RuleViolation, SessionState, TimeEntryId, TimeEntryQuery,
    TimeEntryView, TimeSessionId, TimerView, UnitId,
};
use wl_domain::timer::{self, TimeUnit};
use wl_domain::{CodeSet, CurrencyTable, PricingMode, RecordId, UnitKind};

use crate::query::{Keyset, decode_cursor, encode_cursor};
use crate::runner::{Audited, PlanBody, UseCase};
use crate::work::{changeable_job, require_unbilled, save_job};
use crate::{
    AccessGate, AuditSubject, BusinessStore, Fingerprinter, ProfileLock, StoredJob,
    StoredJobPricing, WorkTx, pricing,
};

use super::ports::{
    EndKind, NewCorrection, NewEntry, NewSession, StoredEntry, StoredSession, TimeTx,
};
use super::{quantity, rules};

/// Fractional digits of a time added to a quantity. A stored quantity keeps no
/// trailing zeros, so the scale of a line is not recorded; hours and minutes
/// are applied to two digits.
const APPLIED_SCALE: u32 = 2;

type Run<'a, S, L, G, F> = &'a UseCase<S, L, G, F>;

fn entry_view(entry: StoredEntry) -> TimeEntryView {
    TimeEntryView {
        id: entry.id,
        revision: entry.revision,
        job: entry.job,
        seconds: entry.seconds,
        started_on: entry.started_on,
        source: entry.source,
        corrections: entry.corrections,
        applied: entry.applied,
    }
}

fn stored_entry<T: TimeTx + ?Sized>(tx: &mut T, id: TimeEntryId) -> Result<StoredEntry> {
    tx.time_entry(id)?.ok_or(BackendError::NotFound)
}

/// The live session, once the action is known to be allowed in its state.
fn session_in<T: TimeTx + ?Sized>(
    tx: &mut T,
    id: TimeSessionId,
    revision: i64,
    allowed: &[SessionState],
) -> Result<StoredSession> {
    let session = tx
        .active_session()?
        .filter(|session| session.id == id)
        .ok_or(BackendError::TimerNotActive)?;
    rules::require_state(&session, allowed)?;
    if session.revision != revision {
        return Err(BackendError::Conflict);
    }
    Ok(session)
}

fn reloaded<T: TimeTx + ?Sized>(tx: &mut T) -> Result<StoredSession> {
    tx.active_session()?.ok_or(BackendError::Storage)
}

/// `OperationId::TimerGet`
pub fn active_timer<S: BusinessStore>(
    run: Run<'_, S, impl ProfileLock, impl AccessGate, impl Fingerprinter>,
) -> Result<Option<TimerView>>
where
    for<'a> S::Tx<'a>: TimeTx,
{
    run.read(OperationId::TimerGet, |tx, ctx| {
        tx.active_session()?
            .map(|session| rules::view(&session, ctx.now))
            .transpose()
    })
}

/// `OperationId::TimerStart`
pub fn start_timer<S: BusinessStore>(
    run: Run<'_, S, impl ProfileLock, impl AccessGate, impl Fingerprinter>,
    job: JobId,
) -> Result<TimerView>
where
    for<'a> S::Tx<'a>: TimeTx,
{
    run.write(OperationId::TimerStart, &[FieldId::TimerJob], |tx, ctx| {
        let stored = tx.job(job)?.ok_or(BackendError::NotFound)?;
        if stored.cancelled_at.is_some() {
            return Err(BackendError::Rule(RuleViolation::RecordCancelled));
        }
        if tx.active_session()?.is_some() {
            return Err(BackendError::TimerActive);
        }
        let new = NewSession {
            id: TimeSessionId(ctx.ids.next_id()),
            job,
            started_at: ctx.now,
        };
        tx.insert_session(&new)?;
        rules::view(&reloaded(tx)?, ctx.now)
    })
}

/// `OperationId::TimerPause`
pub fn pause_timer<S: BusinessStore>(
    run: Run<'_, S, impl ProfileLock, impl AccessGate, impl Fingerprinter>,
    id: TimeSessionId,
    revision: i64,
) -> Result<TimerView>
where
    for<'a> S::Tx<'a>: TimeTx,
{
    run.write(OperationId::TimerPause, &[], |tx, ctx| {
        let session = session_in(tx, id, revision, &[SessionState::Running])?;
        let intervals = rules::close_open(&session.intervals, ctx.now, EndKind::Pause);
        tx.update_session(id, revision, SessionState::Paused, &intervals)?;
        rules::view(&reloaded(tx)?, ctx.now)
    })
}

/// `OperationId::TimerResume`
pub fn resume_timer<S: BusinessStore>(
    run: Run<'_, S, impl ProfileLock, impl AccessGate, impl Fingerprinter>,
    id: TimeSessionId,
    revision: i64,
) -> Result<TimerView>
where
    for<'a> S::Tx<'a>: TimeTx,
{
    run.write(OperationId::TimerResume, &[], |tx, ctx| {
        let session = session_in(tx, id, revision, &[SessionState::Paused])?;
        let intervals = rules::open_new(&session.intervals, ctx.now);
        tx.update_session(id, revision, SessionState::Running, &intervals)?;
        rules::view(&reloaded(tx)?, ctx.now)
    })
}

/// Closes the session with `intervals` and leaves its entry.
fn finish<T: TimeTx + ?Sized>(
    tx: &mut T,
    ctx: &crate::runner::Ctx<'_>,
    session: &StoredSession,
    intervals: &[super::ports::Interval],
) -> Result<TimeEntryView> {
    let entry = NewEntry {
        id: TimeEntryId(ctx.ids.next_id()),
        job: session.job,
        seconds: rules::elapsed(intervals, ctx.now)?.seconds,
        started_on: ctx.today,
        source: wl_backend_api::EntrySource::Timer,
        created_at: ctx.now,
    };
    tx.finish_session(session.id, session.revision, intervals, &entry)?;
    stored_entry(tx, entry.id).map(entry_view)
}

/// `OperationId::TimerStop`
pub fn stop_timer<S: BusinessStore>(
    run: Run<'_, S, impl ProfileLock, impl AccessGate, impl Fingerprinter>,
    id: TimeSessionId,
    revision: i64,
) -> Result<TimeEntryView>
where
    for<'a> S::Tx<'a>: TimeTx,
{
    run.write(OperationId::TimerStop, &[], |tx, ctx| {
        let allowed = [SessionState::Running, SessionState::Paused];
        let session = session_in(tx, id, revision, &allowed)?;
        let intervals = rules::close_open(&session.intervals, ctx.now, EndKind::Stop);
        finish(tx, ctx, &session, &intervals)
    })
}

/// Puts a session found running at startup into `recovery`: the application
/// was closed with the timer running, and the owner chooses what counts
/// ([`recover_timer`]). A session that is not running is left as it is.
pub fn enter_recovery<S: BusinessStore>(
    run: Run<'_, S, impl ProfileLock, impl AccessGate, impl Fingerprinter>,
) -> Result<Option<TimerView>>
where
    for<'a> S::Tx<'a>: TimeTx,
{
    let Some(found) = active_timer(run)? else {
        return Ok(None);
    };
    if found.state != SessionState::Running {
        return Ok(Some(found));
    }
    run.write(OperationId::TimerRecover, &[], |tx, ctx| {
        let session = session_in(tx, found.session, found.revision, &[SessionState::Running])?;
        tx.update_session(
            session.id,
            session.revision,
            SessionState::RecoveryRequired,
            &session.intervals,
        )?;
        rules::view(&reloaded(tx)?, ctx.now)
    })
    .map(Some)
}

/// `OperationId::TimerRecover`. The time up to a chosen stop counts, never
/// time after now; a stop before the interval began counts nothing.
pub fn recover_timer<S: BusinessStore>(
    run: Run<'_, S, impl ProfileLock, impl AccessGate, impl Fingerprinter>,
    id: TimeSessionId,
    choice: Recovery,
    revision: i64,
) -> Result<RecoveryOutcome>
where
    for<'a> S::Tx<'a>: TimeTx,
{
    run.write(OperationId::TimerRecover, &[], |tx, ctx| {
        let session = session_in(tx, id, revision, &[SessionState::RecoveryRequired])?;
        match choice {
            Recovery::KeepRunning => {
                tx.update_session(id, revision, SessionState::Running, &session.intervals)?;
                rules::view(&reloaded(tx)?, ctx.now).map(RecoveryOutcome::Running)
            }
            Recovery::StopAt(at) => {
                if at.unix_millis() > ctx.now.unix_millis() {
                    return Err(BackendError::InvalidValue);
                }
                let stop = rules::bounded_stop(&session.intervals, at, ctx.now);
                let intervals = rules::close_open(&session.intervals, stop, EndKind::Recovered);
                finish(tx, ctx, &session, &intervals).map(RecoveryOutcome::Stopped)
            }
        }
    })
}

/// `OperationId::TimeEntryList`
pub fn list_time_entries<S: BusinessStore>(
    run: Run<'_, S, impl ProfileLock, impl AccessGate, impl Fingerprinter>,
    query: &TimeEntryQuery,
    page: &PageRequest,
) -> Result<Page<TimeEntryView>>
where
    for<'a> S::Tx<'a>: TimeTx,
{
    let op = OperationId::TimeEntryList;
    let limit = page.limit()?;
    let after = page
        .cursor
        .as_ref()
        .map(|cursor| decode_cursor(op, cursor))
        .transpose()?;
    run.read(op, |tx, _| {
        // One row more than the page tells whether another page follows.
        let mut rows = tx.list_time_entries(query, after.as_ref(), limit + 1)?;
        let more = rows.len() > usize::from(limit);
        rows.truncate(usize::from(limit));
        let next = match (more, rows.last()) {
            (true, Some(last)) => Some(encode_cursor(
                op,
                &Keyset {
                    key: last.created_at.to_rfc3339(),
                    id: last.id.0,
                },
            )?),
            _ => None,
        };
        Ok(Page {
            rows: rows.into_iter().map(entry_view).collect(),
            next,
            total: None,
        })
    })
}

/// `OperationId::TimeEntryCorrect`: the entry and its revision are found
/// first, then the confirmation is asked for, then the values are checked.
pub fn correct_time_entry<S: BusinessStore>(
    run: Run<'_, S, impl ProfileLock, impl AccessGate, impl Fingerprinter>,
    request: &CorrectTimeEntry,
) -> Result<Outcome<TimeEntryView>>
where
    for<'a> S::Tx<'a>: TimeTx,
{
    let current = |tx: &mut S::Tx<'_>| {
        let entry = stored_entry(tx, request.entry)?;
        if entry.revision == request.expected_revision {
            Ok(entry)
        } else {
            Err(BackendError::Conflict)
        }
    };
    run.sensitive(
        OperationId::TimeEntryCorrect,
        &[FieldId::TimeSeconds, FieldId::TimeReason],
        request.execution.clone(),
        &(
            request.entry,
            request.seconds,
            request.reason.trim(),
            request.expected_revision,
        ),
        |tx, _| {
            let entry = current(tx)?;
            request.validate()?;
            Ok(PlanBody {
                affected: vec![PlannedRecord {
                    kind: RecordKind::TimeEntry,
                    id: entry.id.0,
                    code: None,
                    revision: entry.revision,
                }],
                consequences: vec![Consequence {
                    code: ConsequenceCode::ValueChanged,
                    count: 1,
                }],
                financial: None,
                provisional: Vec::new(),
            })
        },
        |tx, ctx| {
            let entry = current(tx)?;
            request.validate()?;
            let correction = NewCorrection {
                id: ctx.ids.next_id(),
                seconds: request.seconds,
                reason: request.reason.trim().to_owned(),
                at: ctx.now,
            };
            tx.correct_entry(entry.id, entry.revision, &correction)?;
            stored_entry(tx, entry.id).map(entry_view)
        },
    )
}

/// What applying time to a job changed.
struct AppliedTime {
    job: JobView,
    entry: TimeEntryId,
}

/// The job as it is to take the time of an entry, and the new quantity.
struct Application {
    entry: StoredEntry,
    job: StoredJob,
    unit: UnitId,
    quantity: String,
}

fn time_unit(kind: &str) -> Result<TimeUnit> {
    let kind = UnitKind::parse_code(kind).ok_or(BackendError::UnitNotTime)?;
    timer::time_unit(kind).map_err(|_| BackendError::UnitNotTime)
}

/// Finds the records and checks the rules that decide whether the entry can
/// be added to the quantity of the line, in that order.
fn prepared<T>(tx: &mut T, request: &ApplyTime) -> Result<Application>
where
    T: TimeTx + WorkTx + crate::BusinessTx + crate::InvoiceTx + crate::LegacyFinanceTx,
{
    let entry = stored_entry(tx, request.entry)?;
    let job = changeable_job(tx, request.job_line, request.expected_job_revision)?;
    if entry.job != job.id {
        return Err(BackendError::InvalidValue);
    }
    if entry.applied {
        return Err(BackendError::Rule(RuleViolation::InvalidTransition));
    }
    require_unbilled(tx, job.id)?;
    let StoredJobPricing::Snapshot(snapshot) = &job.pricing else {
        return Err(BackendError::UnitNotTime);
    };
    let unit = snapshot.unit.as_ref().ok_or(BackendError::UnitNotTime)?;
    let time_unit = time_unit(&unit.kind)?;
    if snapshot.conversion.is_some() {
        return Err(BackendError::InvalidValue);
    }
    let added = timer::convert_fixed(entry.seconds, time_unit, APPLIED_SCALE)
        .map_err(|_| BackendError::ArithmeticOverflow)?;
    let quantity = quantity::add(&snapshot.quantity, &added)?;
    Ok(Application {
        entry,
        unit: unit.id,
        quantity,
        job,
    })
}

/// `OperationId::TimeEntryApply`: adds the entry to the quantity of the job
/// line through the pricing of the job, against the expected revision of the
/// job, and marks the entry applied, in one transaction.
pub fn apply_time<S: BusinessStore>(
    run: Run<'_, S, impl ProfileLock, impl AccessGate, impl Fingerprinter>,
    request: &ApplyTime,
) -> Result<Outcome<JobView>>
where
    for<'a> S::Tx<'a>: TimeTx,
{
    let outcome = run.sensitive(
        OperationId::TimeEntryApply,
        &[],
        request.execution.clone(),
        &(
            request.entry,
            request.job_line,
            request.expected_job_revision,
        ),
        |tx, _| {
            let found = prepared(tx, request)?;
            Ok(PlanBody {
                affected: vec![
                    PlannedRecord {
                        kind: RecordKind::Job,
                        id: found.job.id.0,
                        code: Some(found.job.code.as_str().to_owned()),
                        revision: request.expected_job_revision,
                    },
                    PlannedRecord {
                        kind: RecordKind::TimeEntry,
                        id: found.entry.id.0,
                        code: None,
                        revision: found.entry.revision,
                    },
                ],
                consequences: vec![Consequence {
                    code: ConsequenceCode::ValueChanged,
                    count: 1,
                }],
                financial: None,
                provisional: Vec::new(),
            })
        },
        |tx, ctx| {
            let found = prepared(tx, request)?;
            let mut job = found.job;
            let StoredJobPricing::Snapshot(current) = &job.pricing else {
                return Err(BackendError::UnitNotTime);
            };
            // A price taken from the catalogue is looked up again; one the
            // owner entered by hand is kept.
            let rate = match (current.price_source.as_str(), &current.rate) {
                ("manual", Some(rate)) => RateChoice::Manual(rate.clone()),
                _ => RateChoice::Resolve,
            };
            let item = ItemPricing {
                mode: PricingMode::PerUnit,
                unit: Some(found.unit),
                quantity: Some(found.quantity),
                conversion: None,
                rate,
            };
            let currency = CurrencyTable::builtin()
                .get(&job.currency)
                .map_err(|_| BackendError::NeedsReview)?;
            let snapshot = pricing::snapshot(tx, job.client, currency.code(), job.service, &item)?;
            job.pricing = StoredJobPricing::Snapshot(Box::new(snapshot));
            let job = save_job(tx, job)?;
            tx.mark_entry_applied(
                found.entry.id,
                found.entry.revision,
                ctx.now,
                request.expected_job_revision,
            )?;
            Ok(AppliedTime {
                job,
                entry: found.entry.id,
            })
        },
    )?;
    Ok(match outcome {
        Outcome::Planned(plan) => Outcome::Planned(plan),
        Outcome::Applied(done) => Outcome::Applied(done.job),
    })
}

fn subject(kind: RecordKind, id: RecordId) -> AuditSubject {
    AuditSubject {
        kind: kind.code(),
        id,
    }
}

impl Audited for TimerView {
    fn subject(&self) -> AuditSubject {
        subject(RecordKind::TimeSession, self.session.0)
    }

    fn result_ids(&self) -> Vec<RecordId> {
        vec![self.session.0]
    }
}

impl Audited for TimeEntryView {
    fn subject(&self) -> AuditSubject {
        subject(RecordKind::TimeEntry, self.id.0)
    }

    fn result_ids(&self) -> Vec<RecordId> {
        vec![self.id.0]
    }
}

impl Audited for RecoveryOutcome {
    fn subject(&self) -> AuditSubject {
        match self {
            Self::Running(timer) => timer.subject(),
            Self::Stopped(entry) => entry.subject(),
        }
    }

    fn result_ids(&self) -> Vec<RecordId> {
        match self {
            Self::Running(timer) => timer.result_ids(),
            Self::Stopped(entry) => entry.result_ids(),
        }
    }
}

impl Audited for AppliedTime {
    fn subject(&self) -> AuditSubject {
        subject(RecordKind::Job, self.job.id.0)
    }

    fn result_ids(&self) -> Vec<RecordId> {
        vec![self.job.id.0, self.entry.0]
    }

    fn also_affected(&self) -> Vec<AuditSubject> {
        vec![subject(RecordKind::TimeEntry, self.entry.0)]
    }
}
