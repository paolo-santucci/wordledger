//! Loading a whole fixture batch into an empty synthetic dataset.

use crate::{audit, error::sql, records::INSERT_ALLOCATION};
use rusqlite::{Connection, Statement, params};
use wl_application::{AuditAction, AuditActor, AuditEntry, AuditSeq, AuditSubject, CodeSeries};
use wl_backend_api::{BackendError, Result};
use wl_domain::{FixtureBatch, HumanCode, UtcTimestamp};

/// The tables an empty dataset has no row in. Allocated codes count: they can
/// never be issued again, so a load could not reuse them.
const MUST_BE_EMPTY: [&str; 25] = [
    "SELECT EXISTS(SELECT 1 FROM client)",
    "SELECT EXISTS(SELECT 1 FROM job)",
    "SELECT EXISTS(SELECT 1 FROM invoice)",
    "SELECT EXISTS(SELECT 1 FROM invoice_line)",
    "SELECT EXISTS(SELECT 1 FROM payment)",
    "SELECT EXISTS(SELECT 1 FROM allocation)",
    "SELECT EXISTS(SELECT 1 FROM file)",
    "SELECT EXISTS(SELECT 1 FROM code_allocation)",
    "SELECT EXISTS(SELECT 1 FROM contact)",
    "SELECT EXISTS(SELECT 1 FROM party_channel)",
    "SELECT EXISTS(SELECT 1 FROM client_category)",
    "SELECT EXISTS(SELECT 1 FROM client_history)",
    "SELECT EXISTS(SELECT 1 FROM service_group)",
    "SELECT EXISTS(SELECT 1 FROM service)",
    "SELECT EXISTS(SELECT 1 FROM unit)",
    "SELECT EXISTS(SELECT 1 FROM unit_ratio)",
    "SELECT EXISTS(SELECT 1 FROM price)",
    "SELECT EXISTS(SELECT 1 FROM special_status)",
    "SELECT EXISTS(SELECT 1 FROM project)",
    "SELECT EXISTS(SELECT 1 FROM quote)",
    "SELECT EXISTS(SELECT 1 FROM quote_item)",
    "SELECT EXISTS(SELECT 1 FROM job_special_status)",
    "SELECT EXISTS(SELECT 1 FROM project_special_status)",
    "SELECT EXISTS(SELECT 1 FROM job_membership_change)",
    "SELECT EXISTS(SELECT 1 FROM idempotency_record)",
];

/// The caller's transaction scope makes the load all or nothing.
pub(crate) fn bulk_load(
    database: &Connection,
    batch: &FixtureBatch,
    at: UtcTimestamp,
    actor: AuditActor,
) -> Result<()> {
    require_empty_synthetic(database)?;
    let entry = AuditEntry {
        subject: Some(AuditSubject {
            kind: "dataset",
            id: batch.lineage_id,
        }),
        ..AuditEntry::succeeded(at, actor, AuditAction::FixtureSeed)
    };
    let audit_seq = audit::append_audit(database, &entry)?;
    database
        .execute(
            "UPDATE dataset_info SET lineage_id=?1 WHERE id=1",
            [batch.lineage_id.to_string()],
        )
        .map_err(sql)?;
    let mut codes = CodeClaims::new(database, audit_seq)?;
    load_clients(database, batch, &mut codes)?;
    load_jobs(database, batch, &mut codes)?;
    load_invoices(database, batch, &mut codes)?;
    load_invoice_lines(database, batch)?;
    load_payments(database, batch, &mut codes)?;
    load_allocations(database, batch)?;
    load_files(database, batch)
}

fn require_empty_synthetic(database: &Connection) -> Result<()> {
    let flag =
        |query| -> Result<bool> { database.query_row(query, [], |row| row.get(0)).map_err(sql) };
    if !flag("SELECT synthetic = 1 FROM dataset_info WHERE id=1")? {
        return Err(BackendError::SyntheticRequired);
    }
    for query in MUST_BE_EMPTY {
        if flag(query)? {
            return Err(BackendError::DatasetNotEmpty);
        }
    }
    Ok(())
}

/// Marks each loaded code as allocated and moves its series past it.
struct CodeClaims<'c> {
    advance: Statement<'c>,
    record: Statement<'c>,
    audit_seq: AuditSeq,
}

impl<'c> CodeClaims<'c> {
    fn new(database: &'c Connection, audit_seq: AuditSeq) -> Result<Self> {
        Ok(Self {
            advance: prepare(
                database,
                "UPDATE code_series SET next_value = max(next_value, ?3)
                    WHERE series = ?1 AND prefix = ?2",
            )?,
            record: prepare(database, INSERT_ALLOCATION)?,
            audit_seq,
        })
    }

    fn claim(&mut self, code: &HumanCode, series: CodeSeries, at: UtcTimestamp) -> Result<()> {
        let (prefix, digits) = code
            .as_str()
            .split_once('-')
            .ok_or(BackendError::InvalidValue)?;
        let number: i64 = digits.parse().map_err(|_| BackendError::InvalidValue)?;
        let following = number
            .checked_add(1)
            .ok_or(BackendError::ArithmeticOverflow)?;
        let advanced = self
            .advance
            .execute(params![series.name(), prefix, following])
            .map_err(sql)?;
        // No row means the code belongs to another series.
        if advanced != 1 {
            return Err(BackendError::InvalidValue);
        }
        let values = params![
            code.as_str(),
            series.name(),
            at.to_rfc3339(),
            self.audit_seq.0
        ];
        self.record.execute(values).map_err(sql)?;
        Ok(())
    }
}

/// One statement serves every row of a table.
fn prepare<'c>(database: &'c Connection, statement: &str) -> Result<Statement<'c>> {
    database.prepare(statement).map_err(sql)
}

fn load_clients(
    database: &Connection,
    batch: &FixtureBatch,
    codes: &mut CodeClaims<'_>,
) -> Result<()> {
    let mut insert = prepare(
        database,
        "INSERT INTO client(id, code, display_name, default_currency, created_at)
                VALUES (?1, ?2, ?3, ?4, ?5)",
    )?;
    for row in &batch.clients {
        codes.claim(&row.code, CodeSeries::Client, row.created_at)?;
        insert
            .execute(params![
                row.id.to_string(),
                row.code.as_str(),
                row.display_name,
                row.default_currency,
                row.created_at.to_rfc3339(),
            ])
            .map_err(sql)?;
    }
    Ok(())
}

fn load_jobs(
    database: &Connection,
    batch: &FixtureBatch,
    codes: &mut CodeClaims<'_>,
) -> Result<()> {
    let mut insert = prepare(
        database,
        "INSERT INTO job(id, code, client_id, title, status, currency, quantity,
                unit_price_minor, amount_minor, created_at)
                VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
    )?;
    for row in &batch.jobs {
        codes.claim(&row.code, CodeSeries::Job, row.created_at)?;
        insert
            .execute(params![
                row.id.to_string(),
                row.code.as_str(),
                row.client_id.to_string(),
                row.title,
                row.status,
                row.currency,
                row.quantity.to_canonical_string(),
                row.unit_price_minor,
                row.amount_minor,
                row.created_at.to_rfc3339(),
            ])
            .map_err(sql)?;
    }
    Ok(())
}

fn load_invoices(
    database: &Connection,
    batch: &FixtureBatch,
    codes: &mut CodeClaims<'_>,
) -> Result<()> {
    let mut insert = prepare(
        database,
        "INSERT INTO invoice(id, code, client_id, status, currency, issue_date, total_minor,
                base_currency, base_total_minor, fx_rate, created_at)
                VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)",
    )?;
    for row in &batch.invoices {
        codes.claim(&row.code, CodeSeries::Invoice, row.created_at)?;
        insert
            .execute(params![
                row.id.to_string(),
                row.code.as_str(),
                row.client_id.to_string(),
                row.status,
                row.currency,
                row.issue_date.to_string(),
                row.total_minor,
                row.base_currency,
                row.base_total_minor,
                row.fx_rate.map(|rate| rate.to_canonical_string()),
                row.created_at.to_rfc3339(),
            ])
            .map_err(sql)?;
    }
    Ok(())
}

fn load_invoice_lines(database: &Connection, batch: &FixtureBatch) -> Result<()> {
    let mut insert = prepare(
        database,
        "INSERT INTO invoice_line(id, invoice_id, line_no, job_id, description, quantity,
                unit_price_minor, amount_minor) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
    )?;
    for row in &batch.invoice_lines {
        insert
            .execute(params![
                row.id.to_string(),
                row.invoice_id.to_string(),
                row.line_no,
                row.job_id.map(|id| id.to_string()),
                row.description,
                row.quantity.to_canonical_string(),
                row.unit_price_minor,
                row.amount_minor,
            ])
            .map_err(sql)?;
    }
    Ok(())
}

fn load_payments(
    database: &Connection,
    batch: &FixtureBatch,
    codes: &mut CodeClaims<'_>,
) -> Result<()> {
    let mut insert = prepare(
        database,
        "INSERT INTO payment(id, code, client_id, currency, amount_minor, received_on,
                fee_kind, fee_minor, created_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
    )?;
    for row in &batch.payments {
        codes.claim(&row.code, CodeSeries::Payment, row.created_at)?;
        insert
            .execute(params![
                row.id.to_string(),
                row.code.as_str(),
                row.client_id.to_string(),
                row.currency,
                row.amount_minor,
                row.received_on.to_string(),
                row.fee_kind,
                row.fee_minor,
                row.created_at.to_rfc3339(),
            ])
            .map_err(sql)?;
    }
    Ok(())
}

fn load_allocations(database: &Connection, batch: &FixtureBatch) -> Result<()> {
    let mut insert = prepare(
        database,
        "INSERT INTO allocation(id, payment_id, invoice_id, currency, amount_minor,
                base_amount_minor, created_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
    )?;
    for row in &batch.allocations {
        insert
            .execute(params![
                row.id.to_string(),
                row.payment_id.to_string(),
                row.invoice_id.to_string(),
                row.currency,
                row.amount_minor,
                row.base_amount_minor,
                row.created_at.to_rfc3339(),
            ])
            .map_err(sql)?;
    }
    Ok(())
}

fn load_files(database: &Connection, batch: &FixtureBatch) -> Result<()> {
    let mut insert = prepare(
        database,
        "INSERT INTO file(id, sha256, byte_len, media_type, original_name, owner_kind,
                owner_id, created_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
    )?;
    for row in &batch.files {
        let byte_len = i64::try_from(row.byte_len).map_err(|_| BackendError::InvalidValue)?;
        insert
            .execute(params![
                row.id.to_string(),
                row.sha256,
                byte_len,
                row.media_type,
                row.original_name,
                row.owner_kind,
                row.owner_id.map(|id| id.to_string()),
                row.created_at.to_rfc3339(),
            ])
            .map_err(sql)?;
    }
    Ok(())
}
