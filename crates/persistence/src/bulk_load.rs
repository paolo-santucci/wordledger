//! Loading a whole fixture batch into an empty synthetic dataset.

use crate::{audit, error::sql, records::INSERT_ALLOCATION};
use rusqlite::{Connection, Statement, params};
use wl_application::{AuditAction, AuditActor, AuditEntry, AuditSeq, AuditSubject, CodeSeries};
use wl_backend_api::{BackendError, Result};
use wl_domain::{
    BusinessRows, FixtureBatch, HumanCode, PricingRow, RecordId, UnitSnapshotRow, UtcTimestamp,
};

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
    // Each table follows the ones it refers to.
    let business = &batch.business;
    load_parties(database, business)?;
    load_catalogue(database, business)?;
    load_quotes(database, business, &mut codes)?;
    load_projects(database, business, &mut codes)?;
    load_jobs(database, batch, &mut codes)?;
    load_job_details(database, business)?;
    load_work_links(database, business, audit_seq)?;
    load_idempotency_records(database, business)?;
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

    /// `series` is the stored name.
    fn claim(&mut self, code: &HumanCode, series: &str, at: UtcTimestamp) -> Result<()> {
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
            .execute(params![series, prefix, following])
            .map_err(sql)?;
        // No row means the code belongs to another series.
        if advanced != 1 {
            return Err(BackendError::InvalidValue);
        }
        let values = params![code.as_str(), series, at.to_rfc3339(), self.audit_seq.0];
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
        codes.claim(&row.code, CodeSeries::Client.name(), row.created_at)?;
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

/// Runs one statement for every row.
fn insert_each<T>(
    database: &Connection,
    statement: &str,
    rows: &[T],
    mut insert: impl FnMut(&mut Statement<'_>, &T) -> rusqlite::Result<usize>,
) -> Result<()> {
    let mut statement = prepare(database, statement)?;
    for row in rows {
        insert(&mut statement, row).map_err(sql)?;
    }
    Ok(())
}

fn text(id: Option<RecordId>) -> Option<String> {
    id.map(|id| id.to_string())
}

/// Contacts, what clients hold beyond their first columns, and both kinds of
/// party history.
fn load_parties(database: &Connection, rows: &BusinessRows) -> Result<()> {
    insert_each(
        database,
        "INSERT INTO contact(id, client_id, name, role, created_at) VALUES (?1, ?2, ?3, ?4, ?5)",
        &rows.contacts,
        |insert, row| {
            insert.execute(params![
                row.id.to_string(),
                row.client_id.to_string(),
                row.name,
                row.role,
                row.created_at.to_rfc3339(),
            ])
        },
    )?;
    insert_each(
        database,
        "UPDATE client SET company=?2, country=?3, vat_id=?4, locale=?5, minimum_fee_minor=?6,
            minimum_fee_scope=?7, invoice_threshold_minor=?8, invoice_period=?9, pm_contact_id=?10
            WHERE id=?1",
        &rows.client_details,
        |update, row| {
            update.execute(params![
                row.client_id.to_string(),
                row.company,
                row.country,
                row.vat_id,
                row.locale,
                row.minimum_fee_minor,
                row.minimum_fee_scope,
                row.invoice_threshold_minor,
                row.invoice_period,
                text(row.pm_contact_id),
            ])
        },
    )?;
    insert_each(
        database,
        "INSERT INTO party_channel(id, client_id, contact_id, kind, value, is_primary, position)
            VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
        &rows.party_channels,
        |insert, row| {
            insert.execute(params![
                row.id.to_string(),
                row.client_id.to_string(),
                text(row.contact_id),
                row.kind,
                row.value,
                row.primary,
                row.position,
            ])
        },
    )?;
    insert_each(
        database,
        "INSERT INTO client_category(client_id, category) VALUES (?1, ?2)",
        &rows.client_categories,
        |insert, row| insert.execute(params![row.client_id.to_string(), row.category]),
    )?;
    insert_each(
        database,
        "INSERT INTO client_history(id, client_id, kind, occurred_on, text, due_on, created_at)
            VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
        &rows.client_history,
        |insert, row| {
            insert.execute(params![
                row.id.to_string(),
                row.client_id.to_string(),
                row.kind,
                row.occurred_on.to_string(),
                row.text,
                row.due_on.map(|day| day.to_string()),
                row.created_at.to_rfc3339(),
            ])
        },
    )
}

/// Services, units, prices and special statuses.
fn load_catalogue(database: &Connection, rows: &BusinessRows) -> Result<()> {
    insert_each(
        database,
        "INSERT INTO service_group(id, parent_id, name, created_at) VALUES (?1, ?2, ?3, ?4)",
        &rows.service_groups,
        |insert, row| {
            insert.execute(params![
                row.id.to_string(),
                text(row.parent_id),
                row.name,
                row.created_at.to_rfc3339(),
            ])
        },
    )?;
    insert_each(
        database,
        "INSERT INTO service(id, group_id, name, service_type, source_language, target_language,
            created_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
        &rows.services,
        |insert, row| {
            insert.execute(params![
                row.id.to_string(),
                row.group_id.to_string(),
                row.name,
                row.service_type,
                row.source_language,
                row.target_language,
                row.created_at.to_rfc3339(),
            ])
        },
    )?;
    insert_each(
        database,
        "INSERT INTO unit(id, kind, name, created_at) VALUES (?1, ?2, ?3, ?4)",
        &rows.units,
        |insert, row| {
            insert.execute(params![
                row.id.to_string(),
                row.kind,
                row.name,
                row.created_at.to_rfc3339(),
            ])
        },
    )?;
    insert_each(
        database,
        "INSERT INTO unit_ratio(id, from_unit_id, to_unit_id, ratio, created_at)
            VALUES (?1, ?2, ?3, ?4, ?5)",
        &rows.unit_ratios,
        |insert, row| {
            insert.execute(params![
                row.id.to_string(),
                row.from_unit_id.to_string(),
                row.to_unit_id.to_string(),
                row.ratio.to_canonical_string(),
                row.created_at.to_rfc3339(),
            ])
        },
    )?;
    insert_each(
        database,
        "INSERT INTO price(id, client_id, service_id, unit_id, currency, unit_price,
            copied_from_id, created_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
        &rows.prices,
        |insert, row| {
            insert.execute(params![
                row.id.to_string(),
                text(row.client_id),
                row.service_id.to_string(),
                row.unit_id.to_string(),
                row.currency,
                row.unit_price,
                text(row.copied_from_id),
                row.created_at.to_rfc3339(),
            ])
        },
    )?;
    insert_each(
        database,
        "INSERT INTO special_status(id, name, colour, applies_to, created_at)
            VALUES (?1, ?2, ?3, ?4, ?5)",
        &rows.special_statuses,
        |insert, row| {
            insert.execute(params![
                row.id.to_string(),
                row.name,
                row.colour,
                row.applies_to,
                row.created_at.to_rfc3339(),
            ])
        },
    )
}

/// The columns a unit snapshot fills.
fn unit_columns(unit: Option<&UnitSnapshotRow>) -> (Option<String>, Option<&str>, Option<&str>) {
    (
        unit.map(|unit| unit.id.to_string()),
        unit.map(|unit| unit.kind.as_str()),
        unit.map(|unit| unit.name.as_str()),
    )
}

/// Quotes are loaded before the projects made from them, so `project_id` is
/// set by [`load_projects`].
fn load_quotes(
    database: &Connection,
    rows: &BusinessRows,
    codes: &mut CodeClaims<'_>,
) -> Result<()> {
    for row in &rows.quotes {
        codes.claim(&row.code, "quote", row.created_at)?;
    }
    insert_each(
        database,
        "INSERT INTO quote(id, code, client_id, contact_id, title, currency, status,
            requested_on, answered_on, total_minor, converted_at, conversion_target, created_at)
            VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13)",
        &rows.quotes,
        |insert, row| {
            insert.execute(params![
                row.id.to_string(),
                row.code.as_str(),
                row.client_id.to_string(),
                text(row.contact_id),
                row.title,
                row.currency,
                row.status,
                row.requested_on.map(|day| day.to_string()),
                row.answered_on.map(|day| day.to_string()),
                row.total_minor,
                row.converted_at.map(|at| at.to_rfc3339()),
                row.conversion_target,
                row.created_at.to_rfc3339(),
            ])
        },
    )?;
    insert_each(
        database,
        "INSERT INTO quote_item(id, quote_id, position, name, service_group_id, service_id,
            quantity, amount_minor, pricing_mode, rate, unit_id, unit_kind, unit_name,
            source_quantity, source_unit_id, source_unit_kind, source_unit_name,
            conversion_ratio, price_source, price_id, minimum_fee_minor)
            VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16,
                ?17, ?18, ?19, ?20, ?21)",
        &rows.quote_items,
        |insert, row| {
            let pricing = &row.pricing;
            let conversion = pricing.conversion.as_ref();
            let unit = unit_columns(pricing.unit.as_ref());
            let source = unit_columns(conversion.map(|from| &from.source_unit));
            insert.execute(params![
                row.id.to_string(),
                row.quote_id.to_string(),
                row.position,
                row.name,
                text(row.service_group_id),
                text(row.service_id),
                row.quantity.to_canonical_string(),
                row.amount_minor,
                pricing.mode,
                pricing.rate,
                unit.0,
                unit.1,
                unit.2,
                conversion.map(|from| from.source_quantity.to_canonical_string()),
                source.0,
                source.1,
                source.2,
                conversion.map(|from| from.ratio.to_canonical_string()),
                pricing.price_source,
                text(pricing.price_id),
                pricing.minimum_fee_minor,
            ])
        },
    )
}

fn load_projects(
    database: &Connection,
    rows: &BusinessRows,
    codes: &mut CodeClaims<'_>,
) -> Result<()> {
    for row in &rows.projects {
        codes.claim(&row.code, "project", row.created_at)?;
    }
    insert_each(
        database,
        "INSERT INTO project(id, code, client_id, name, start_at, deadline_at, completed_at,
            status, origin_quote_id, created_at)
            VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
        &rows.projects,
        |insert, row| {
            insert.execute(params![
                row.id.to_string(),
                row.code.as_str(),
                row.client_id.to_string(),
                row.name,
                row.start_at.map(|at| at.to_string()),
                row.deadline_at.map(|at| at.to_string()),
                row.completed_at.map(|at| at.to_string()),
                row.status,
                text(row.origin_quote_id),
                row.created_at.to_rfc3339(),
            ])
        },
    )?;
    insert_each(
        database,
        "UPDATE quote SET project_id=?2 WHERE id=?1",
        &rows.quotes,
        |update, row| update.execute(params![row.id.to_string(), text(row.project_id)]),
    )
}

/// The pricing columns of one job, as [`PricingRow`] holds them.
fn load_job_details(database: &Connection, rows: &BusinessRows) -> Result<()> {
    insert_each(
        database,
        "UPDATE job SET project_id=?2, contact_id=?3, po_number=?4, service_group_id=?5,
            service_id=?6, assigned_at=?7, deadline_at=?8, completed_at=?9, cancelled_at=?10,
            origin_quote_id=?11, origin_quote_item_id=?12, pricing_mode=?13, rate=?14,
            unit_id=?15, unit_kind=?16, unit_name=?17, source_quantity=?18, source_unit_id=?19,
            source_unit_kind=?20, source_unit_name=?21, conversion_ratio=?22, price_source=?23,
            price_id=?24, minimum_fee_minor=?25 WHERE id=?1",
        &rows.job_details,
        |update, row| {
            let pricing: &PricingRow = &row.pricing;
            let conversion = pricing.conversion.as_ref();
            let unit = unit_columns(pricing.unit.as_ref());
            let source = unit_columns(conversion.map(|from| &from.source_unit));
            update.execute(params![
                row.job_id.to_string(),
                text(row.project_id),
                text(row.contact_id),
                row.po_number,
                text(row.service_group_id),
                text(row.service_id),
                row.assigned_at.map(|at| at.to_string()),
                row.deadline_at.map(|at| at.to_string()),
                row.completed_at.map(|at| at.to_string()),
                row.cancelled_at.map(|at| at.to_rfc3339()),
                text(row.origin_quote_id),
                text(row.origin_quote_item_id),
                pricing.mode,
                pricing.rate,
                unit.0,
                unit.1,
                unit.2,
                conversion.map(|from| from.source_quantity.to_canonical_string()),
                source.0,
                source.1,
                source.2,
                conversion.map(|from| from.ratio.to_canonical_string()),
                pricing.price_source,
                text(pricing.price_id),
                pricing.minimum_fee_minor,
            ])
        },
    )
}

/// Special statuses assigned and jobs moved between projects.
fn load_work_links(database: &Connection, rows: &BusinessRows, audit_seq: AuditSeq) -> Result<()> {
    insert_each(
        database,
        "INSERT INTO job_special_status(job_id, special_status_id) VALUES (?1, ?2)",
        &rows.job_special_statuses,
        |insert, row| {
            insert.execute(params![
                row.owner_id.to_string(),
                row.special_status_id.to_string()
            ])
        },
    )?;
    insert_each(
        database,
        "INSERT INTO project_special_status(project_id, special_status_id) VALUES (?1, ?2)",
        &rows.project_special_statuses,
        |insert, row| {
            insert.execute(params![
                row.owner_id.to_string(),
                row.special_status_id.to_string()
            ])
        },
    )?;
    insert_each(
        database,
        "INSERT INTO job_membership_change(id, job_id, from_project_id, to_project_id,
            changed_at, audit_seq) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
        &rows.membership_changes,
        |insert, row| {
            insert.execute(params![
                row.id.to_string(),
                row.job_id.to_string(),
                text(row.from_project_id),
                text(row.to_project_id),
                row.changed_at.to_rfc3339(),
                audit_seq.0,
            ])
        },
    )
}

fn load_idempotency_records(database: &Connection, rows: &BusinessRows) -> Result<()> {
    let mut insert = prepare(
        database,
        "INSERT INTO idempotency_record(actor, operation, key, payload_sha256, result_ids,
            created_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
    )?;
    for row in &rows.idempotency_records {
        let results: Vec<String> = row.result_ids.iter().map(RecordId::to_string).collect();
        // Identifiers are hexadecimal, so none needs escaping.
        let results = match results.as_slice() {
            [] => "[]".to_owned(),
            ids => format!("[\"{}\"]", ids.join("\",\"")),
        };
        insert
            .execute(params![
                row.actor,
                row.operation,
                row.key,
                row.payload_sha256,
                results,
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
        codes.claim(&row.code, CodeSeries::Job.name(), row.created_at)?;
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
        codes.claim(&row.code, CodeSeries::Invoice.name(), row.created_at)?;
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
        codes.claim(&row.code, CodeSeries::Payment.name(), row.created_at)?;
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
