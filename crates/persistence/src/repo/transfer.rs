//! The structured-import run store of schema 7: `imp_run` and `imp_row` behind
//! the application's `ImportRunStore` port.
//!
//! A run never stores a cell value: a row is a number, an outcome and a code.
//! Each `record` is one immediate transaction, so a chunk commits whole or not
//! at all.
//!
//! Conventions that callers rely on:
//! - the run id is the first sixteen bytes of the run key, which must be 64
//!   lowercase hex digits (a SHA-256), so a retry of the same import finds the
//!   same run without a random source;
//! - the port carries neither the file format nor the mapping, so the table's
//!   `source_sha256` and `mapping_sha256` both hold the run key, `mapping` is
//!   `{}` and `format` is `csv`. They are placeholders until the port names them;
//! - a rejected row stores `reason_code` as `CODE`, the unit separator U+001F and
//!   the column header; a created row stores no record reference, since the port
//!   does not carry one;
//! - `begin` on a failed or cancelled run reopens it as running, so a retry
//!   resumes; a done run is returned unchanged;
//! - `updated_at` comes from SQLite's clock, as the port carries no time after `begin`.

use rusqlite::{Row, params};
use wl_application::BusinessStore;
use wl_application::transfer::{
    ImportRunStore, RowOutcome, RowResult, RunKey, RunState, StoredRun,
};
use wl_backend_api::{
    BackendError, ErrorCode, ImportRunId, ImportScenario, Result, RowProblem, RuleViolation,
};
use wl_domain::{RecordId, UtcTimestamp};

use super::row::{column, id};
use crate::{SqliteBusinessStore, SqliteBusinessTx};

const INVALID_TRANSITION: BackendError = BackendError::Rule(RuleViolation::InvalidTransition);
const RUN_COLUMNS: &str = "id, idempotency_key, scenario, state, rows_total,
    (SELECT COUNT(*) FROM imp_row WHERE run_id=imp_run.id AND outcome='created')";
const NOW: &str = "strftime('%Y-%m-%dT%H:%M:%fZ','now')";
/// Separates the code from the column header in `reason_code`.
const SEPARATOR: char = '\u{1f}';

impl ImportRunStore for SqliteBusinessStore {
    fn begin(
        &self,
        key: &RunKey,
        scenario: ImportScenario,
        rows: u64,
        at: UtcTimestamp,
    ) -> Result<StoredRun> {
        let run_id = run_id(key)?;
        let rows = to_i64(rows)?;
        self.write(|tx| {
            if let Some(existing) = find(tx, run_id)? {
                return reopen(tx, existing, at);
            }
            tx.exec(
                "INSERT INTO imp_run(id, scenario, format, source_sha256, mapping, mapping_sha256,
                    idempotency_key, state, rows_total, rows_done, created_at, updated_at)
                 VALUES (?1, ?2, 'csv', ?3, '{}', ?3, ?3, 'running', ?4, 0, ?5, ?5)",
                params![
                    run_id.to_string(),
                    scenario_word(scenario),
                    key.0,
                    rows,
                    at.to_rfc3339()
                ],
            )?;
            load(tx, run_id)
        })
    }

    fn get(&self, id: ImportRunId) -> Result<StoredRun> {
        self.read(|tx| load(tx, id.0))
    }

    fn done_rows(&self, id: ImportRunId, first: u64, last: u64) -> Result<Vec<u64>> {
        self.read(|tx| {
            load(tx, id.0)?;
            if first > last {
                return Ok(Vec::new());
            }
            let (first, last) = (to_i64(first)?, to_i64(last)?);
            tx.fetch_all(
                "SELECT row_no FROM imp_row WHERE run_id=?1 AND row_no BETWEEN ?2 AND ?3
                    ORDER BY row_no",
                params![id.0.to_string(), first, last],
                |row| to_u64(column(row, 0)?),
            )
        })
    }

    fn record(&self, id: ImportRunId, outcomes: &[RowOutcome]) -> Result<()> {
        self.write(|tx| {
            let run = load(tx, id.0)?;
            if run.state != RunState::Running {
                return Err(INVALID_TRANSITION);
            }
            for outcome in outcomes {
                insert_outcome(tx, id.0, run.rows, outcome)?;
            }
            tx.exec(
                &format!(
                    "UPDATE imp_run SET updated_at={NOW},
                        rows_done=(SELECT COUNT(*) FROM imp_row WHERE run_id=?1) WHERE id=?1"
                ),
                [id.0.to_string()],
            )?;
            Ok(())
        })
    }

    fn finish(&self, id: ImportRunId, state: RunState) -> Result<StoredRun> {
        self.write(|tx| {
            let run = load(tx, id.0)?;
            match (run.state, state) {
                (_, RunState::Running) => return Err(INVALID_TRANSITION),
                (current, wanted) if current == wanted => return Ok(run),
                (RunState::Running, _) => {}
                _ => return Err(INVALID_TRANSITION),
            }
            set_state(tx, id.0, state_word(state), NOW)?;
            load(tx, id.0)
        })
    }

    fn rejected(&self, id: ImportRunId) -> Result<Vec<RowProblem>> {
        self.read(|tx| {
            load(tx, id.0)?;
            tx.fetch_all(
                "SELECT row_no, reason_code FROM imp_row
                    WHERE run_id=?1 AND outcome='rejected' ORDER BY row_no",
                [id.0.to_string()],
                read_problem,
            )
        })
    }
}

/// The run id a key names; a key that is not a SHA-256 in lowercase hex is refused.
fn run_id(key: &RunKey) -> Result<RecordId> {
    let digits = key.0.as_bytes();
    let hex = digits.len() == 64
        && digits
            .iter()
            .all(|d| matches!(d, b'0'..=b'9' | b'a'..=b'f'));
    if !hex {
        return Err(BackendError::InvalidValue);
    }
    let mut bytes = [0_u8; 16];
    let (pairs, _) = digits.as_chunks::<2>();
    for (byte, pair) in bytes.iter_mut().zip(pairs) {
        let pair = std::str::from_utf8(pair).map_err(|_| BackendError::InvalidValue)?;
        *byte = u8::from_str_radix(pair, 16).map_err(|_| BackendError::InvalidValue)?;
    }
    Ok(RecordId::from_bytes(bytes))
}

fn find(tx: &SqliteBusinessTx<'_>, run_id: RecordId) -> Result<Option<StoredRun>> {
    let sql = format!("SELECT {RUN_COLUMNS} FROM imp_run WHERE id=?1");
    tx.fetch_one(&sql, [run_id.to_string()], read_run)
}

fn load(tx: &SqliteBusinessTx<'_>, run_id: RecordId) -> Result<StoredRun> {
    find(tx, run_id)?.ok_or(BackendError::NotFound)
}

/// A failed or cancelled run is running again; any other run is as it was.
fn reopen(tx: &SqliteBusinessTx<'_>, run: StoredRun, at: UtcTimestamp) -> Result<StoredRun> {
    if !matches!(run.state, RunState::Failed | RunState::Cancelled) {
        return Ok(run);
    }
    set_state(tx, run.id.0, "running", &format!("'{}'", at.to_rfc3339()))?;
    load(tx, run.id.0)
}

/// `updated` is an SQL expression: the clock, or a quoted timestamp.
fn set_state(
    tx: &SqliteBusinessTx<'_>,
    run_id: RecordId,
    state: &str,
    updated: &str,
) -> Result<()> {
    tx.exec_existing(
        &format!("UPDATE imp_run SET state=?1, updated_at={updated} WHERE id=?2"),
        params![state, run_id.to_string()],
    )
}

fn insert_outcome(
    tx: &SqliteBusinessTx<'_>,
    run_id: RecordId,
    rows: u64,
    outcome: &RowOutcome,
) -> Result<()> {
    if outcome.row == 0 || outcome.row > rows {
        return Err(BackendError::InvalidValue);
    }
    let (word, reason) = match &outcome.result {
        RowResult::Created => ("created", None),
        RowResult::Rejected { column, code } => {
            ("rejected", Some(format!("{}{SEPARATOR}{column}", code.0)))
        }
    };
    tx.exec(
        "INSERT INTO imp_row(run_id, row_no, outcome, reason_code) VALUES (?1, ?2, ?3, ?4)",
        params![run_id.to_string(), to_i64(outcome.row)?, word, reason],
    )?;
    Ok(())
}

fn read_run(row: &Row<'_>) -> Result<StoredRun> {
    let scenario: String = column(row, 2)?;
    let state: String = column(row, 3)?;
    Ok(StoredRun {
        id: ImportRunId(id(row, 0)?),
        key: RunKey(column(row, 1)?),
        scenario: scenario_of(&scenario)?,
        state: state_of(&state)?,
        rows: to_u64(column(row, 4)?)?,
        created: to_u64(column(row, 5)?)?,
    })
}

fn read_problem(row: &Row<'_>) -> Result<RowProblem> {
    let reason: Option<String> = column(row, 1)?;
    let reason = reason.ok_or(BackendError::DatasetDamaged)?;
    let (code, header) = reason
        .split_once(SEPARATOR)
        .ok_or(BackendError::DatasetDamaged)?;
    Ok(RowProblem {
        row: to_u64(column(row, 0)?)?,
        column: header.to_owned(),
        code: ErrorCode(code.to_owned()),
    })
}

fn to_i64(value: u64) -> Result<i64> {
    i64::try_from(value).map_err(|_| BackendError::InvalidValue)
}

/// A stored count that is negative means the dataset was not written by us.
fn to_u64(value: i64) -> Result<u64> {
    u64::try_from(value).map_err(|_| BackendError::DatasetDamaged)
}

fn scenario_word(scenario: ImportScenario) -> &'static str {
    match scenario {
        ImportScenario::Clients => "clients",
        ImportScenario::Contacts => "contacts",
        ImportScenario::Jobs => "jobs",
    }
}

fn scenario_of(word: &str) -> Result<ImportScenario> {
    match word {
        "clients" => Ok(ImportScenario::Clients),
        "contacts" => Ok(ImportScenario::Contacts),
        "jobs" => Ok(ImportScenario::Jobs),
        _ => Err(BackendError::DatasetDamaged),
    }
}

fn state_word(state: RunState) -> &'static str {
    match state {
        RunState::Running => "running",
        RunState::Done => "done",
        RunState::Failed => "failed",
        RunState::Cancelled => "cancelled",
    }
}

fn state_of(word: &str) -> Result<RunState> {
    match word {
        "running" => Ok(RunState::Running),
        "done" => Ok(RunState::Done),
        "failed" => Ok(RunState::Failed),
        "cancelled" => Ok(RunState::Cancelled),
        _ => Err(BackendError::DatasetDamaged),
    }
}
