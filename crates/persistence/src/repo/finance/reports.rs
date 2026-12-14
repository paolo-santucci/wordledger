//! The repository of [`wl_application::FinanceReportTx`]. It selects rows by
//! date and client and sums nothing.

use rusqlite::{named_params, params};
use wl_application::{
    AuditSeq, CashKind, DifferencePosition, StoredCash, StoredDocument, StoredSettlement,
    StoredSettlementRow,
};
use wl_backend_api::{
    BackendError, ClientId, CreditNoteId, InvoiceId, RecordId, Result, SettlementId,
};
use wl_domain::CivilDate;

use super::cash::{CashTable, cash_query, cash_row, cash_table};
use super::credits::credit_note;
use super::invoices::{get, invoice, parsed, record_id, select};
use super::ledger::{
    ADJUSTMENT, REVERSAL, SETTLEMENT, adjustment_row, reversal_row, settlement, settlement_legs,
    settlement_row,
};
use crate::SqliteBusinessTx;

/// The invoices, then the credit notes, issued in the period, void ones
/// included. Each group is ordered by issue date.
pub(super) fn documents_in(
    tx: &mut SqliteBusinessTx<'_>,
    from: CivilDate,
    to: CivilDate,
    client: Option<ClientId>,
) -> Result<Vec<StoredDocument>> {
    documents(
        tx,
        "issue_on BETWEEN :from AND :to",
        from.to_string(),
        to,
        client,
    )
}

/// The payments, then the refunds, that the period touches: received or paid in
/// it, or with a fee or a reversal dated in it. The caller applies each date.
pub(super) fn movements_in(
    tx: &mut SqliteBusinessTx<'_>,
    from: CivilDate,
    to: CivilDate,
    client: Option<ClientId>,
) -> Result<Vec<StoredCash>> {
    let mut found = Vec::new();
    for kind in [CashKind::Payment, CashKind::Refund] {
        let CashTable { date, link, .. } = cash_table(kind);
        let query = format!(
            "{} WHERE (:client IS NULL OR d.client_id = :client)
                AND (d.{date} BETWEEN :from AND :to
                    OR EXISTS (SELECT 1 FROM fin_bank_fee f
                        WHERE f.{link} = d.id AND f.fee_on BETWEEN :from AND :to)
                    OR EXISTS (SELECT 1 FROM fin_cash_reversal r
                        WHERE r.{link} = d.id AND r.effective_on BETWEEN :from AND :to))
                ORDER BY d.created_at, d.id",
            cash_query(kind)
        );
        found.extend(select(
            tx.connection(),
            &query,
            named_params! {
                ":from": from.to_string(),
                ":to": to.to_string(),
                ":client": client.map(|client| client.0.to_string()),
            },
            |row| cash_row(row, kind),
        )?);
    }
    Ok(found)
}

/// Postings, then reversals, then share adjustments, each dated in the period by
/// its own effective date.
pub(super) fn settlement_rows_in(
    tx: &mut SqliteBusinessTx<'_>,
    from: CivilDate,
    to: CivilDate,
    client: Option<ClientId>,
) -> Result<Vec<StoredSettlementRow>> {
    let parameters = named_params! {
        ":from": from.to_string(),
        ":to": to.to_string(),
        ":client": client.map(|client| client.0.to_string()),
    };
    let dated = |column: &str| {
        format!(
            "WHERE {column}.effective_on BETWEEN :from AND :to
                AND (:client IS NULL OR s.client_id = :client)
                ORDER BY {column}.effective_on, {column}.audit_seq, {column}.id"
        )
    };

    let query = format!("{SETTLEMENT} {}", dated("s"));
    let postings = select(tx.connection(), &query, parameters, settlement_row)?;
    let query = format!(
        "{REVERSAL} JOIN fin_settlement s ON s.id = r.settlement_id {}",
        dated("r")
    );
    let reversals = select(tx.connection(), &query, parameters, reversal_row)?;
    let query = format!(
        "{} JOIN fin_settlement_leg l ON l.id = a.leg_id
            JOIN fin_settlement s ON s.id = l.settlement_id {}",
        ADJUSTMENT.replace("a.id,", "a.id, l.settlement_id,"),
        dated("a")
    );
    let adjustments = select(tx.connection(), &query, parameters, |row| {
        Ok((
            SettlementId(record_id(row, "settlement_id")?),
            adjustment_row(row)?,
        ))
    })?;

    let mut rows = Vec::new();
    for mut posting in postings {
        posting.legs = settlement_legs(tx, posting.id)?;
        rows.push(StoredSettlementRow::Posting(posting));
    }
    for reversal in reversals {
        let of = posted(tx, reversal.settlement)?;
        rows.push(StoredSettlementRow::Reversal { reversal, of });
    }
    for (id, adjustment) in adjustments {
        let of = posted(tx, id)?;
        rows.push(StoredSettlementRow::Adjustment { adjustment, of });
    }
    Ok(rows)
}

/// One position of a posting or of what a reversal changed of a settlement,
/// selected in the order of its fields. An empty reversal is the posting. The
/// date of a reversal is that of its adjustments; no amount is added up here.
const POSITIONS: &str = "SELECT effective_on, audit_seq, settlement_id, reversal_id FROM (
    SELECT s.effective_on, s.audit_seq, s.id AS settlement_id, '' AS reversal_id
        FROM fin_settlement s
        WHERE s.effective_on BETWEEN :from AND :to
            AND (:client IS NULL OR s.client_id = :client)
            AND s.difference_kind = :kind
    UNION ALL
    SELECT min(a.effective_on), r.audit_seq, s.id, r.id
        FROM fin_share_adjustment a
        JOIN fin_settlement_leg l ON l.id = a.leg_id
        JOIN fin_settlement s ON s.id = l.settlement_id
        JOIN fin_reversal r ON r.id = a.reversal_id
        WHERE a.effective_on BETWEEN :from AND :to
            AND a.difference_delta_minor IS NOT NULL
            AND (:client IS NULL OR s.client_id = :client)
            AND s.difference_kind = :kind
        GROUP BY s.id, r.id)
    WHERE (effective_on, audit_seq, settlement_id, reversal_id)
        > (:after_on, :after_seq, :after_settlement, :after_reversal)
    ORDER BY effective_on, audit_seq, settlement_id, reversal_id LIMIT :limit";

pub(super) fn difference_positions(
    tx: &mut SqliteBusinessTx<'_>,
    kind: &str,
    from: CivilDate,
    to: CivilDate,
    client: Option<ClientId>,
    after: Option<&DifferencePosition>,
    limit: u16,
) -> Result<Vec<DifferencePosition>> {
    let text = |id: Option<RecordId>| id.map(|id| id.to_string()).unwrap_or_default();
    let parameters = named_params! {
        ":kind": kind,
        ":from": from.to_string(),
        ":to": to.to_string(),
        ":client": client.map(|client| client.0.to_string()),
        // Every date sorts after the empty text.
        ":after_on": after.map(|at| at.effective_on.to_string()).unwrap_or_default(),
        ":after_seq": after.map_or(0, |at| at.audit_seq.0),
        ":after_settlement": text(after.map(|at| at.settlement.0)),
        ":after_reversal": text(after.and_then(|at| at.reversal)),
        ":limit": limit,
    };
    select(tx.connection(), POSITIONS, parameters, |row| {
        let reversal: String = get(row, "reversal_id")?;
        Ok(DifferencePosition {
            effective_on: parsed(row, "effective_on", CivilDate::parse)?,
            audit_seq: AuditSeq(get(row, "audit_seq")?),
            settlement: SettlementId(record_id(row, "settlement_id")?),
            reversal: (!reversal.is_empty())
                .then(|| record_id(row, "reversal_id"))
                .transpose()?,
        })
    })
}

/// The posting at `at`, or its reversal followed by the share adjustments that
/// the reversal made on the settlement, in date order.
pub(super) fn difference_rows(
    tx: &mut SqliteBusinessTx<'_>,
    at: &DifferencePosition,
) -> Result<Vec<StoredSettlementRow>> {
    let of = posted(tx, at.settlement)?;
    let Some(id) = at.reversal else {
        return Ok(vec![StoredSettlementRow::Posting(of)]);
    };
    let query = format!("{REVERSAL} WHERE r.id = ?1");
    let found = select(
        tx.connection(),
        &query,
        params![id.to_string()],
        reversal_row,
    )?;
    let reversal = found
        .into_iter()
        .next()
        .ok_or(BackendError::DatasetDamaged)?;
    let query = format!(
        "{ADJUSTMENT} JOIN fin_settlement_leg l ON l.id = a.leg_id
            WHERE a.reversal_id = ?1 AND l.settlement_id = ?2
            ORDER BY a.effective_on, a.audit_seq, a.id"
    );
    let parameters = params![id.to_string(), at.settlement.0.to_string()];
    let adjustments = select(tx.connection(), &query, parameters, adjustment_row)?;

    let reversed = posted(tx, reversal.settlement)?;
    let mut rows = vec![StoredSettlementRow::Reversal {
        reversal,
        of: reversed,
    }];
    rows.extend(adjustments.into_iter().map(|adjustment| {
        let of = of.clone();
        StoredSettlementRow::Adjustment { adjustment, of }
    }));
    Ok(rows)
}

/// The documents issued by `as_of` and not void at that date: invoices, then
/// credit notes. Whether anything is still open on them is the caller's to
/// compute.
pub(super) fn open_documents(
    tx: &mut SqliteBusinessTx<'_>,
    as_of: CivilDate,
    client: Option<ClientId>,
) -> Result<Vec<StoredDocument>> {
    let open = "issue_on BETWEEN :from AND :to
        AND (status = 'issued' OR (status = 'void' AND voided_on > :to))";
    // A civil date sorts after the empty text, so this has no lower bound.
    documents(tx, open, String::new(), as_of, client)
}

/// The documents that meet `condition`, read by the repository of each kind.
fn documents(
    tx: &mut SqliteBusinessTx<'_>,
    condition: &str,
    from: String,
    to: CivilDate,
    client: Option<ClientId>,
) -> Result<Vec<StoredDocument>> {
    let parameters = named_params! {
        ":from": from,
        ":to": to.to_string(),
        ":client": client.map(|client| client.0.to_string()),
    };
    let ids = |database: &rusqlite::Connection, table: &str| {
        let query = format!(
            "SELECT id FROM {table} WHERE {condition}
                AND (:client IS NULL OR client_id = :client)
                ORDER BY issue_on, created_at, id"
        );
        select(database, &query, parameters, |row| record_id(row, "id"))
    };
    let invoices = ids(tx.connection(), "fin_invoice")?;
    let credit_notes = ids(tx.connection(), "fin_credit_note")?;

    let mut found = Vec::new();
    for id in invoices {
        let stored = invoice(tx, InvoiceId(id))?.ok_or(BackendError::DatasetDamaged)?;
        found.push(StoredDocument::Invoice(Box::new(stored)));
    }
    for id in credit_notes {
        let stored = credit_note(tx, CreditNoteId(id))?.ok_or(BackendError::DatasetDamaged)?;
        found.push(StoredDocument::CreditNote(Box::new(stored)));
    }
    Ok(found)
}

/// The settlement that a reversal or an adjustment belongs to.
fn posted(tx: &mut SqliteBusinessTx<'_>, id: SettlementId) -> Result<StoredSettlement> {
    settlement(tx, id)?.ok_or(BackendError::DatasetDamaged)
}
