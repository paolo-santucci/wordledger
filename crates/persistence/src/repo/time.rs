//! The time repository of schema 7: `time_session`, `time_interval`,
//! `time_entry` and the insert-only `time_entry_correction`, behind the
//! application's `TimeTx` port.
//!
//! Conventions that callers rely on:
//! - a new session and a new entry are stored at revision 1 and every write
//!   adds 1;
//! - one session is live (`running`, `paused` or `recovery`) in the dataset:
//!   the `one_active` partial unique index is the last word, and a second start
//!   is `TIMER_ACTIVE`;
//! - an interval that is closed is never rewritten, and nothing here deletes
//!   one, so a kill between two writes loses no completed interval;
//! - durations are whole seconds in an integer column; no floating point.

use rusqlite::{Row, params};
use wl_application::query::Keyset;
use wl_application::time_tracking::{
    EndKind, Interval, IntervalEnd, NewCorrection, NewEntry, NewSession, StoredEntry,
    StoredSession, TimeTx,
};
use wl_backend_api::{
    BackendError, CivilDate, EntrySource, JobId, Result, SessionState, TimeEntryId, TimeEntryQuery,
    TimeSessionId,
};
use wl_domain::UtcTimestamp;

use super::row::{column, id, optional_time, stored, time};
use crate::SqliteBusinessTx;

const LIVE: &str = "('running', 'paused', 'recovery')";

const ENTRY_COLUMNS: &str = "id, revision, job_id, seconds, started_on, source,
    applied_at IS NOT NULL,
    (SELECT COUNT(*) FROM time_entry_correction WHERE entry_id = time_entry.id),
    created_at";

impl TimeTx for SqliteBusinessTx<'_> {
    fn active_session(&mut self) -> Result<Option<StoredSession>> {
        let sql =
            format!("SELECT id, revision, job_id, state FROM time_session WHERE state IN {LIVE}");
        let found = self.fetch_one(&sql, [], read_session)?;
        found
            .map(|mut session| {
                session.intervals = intervals(self, session.id)?;
                Ok(session)
            })
            .transpose()
    }

    fn insert_session(&mut self, new: &NewSession) -> Result<()> {
        if self.active_session()?.is_some() {
            return Err(BackendError::TimerActive);
        }
        let session = new.id.0.to_string();
        let started = new.started_at.to_rfc3339();
        self.exec(
            "INSERT INTO time_session(id, job_id, state, created_at, revision)
             VALUES (?1, ?2, 'running', ?3, 1)",
            params![session, new.job.0.to_string(), started],
        )?;
        self.exec(
            "INSERT INTO time_interval(session_id, seq, started_at) VALUES (?1, 0, ?2)",
            params![session, started],
        )?;
        Ok(())
    }

    fn update_session(
        &mut self,
        id: TimeSessionId,
        expected_revision: i64,
        state: SessionState,
        intervals: &[Interval],
    ) -> Result<()> {
        write_session(self, id, expected_revision, state_word(state), intervals)
    }

    fn finish_session(
        &mut self,
        id: TimeSessionId,
        expected_revision: i64,
        intervals: &[Interval],
        entry: &NewEntry,
    ) -> Result<()> {
        write_session(self, id, expected_revision, "stopped", intervals)?;
        self.exec(
            "INSERT INTO time_entry(id, job_id, session_id, seconds, started_on, source,
                created_at, revision)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, 1)",
            params![
                entry.id.0.to_string(),
                entry.job.0.to_string(),
                id.0.to_string(),
                seconds_column(entry.seconds)?,
                String::from(entry.started_on),
                source_word(entry.source),
                entry.created_at.to_rfc3339(),
            ],
        )?;
        Ok(())
    }

    fn time_entry(&mut self, id: TimeEntryId) -> Result<Option<StoredEntry>> {
        let sql = format!("SELECT {ENTRY_COLUMNS} FROM time_entry WHERE id=?1");
        self.fetch_one(&sql, [id.0.to_string()], read_entry)
    }

    fn list_time_entries(
        &mut self,
        query: &TimeEntryQuery,
        after: Option<&Keyset>,
        limit: u16,
    ) -> Result<Vec<StoredEntry>> {
        let sql = format!(
            "SELECT {ENTRY_COLUMNS} FROM time_entry
             WHERE (?1 IS NULL OR job_id = ?1)
               AND (?2 IS NULL OR (applied_at IS NOT NULL) = ?2)
               AND (?3 IS NULL OR created_at > ?3 OR (created_at = ?3 AND id > ?4))
             ORDER BY created_at, id LIMIT ?5"
        );
        self.fetch_all(
            &sql,
            params![
                query.job.map(|job| job.0.to_string()),
                query.applied.map(i64::from),
                after.map(|position| position.key.clone()),
                after.map(|position| position.id.to_string()),
                i64::from(limit),
            ],
            read_entry,
        )
    }

    fn correct_entry(
        &mut self,
        id: TimeEntryId,
        expected_revision: i64,
        correction: &NewCorrection,
    ) -> Result<()> {
        let current = self.time_entry(id)?.ok_or(BackendError::NotFound)?;
        if current.revision != expected_revision {
            return Err(BackendError::Conflict);
        }
        self.exec(
            "INSERT INTO time_entry_correction(id, entry_id, old_seconds, new_seconds, reason,
                corrected_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![
                correction.id.to_string(),
                id.0.to_string(),
                seconds_column(current.seconds)?,
                seconds_column(correction.seconds)?,
                correction.reason,
                correction.at.to_rfc3339(),
            ],
        )?;
        let changed = self.exec(
            "UPDATE time_entry SET seconds=?1, revision=revision+1 WHERE id=?2 AND revision=?3",
            params![
                seconds_column(correction.seconds)?,
                id.0.to_string(),
                expected_revision
            ],
        )?;
        expect_one(changed)
    }

    fn mark_entry_applied(
        &mut self,
        id: TimeEntryId,
        expected_revision: i64,
        at: UtcTimestamp,
        job_revision: i64,
    ) -> Result<()> {
        let changed = self.exec(
            "UPDATE time_entry SET applied_at=?1, applied_job_revision=?2, revision=revision+1
             WHERE id=?3 AND revision=?4 AND applied_at IS NULL",
            params![
                at.to_rfc3339(),
                job_revision,
                id.0.to_string(),
                expected_revision
            ],
        )?;
        expect_one(changed)
    }
}

/// A write that matched no row lost a race, or named a stale revision.
fn expect_one(changed: usize) -> Result<()> {
    match changed {
        1 => Ok(()),
        _ => Err(BackendError::Conflict),
    }
}

/// Moves a live session to `state` and stores its intervals. A closed interval
/// keeps what it holds.
fn write_session(
    tx: &SqliteBusinessTx<'_>,
    id: TimeSessionId,
    expected_revision: i64,
    state: &str,
    intervals: &[Interval],
) -> Result<()> {
    let sql = format!(
        "UPDATE time_session SET state=?1, revision=revision+1
         WHERE id=?2 AND revision=?3 AND state IN {LIVE}"
    );
    let changed = tx.exec(&sql, params![state, id.0.to_string(), expected_revision])?;
    expect_one(changed)?;
    for (seq, interval) in intervals.iter().enumerate() {
        let seq = i64::try_from(seq).map_err(|_| BackendError::InvalidValue)?;
        let (ended_at, end_kind) = match interval.end {
            Some(end) => (Some(end.at.to_rfc3339()), Some(end_word(end.kind))),
            None => (None, None),
        };
        tx.exec(
            "INSERT INTO time_interval(session_id, seq, started_at, ended_at, end_kind)
             VALUES (?1, ?2, ?3, ?4, ?5)
             ON CONFLICT(session_id, seq) DO UPDATE
               SET ended_at=excluded.ended_at, end_kind=excluded.end_kind
               WHERE time_interval.ended_at IS NULL",
            params![
                id.0.to_string(),
                seq,
                interval.started_at.to_rfc3339(),
                ended_at,
                end_kind
            ],
        )?;
    }
    Ok(())
}

fn intervals(tx: &SqliteBusinessTx<'_>, session: TimeSessionId) -> Result<Vec<Interval>> {
    tx.fetch_all(
        "SELECT started_at, ended_at, end_kind FROM time_interval
         WHERE session_id=?1 ORDER BY seq",
        [session.0.to_string()],
        |row| {
            let end = optional_time(row, 1)?;
            let kind: Option<String> = column(row, 2)?;
            Ok(Interval {
                started_at: time(row, 0)?,
                end: match (end, kind) {
                    (Some(at), Some(kind)) => Some(IntervalEnd {
                        at,
                        kind: end_kind(&kind)?,
                    }),
                    (None, None) => None,
                    _ => return Err(BackendError::DatasetDamaged),
                },
            })
        },
    )
}

fn read_session(row: &Row<'_>) -> Result<StoredSession> {
    let state: String = column(row, 3)?;
    Ok(StoredSession {
        id: TimeSessionId(id(row, 0)?),
        revision: column(row, 1)?,
        job: JobId(id(row, 2)?),
        state: match state.as_str() {
            "running" => SessionState::Running,
            "paused" => SessionState::Paused,
            "recovery" => SessionState::RecoveryRequired,
            _ => return Err(BackendError::DatasetDamaged),
        },
        intervals: Vec::new(),
    })
}

fn read_entry(row: &Row<'_>) -> Result<StoredEntry> {
    let source: String = column(row, 5)?;
    let seconds: i64 = column(row, 3)?;
    let corrections: i64 = column(row, 7)?;
    Ok(StoredEntry {
        id: TimeEntryId(id(row, 0)?),
        revision: column(row, 1)?,
        job: JobId(id(row, 2)?),
        seconds: u64::try_from(seconds).map_err(|_| BackendError::DatasetDamaged)?,
        started_on: stored(&column::<String>(row, 4)?, CivilDate::parse)?,
        source: match source.as_str() {
            "timer" => EntrySource::Timer,
            "manual" => EntrySource::Manual,
            _ => return Err(BackendError::DatasetDamaged),
        },
        corrections: u32::try_from(corrections).map_err(|_| BackendError::DatasetDamaged)?,
        applied: column(row, 6)?,
        created_at: time(row, 8)?,
    })
}

fn seconds_column(seconds: u64) -> Result<i64> {
    i64::try_from(seconds).map_err(|_| BackendError::InvalidValue)
}

fn state_word(state: SessionState) -> &'static str {
    match state {
        SessionState::Running => "running",
        SessionState::Paused => "paused",
        SessionState::RecoveryRequired => "recovery",
    }
}

fn source_word(source: EntrySource) -> &'static str {
    match source {
        EntrySource::Timer => "timer",
        EntrySource::Manual => "manual",
    }
}

fn end_word(kind: EndKind) -> &'static str {
    match kind {
        EndKind::Pause => "pause",
        EndKind::Stop => "stop",
        EndKind::Recovered => "recovered",
    }
}

fn end_kind(word: &str) -> Result<EndKind> {
    match word {
        "pause" => Ok(EndKind::Pause),
        "stop" => Ok(EndKind::Stop),
        "recovered" => Ok(EndKind::Recovered),
        _ => Err(BackendError::DatasetDamaged),
    }
}
