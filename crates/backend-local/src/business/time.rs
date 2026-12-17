//! Time tracking over the local profile (FR-65..FR-68).
//!
//! Each operation runs the use case of `wl_application::time_tracking` on the
//! runner composed for its registry row, so the access check, the audit row and
//! the revision check are the runner's. Recovering a timer and applying time to
//! a job are the graphical interface's alone: only `GuiBackend` reaches them.
//! [`recover_interrupted_timer`] runs once when the graphical interface opens
//! the profile, so a timer left running by a process that was killed waits for
//! the owner's choice.

use wl_application::time_tracking;
use wl_backend_api::{
    ApplyTime, CorrectTimeEntry, JobId, JobView, OperationId, Outcome, Page, PageRequest, Recovery,
    RecoveryOutcome, Result, TimeEntryQuery, TimeEntryView, TimeSessionId, TimerView,
};

use super::runner;
use crate::LocalBackend;

pub(super) fn active_timer(backend: &LocalBackend) -> Result<Option<TimerView>> {
    time_tracking::active_timer(&runner(backend, OperationId::TimerGet)?)
}

pub(super) fn start_timer(backend: &LocalBackend, job: JobId) -> Result<TimerView> {
    time_tracking::start_timer(&runner(backend, OperationId::TimerStart)?, job)
}

pub(super) fn pause_timer(
    backend: &LocalBackend,
    id: TimeSessionId,
    rev: i64,
) -> Result<TimerView> {
    time_tracking::pause_timer(&runner(backend, OperationId::TimerPause)?, id, rev)
}

pub(super) fn resume_timer(
    backend: &LocalBackend,
    id: TimeSessionId,
    rev: i64,
) -> Result<TimerView> {
    time_tracking::resume_timer(&runner(backend, OperationId::TimerResume)?, id, rev)
}

pub(super) fn stop_timer(
    backend: &LocalBackend,
    id: TimeSessionId,
    rev: i64,
) -> Result<TimeEntryView> {
    time_tracking::stop_timer(&runner(backend, OperationId::TimerStop)?, id, rev)
}

pub(super) fn list_time_entries(
    backend: &LocalBackend,
    q: &TimeEntryQuery,
    p: &PageRequest,
) -> Result<Page<TimeEntryView>> {
    time_tracking::list_time_entries(&runner(backend, OperationId::TimeEntryList)?, q, p)
}

pub(super) fn correct_time_entry(
    backend: &LocalBackend,
    request: &CorrectTimeEntry,
) -> Result<Outcome<TimeEntryView>> {
    time_tracking::correct_time_entry(&runner(backend, OperationId::TimeEntryCorrect)?, request)
}

pub(super) fn recover_timer(
    backend: &LocalBackend,
    id: TimeSessionId,
    choice: Recovery,
    rev: i64,
) -> Result<RecoveryOutcome> {
    time_tracking::recover_timer(
        &runner(backend, OperationId::TimerRecover)?,
        id,
        choice,
        rev,
    )
}

pub(super) fn apply_time(backend: &LocalBackend, request: &ApplyTime) -> Result<Outcome<JobView>> {
    time_tracking::apply_time(&runner(backend, OperationId::TimeEntryApply)?, request)
}

/// Puts a timer found running into recovery. Best effort, like the rest of the
/// start-up clean-up: a profile without a dataset, or a store that cannot be
/// read, never stops the graphical interface from opening, and the next start
/// tries again.
pub(crate) fn recover_interrupted_timer(backend: &LocalBackend) {
    let Ok(run) = runner(backend, OperationId::TimerRecover) else {
        return;
    };
    let _ = time_tracking::enter_recovery(&run);
}

#[cfg(test)]
mod tests;
