//! The repository of [`wl_application::LegacyFinanceTx`]: the schema-3 invoices
//! and payments, read as they were stored. Nothing here writes.

use rusqlite::{Row, named_params, params};
use wl_application::{
    LegacyOwner, StoredLegacyAllocation, StoredLegacyInvoice, StoredLegacyLine,
    StoredLegacyPayment, query::Keyset,
};
use wl_backend_api::{ClientId, JobId, LegacyInvoiceId, LegacyPaymentId, Result};
use wl_domain::{CivilDate, HumanCode};

use super::invoices::{
    after_values, first, get, optional_id, parsed, record_id, select, timestamp,
};
use crate::SqliteBusinessTx;

const INVOICE: &str = "SELECT id, code, client_id, status, currency, issue_date, total_minor,
    base_currency, base_total_minor, fx_rate, created_at, revision FROM invoice";

const PAYMENT: &str = "SELECT id, code, client_id, currency, amount_minor, received_on,
    fee_kind, fee_minor, created_at, revision FROM payment";

/// The filter and order of both lists: by creation then id, the keyset key being
/// the creation timestamp.
const PAGE: &str = "WHERE (created_at, id) > (:after_key, :after_id)
    AND (:client IS NULL OR client_id = :client)
    ORDER BY created_at, id LIMIT :limit";

/// The lines of the schema-3 invoices that are not void. Unknown status codes
/// still bill their jobs.
pub(super) const BILLING: &str = "FROM invoice_line l JOIN invoice i ON i.id = l.invoice_id
    WHERE i.status <> 'void'";

pub(super) fn legacy_invoice(
    tx: &mut SqliteBusinessTx<'_>,
    id: LegacyInvoiceId,
) -> Result<Option<StoredLegacyInvoice>> {
    let query = format!("{INVOICE} WHERE id = ?1");
    let key = params![id.0.to_string()];
    first(tx.connection(), &query, key, invoice_row)
}

pub(super) fn legacy_lines(
    tx: &mut SqliteBusinessTx<'_>,
    id: LegacyInvoiceId,
) -> Result<Vec<StoredLegacyLine>> {
    select(
        tx.connection(),
        "SELECT line_no, job_id, description, quantity, unit_price_minor, amount_minor
            FROM invoice_line WHERE invoice_id = ?1 ORDER BY line_no",
        params![id.0.to_string()],
        |row| {
            Ok(StoredLegacyLine {
                position: get(row, "line_no")?,
                job: optional_id(row, "job_id")?.map(JobId),
                description: get(row, "description")?,
                quantity: get(row, "quantity")?,
                unit_price_minor: get(row, "unit_price_minor")?,
                amount_minor: get(row, "amount_minor")?,
            })
        },
    )
}

pub(super) fn legacy_allocations(
    tx: &mut SqliteBusinessTx<'_>,
    owner: LegacyOwner,
) -> Result<Vec<StoredLegacyAllocation>> {
    let (column, id) = match owner {
        LegacyOwner::Invoice(invoice) => ("invoice_id", invoice.0),
        LegacyOwner::Payment(payment) => ("payment_id", payment.0),
    };
    let query = format!(
        "SELECT id, payment_id, invoice_id, currency, amount_minor, base_amount_minor
            FROM allocation WHERE {column} = ?1 ORDER BY created_at, id"
    );
    select(tx.connection(), &query, params![id.to_string()], |row| {
        Ok(StoredLegacyAllocation {
            id: record_id(row, "id")?,
            payment: LegacyPaymentId(record_id(row, "payment_id")?),
            invoice: LegacyInvoiceId(record_id(row, "invoice_id")?),
            currency: get(row, "currency")?,
            amount_minor: get(row, "amount_minor")?,
            base_amount_minor: get(row, "base_amount_minor")?,
        })
    })
}

pub(super) fn legacy_payment(
    tx: &mut SqliteBusinessTx<'_>,
    id: LegacyPaymentId,
) -> Result<Option<StoredLegacyPayment>> {
    let query = format!("{PAYMENT} WHERE id = ?1");
    let key = params![id.0.to_string()];
    first(tx.connection(), &query, key, payment_row)
}

pub(super) fn list_legacy_invoices(
    tx: &mut SqliteBusinessTx<'_>,
    client: Option<ClientId>,
    after: Option<&Keyset>,
    limit: u16,
) -> Result<Vec<StoredLegacyInvoice>> {
    page(tx, INVOICE, client, after, limit, invoice_row)
}

pub(super) fn list_legacy_payments(
    tx: &mut SqliteBusinessTx<'_>,
    client: Option<ClientId>,
    after: Option<&Keyset>,
    limit: u16,
) -> Result<Vec<StoredLegacyPayment>> {
    page(tx, PAYMENT, client, after, limit, payment_row)
}

/// In the creation order of the invoices, each once.
pub(super) fn legacy_billing(
    tx: &mut SqliteBusinessTx<'_>,
    job: JobId,
) -> Result<Vec<LegacyInvoiceId>> {
    let query = format!(
        "SELECT i.id {BILLING} AND l.job_id = ?1 GROUP BY i.id ORDER BY i.created_at, i.id"
    );
    select(tx.connection(), &query, params![job.0.to_string()], |row| {
        record_id(row, "id").map(LegacyInvoiceId)
    })
}

/// In job id order; `after` is the last job of the previous page.
pub(super) fn duplicate_billed_jobs(
    tx: &mut SqliteBusinessTx<'_>,
    after: Option<JobId>,
    limit: u16,
) -> Result<Vec<(JobId, Vec<LegacyInvoiceId>)>> {
    // A job id sorts after the empty text.
    let query = format!(
        "SELECT l.job_id {BILLING} AND l.job_id > ?1 GROUP BY l.job_id
            HAVING count(DISTINCT i.id) > 1 ORDER BY l.job_id LIMIT ?2"
    );
    let after = after.map(|job| job.0.to_string()).unwrap_or_default();
    let jobs = select(tx.connection(), &query, params![after, limit], |row| {
        record_id(row, "job_id").map(JobId)
    })?;
    jobs.into_iter()
        .map(|job| Ok((job, legacy_billing(tx, job)?)))
        .collect()
}

fn page<T>(
    tx: &mut SqliteBusinessTx<'_>,
    rows: &str,
    client: Option<ClientId>,
    after: Option<&Keyset>,
    limit: u16,
    read: fn(&Row<'_>) -> Result<T>,
) -> Result<Vec<T>> {
    let query = format!("{rows} {PAGE}");
    let (after_key, after_id) = after_values(after);
    select(
        tx.connection(),
        &query,
        named_params! {
            ":after_key": after_key,
            ":after_id": after_id,
            ":client": client.map(|client| client.0.to_string()),
            ":limit": limit,
        },
        read,
    )
}

fn invoice_row(row: &Row<'_>) -> Result<StoredLegacyInvoice> {
    Ok(StoredLegacyInvoice {
        id: LegacyInvoiceId(record_id(row, "id")?),
        code: parsed(row, "code", HumanCode::parse)?,
        client: ClientId(record_id(row, "client_id")?),
        status: get(row, "status")?,
        currency: get(row, "currency")?,
        issue_on: parsed(row, "issue_date", CivilDate::parse)?,
        total_minor: get(row, "total_minor")?,
        base_currency: get(row, "base_currency")?,
        base_total_minor: get(row, "base_total_minor")?,
        fx_rate: get(row, "fx_rate")?,
        created_at: timestamp(row, "created_at")?,
        revision: get(row, "revision")?,
    })
}

fn payment_row(row: &Row<'_>) -> Result<StoredLegacyPayment> {
    Ok(StoredLegacyPayment {
        id: LegacyPaymentId(record_id(row, "id")?),
        code: parsed(row, "code", HumanCode::parse)?,
        client: ClientId(record_id(row, "client_id")?),
        currency: get(row, "currency")?,
        amount_minor: get(row, "amount_minor")?,
        received_on: parsed(row, "received_on", CivilDate::parse)?,
        fee_kind: get(row, "fee_kind")?,
        fee_minor: get(row, "fee_minor")?,
        created_at: timestamp(row, "created_at")?,
        revision: get(row, "revision")?,
    })
}
