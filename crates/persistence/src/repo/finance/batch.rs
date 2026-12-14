//! The repository of [`wl_application::BatchTx`]. The outcome of an item and
//! the end of a run are written once.

use rusqlite::{Row, params};
use wl_application::{AuditActor, StoredBatch, StoredBatchItem, StoredBatchRun};
use wl_backend_api::{BackendError, BatchId, Result};
use wl_domain::{HumanCode, RecordId, UtcTimestamp};

use super::invoices::{execute, first, get, optional, parsed, record_id, select, timestamp};
use crate::SqliteBusinessTx;

const ITEM: &str = "SELECT run_id, position, status, request, result_ids, outcome_code,
    finished_at FROM fin_batch_item WHERE run_id = ?1";

pub(super) fn insert_run(tx: &mut SqliteBusinessTx<'_>, run: &StoredBatchRun) -> Result<()> {
    execute(
        tx.connection(),
        "INSERT INTO fin_batch_run(id, code, kind, actor, status, item_count, plan_token,
            created_at, finished_at, revision)
            VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
        params![
            run.id.0.to_string(),
            run.code.as_str(),
            run.kind,
            run.actor.code(),
            run.status,
            run.item_count,
            run.plan_token,
            run.created_at.to_rfc3339(),
            run.finished_at.map(UtcTimestamp::to_rfc3339),
            run.revision,
        ],
    )?;
    Ok(())
}

pub(super) fn insert_items(tx: &mut SqliteBusinessTx<'_>, items: &[StoredBatchItem]) -> Result<()> {
    tx.atomically(|database| {
        for item in items {
            execute(
                database,
                "INSERT INTO fin_batch_item(run_id, position, status, request, result_ids,
                    outcome_code, finished_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                params![
                    item.run.0.to_string(),
                    item.position,
                    item.status,
                    item.request,
                    id_list(item.result_ids.as_deref())?,
                    item.outcome_code,
                    item.finished_at.map(UtcTimestamp::to_rfc3339),
                ],
            )?;
        }
        Ok(())
    })
}

pub(super) fn run(tx: &mut SqliteBusinessTx<'_>, id: BatchId) -> Result<Option<StoredBatch>> {
    let key = id.0.to_string();
    let found = first(
        tx.connection(),
        "SELECT id, code, kind, actor, status, item_count, plan_token, created_at,
            finished_at, revision FROM fin_batch_run WHERE id = ?1",
        params![key],
        run_row,
    )?;
    let Some(run) = found else {
        return Ok(None);
    };
    let query = format!("{ITEM} ORDER BY position");
    let items = select(tx.connection(), &query, params![key], item_row)?;
    Ok(Some(StoredBatch { run, items }))
}

pub(super) fn pending_items(
    tx: &mut SqliteBusinessTx<'_>,
    run: BatchId,
) -> Result<Vec<StoredBatchItem>> {
    let query = format!("{ITEM} AND status = 'pending' ORDER BY position");
    select(
        tx.connection(),
        &query,
        params![run.0.to_string()],
        item_row,
    )
}

/// Only a pending item takes an outcome. `Conflict` otherwise, so that two
/// resumptions of one run cannot both commit the effects of an item.
pub(super) fn mark_item(tx: &mut SqliteBusinessTx<'_>, item: &StoredBatchItem) -> Result<()> {
    let changed = execute(
        tx.connection(),
        "UPDATE fin_batch_item SET status = ?3, result_ids = ?4, outcome_code = ?5,
            finished_at = ?6 WHERE run_id = ?1 AND position = ?2 AND status = 'pending'",
        params![
            item.run.0.to_string(),
            item.position,
            item.status,
            id_list(item.result_ids.as_deref())?,
            item.outcome_code,
            item.finished_at.map(UtcTimestamp::to_rfc3339),
        ],
    )?;
    written_once(changed)
}

pub(super) fn finish_run(
    tx: &mut SqliteBusinessTx<'_>,
    id: BatchId,
    at: UtcTimestamp,
) -> Result<()> {
    let changed = execute(
        tx.connection(),
        "UPDATE fin_batch_run SET status = 'finished', finished_at = ?2,
            revision = revision + 1 WHERE id = ?1 AND status = 'running'",
        params![id.0.to_string(), at.to_rfc3339()],
    )?;
    written_once(changed)
}

fn written_once(changed: usize) -> Result<()> {
    if changed == 1 {
        Ok(())
    } else {
        Err(BackendError::Conflict)
    }
}

/// The JSON array of the identifiers an item produced.
fn id_list(ids: Option<&[RecordId]>) -> Result<Option<String>> {
    ids.map(|ids| {
        let texts: Vec<String> = ids.iter().map(RecordId::to_string).collect();
        serde_json::to_string(&texts).map_err(|_| BackendError::Storage)
    })
    .transpose()
}

fn parse_id_list(text: &str) -> Result<Vec<RecordId>> {
    let texts: Vec<String> =
        serde_json::from_str(text).map_err(|_| BackendError::DatasetDamaged)?;
    texts
        .iter()
        .map(|id| RecordId::parse(id).map_err(|_| BackendError::DatasetDamaged))
        .collect()
}

fn run_row(row: &Row<'_>) -> Result<StoredBatchRun> {
    Ok(StoredBatchRun {
        id: BatchId(record_id(row, "id")?),
        code: parsed(row, "code", HumanCode::parse)?,
        kind: get(row, "kind")?,
        actor: actor(&get::<String>(row, "actor")?)?,
        status: get(row, "status")?,
        item_count: get(row, "item_count")?,
        plan_token: get(row, "plan_token")?,
        created_at: timestamp(row, "created_at")?,
        finished_at: optional(row, "finished_at", UtcTimestamp::parse_rfc3339)?,
        revision: get(row, "revision")?,
    })
}

fn actor(code: &str) -> Result<AuditActor> {
    use AuditActor as A;
    [A::Gui, A::Cli, A::Mcp, A::Diagnostics, A::System]
        .into_iter()
        .find(|actor| actor.code() == code)
        .ok_or(BackendError::DatasetDamaged)
}

fn item_row(row: &Row<'_>) -> Result<StoredBatchItem> {
    Ok(StoredBatchItem {
        run: BatchId(record_id(row, "run_id")?),
        position: get(row, "position")?,
        status: get(row, "status")?,
        request: get(row, "request")?,
        result_ids: get::<Option<String>>(row, "result_ids")?
            .map(|text| parse_id_list(&text))
            .transpose()?,
        outcome_code: get(row, "outcome_code")?,
        finished_at: optional(row, "finished_at", UtcTimestamp::parse_rfc3339)?,
    })
}
