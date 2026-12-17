//! Time tracking: one timer at a time, and the entries it leaves (FR-65..FR-68).
//!
//! Recovering a timer after a crash and applying time to a job are the
//! graphical interface's alone ([`TimeAdmin`]); the command line and MCP start,
//! pause, resume and stop the timer, and list entries.

use serde::{Deserialize, Serialize};
use wl_domain::{CivilDate, RecordId, UtcTimestamp};

use crate::{
    BackendError, Execution, FieldError, FieldId, FieldReason, JobId, JobView, Outcome, Page,
    PageRequest, Result,
};

/// Longest reason of a correction, in characters.
pub const MAX_CORRECTION_REASON_CHARS: usize = 500;

macro_rules! time_ids {
    ($($name:ident),+ $(,)?) => {
        $(
            #[derive(
                Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize,
            )]
            pub struct $name(pub RecordId);
        )+
    };
}

time_ids!(TimeSessionId, TimeEntryId);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SessionState {
    Running,
    Paused,
    /// The app closed with the timer running: the owner chooses what counts.
    RecoveryRequired,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EntrySource {
    Timer,
    Manual,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct TimerView {
    pub session: TimeSessionId,
    pub revision: i64,
    pub job: JobId,
    pub state: SessionState,
    pub elapsed_seconds: u64,
    /// When the current interval began; `None` unless the timer runs.
    pub running_since: Option<UtcTimestamp>,
    /// The clock moved back during an interval, which then counts for 0 s.
    pub clock_went_back: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct TimeEntryView {
    pub id: TimeEntryId,
    pub revision: i64,
    pub job: JobId,
    pub seconds: u64,
    pub started_on: CivilDate,
    pub source: EntrySource,
    pub corrections: u32,
    /// The entry was added to its job's quantity.
    pub applied: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TimeEntryQuery {
    #[serde(default)]
    pub job: Option<JobId>,
    #[serde(default)]
    pub applied: Option<bool>,
}

/// Replace the seconds of an entry, with the reason. The old value stays in
/// the entry's history.
#[derive(Debug, Clone)]
pub struct CorrectTimeEntry {
    pub entry: TimeEntryId,
    pub seconds: u64,
    /// 1..=500 characters once trimmed.
    pub reason: String,
    pub expected_revision: i64,
    pub execution: Execution,
}

impl CorrectTimeEntry {
    pub fn validate(&self) -> Result<()> {
        let refuse = |reason| {
            Err(BackendError::Validation(FieldError {
                field: FieldId::TimeReason,
                reason,
            }))
        };
        match self.reason.trim().chars().count() {
            0 => return refuse(FieldReason::Required),
            count if count > MAX_CORRECTION_REASON_CHARS => return refuse(FieldReason::TooLong),
            _ => {}
        }
        // A stored duration is a signed 64-bit count of seconds.
        if i64::try_from(self.seconds).is_err() {
            return Err(BackendError::Validation(FieldError {
                field: FieldId::TimeSeconds,
                reason: FieldReason::OutOfRange,
            }));
        }
        Ok(())
    }
}

/// `OperationId::TimerGet`, `TimerStart`, `TimerPause`, `TimerResume`,
/// `TimerStop`, `TimeEntryList` and `TimeEntryCorrect`. `rev` is the revision
/// the caller last read.
pub trait TimeBackend {
    /// `OperationId::TimerGet`: the one session that is not stopped.
    fn active_timer(&self) -> Result<Option<TimerView>>;
    /// `OperationId::TimerStart`. `TIMER_ACTIVE` while another session lives.
    fn start_timer(&self, job: JobId) -> Result<TimerView>;
    /// `OperationId::TimerPause`. `TIMER_NOT_ACTIVE` unless it runs.
    fn pause_timer(&self, id: TimeSessionId, rev: i64) -> Result<TimerView>;
    /// `OperationId::TimerResume`. `TIMER_NOT_ACTIVE` unless it is paused.
    fn resume_timer(&self, id: TimeSessionId, rev: i64) -> Result<TimerView>;
    /// `OperationId::TimerStop`. `TIMER_RECOVERY_REQUIRED` while the owner
    /// has not chosen.
    fn stop_timer(&self, id: TimeSessionId, rev: i64) -> Result<TimeEntryView>;
    /// `OperationId::TimeEntryList`
    fn list_time_entries(&self, q: &TimeEntryQuery, p: &PageRequest)
    -> Result<Page<TimeEntryView>>;
    /// `OperationId::TimeEntryCorrect`
    fn correct_time_entry(&self, req: &CorrectTimeEntry) -> Result<Outcome<TimeEntryView>>;
}

/// What the owner chose for a timer that was running when the app closed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Recovery {
    KeepRunning,
    /// Count the time up to this moment and stop.
    StopAt(UtcTimestamp),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum RecoveryOutcome {
    Running(TimerView),
    Stopped(TimeEntryView),
}

/// Add an entry to the quantity of a job. A job prices one line, so the line
/// is named by its job.
#[derive(Debug, Clone)]
pub struct ApplyTime {
    pub entry: TimeEntryId,
    pub job_line: JobId,
    pub expected_job_revision: i64,
    /// `DryRun` returns the plan; `Confirm` applies it.
    pub execution: Execution,
}

/// Time tracking only the graphical interface does.
pub trait TimeAdmin {
    /// `OperationId::TimerRecover`
    fn recover_timer(
        &self,
        id: TimeSessionId,
        choice: Recovery,
        rev: i64,
    ) -> Result<RecoveryOutcome>;
    /// `OperationId::TimeEntryApply`. `UNIT_NOT_TIME` unless the job's unit
    /// is hours or minutes; an entry is applied once.
    fn apply_time(&self, req: &ApplyTime) -> Result<Outcome<JobView>>;
}
