//! The repository of [`wl_application::CreditTx`].

use rusqlite::{Row, named_params, params};
use wl_application::{
    CreditIssueStamp, CreditVoidStamp, StoredCreditLine, StoredCreditNote, StoredCreditSplit,
    query::Keyset,
};
use wl_backend_api::{ClientId, CreditNoteId, CreditNoteQuery, InvoiceId, InvoiceLineId, Result};
use wl_domain::{CodeSet, HumanCode};

use super::invoices::{
    Document, after_values, execute, first, get, parsed, posting, record_id, require_draft, select,
    timestamp, void,
};
use crate::SqliteBusinessTx;

const CREDIT_NOTE: &str = "SELECT d.id, d.code, d.invoice_id, d.client_id, d.status, d.scope,
    d.currency, d.notes, d.number_id, n.number AS number_text, d.issue_on, d.issued_at, d.scale,
    d.base_currency, d.base_scale, d.fx_snapshot_id, d.lines_total_minor, d.net_minor,
    d.tax_basis_minor, d.tax_total_minor, d.total_minor, d.base_total_minor, d.calc_policy,
    d.reduction_minor, d.refundable_minor, d.credit_seq, d.ledger_seq, d.voided_on, d.voided_at,
    d.void_reason, d.created_at, d.revision
    FROM fin_credit_note d LEFT JOIN fin_document_number n ON n.id = d.number_id";

pub(super) fn credit_note(
    tx: &mut SqliteBusinessTx<'_>,
    id: CreditNoteId,
) -> Result<Option<StoredCreditNote>> {
    let query = format!("{CREDIT_NOTE} WHERE d.id = ?1");
    let key = params![id.0.to_string()];
    first(tx.connection(), &query, key, credit_row)
}

/// In the position order of the invoice lines they reduce.
pub(super) fn credit_lines(
    tx: &mut SqliteBusinessTx<'_>,
    id: CreditNoteId,
) -> Result<Vec<StoredCreditLine>> {
    select(
        tx.connection(),
        "SELECT c.id, c.credit_note_id, c.invoice_line_id, c.amount_minor
            FROM fin_credit_note_line c JOIN fin_invoice_line l ON l.id = c.invoice_line_id
            WHERE c.credit_note_id = ?1 ORDER BY l.position, c.id",
        params![id.0.to_string()],
        |row| {
            Ok(StoredCreditLine {
                id: record_id(row, "id")?,
                credit_note: CreditNoteId(record_id(row, "credit_note_id")?),
                invoice_line: InvoiceLineId(record_id(row, "invoice_line_id")?),
                amount_minor: get(row, "amount_minor")?,
            })
        },
    )
}

/// Every credit note of the invoice, in any status, in creation order.
pub(super) fn credits_of_invoice(
    tx: &mut SqliteBusinessTx<'_>,
    invoice: InvoiceId,
) -> Result<Vec<StoredCreditNote>> {
    let query = format!("{CREDIT_NOTE} WHERE d.invoice_id = ?1 ORDER BY d.created_at, d.id");
    let key = params![invoice.0.to_string()];
    select(tx.connection(), &query, key, credit_row)
}

/// Ordered by creation then id; the keyset key is the creation timestamp.
pub(super) fn list_credit_notes(
    tx: &mut SqliteBusinessTx<'_>,
    filter: &CreditNoteQuery,
    after: Option<&Keyset>,
    limit: u16,
) -> Result<Vec<StoredCreditNote>> {
    let query = format!(
        "{CREDIT_NOTE} WHERE (d.created_at, d.id) > (:after_key, :after_id)
            AND (:client IS NULL OR d.client_id = :client)
            AND (:status IS NULL OR d.status = :status)
            ORDER BY d.created_at, d.id LIMIT :limit"
    );
    let (after_key, after_id) = after_values(after);
    select(
        tx.connection(),
        &query,
        named_params! {
            ":after_key": after_key,
            ":after_id": after_id,
            ":client": filter.client.map(|client| client.0.to_string()),
            ":status": filter.status.map(CodeSet::code),
            ":limit": limit,
        },
        credit_row,
    )
}

pub(super) fn insert_credit_draft(
    tx: &mut SqliteBusinessTx<'_>,
    draft: &StoredCreditNote,
) -> Result<()> {
    execute(
        tx.connection(),
        "INSERT INTO fin_credit_note(id, code, invoice_id, client_id, status, scope, currency,
            notes, ledger_seq, created_at, revision)
            VALUES (?1, ?2, ?3, ?4, 'draft', ?5, ?6, ?7, ?8, ?9, ?10)",
        params![
            draft.id.0.to_string(),
            draft.code.as_str(),
            draft.invoice.0.to_string(),
            draft.client.0.to_string(),
            draft.scope,
            draft.currency,
            draft.notes,
            draft.ledger_seq,
            draft.created_at.to_rfc3339(),
            draft.revision,
        ],
    )?;
    Ok(())
}

/// The invoice a credit note corrects never changes.
pub(super) fn update_credit_header(
    tx: &mut SqliteBusinessTx<'_>,
    draft: &StoredCreditNote,
) -> Result<()> {
    let key = draft.id.0.to_string();
    require_draft(tx.connection(), Document::CreditNote, &key)?;
    execute(
        tx.connection(),
        "UPDATE fin_credit_note SET client_id = ?2, scope = ?3, currency = ?4, notes = ?5
            WHERE id = ?1",
        params![
            key,
            draft.client.0.to_string(),
            draft.scope,
            draft.currency,
            draft.notes,
        ],
    )?;
    Ok(())
}

pub(super) fn replace_credit_lines(
    tx: &mut SqliteBusinessTx<'_>,
    credit_note: CreditNoteId,
    lines: &[StoredCreditLine],
) -> Result<()> {
    let key = credit_note.0.to_string();
    require_draft(tx.connection(), Document::CreditNote, &key)?;
    tx.atomically(|database| {
        execute(
            database,
            "DELETE FROM fin_credit_note_line WHERE credit_note_id = ?1",
            params![key],
        )?;
        for line in lines {
            execute(
                database,
                "INSERT INTO fin_credit_note_line(id, credit_note_id, invoice_line_id,
                    amount_minor) VALUES (?1, ?2, ?3, ?4)",
                params![
                    line.id.to_string(),
                    key,
                    line.invoice_line.0.to_string(),
                    line.amount_minor,
                ],
            )?;
        }
        Ok(())
    })
}

pub(super) fn delete_credit_draft(tx: &mut SqliteBusinessTx<'_>, id: CreditNoteId) -> Result<()> {
    let key = id.0.to_string();
    require_draft(tx.connection(), Document::CreditNote, &key)?;
    tx.atomically(|database| {
        for statement in [
            "DELETE FROM fin_component WHERE credit_note_id = ?1",
            "DELETE FROM fin_credit_note_line WHERE credit_note_id = ?1",
            "DELETE FROM fin_credit_note WHERE id = ?1",
        ] {
            execute(database, statement, params![key])?;
        }
        Ok(())
    })
}

pub(super) fn mark_credit_issued(
    tx: &mut SqliteBusinessTx<'_>,
    stamp: &CreditIssueStamp,
) -> Result<bool> {
    let key = stamp.credit_note.0.to_string();
    let posting = &stamp.posting;
    let split = &stamp.split;
    tx.atomically(|database| {
        let changed = execute(
            database,
            "UPDATE fin_credit_note SET status = 'issued', number_id = ?2, issue_on = ?3,
                issued_at = ?4, scale = ?5, base_currency = ?6, base_scale = ?7,
                fx_snapshot_id = ?8, lines_total_minor = ?9, net_minor = ?10,
                tax_basis_minor = ?11, tax_total_minor = ?12, total_minor = ?13,
                base_total_minor = ?14, calc_policy = ?15, reduction_minor = ?16,
                refundable_minor = ?17, credit_seq = ?18
                WHERE id = ?1 AND status = 'draft'",
            params![
                key,
                posting.number.id.to_string(),
                posting.issue_on.to_string(),
                posting.issued_at.to_rfc3339(),
                posting.scale,
                posting.base_currency,
                posting.base_scale,
                posting.fx_snapshot.map(|snapshot| snapshot.to_string()),
                posting.lines_total_minor,
                posting.net_minor,
                posting.tax_basis_minor,
                posting.tax_total_minor,
                posting.total_minor,
                posting.base_total_minor,
                posting.calc_policy,
                split.reduction_minor,
                split.refundable_minor,
                split.credit_seq,
            ],
        )?;
        if changed != 1 {
            return Ok(false);
        }
        execute(
            database,
            "UPDATE fin_invoice SET credit_seq = max(credit_seq, ?2)
                WHERE id = (SELECT invoice_id FROM fin_credit_note WHERE id = ?1)",
            params![key, split.credit_seq],
        )?;
        Ok(true)
    })
}

pub(super) fn mark_credit_void(
    tx: &mut SqliteBusinessTx<'_>,
    stamp: &CreditVoidStamp,
) -> Result<bool> {
    let changed = execute(
        tx.connection(),
        "UPDATE fin_credit_note SET status = 'void', voided_on = ?2, voided_at = ?3,
            void_reason = ?4 WHERE id = ?1 AND status = 'issued'",
        params![
            stamp.credit_note.0.to_string(),
            stamp.void.voided_on.to_string(),
            stamp.void.voided_at.to_rfc3339(),
            stamp.void.reason,
        ],
    )?;
    Ok(changed == 1)
}

pub(super) fn bump_credit(
    tx: &mut SqliteBusinessTx<'_>,
    id: CreditNoteId,
    expected: i64,
) -> Result<bool> {
    let changed = execute(
        tx.connection(),
        "UPDATE fin_credit_note SET revision = revision + 1 WHERE id = ?1 AND revision = ?2",
        params![id.0.to_string(), expected],
    )?;
    Ok(changed == 1)
}

fn credit_row(row: &Row<'_>) -> Result<StoredCreditNote> {
    Ok(StoredCreditNote {
        id: CreditNoteId(record_id(row, "id")?),
        code: parsed(row, "code", HumanCode::parse)?,
        invoice: InvoiceId(record_id(row, "invoice_id")?),
        client: ClientId(record_id(row, "client_id")?),
        status: get(row, "status")?,
        scope: get(row, "scope")?,
        currency: get(row, "currency")?,
        notes: get(row, "notes")?,
        posting: posting(row)?,
        split: split(row)?,
        ledger_seq: get(row, "ledger_seq")?,
        void: void(row)?,
        created_at: timestamp(row, "created_at")?,
        revision: get(row, "revision")?,
    })
}

fn split(row: &Row<'_>) -> Result<Option<StoredCreditSplit>> {
    let Some(credit_seq) = get::<Option<i64>>(row, "credit_seq")? else {
        return Ok(None);
    };
    Ok(Some(StoredCreditSplit {
        reduction_minor: get(row, "reduction_minor")?,
        refundable_minor: get(row, "refundable_minor")?,
        credit_seq,
    }))
}
