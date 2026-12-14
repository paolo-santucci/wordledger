//! The repository of [`wl_application::NumberingTx`].

use rusqlite::{Row, params};
use wl_application::{StoredCounter, StoredDocumentNumber, StoredSequence};
use wl_backend_api::{BackendError, ClientId, DocumentKind, NumberingId, Result};
use wl_domain::{CodeSet, UtcTimestamp};

use super::invoices::{execute, first, get, optional, optional_id, record_id, select, timestamp};
use crate::SqliteBusinessTx;

const SEQUENCE: &str = "SELECT id, document_kind, client_id, prefix, suffix, min_digits,
    reset_period, archived_at, created_at, revision FROM fin_numbering_sequence";

pub(super) fn active_sequence(
    tx: &mut SqliteBusinessTx<'_>,
    kind: DocumentKind,
    client: Option<ClientId>,
) -> Result<Option<StoredSequence>> {
    let query =
        format!("{SEQUENCE} WHERE document_kind = ?1 AND client_id IS ?2 AND archived_at IS NULL");
    let key = params![kind.code(), client.map(|client| client.0.to_string())];
    first(tx.connection(), &query, key, sequence_row)
}

/// Every sequence, archived ones included, in creation order.
pub(super) fn sequences(tx: &mut SqliteBusinessTx<'_>) -> Result<Vec<StoredSequence>> {
    let query = format!("{SEQUENCE} ORDER BY created_at, id");
    select(tx.connection(), &query, [], sequence_row)
}

pub(super) fn insert_sequence(
    tx: &mut SqliteBusinessTx<'_>,
    sequence: &StoredSequence,
) -> Result<()> {
    execute(
        tx.connection(),
        "INSERT INTO fin_numbering_sequence(id, document_kind, client_id, prefix, suffix,
            min_digits, reset_period, archived_at, created_at, revision)
            VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
        params![
            sequence.id.0.to_string(),
            sequence.kind,
            sequence.client.map(|client| client.0.to_string()),
            sequence.prefix,
            sequence.suffix,
            sequence.min_digits,
            sequence.reset,
            sequence.archived_at.map(UtcTimestamp::to_rfc3339),
            sequence.created_at.to_rfc3339(),
            sequence.revision,
        ],
    )?;
    Ok(())
}

/// The kind and the client of a sequence never change.
pub(super) fn update_sequence(
    tx: &mut SqliteBusinessTx<'_>,
    sequence: &StoredSequence,
) -> Result<()> {
    let changed = execute(
        tx.connection(),
        "UPDATE fin_numbering_sequence SET prefix = ?2, suffix = ?3, min_digits = ?4,
            reset_period = ?5, archived_at = ?6, revision = ?7 WHERE id = ?1",
        params![
            sequence.id.0.to_string(),
            sequence.prefix,
            sequence.suffix,
            sequence.min_digits,
            sequence.reset,
            sequence.archived_at.map(UtcTimestamp::to_rfc3339),
            sequence.revision,
        ],
    )?;
    match changed {
        0 => Err(BackendError::NotFound),
        _ => Ok(()),
    }
}

pub(super) fn counter(
    tx: &mut SqliteBusinessTx<'_>,
    sequence: NumberingId,
    period: &str,
) -> Result<Option<StoredCounter>> {
    first(
        tx.connection(),
        "SELECT next_value, revision FROM fin_numbering_counter
            WHERE sequence_id = ?1 AND period_key = ?2",
        params![sequence.0.to_string(), period],
        |row| {
            Ok(StoredCounter {
                sequence,
                period: period.to_owned(),
                next_value: unsigned(get(row, "next_value")?)?,
                revision: get(row, "revision")?,
            })
        },
    )
}

/// One statement, so that the value read and the increment cannot come apart.
/// A counter is not a posted record, so it may be inserted or incremented.
pub(super) fn take_number(
    tx: &mut SqliteBusinessTx<'_>,
    sequence: NumberingId,
    period: &str,
) -> Result<u64> {
    let taken = tx
        .connection()
        .query_row(
            "INSERT INTO fin_numbering_counter(sequence_id, period_key, next_value)
                VALUES (?1, ?2, 2)
                ON CONFLICT(sequence_id, period_key)
                DO UPDATE SET next_value = next_value + 1, revision = revision + 1
                RETURNING next_value - 1",
            params![sequence.0.to_string(), period],
            |row| row.get(0),
        )
        .map_err(crate::error::sql)?;
    unsigned(taken)
}

pub(super) fn set_counter(
    tx: &mut SqliteBusinessTx<'_>,
    sequence: NumberingId,
    period: &str,
    next_value: u64,
) -> Result<()> {
    let next_value = i64::try_from(next_value).map_err(|_| BackendError::InvalidValue)?;
    execute(
        tx.connection(),
        "INSERT INTO fin_numbering_counter(sequence_id, period_key, next_value)
            VALUES (?1, ?2, ?3)
            ON CONFLICT(sequence_id, period_key)
            DO UPDATE SET next_value = excluded.next_value, revision = revision + 1",
        params![sequence.0.to_string(), period, next_value],
    )?;
    Ok(())
}

pub(super) fn max_used(
    tx: &mut SqliteBusinessTx<'_>,
    sequence: NumberingId,
    period: &str,
) -> Result<Option<u64>> {
    let highest = first(
        tx.connection(),
        "SELECT value FROM fin_document_number
            WHERE sequence_id = ?1 AND period_key = ?2 ORDER BY value DESC LIMIT 1",
        params![sequence.0.to_string(), period],
        |row| get(row, "value"),
    )?;
    highest.map(unsigned).transpose()
}

/// A legal number of any origin counts as taken.
pub(super) fn number_taken(
    tx: &mut SqliteBusinessTx<'_>,
    kind: DocumentKind,
    number: &str,
) -> Result<bool> {
    let found = first(
        tx.connection(),
        "SELECT 1 FROM fin_document_number WHERE number = ?1 AND document_kind = ?2",
        params![number, kind.code()],
        |_| Ok(()),
    )?;
    Ok(found.is_some())
}

pub(super) fn code_exists(tx: &mut SqliteBusinessTx<'_>, text: &str) -> Result<bool> {
    let found = first(
        tx.connection(),
        "SELECT 1 FROM code_allocation WHERE code = ?1",
        params![text],
        |_| Ok(()),
    )?;
    Ok(found.is_some())
}

/// A number that is already recorded is refused as a posted record; ask
/// [`number_taken`] first.
pub(super) fn insert_document_number(
    tx: &mut SqliteBusinessTx<'_>,
    number: &StoredDocumentNumber,
) -> Result<()> {
    let value = number
        .value
        .map(i64::try_from)
        .transpose()
        .map_err(|_| BackendError::InvalidValue)?;
    execute(
        tx.connection(),
        "INSERT INTO fin_document_number(id, document_kind, number, origin, sequence_id,
            period_key, value, allocated_at, audit_seq)
            VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
        params![
            number.id.to_string(),
            number.kind,
            number.number,
            number.origin,
            number.sequence.map(|sequence| sequence.0.to_string()),
            number.period,
            value,
            number.allocated_at.to_rfc3339(),
            number.audit_seq.0,
        ],
    )?;
    Ok(())
}

fn sequence_row(row: &Row<'_>) -> Result<StoredSequence> {
    Ok(StoredSequence {
        id: NumberingId(record_id(row, "id")?),
        kind: get(row, "document_kind")?,
        client: optional_id(row, "client_id")?.map(ClientId),
        prefix: get(row, "prefix")?,
        suffix: get(row, "suffix")?,
        min_digits: get(row, "min_digits")?,
        reset: get(row, "reset_period")?,
        archived_at: optional(row, "archived_at", UtcTimestamp::parse_rfc3339)?,
        created_at: timestamp(row, "created_at")?,
        revision: get(row, "revision")?,
    })
}

/// A negative value was not written by us.
fn unsigned(value: i64) -> Result<u64> {
    u64::try_from(value).map_err(|_| BackendError::DatasetDamaged)
}
