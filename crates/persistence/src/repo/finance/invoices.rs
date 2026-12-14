//! The repository of [`wl_application::InvoiceTx`], with the row helpers that
//! the other document, numbering and rate repositories share. Reads return
//! stored values as they are: status and kind codes stay text, and nothing is
//! summed in SQL.

use rusqlite::{Connection, OptionalExtension, Params, Row, named_params, params, types::FromSql};
use wl_application::{
    IssueStamp, StoredClientFacts, StoredComponent, StoredInvoice, StoredInvoiceLine, StoredJob,
    StoredJobBilling, StoredNumberRef, StoredPosting, StoredVoid, VoidStamp, WorkTx, query::Keyset,
};
use wl_backend_api::{
    BackendError, BillableQuery, ClientId, CreditNoteId, DocumentTarget, InvoiceId, InvoiceLineId,
    InvoiceQuery, JobId, Result, RuleViolation,
};
use wl_domain::{CivilDate, CodeSet, DomainError, HumanCode, JobStatus, RecordId, UtcTimestamp};

use super::legacy::BILLING;
use crate::{SqliteBusinessTx, error::sql};

// The posting columns have the same names on invoices and credit notes.
const INVOICE: &str = "SELECT d.id, d.code, d.client_id, d.status, d.currency,
    d.corrects_invoice_id, d.notes, d.due_on, d.number_id, n.number AS number_text, d.issue_on,
    d.issued_at, d.scale, d.base_currency, d.base_scale, d.fx_snapshot_id, d.lines_total_minor,
    d.net_minor, d.tax_basis_minor, d.tax_total_minor, d.total_minor, d.base_total_minor,
    d.calc_policy, d.client_name, d.client_company, d.client_address, d.client_country,
    d.client_vat_id, d.client_tax_code, d.payment_terms_days, d.ledger_seq, d.credit_seq,
    d.voided_on, d.voided_at, d.void_reason, d.created_at, d.revision
    FROM fin_invoice d LEFT JOIN fin_document_number n ON n.id = d.number_id";

pub(super) fn invoice(
    tx: &mut SqliteBusinessTx<'_>,
    id: InvoiceId,
) -> Result<Option<StoredInvoice>> {
    let query = format!("{INVOICE} WHERE d.id = ?1");
    let key = params![id.0.to_string()];
    first(tx.connection(), &query, key, invoice_row)
}

pub(super) fn invoice_lines(
    tx: &mut SqliteBusinessTx<'_>,
    id: InvoiceId,
) -> Result<Vec<StoredInvoiceLine>> {
    select(
        tx.connection(),
        "SELECT id, invoice_id, position, job_id, job_code, description, pricing_mode, rate,
            quantity, unit_kind, unit_name, price_source, amount_minor
            FROM fin_invoice_line WHERE invoice_id = ?1 ORDER BY position",
        params![id.0.to_string()],
        line_row,
    )
}

pub(super) fn components(
    tx: &mut SqliteBusinessTx<'_>,
    owner: DocumentTarget,
) -> Result<Vec<StoredComponent>> {
    let (column, id) = owner_key(owner);
    let query = format!(
        "SELECT id, position, kind, label, percent, fixed_minor, taxable, basis_minor,
            amount_minor, source_component_id
            FROM fin_component WHERE {column} = ?1 ORDER BY position, id"
    );
    select(tx.connection(), &query, params![id], |row| {
        component_row(row, owner)
    })
}

/// Ordered by creation then id; the keyset key is the creation timestamp.
/// An overdue invoice is an issued one: the date and the balance that make it
/// overdue are the caller's to apply.
pub(super) fn list_invoices(
    tx: &mut SqliteBusinessTx<'_>,
    filter: &InvoiceQuery,
    after: Option<&Keyset>,
    limit: u16,
) -> Result<Vec<StoredInvoice>> {
    // Every stored row sorts after the pair of empty strings.
    let query = format!(
        "{INVOICE} WHERE (d.created_at, d.id) > (:after_key, :after_id)
            AND (:client IS NULL OR d.client_id = :client)
            AND (:status IS NULL OR d.status = :status)
            AND (NOT :overdue OR d.status = 'issued')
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
            ":overdue": filter.overdue_only,
            ":limit": limit,
        },
        invoice_row,
    )
}

pub(super) fn insert_invoice_draft(
    tx: &mut SqliteBusinessTx<'_>,
    draft: &StoredInvoice,
) -> Result<()> {
    execute(
        tx.connection(),
        "INSERT INTO fin_invoice(id, code, client_id, status, currency, corrects_invoice_id,
            notes, due_on, ledger_seq, credit_seq, created_at, revision)
            VALUES (?1, ?2, ?3, 'draft', ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)",
        params![
            draft.id.0.to_string(),
            draft.code.as_str(),
            draft.client.0.to_string(),
            draft.currency,
            draft.corrects.map(|original| original.0.to_string()),
            draft.notes,
            draft.due_on.map(|date| date.to_string()),
            draft.ledger_seq,
            draft.credit_seq,
            draft.created_at.to_rfc3339(),
            draft.revision,
        ],
    )?;
    Ok(())
}

/// The reservation of a job follows it to its new line. A job that leaves the
/// draft loses its reservation; a new job gets one from
/// [`insert_job_billing`].
pub(super) fn replace_draft_lines(
    tx: &mut SqliteBusinessTx<'_>,
    invoice: InvoiceId,
    lines: &[StoredInvoiceLine],
) -> Result<()> {
    let key = invoice.0.to_string();
    require_draft(tx.connection(), Document::Invoice, &key)?;
    tx.atomically(|database| {
        let reserved = select(
            database,
            "SELECT job_id, since FROM fin_job_billing WHERE invoice_id = ?1",
            params![key],
            |row| Ok((get::<String>(row, "job_id")?, get::<String>(row, "since")?)),
        )?;
        execute(
            database,
            "DELETE FROM fin_job_billing WHERE invoice_id = ?1",
            params![key],
        )?;
        execute(
            database,
            "DELETE FROM fin_invoice_line WHERE invoice_id = ?1",
            params![key],
        )?;
        for line in lines {
            insert_line(database, &key, line)?;
        }
        for (job, since) in reserved {
            execute(
                database,
                "INSERT INTO fin_job_billing(job_id, invoice_id, line_id, since)
                    SELECT job_id, invoice_id, id, ?3 FROM fin_invoice_line
                    WHERE invoice_id = ?1 AND job_id = ?2",
                params![key, job, since],
            )?;
        }
        Ok(())
    })
}

/// The components of a posted document are refused by the schema triggers.
pub(super) fn replace_components(
    tx: &mut SqliteBusinessTx<'_>,
    owner: DocumentTarget,
    components: &[StoredComponent],
) -> Result<()> {
    let (column, id) = owner_key(owner);
    tx.atomically(|database| {
        let delete = format!("DELETE FROM fin_component WHERE {column} = ?1");
        execute(database, &delete, params![id])?;
        let insert = format!(
            "INSERT INTO fin_component(id, {column}, position, kind, label, percent,
                fixed_minor, taxable, basis_minor, amount_minor, source_component_id)
                VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)"
        );
        for component in components {
            execute(
                database,
                &insert,
                params![
                    component.id.to_string(),
                    id,
                    component.position,
                    component.kind,
                    component.label,
                    component.percent,
                    component.fixed_minor,
                    component.taxable,
                    component.basis_minor,
                    component.amount_minor,
                    component.source.map(|source| source.to_string()),
                ],
            )?;
        }
        Ok(())
    })
}

pub(super) fn update_draft_header(
    tx: &mut SqliteBusinessTx<'_>,
    draft: &StoredInvoice,
) -> Result<()> {
    let key = draft.id.0.to_string();
    require_draft(tx.connection(), Document::Invoice, &key)?;
    execute(
        tx.connection(),
        "UPDATE fin_invoice SET client_id = ?2, currency = ?3, corrects_invoice_id = ?4,
            notes = ?5, due_on = ?6 WHERE id = ?1",
        params![
            key,
            draft.client.0.to_string(),
            draft.currency,
            draft.corrects.map(|original| original.0.to_string()),
            draft.notes,
            draft.due_on.map(|date| date.to_string()),
        ],
    )?;
    Ok(())
}

pub(super) fn delete_draft(tx: &mut SqliteBusinessTx<'_>, id: InvoiceId) -> Result<()> {
    let key = id.0.to_string();
    // The triggers would let the billing of a void invoice go, so ask first.
    require_draft(tx.connection(), Document::Invoice, &key)?;
    tx.atomically(|database| {
        for statement in [
            "DELETE FROM fin_job_billing WHERE invoice_id = ?1",
            "DELETE FROM fin_component WHERE invoice_id = ?1",
            "DELETE FROM fin_invoice_line WHERE invoice_id = ?1",
            "DELETE FROM fin_invoice WHERE id = ?1",
        ] {
            execute(database, statement, params![key])?;
        }
        Ok(())
    })
}

pub(super) fn mark_issued(tx: &mut SqliteBusinessTx<'_>, stamp: &IssueStamp) -> Result<bool> {
    let posting = &stamp.posting;
    let facts = &stamp.client_facts;
    let changed = execute(
        tx.connection(),
        "UPDATE fin_invoice SET status = 'issued', number_id = ?2, issue_on = ?3,
            issued_at = ?4, scale = ?5, base_currency = ?6, base_scale = ?7,
            fx_snapshot_id = ?8, lines_total_minor = ?9, net_minor = ?10, tax_basis_minor = ?11,
            tax_total_minor = ?12, total_minor = ?13, base_total_minor = ?14, calc_policy = ?15,
            due_on = ?16, client_name = ?17, client_company = ?18, client_address = ?19,
            client_country = ?20, client_vat_id = ?21, client_tax_code = ?22,
            payment_terms_days = ?23
            WHERE id = ?1 AND status = 'draft'",
        params![
            stamp.invoice.0.to_string(),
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
            stamp.due_on.to_string(),
            facts.name,
            facts.company,
            facts.address,
            facts.country,
            facts.vat_id,
            facts.tax_code,
            facts.payment_terms_days,
        ],
    )?;
    Ok(changed == 1)
}

pub(super) fn mark_void(tx: &mut SqliteBusinessTx<'_>, stamp: &VoidStamp) -> Result<bool> {
    let changed = execute(
        tx.connection(),
        "UPDATE fin_invoice SET status = 'void', voided_on = ?2, voided_at = ?3,
            void_reason = ?4 WHERE id = ?1 AND status = 'issued'",
        params![
            stamp.invoice.0.to_string(),
            stamp.void.voided_on.to_string(),
            stamp.void.voided_at.to_rfc3339(),
            stamp.void.reason,
        ],
    )?;
    Ok(changed == 1)
}

pub(super) fn bump_invoice(
    tx: &mut SqliteBusinessTx<'_>,
    id: InvoiceId,
    expected: i64,
) -> Result<bool> {
    let changed = execute(
        tx.connection(),
        "UPDATE fin_invoice SET revision = revision + 1 WHERE id = ?1 AND revision = ?2",
        params![id.0.to_string(), expected],
    )?;
    Ok(changed == 1)
}

pub(super) fn job_billing(
    tx: &mut SqliteBusinessTx<'_>,
    job: JobId,
) -> Result<Option<StoredJobBilling>> {
    first(
        tx.connection(),
        "SELECT job_id, invoice_id, line_id, since FROM fin_job_billing WHERE job_id = ?1",
        params![job.0.to_string()],
        |row| {
            Ok(StoredJobBilling {
                job: JobId(record_id(row, "job_id")?),
                invoice: InvoiceId(record_id(row, "invoice_id")?),
                line: InvoiceLineId(record_id(row, "line_id")?),
                since: timestamp(row, "since")?,
            })
        },
    )
}

/// The job is looked up first because a job on an issued invoice would
/// otherwise be reported by its trigger as a posted record. The write
/// transaction is immediate, so no other writer can reserve it in between.
pub(super) fn insert_job_billing(
    tx: &mut SqliteBusinessTx<'_>,
    billing: &StoredJobBilling,
) -> Result<()> {
    if job_billing(tx, billing.job)?.is_some() {
        return Err(BackendError::Rule(RuleViolation::JobAlreadyBilled));
    }
    execute(
        tx.connection(),
        "INSERT INTO fin_job_billing(job_id, invoice_id, line_id, since) VALUES (?1, ?2, ?3, ?4)",
        params![
            billing.job.0.to_string(),
            billing.invoice.0.to_string(),
            billing.line.0.to_string(),
            billing.since.to_rfc3339(),
        ],
    )?;
    Ok(())
}

pub(super) fn delete_job_billing(tx: &mut SqliteBusinessTx<'_>, job: JobId) -> Result<()> {
    execute(
        tx.connection(),
        "DELETE FROM fin_job_billing WHERE job_id = ?1",
        params![job.0.to_string()],
    )?;
    Ok(())
}

/// Ordered by creation then id, like [`list_invoices`]. Each job of the page is
/// read by the work repository, which owns the job row.
pub(super) fn billable_candidates(
    tx: &mut SqliteBusinessTx<'_>,
    filter: &BillableQuery,
    after: Option<&Keyset>,
    limit: u16,
) -> Result<Vec<StoredJob>> {
    candidates(tx, "", filter, after, limit)
}

/// [`billable_candidates`] without the rows that are certain to be excluded.
/// The status is a fixed code, so that the index on status and creation serves
/// both the condition and the order.
pub(super) fn open_billable_candidates(
    tx: &mut SqliteBusinessTx<'_>,
    filter: &BillableQuery,
    after: Option<&Keyset>,
    limit: u16,
) -> Result<Vec<StoredJob>> {
    let open = format!(
        "AND status = '{delivered}' AND cancelled_at IS NULL
            AND NOT EXISTS (SELECT 1 FROM fin_job_billing b WHERE b.job_id = job.id)
            AND NOT EXISTS (SELECT 1 {BILLING} AND l.job_id = job.id)",
        delivered = JobStatus::Delivered.code(),
    );
    candidates(tx, &open, filter, after, limit)
}

/// The jobs of the filter that also meet `condition`, which is SQL of this
/// module and never input.
fn candidates(
    tx: &mut SqliteBusinessTx<'_>,
    condition: &str,
    filter: &BillableQuery,
    after: Option<&Keyset>,
    limit: u16,
) -> Result<Vec<StoredJob>> {
    let (after_key, after_id) = after_values(after);
    let query = format!(
        "SELECT id FROM job WHERE (created_at, id) > (:after_key, :after_id)
            AND (:client IS NULL OR client_id = :client)
            AND (:project IS NULL OR project_id = :project)
            AND (:currency IS NULL OR currency = :currency)
            {condition}
            ORDER BY created_at, id LIMIT :limit"
    );
    let ids = select(
        tx.connection(),
        &query,
        named_params! {
            ":after_key": after_key,
            ":after_id": after_id,
            ":client": filter.client.map(|client| client.0.to_string()),
            ":project": filter.project.map(|project| project.0.to_string()),
            ":currency": filter.currency,
            ":limit": limit,
        },
        |row| record_id(row, "id").map(JobId),
    )?;
    ids.into_iter()
        .map(|id| tx.job(id)?.ok_or(BackendError::DatasetDamaged))
        .collect()
}

fn insert_line(database: &Connection, invoice: &str, line: &StoredInvoiceLine) -> Result<()> {
    execute(
        database,
        "INSERT INTO fin_invoice_line(id, invoice_id, position, job_id, job_code, description,
            pricing_mode, rate, quantity, unit_kind, unit_name, price_source, amount_minor)
            VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13)",
        params![
            line.id.0.to_string(),
            invoice,
            line.position,
            line.job.0.to_string(),
            line.job_code,
            line.description,
            line.pricing_mode,
            line.rate,
            line.quantity,
            line.unit_kind,
            line.unit_name,
            line.price_source,
            line.amount_minor,
        ],
    )?;
    Ok(())
}

fn invoice_row(row: &Row<'_>) -> Result<StoredInvoice> {
    Ok(StoredInvoice {
        id: InvoiceId(record_id(row, "id")?),
        code: parsed(row, "code", HumanCode::parse)?,
        client: ClientId(record_id(row, "client_id")?),
        status: get(row, "status")?,
        currency: get(row, "currency")?,
        corrects: optional_id(row, "corrects_invoice_id")?.map(InvoiceId),
        notes: get(row, "notes")?,
        due_on: optional(row, "due_on", CivilDate::parse)?,
        posting: posting(row)?,
        client_facts: client_facts(row)?,
        void: void(row)?,
        ledger_seq: get(row, "ledger_seq")?,
        credit_seq: get(row, "credit_seq")?,
        created_at: timestamp(row, "created_at")?,
        revision: get(row, "revision")?,
    })
}

fn client_facts(row: &Row<'_>) -> Result<Option<StoredClientFacts>> {
    let Some(name) = get::<Option<String>>(row, "client_name")? else {
        return Ok(None);
    };
    Ok(Some(StoredClientFacts {
        name,
        company: get(row, "client_company")?,
        address: get(row, "client_address")?,
        country: get(row, "client_country")?,
        vat_id: get(row, "client_vat_id")?,
        tax_code: get(row, "client_tax_code")?,
        payment_terms_days: get(row, "payment_terms_days")?,
    }))
}

fn line_row(row: &Row<'_>) -> Result<StoredInvoiceLine> {
    Ok(StoredInvoiceLine {
        id: InvoiceLineId(record_id(row, "id")?),
        invoice: InvoiceId(record_id(row, "invoice_id")?),
        position: get(row, "position")?,
        job: JobId(record_id(row, "job_id")?),
        job_code: get(row, "job_code")?,
        description: get(row, "description")?,
        pricing_mode: get(row, "pricing_mode")?,
        rate: get(row, "rate")?,
        quantity: get(row, "quantity")?,
        unit_kind: get(row, "unit_kind")?,
        unit_name: get(row, "unit_name")?,
        price_source: get(row, "price_source")?,
        amount_minor: get(row, "amount_minor")?,
    })
}

fn component_row(row: &Row<'_>, owner: DocumentTarget) -> Result<StoredComponent> {
    Ok(StoredComponent {
        id: record_id(row, "id")?,
        owner,
        position: get(row, "position")?,
        kind: get(row, "kind")?,
        label: get(row, "label")?,
        percent: get(row, "percent")?,
        fixed_minor: get(row, "fixed_minor")?,
        taxable: get(row, "taxable")?,
        basis_minor: get(row, "basis_minor")?,
        amount_minor: get(row, "amount_minor")?,
        source: optional_id(row, "source_component_id")?,
    })
}

/// The column of `fin_component` that names the owner, and the owner's id.
fn owner_key(owner: DocumentTarget) -> (&'static str, String) {
    match owner {
        DocumentTarget::Invoice(InvoiceId(id)) => ("invoice_id", id.to_string()),
        DocumentTarget::CreditNote(CreditNoteId(id)) => ("credit_note_id", id.to_string()),
    }
}

// ---------------------------------------------------------------------------
// Shared by the document, numbering and rate repositories.

/// A kind of document with a draft state.
#[derive(Debug, Clone, Copy)]
pub(super) enum Document {
    Invoice,
    CreditNote,
}

/// `NotFound` if there is no such document, `NOT_A_DRAFT` if it is posted.
pub(super) fn require_draft(database: &Connection, document: Document, id: &str) -> Result<()> {
    let query = match document {
        Document::Invoice => "SELECT status FROM fin_invoice WHERE id = ?1",
        Document::CreditNote => "SELECT status FROM fin_credit_note WHERE id = ?1",
    };
    match first(database, query, params![id], |row| {
        get::<String>(row, "status")
    })? {
        None => Err(BackendError::NotFound),
        Some(status) if status == "draft" => Ok(()),
        Some(_) => Err(BackendError::Rule(RuleViolation::NotADraft)),
    }
}

/// The posting columns of a row that was joined to its legal number.
pub(super) fn posting(row: &Row<'_>) -> Result<Option<StoredPosting>> {
    let Some(number) = optional_id(row, "number_id")? else {
        return Ok(None);
    };
    Ok(Some(StoredPosting {
        number: StoredNumberRef {
            id: number,
            text: get(row, "number_text")?,
        },
        issue_on: parsed(row, "issue_on", CivilDate::parse)?,
        issued_at: timestamp(row, "issued_at")?,
        scale: get(row, "scale")?,
        base_currency: get(row, "base_currency")?,
        base_scale: get(row, "base_scale")?,
        fx_snapshot: optional_id(row, "fx_snapshot_id")?,
        lines_total_minor: get(row, "lines_total_minor")?,
        net_minor: get(row, "net_minor")?,
        tax_basis_minor: get(row, "tax_basis_minor")?,
        tax_total_minor: get(row, "tax_total_minor")?,
        total_minor: get(row, "total_minor")?,
        base_total_minor: get(row, "base_total_minor")?,
        calc_policy: get(row, "calc_policy")?,
    }))
}

pub(super) fn void(row: &Row<'_>) -> Result<Option<StoredVoid>> {
    let Some(voided_on) = optional(row, "voided_on", CivilDate::parse)? else {
        return Ok(None);
    };
    Ok(Some(StoredVoid {
        voided_on,
        voided_at: timestamp(row, "voided_at")?,
        reason: get(row, "void_reason")?,
    }))
}

/// The keyset position to read after; the empty pair is before every row.
pub(super) fn after_values(after: Option<&Keyset>) -> (&str, String) {
    (
        after.map_or("", |after| after.key.as_str()),
        after.map(|after| after.id.to_string()).unwrap_or_default(),
    )
}

/// Every row of `query`, each read by `read`.
pub(super) fn select<T>(
    database: &Connection,
    query: &str,
    parameters: impl Params,
    read: impl Fn(&Row<'_>) -> Result<T>,
) -> Result<Vec<T>> {
    let mut statement = database.prepare(query).map_err(sql)?;
    let mut rows = statement.query(parameters).map_err(sql)?;
    let mut found = Vec::new();
    while let Some(row) = rows.next().map_err(sql)? {
        found.push(read(row)?);
    }
    Ok(found)
}

pub(super) fn first<T>(
    database: &Connection,
    query: &str,
    parameters: impl Params,
    read: impl Fn(&Row<'_>) -> Result<T>,
) -> Result<Option<T>> {
    let mut statement = database.prepare(query).map_err(sql)?;
    let found = statement
        .query_row(parameters, |row| Ok(read(row)))
        .optional()
        .map_err(sql)?;
    found.transpose()
}

/// The number of rows the statement changed.
pub(super) fn execute(
    database: &Connection,
    statement: &str,
    parameters: impl Params,
) -> Result<usize> {
    database.execute(statement, parameters).map_err(sql)
}

pub(super) fn get<T: FromSql>(row: &Row<'_>, column: &str) -> Result<T> {
    row.get(column).map_err(sql)
}

/// Text that does not parse means the dataset was not written by us.
pub(super) fn parsed<T>(
    row: &Row<'_>,
    column: &str,
    parse: impl FnOnce(&str) -> std::result::Result<T, DomainError>,
) -> Result<T> {
    parse(&get::<String>(row, column)?).map_err(|_| BackendError::DatasetDamaged)
}

pub(super) fn optional<T>(
    row: &Row<'_>,
    column: &str,
    parse: impl FnOnce(&str) -> std::result::Result<T, DomainError>,
) -> Result<Option<T>> {
    get::<Option<String>>(row, column)?
        .map(|text| parse(&text).map_err(|_| BackendError::DatasetDamaged))
        .transpose()
}

pub(super) fn record_id(row: &Row<'_>, column: &str) -> Result<RecordId> {
    parsed(row, column, RecordId::parse)
}

pub(super) fn optional_id(row: &Row<'_>, column: &str) -> Result<Option<RecordId>> {
    optional(row, column, RecordId::parse)
}

pub(super) fn timestamp(row: &Row<'_>, column: &str) -> Result<UtcTimestamp> {
    parsed(row, column, UtcTimestamp::parse_rfc3339)
}
