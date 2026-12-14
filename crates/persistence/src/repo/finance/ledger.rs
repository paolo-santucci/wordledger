//! The repository of [`wl_application::LedgerTx`]. Settlements, their legs,
//! reversals and share adjustments are only ever inserted.

use rusqlite::{Row, params};
use wl_application::{
    AuditSeq, LedgerRef, StoredLedger, StoredLedgerLeg, StoredLeg, StoredReversal,
    StoredSettlement, StoredShareAdjustment,
};
use wl_backend_api::{
    BackendError, ClientId, CreditNoteId, InvoiceId, PaymentId, RefundId, Result, SettlementId,
};
use wl_domain::{CivilDate, RecordId};

use super::invoices::{execute, first, get, optional_id, parsed, record_id, select, timestamp};
use crate::SqliteBusinessTx;

/// A query of settlements without their legs, ready for a `WHERE` clause on `s`.
pub(super) const SETTLEMENT: &str = "SELECT s.id, s.kind, s.client_id, s.effective_on,
    s.base_currency, s.difference_kind, s.difference_minor, s.implied_rate, s.policy, s.reason,
    s.created_at, s.audit_seq FROM fin_settlement s";

/// A query of reversals, ready for a `JOIN` or `WHERE` clause on `r`.
pub(super) const REVERSAL: &str = "SELECT r.id, r.settlement_id, r.cause, r.reason,
    r.effective_on, r.created_at, r.audit_seq FROM fin_reversal r";

/// A query of share adjustments, ready for a `JOIN` or `WHERE` clause on `a`.
pub(super) const ADJUSTMENT: &str = "SELECT a.id, a.leg_id, a.reversal_id, a.base_delta_minor,
    a.difference_delta_minor, a.effective_on, a.created_at, a.audit_seq
    FROM fin_share_adjustment a";

const LEG: &str = "SELECT l.id, l.role, l.invoice_id, l.credit_note_id, l.payment_id,
    l.refund_id, l.seq, l.currency, l.amount_minor, l.base_minor";

/// The record that keeps a ledger: its table, the column of a leg that names it,
/// and how its totals read. A draft document has no ledger.
struct Owner {
    table: &'static str,
    link: &'static str,
    totals: &'static str,
    id: RecordId,
}

fn owner_of(record: LedgerRef) -> Owner {
    const DOCUMENT: &str = "currency, base_currency, total_minor, base_total_minor";
    const CASH: &str = "currency, base_currency,
        coalesce(gross_minor, observed_net_minor) AS total_minor,
        base_gross_minor AS base_total_minor";
    let (table, link, totals, id) = match record {
        LedgerRef::Invoice(InvoiceId(id)) => ("fin_invoice", "invoice_id", DOCUMENT, id),
        LedgerRef::CreditNote(CreditNoteId(id)) => {
            ("fin_credit_note", "credit_note_id", DOCUMENT, id)
        }
        LedgerRef::Payment(PaymentId(id)) => ("fin_payment", "payment_id", CASH, id),
        LedgerRef::Refund(RefundId(id)) => ("fin_refund", "refund_id", CASH, id),
    };
    Owner {
        table,
        link,
        totals,
        id,
    }
}

pub(super) fn ledger(
    tx: &mut SqliteBusinessTx<'_>,
    record: LedgerRef,
) -> Result<Option<StoredLedger>> {
    let owner = owner_of(record);
    let posted = match record {
        LedgerRef::Invoice(_) | LedgerRef::CreditNote(_) => " AND status <> 'draft'",
        LedgerRef::Payment(_) | LedgerRef::Refund(_) => "",
    };
    let query = format!(
        "SELECT {} FROM {} WHERE id = ?1{posted}",
        owner.totals, owner.table
    );
    let found = first(
        tx.connection(),
        &query,
        params![owner.id.to_string()],
        |row| {
            Ok(StoredLedger {
                owner: record,
                currency: get(row, "currency")?,
                base_currency: get(row, "base_currency")?,
                total_minor: get(row, "total_minor")?,
                base_total_minor: get(row, "base_total_minor")?,
                legs: Vec::new(),
            })
        },
    )?;
    let Some(mut ledger) = found else {
        return Ok(None);
    };
    ledger.legs = ledger_legs(tx, &owner)?;
    Ok(Some(ledger))
}

pub(super) fn settlement(
    tx: &mut SqliteBusinessTx<'_>,
    id: SettlementId,
) -> Result<Option<StoredSettlement>> {
    let query = format!("{SETTLEMENT} WHERE s.id = ?1");
    let key = params![id.0.to_string()];
    let Some(mut found) = first(tx.connection(), &query, key, settlement_row)? else {
        return Ok(None);
    };
    found.legs = settlement_legs(tx, id)?;
    Ok(Some(found))
}

/// The write transaction is immediate, so no other writer takes the position.
pub(super) fn next_seq(tx: &mut SqliteBusinessTx<'_>, record: LedgerRef) -> Result<i64> {
    let owner = owner_of(record);
    let statement = format!(
        "UPDATE {} SET ledger_seq = ledger_seq + 1 WHERE id = ?1 RETURNING ledger_seq",
        owner.table
    );
    let key = params![owner.id.to_string()];
    first(tx.connection(), &statement, key, |row| {
        get(row, "ledger_seq")
    })?
    .ok_or(BackendError::NotFound)
}

pub(super) fn insert_settlement(
    tx: &mut SqliteBusinessTx<'_>,
    settlement: &StoredSettlement,
) -> Result<()> {
    let id = settlement.id.0.to_string();
    tx.atomically(|database| {
        execute(
            database,
            "INSERT INTO fin_settlement(id, kind, client_id, effective_on, base_currency,
                difference_kind, difference_minor, implied_rate, policy, reason, created_at,
                audit_seq) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)",
            params![
                id,
                settlement.kind,
                settlement.client.0.to_string(),
                settlement.effective_on.to_string(),
                settlement.base_currency,
                settlement.difference_kind,
                settlement.difference_minor,
                settlement.implied_rate,
                settlement.policy,
                settlement.reason,
                settlement.created_at.to_rfc3339(),
                settlement.audit_seq.0,
            ],
        )?;
        for leg in &settlement.legs {
            let owner = owner_of(leg.record);
            let statement = format!(
                "INSERT INTO fin_settlement_leg(id, settlement_id, role, {}, seq, currency,
                    amount_minor, base_minor) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
                owner.link
            );
            execute(
                database,
                &statement,
                params![
                    leg.id.to_string(),
                    id,
                    leg.role,
                    owner.id.to_string(),
                    leg.seq,
                    leg.currency,
                    leg.amount_minor,
                    leg.base_minor,
                ],
            )?;
        }
        Ok(())
    })
}

pub(super) fn insert_reversal(
    tx: &mut SqliteBusinessTx<'_>,
    reversal: &StoredReversal,
) -> Result<()> {
    execute(
        tx.connection(),
        "INSERT INTO fin_reversal(id, settlement_id, cause, reason, effective_on, created_at,
            audit_seq) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
        params![
            reversal.id.to_string(),
            reversal.settlement.0.to_string(),
            reversal.cause,
            reversal.reason,
            reversal.effective_on.to_string(),
            reversal.created_at.to_rfc3339(),
            reversal.audit_seq.0,
        ],
    )?;
    Ok(())
}

pub(super) fn insert_share_adjustments(
    tx: &mut SqliteBusinessTx<'_>,
    adjustments: &[StoredShareAdjustment],
) -> Result<()> {
    tx.atomically(|database| {
        for adjustment in adjustments {
            execute(
                database,
                "INSERT INTO fin_share_adjustment(id, leg_id, reversal_id, base_delta_minor,
                    difference_delta_minor, effective_on, created_at, audit_seq)
                    VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
                params![
                    adjustment.id.to_string(),
                    adjustment.leg.to_string(),
                    adjustment.reversal.to_string(),
                    adjustment.base_delta_minor,
                    adjustment.difference_delta_minor,
                    adjustment.effective_on.to_string(),
                    adjustment.created_at.to_rfc3339(),
                    adjustment.audit_seq.0,
                ],
            )?;
        }
        Ok(())
    })
}

/// The legs of one settlement, the target first.
pub(super) fn settlement_legs(
    tx: &mut SqliteBusinessTx<'_>,
    id: SettlementId,
) -> Result<Vec<StoredLeg>> {
    let query = format!(
        "{LEG} FROM fin_settlement_leg l WHERE l.settlement_id = ?1
            ORDER BY l.role = 'source'"
    );
    select(tx.connection(), &query, params![id.0.to_string()], leg_row)
}

pub(super) fn settlement_row(row: &Row<'_>) -> Result<StoredSettlement> {
    Ok(StoredSettlement {
        id: SettlementId(record_id(row, "id")?),
        kind: get(row, "kind")?,
        client: ClientId(record_id(row, "client_id")?),
        effective_on: parsed(row, "effective_on", CivilDate::parse)?,
        base_currency: get(row, "base_currency")?,
        difference_kind: get(row, "difference_kind")?,
        difference_minor: get(row, "difference_minor")?,
        implied_rate: get(row, "implied_rate")?,
        policy: get(row, "policy")?,
        reason: get(row, "reason")?,
        created_at: timestamp(row, "created_at")?,
        audit_seq: AuditSeq(get(row, "audit_seq")?),
        legs: Vec::new(),
    })
}

pub(super) fn reversal_row(row: &Row<'_>) -> Result<StoredReversal> {
    Ok(StoredReversal {
        id: record_id(row, "id")?,
        settlement: SettlementId(record_id(row, "settlement_id")?),
        cause: get(row, "cause")?,
        reason: get(row, "reason")?,
        effective_on: parsed(row, "effective_on", CivilDate::parse)?,
        created_at: timestamp(row, "created_at")?,
        audit_seq: AuditSeq(get(row, "audit_seq")?),
    })
}

pub(super) fn adjustment_row(row: &Row<'_>) -> Result<StoredShareAdjustment> {
    Ok(StoredShareAdjustment {
        id: record_id(row, "id")?,
        leg: record_id(row, "leg_id")?,
        reversal: record_id(row, "reversal_id")?,
        base_delta_minor: get(row, "base_delta_minor")?,
        difference_delta_minor: get(row, "difference_delta_minor")?,
        effective_on: parsed(row, "effective_on", CivilDate::parse)?,
        created_at: timestamp(row, "created_at")?,
        audit_seq: AuditSeq(get(row, "audit_seq")?),
    })
}

fn leg_row(row: &Row<'_>) -> Result<StoredLeg> {
    let record = if let Some(id) = optional_id(row, "invoice_id")? {
        LedgerRef::Invoice(InvoiceId(id))
    } else if let Some(id) = optional_id(row, "credit_note_id")? {
        LedgerRef::CreditNote(CreditNoteId(id))
    } else if let Some(id) = optional_id(row, "payment_id")? {
        LedgerRef::Payment(PaymentId(id))
    } else {
        LedgerRef::Refund(RefundId(record_id(row, "refund_id")?))
    };
    Ok(StoredLeg {
        id: record_id(row, "id")?,
        role: get(row, "role")?,
        record,
        seq: get(row, "seq")?,
        currency: get(row, "currency")?,
        amount_minor: get(row, "amount_minor")?,
        base_minor: get(row, "base_minor")?,
    })
}

/// Every leg of one ledger in position order, each with what happened to it.
fn ledger_legs(tx: &mut SqliteBusinessTx<'_>, owner: &Owner) -> Result<Vec<StoredLedgerLeg>> {
    let query = format!(
        "{LEG}, s.id AS settlement_id, s.kind, s.effective_on FROM fin_settlement_leg l
            JOIN fin_settlement s ON s.id = l.settlement_id
            WHERE l.{} = ?1 ORDER BY l.seq",
        owner.link
    );
    let key = params![owner.id.to_string()];
    let mut legs = select(tx.connection(), &query, key, |row| {
        Ok(StoredLedgerLeg {
            leg: leg_row(row)?,
            settlement: SettlementId(record_id(row, "settlement_id")?),
            kind: get(row, "kind")?,
            effective_on: parsed(row, "effective_on", CivilDate::parse)?,
            reversal: None,
            adjustments: Vec::new(),
        })
    })?;
    let reversal = format!("{REVERSAL} WHERE r.settlement_id = ?1");
    let adjustments = format!("{ADJUSTMENT} WHERE a.leg_id = ?1 ORDER BY a.audit_seq, a.rowid");
    for entry in &mut legs {
        let settlement = params![entry.settlement.0.to_string()];
        entry.reversal = first(tx.connection(), &reversal, settlement, reversal_row)?;
        let leg = params![entry.leg.id.to_string()];
        entry.adjustments = select(tx.connection(), &adjustments, leg, adjustment_row)?;
    }
    Ok(legs)
}
