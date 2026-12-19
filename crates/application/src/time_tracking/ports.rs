//! The port of time tracking: sessions, intervals and entries as one
//! transaction sees them. The services run it inside the use-case runner, so
//! every write commits with its audit row and the revision checks of the
//! runner; a stale `expected_revision` is `REVISION_CONFLICT`.

use wl_backend_api::{
    CivilDate, EntrySource, JobId, Result, SessionState, TimeEntryId, TimeEntryQuery, TimeSessionId,
};
use wl_domain::{RecordId, UtcTimestamp};

use crate::query::Keyset;

/// Why a stretch of a session ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EndKind {
    Pause,
    Stop,
    /// The owner chose where an interrupted timer stopped.
    Recovered,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct IntervalEnd {
    pub at: UtcTimestamp,
    pub kind: EndKind,
}

/// A stretch of a session that ran. `end` is `None` while it runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Interval {
    pub started_at: UtcTimestamp,
    pub end: Option<IntervalEnd>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredSession {
    pub id: TimeSessionId,
    pub revision: i64,
    pub job: JobId,
    pub state: SessionState,
    /// In the order they ran.
    pub intervals: Vec<Interval>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NewSession {
    pub id: TimeSessionId,
    pub job: JobId,
    pub started_at: UtcTimestamp,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NewEntry {
    pub id: TimeEntryId,
    pub job: JobId,
    /// Whole seconds; never a fraction.
    pub seconds: u64,
    pub started_on: CivilDate,
    pub source: EntrySource,
    pub created_at: UtcTimestamp,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StoredEntry {
    pub id: TimeEntryId,
    pub revision: i64,
    pub job: JobId,
    pub seconds: u64,
    pub started_on: CivilDate,
    pub source: EntrySource,
    pub corrections: u32,
    pub applied: bool,
    pub created_at: UtcTimestamp,
}

/// A correction. The store keeps the replaced value beside the new one and
/// never rewrites it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewCorrection {
    pub id: RecordId,
    pub seconds: u64,
    pub reason: String,
    pub at: UtcTimestamp,
}

/// Timer sessions and the entries they leave, inside one transaction.
pub trait TimeTx {
    /// The one session that is not stopped.
    fn active_session(&mut self) -> Result<Option<StoredSession>>;
    /// `TIMER_ACTIVE` while another session is not stopped. The session starts
    /// running, with one open interval beginning at `started_at`.
    fn insert_session(&mut self, new: &NewSession) -> Result<()>;
    /// Replaces the state and the intervals of a session that is not stopped
    /// and adds 1 to its revision. Intervals already closed stay as they are.
    fn update_session(
        &mut self,
        id: TimeSessionId,
        expected_revision: i64,
        state: SessionState,
        intervals: &[Interval],
    ) -> Result<()>;
    /// Closes the intervals, stops the session and stores its entry.
    fn finish_session(
        &mut self,
        id: TimeSessionId,
        expected_revision: i64,
        intervals: &[Interval],
        entry: &NewEntry,
    ) -> Result<()>;
    fn time_entry(&mut self, id: TimeEntryId) -> Result<Option<StoredEntry>>;
    /// Oldest first, by creation then id; at most `limit` rows.
    fn list_time_entries(
        &mut self,
        query: &TimeEntryQuery,
        after: Option<&Keyset>,
        limit: u16,
    ) -> Result<Vec<StoredEntry>>;
    /// Inserts the correction row and replaces the seconds of the entry.
    fn correct_entry(
        &mut self,
        id: TimeEntryId,
        expected_revision: i64,
        correction: &NewCorrection,
    ) -> Result<()>;
    /// Marks the entry as added to `job_revision` of its job. An entry is
    /// applied once: a second call is `REVISION_CONFLICT`.
    fn mark_entry_applied(
        &mut self,
        id: TimeEntryId,
        expected_revision: i64,
        at: UtcTimestamp,
        job_revision: i64,
    ) -> Result<()>;
}
