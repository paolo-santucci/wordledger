//! The repository of [`wl_application::CashTx`]. Payments and refunds are two
//! tables of one shape; a posted movement is never rewritten.

use rusqlite::{Row, named_params, params};
use wl_application::{
    AuditSeq, CashKind, CashRef, StoredCash, StoredCashReversal, StoredFee, query::Keyset,
};
use wl_backend_api::{BackendError, CashQuery, ClientId, PaymentId, RefundId, Result};
use wl_domain::{CivilDate, HumanCode, RecordId};

use super::invoices::{
    after_values, execute, first, get, optional_id, parsed, record_id, select, timestamp,
};
use crate::SqliteBusinessTx;

/// Where the movements of one kind are kept.
pub(super) struct CashTable {
    pub(super) table: &'static str,
    /// The date received or paid.
    pub(super) date: &'static str,
    /// The column of fees, reversals and settlement legs that names a movement.
    pub(super) link: &'static str,
}

pub(super) fn cash_table(kind: CashKind) -> CashTable {
    match kind {
        CashKind::Payment => CashTable {
            table: "fin_payment",
            date: "received_on",
            link: "payment_id",
        },
        CashKind::Refund => CashTable {
            table: "fin_refund",
            date: "paid_on",
            link: "refund_id",
        },
    }
}

fn kind_of(movement: CashRef) -> (CashKind, RecordId) {
    match movement {
        CashRef::Payment(PaymentId(id)) => (CashKind::Payment, id),
        CashRef::Refund(RefundId(id)) => (CashKind::Refund, id),
    }
}

/// A query of the movements of `kind`, ready for a `WHERE` clause on `d`.
pub(super) fn cash_query(kind: CashKind) -> String {
    let CashTable { table, date, .. } = cash_table(kind);
    format!(
        "SELECT d.id, d.code, d.client_id, d.currency, d.scale, d.completeness, d.gross_minor,
            d.observed_net_minor, d.base_currency, d.base_scale, d.base_gross_minor,
            d.fx_snapshot_id, d.{date} AS moved_on, d.method, d.reference, d.notes,
            d.ledger_seq, d.created_at, d.revision FROM {table} d"
    )
}

pub(super) fn cash_row(row: &Row<'_>, kind: CashKind) -> Result<StoredCash> {
    let id = record_id(row, "id")?;
    Ok(StoredCash {
        movement: match kind {
            CashKind::Payment => CashRef::Payment(PaymentId(id)),
            CashKind::Refund => CashRef::Refund(RefundId(id)),
        },
        code: parsed(row, "code", HumanCode::parse)?,
        client: ClientId(record_id(row, "client_id")?),
        currency: get(row, "currency")?,
        scale: get(row, "scale")?,
        completeness: get(row, "completeness")?,
        gross_minor: get(row, "gross_minor")?,
        observed_net_minor: get(row, "observed_net_minor")?,
        base_currency: get(row, "base_currency")?,
        base_scale: get(row, "base_scale")?,
        base_gross_minor: get(row, "base_gross_minor")?,
        fx_snapshot: optional_id(row, "fx_snapshot_id")?,
        date: parsed(row, "moved_on", CivilDate::parse)?,
        method: get(row, "method")?,
        reference: get(row, "reference")?,
        notes: get(row, "notes")?,
        ledger_seq: get(row, "ledger_seq")?,
        created_at: timestamp(row, "created_at")?,
        revision: get(row, "revision")?,
    })
}

pub(super) fn payment(tx: &mut SqliteBusinessTx<'_>, id: PaymentId) -> Result<Option<StoredCash>> {
    movement(tx, CashRef::Payment(id))
}

pub(super) fn refund(tx: &mut SqliteBusinessTx<'_>, id: RefundId) -> Result<Option<StoredCash>> {
    movement(tx, CashRef::Refund(id))
}

/// Ordered by creation then id; the keyset key is the creation timestamp.
pub(super) fn list_cash(
    tx: &mut SqliteBusinessTx<'_>,
    kind: CashKind,
    filter: &CashQuery,
    after: Option<&Keyset>,
    limit: u16,
) -> Result<Vec<StoredCash>> {
    let query = format!(
        "{} WHERE (d.created_at, d.id) > (:after_key, :after_id)
            AND (:client IS NULL OR d.client_id = :client)
            ORDER BY d.created_at, d.id LIMIT :limit",
        cash_query(kind)
    );
    let (after_key, after_id) = after_values(after);
    select(
        tx.connection(),
        &query,
        named_params! {
            ":after_key": after_key,
            ":after_id": after_id,
            ":client": filter.client.map(|client| client.0.to_string()),
            ":limit": limit,
        },
        |row| cash_row(row, kind),
    )
}

pub(super) fn insert_payment(tx: &mut SqliteBusinessTx<'_>, payment: &StoredCash) -> Result<()> {
    insert(tx, CashKind::Payment, payment)
}

pub(super) fn insert_refund(tx: &mut SqliteBusinessTx<'_>, refund: &StoredCash) -> Result<()> {
    insert(tx, CashKind::Refund, refund)
}

pub(super) fn insert_fee(tx: &mut SqliteBusinessTx<'_>, fee: &StoredFee) -> Result<()> {
    let (kind, movement) = kind_of(fee.movement);
    let link = cash_table(kind).link;
    let statement = format!(
        "INSERT INTO fin_bank_fee(id, {link}, currency, scale, amount_minor, base_currency,
            base_minor, fx_snapshot_id, fee_on, created_at)
            VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)"
    );
    execute(
        tx.connection(),
        &statement,
        params![
            fee.id.to_string(),
            movement.to_string(),
            fee.currency,
            fee.scale,
            fee.amount_minor,
            fee.base_currency,
            fee.base_minor,
            fee.fx_snapshot.map(|snapshot| snapshot.to_string()),
            fee.fee_on.to_string(),
            fee.created_at.to_rfc3339(),
        ],
    )?;
    Ok(())
}

pub(super) fn fee_of(
    tx: &mut SqliteBusinessTx<'_>,
    movement: CashRef,
) -> Result<Option<StoredFee>> {
    let (kind, id) = kind_of(movement);
    let query = format!(
        "SELECT id, currency, scale, amount_minor, base_currency, base_minor, fx_snapshot_id,
            fee_on, created_at FROM fin_bank_fee WHERE {} = ?1",
        cash_table(kind).link
    );
    first(tx.connection(), &query, params![id.to_string()], |row| {
        Ok(StoredFee {
            id: record_id(row, "id")?,
            movement,
            currency: get(row, "currency")?,
            scale: get(row, "scale")?,
            amount_minor: get(row, "amount_minor")?,
            base_currency: get(row, "base_currency")?,
            base_minor: get(row, "base_minor")?,
            fx_snapshot: optional_id(row, "fx_snapshot_id")?,
            fee_on: parsed(row, "fee_on", CivilDate::parse)?,
            created_at: timestamp(row, "created_at")?,
        })
    })
}

pub(super) fn insert_cash_reversal(
    tx: &mut SqliteBusinessTx<'_>,
    reversal: &StoredCashReversal,
) -> Result<()> {
    let (kind, movement) = kind_of(reversal.movement);
    let link = cash_table(kind).link;
    let statement = format!(
        "INSERT INTO fin_cash_reversal(id, {link}, reason, effective_on, created_at, audit_seq)
            VALUES (?1, ?2, ?3, ?4, ?5, ?6)"
    );
    execute(
        tx.connection(),
        &statement,
        params![
            reversal.id.to_string(),
            movement.to_string(),
            reversal.reason,
            reversal.effective_on.to_string(),
            reversal.created_at.to_rfc3339(),
            reversal.audit_seq.0,
        ],
    )?;
    Ok(())
}

pub(super) fn cash_reversal_of(
    tx: &mut SqliteBusinessTx<'_>,
    movement: CashRef,
) -> Result<Option<StoredCashReversal>> {
    let (kind, id) = kind_of(movement);
    let query = format!(
        "SELECT id, reason, effective_on, created_at, audit_seq FROM fin_cash_reversal
            WHERE {} = ?1",
        cash_table(kind).link
    );
    first(tx.connection(), &query, params![id.to_string()], |row| {
        Ok(StoredCashReversal {
            id: record_id(row, "id")?,
            movement,
            reason: get(row, "reason")?,
            effective_on: parsed(row, "effective_on", CivilDate::parse)?,
            created_at: timestamp(row, "created_at")?,
            audit_seq: AuditSeq(get(row, "audit_seq")?),
        })
    })
}

pub(super) fn bump_cash(
    tx: &mut SqliteBusinessTx<'_>,
    movement: CashRef,
    expected: i64,
) -> Result<bool> {
    let (kind, id) = kind_of(movement);
    let statement = format!(
        "UPDATE {} SET revision = revision + 1 WHERE id = ?1 AND revision = ?2",
        cash_table(kind).table
    );
    let changed = execute(
        tx.connection(),
        &statement,
        params![id.to_string(), expected],
    )?;
    Ok(changed == 1)
}

fn movement(tx: &mut SqliteBusinessTx<'_>, movement: CashRef) -> Result<Option<StoredCash>> {
    let (kind, id) = kind_of(movement);
    let query = format!("{} WHERE d.id = ?1", cash_query(kind));
    first(tx.connection(), &query, params![id.to_string()], |row| {
        cash_row(row, kind)
    })
}

/// A movement of the other kind than its table is a caller's mistake.
fn insert(tx: &mut SqliteBusinessTx<'_>, kind: CashKind, stored: &StoredCash) -> Result<()> {
    let (given, id) = kind_of(stored.movement);
    if given != kind {
        return Err(BackendError::InvalidValue);
    }
    let CashTable { table, date, .. } = cash_table(kind);
    let statement = format!(
        "INSERT INTO {table}(id, code, client_id, currency, scale, completeness, gross_minor,
            observed_net_minor, base_currency, base_scale, base_gross_minor, fx_snapshot_id,
            {date}, method, reference, notes, ledger_seq, created_at, revision)
            VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16,
            ?17, ?18, ?19)"
    );
    execute(
        tx.connection(),
        &statement,
        params![
            id.to_string(),
            stored.code.as_str(),
            stored.client.0.to_string(),
            stored.currency,
            stored.scale,
            stored.completeness,
            stored.gross_minor,
            stored.observed_net_minor,
            stored.base_currency,
            stored.base_scale,
            stored.base_gross_minor,
            stored.fx_snapshot.map(|snapshot| snapshot.to_string()),
            stored.date.to_string(),
            stored.method,
            stored.reference,
            stored.notes,
            stored.ledger_seq,
            stored.created_at.to_rfc3339(),
            stored.revision,
        ],
    )?;
    Ok(())
}
