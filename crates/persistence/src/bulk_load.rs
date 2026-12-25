//! Loading whole sets of business rows: a fixture batch into an empty synthetic
//! dataset, and the rows of an import into the dataset it stages.

use crate::{audit, error::sql, records::INSERT_ALLOCATION};
use rusqlite::{Connection, Statement, params};
use wl_application::{AuditAction, AuditActor, AuditEntry, AuditSeq, AuditSubject, CodeSeries};
use wl_backend_api::{BackendError, Result};
use wl_domain::{
    AllocationRow, BusinessRows, ClientRow, FinCashRow, FinComponentRow, FinPostingRow, FinVoidRow,
    FinanceRows, FixtureBatch, HumanCode, ImportedNoteRow, ImportedRecords, InvoiceLineRow,
    InvoiceRow, JobRow, PaymentRow, PriceRow, PricingRow, RecordId, UnitSnapshotRow, UtcTimestamp,
};

/// The tables an empty dataset has no row in. Allocated codes count: they can
/// never be issued again, so a load could not reuse them.
const MUST_BE_EMPTY: [&str; 80] = [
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
    "SELECT EXISTS(SELECT 1 FROM fin_exchange_rate)",
    "SELECT EXISTS(SELECT 1 FROM fin_rate_snapshot)",
    "SELECT EXISTS(SELECT 1 FROM fin_numbering_sequence)",
    "SELECT EXISTS(SELECT 1 FROM fin_numbering_counter)",
    "SELECT EXISTS(SELECT 1 FROM fin_document_number)",
    "SELECT EXISTS(SELECT 1 FROM fin_invoice)",
    "SELECT EXISTS(SELECT 1 FROM fin_invoice_line)",
    "SELECT EXISTS(SELECT 1 FROM fin_job_billing)",
    "SELECT EXISTS(SELECT 1 FROM fin_credit_note)",
    "SELECT EXISTS(SELECT 1 FROM fin_credit_note_line)",
    "SELECT EXISTS(SELECT 1 FROM fin_component)",
    "SELECT EXISTS(SELECT 1 FROM fin_payment)",
    "SELECT EXISTS(SELECT 1 FROM fin_refund)",
    "SELECT EXISTS(SELECT 1 FROM fin_bank_fee)",
    "SELECT EXISTS(SELECT 1 FROM fin_cash_reversal)",
    "SELECT EXISTS(SELECT 1 FROM fin_settlement)",
    "SELECT EXISTS(SELECT 1 FROM fin_settlement_leg)",
    "SELECT EXISTS(SELECT 1 FROM fin_reversal)",
    "SELECT EXISTS(SELECT 1 FROM fin_share_adjustment)",
    "SELECT EXISTS(SELECT 1 FROM fin_batch_run)",
    "SELECT EXISTS(SELECT 1 FROM fin_batch_item)",
    "SELECT EXISTS(SELECT 1 FROM doc_facts)",
    "SELECT EXISTS(SELECT 1 FROM doc_issue_journal)",
    "SELECT EXISTS(SELECT 1 FROM doc_issuer)",
    "SELECT EXISTS(SELECT 1 FROM doc_rendition)",
    "SELECT EXISTS(SELECT 1 FROM fs_entry)",
    "SELECT EXISTS(SELECT 1 FROM fs_entry_version)",
    "SELECT EXISTS(SELECT 1 FROM fs_folder_template)",
    "SELECT EXISTS(SELECT 1 FROM fs_incident)",
    "SELECT EXISTS(SELECT 1 FROM fs_operation)",
    "SELECT EXISTS(SELECT 1 FROM fs_operation_step)",
    "SELECT EXISTS(SELECT 1 FROM fs_record_folder)",
    "SELECT EXISTS(SELECT 1 FROM tpl_default)",
    "SELECT EXISTS(SELECT 1 FROM tpl_legacy_source)",
    "SELECT EXISTS(SELECT 1 FROM tpl_template)",
    "SELECT EXISTS(SELECT 1 FROM tpl_version)",
    "SELECT EXISTS(SELECT 1 FROM tpl_version_file)",
    "SELECT EXISTS(SELECT 1 FROM act_proposal)",
    "SELECT EXISTS(SELECT 1 FROM act_proposal_target)",
    "SELECT EXISTS(SELECT 1 FROM ui_saved_view)",
    "SELECT EXISTS(SELECT 1 FROM time_session)",
    "SELECT EXISTS(SELECT 1 FROM time_interval)",
    "SELECT EXISTS(SELECT 1 FROM time_entry)",
    "SELECT EXISTS(SELECT 1 FROM time_entry_correction)",
    "SELECT EXISTS(SELECT 1 FROM kb_article)",
    "SELECT EXISTS(SELECT 1 FROM kb_attachment)",
    "SELECT EXISTS(SELECT 1 FROM cal_reminder)",
    "SELECT EXISTS(SELECT 1 FROM imp_run)",
    "SELECT EXISTS(SELECT 1 FROM imp_row)",
    "SELECT EXISTS(SELECT 1 FROM mig_run)",
    "SELECT EXISTS(SELECT 1 FROM mig_source_file)",
    "SELECT EXISTS(SELECT 1 FROM mig_id_map)",
    "SELECT EXISTS(SELECT 1 FROM mig_payload)",
    "SELECT EXISTS(SELECT 1 FROM mig_skipped)",
    "SELECT EXISTS(SELECT 1 FROM mig_signoff)",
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
    load_clients(database, &batch.clients, &mut codes)?;
    // Each table follows the ones it refers to.
    let business = &batch.business;
    load_parties(database, business)?;
    load_catalogue(database, business)?;
    load_quotes(database, business, &mut codes)?;
    load_projects(database, business, &mut codes)?;
    load_jobs(database, &batch.jobs, &mut codes)?;
    load_job_details(database, business)?;
    load_work_links(database, business, audit_seq)?;
    load_idempotency_records(database, business)?;
    load_invoices(database, &batch.invoices, &mut codes)?;
    load_invoice_lines(database, &batch.invoice_lines)?;
    load_payments(database, &batch.payments, &mut codes)?;
    load_allocations(database, &batch.allocations)?;
    register_blobs(database, batch)?;
    load_files(database, batch)?;
    load_issuer(database, business)?;
    load_finance(database, &business.finance, &mut codes, audit_seq)
}

/// Writes the business rows of an import. The caller's transaction scope makes
/// it all or nothing, and has already stored the document numbers the invoices
/// refer to.
pub(crate) fn load_imported(
    database: &Connection,
    rows: &ImportedRecords,
    at: UtcTimestamp,
    audit_seq: AuditSeq,
) -> Result<()> {
    if let Some(currency) = rows.base_currency {
        database
            .execute(
                "UPDATE business_setting SET default_currency=?1 WHERE id=1",
                [currency.as_str()],
            )
            .map_err(sql)?;
    }
    let mut codes = CodeClaims::new(database, audit_seq)?;
    let business = &rows.business;
    load_clients(database, &rows.clients, &mut codes)?;
    load_parties(database, business)?;
    load_client_extras(database, rows)?;
    load_notes(
        database,
        "UPDATE contact SET notes=?2 WHERE id=?1",
        &rows.contact_notes,
    )?;
    load_catalogue(database, business)?;
    load_archived_prices(database, &rows.archived_prices, at)?;
    load_quotes(database, business, &mut codes)?;
    load_projects(database, business, &mut codes)?;
    load_jobs(database, &rows.jobs, &mut codes)?;
    load_job_details(database, business)?;
    load_notes(
        database,
        "UPDATE job SET work_notes=?2 WHERE id=?1",
        &rows.job_notes,
    )?;
    load_invoices(database, &rows.legacy_invoices, &mut codes)?;
    load_invoice_lines(database, &rows.legacy_invoice_lines)?;
    load_payments(database, &rows.legacy_payments, &mut codes)?;
    load_allocations(database, &rows.legacy_allocations)?;
    load_finance(database, &business.finance, &mut codes, audit_seq)
}

fn load_client_extras(database: &Connection, rows: &ImportedRecords) -> Result<()> {
    insert_each(
        database,
        "UPDATE client SET kind=?2, address=?3, tax_code=?4, notes=?5, archived_at=?6 WHERE id=?1",
        &rows.client_extras,
        |update, row| {
            update.execute(params![
                row.client_id.to_string(),
                row.kind,
                row.address,
                row.tax_code,
                row.notes,
                row.archived_at.map(|at| at.to_rfc3339()),
            ])
        },
    )
}

fn load_notes(database: &Connection, statement: &str, rows: &[ImportedNoteRow]) -> Result<()> {
    insert_each(database, statement, rows, |update, row| {
        update.execute(params![row.owner_id.to_string(), row.text])
    })
}

fn load_archived_prices(database: &Connection, rows: &[PriceRow], at: UtcTimestamp) -> Result<()> {
    insert_each(
        database,
        "INSERT INTO price(id, client_id, service_id, unit_id, currency, unit_price,
            archived_at, created_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
        rows,
        |insert, row| {
            insert.execute(params![
                row.id.to_string(),
                text(row.client_id),
                row.service_id.to_string(),
                row.unit_id.to_string(),
                row.currency,
                row.unit_price,
                at.to_rfc3339(),
                row.created_at.to_rfc3339(),
            ])
        },
    )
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
    rows: &[ClientRow],
    codes: &mut CodeClaims<'_>,
) -> Result<()> {
    let mut insert = prepare(
        database,
        "INSERT INTO client(id, code, display_name, default_currency, created_at)
                VALUES (?1, ?2, ?3, ?4, ?5)",
    )?;
    for row in rows {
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

/// A JSON array of identifiers. They are hexadecimal, so none needs escaping.
fn id_list(ids: &[RecordId]) -> String {
    let quoted: Vec<String> = ids.iter().map(|id| format!("\"{id}\"")).collect();
    format!("[{}]", quoted.join(","))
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
        insert
            .execute(params![
                row.actor,
                row.operation,
                row.key,
                row.payload_sha256,
                id_list(&row.result_ids),
                row.created_at.to_rfc3339(),
            ])
            .map_err(sql)?;
    }
    Ok(())
}

fn load_jobs(database: &Connection, rows: &[JobRow], codes: &mut CodeClaims<'_>) -> Result<()> {
    let mut insert = prepare(
        database,
        "INSERT INTO job(id, code, client_id, title, status, currency, quantity,
                unit_price_minor, amount_minor, created_at)
                VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
    )?;
    for row in rows {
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
    rows: &[InvoiceRow],
    codes: &mut CodeClaims<'_>,
) -> Result<()> {
    let mut insert = prepare(
        database,
        "INSERT INTO invoice(id, code, client_id, status, currency, issue_date, total_minor,
                base_currency, base_total_minor, fx_rate, created_at)
                VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)",
    )?;
    for row in rows {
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

fn load_invoice_lines(database: &Connection, rows: &[InvoiceLineRow]) -> Result<()> {
    let mut insert = prepare(
        database,
        "INSERT INTO invoice_line(id, invoice_id, line_no, job_id, description, quantity,
                unit_price_minor, amount_minor) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
    )?;
    for row in rows {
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
    rows: &[PaymentRow],
    codes: &mut CodeClaims<'_>,
) -> Result<()> {
    let mut insert = prepare(
        database,
        "INSERT INTO payment(id, code, client_id, currency, amount_minor, received_on,
                fee_kind, fee_minor, created_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
    )?;
    for row in rows {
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

fn load_allocations(database: &Connection, rows: &[AllocationRow]) -> Result<()> {
    let mut insert = prepare(
        database,
        "INSERT INTO allocation(id, payment_id, invoice_id, currency, amount_minor,
                base_amount_minor, created_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
    )?;
    for row in rows {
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

fn load_issuer(database: &Connection, rows: &BusinessRows) -> Result<()> {
    let Some(issuer) = &rows.issuer else {
        return Ok(());
    };
    database
        .execute(
            "INSERT INTO doc_issuer(id, legal_name, address, country, vat_id, tax_code, email,
                phone, payment_details) VALUES (1, ?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            params![
                issuer.legal_name,
                issuer.address,
                issuer.country,
                issuer.vat_id,
                issuer.tax_code,
                issuer.email,
                issuer.phone,
                issuer.payment_details,
            ],
        )
        .map_err(sql)?;
    Ok(())
}

/// Each file content is a blob, registered once; the schema refuses a second
/// length under one digest.
fn register_blobs(database: &Connection, batch: &FixtureBatch) -> Result<()> {
    let mut insert = prepare(
        database,
        "INSERT INTO blob(sha256, byte_len, created_at) VALUES (?1, ?2, ?3)
            ON CONFLICT(sha256) DO NOTHING",
    )?;
    for row in &batch.files {
        let byte_len = i64::try_from(row.byte_len).map_err(|_| BackendError::InvalidValue)?;
        insert
            .execute(params![row.sha256, byte_len, row.created_at.to_rfc3339()])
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

/// The finance tables, in an order the schema's posting rules accept: a
/// document is inserted as a draft, receives its children, and only then is
/// issued and voided.
fn load_finance(
    database: &Connection,
    rows: &FinanceRows,
    codes: &mut CodeClaims<'_>,
    audit_seq: AuditSeq,
) -> Result<()> {
    load_rates(database, rows)?;
    load_rate_snapshots(database, rows)?;
    load_sequences(database, rows)?;
    load_counters(database, rows)?;
    load_document_numbers(database, rows, audit_seq)?;
    load_fin_invoices(database, rows, codes)?;
    load_credit_notes(database, rows, codes)?;
    load_cash(
        database,
        "INSERT INTO fin_payment(id, code, client_id, currency, scale, completeness,
            gross_minor, observed_net_minor, base_currency, base_scale, base_gross_minor,
            fx_snapshot_id, received_on, method, reference, notes, ledger_seq, created_at)
            VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16,
                ?17, ?18)",
        CodeSeries::Payment,
        &rows.payments,
        codes,
    )?;
    load_cash(
        database,
        "INSERT INTO fin_refund(id, code, client_id, currency, scale, completeness,
            gross_minor, observed_net_minor, base_currency, base_scale, base_gross_minor,
            fx_snapshot_id, paid_on, method, reference, notes, ledger_seq, created_at)
            VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16,
                ?17, ?18)",
        CodeSeries::Refund,
        &rows.refunds,
        codes,
    )?;
    load_bank_fees(database, rows)?;
    load_cash_reversals(database, rows, audit_seq)?;
    load_settlements(database, rows, audit_seq)?;
    load_settlement_legs(database, rows)?;
    load_reversals(database, rows, audit_seq)?;
    load_share_adjustments(database, rows, audit_seq)?;
    load_batch_runs(database, rows, codes)?;
    load_batch_items(database, rows)
}

fn load_fin_invoices(
    database: &Connection,
    rows: &FinanceRows,
    codes: &mut CodeClaims<'_>,
) -> Result<()> {
    for row in &rows.invoices {
        codes.claim(&row.code, CodeSeries::Invoice.name(), row.created_at)?;
    }
    insert_each(
        database,
        "INSERT INTO fin_invoice(id, code, client_id, status, currency, corrects_invoice_id,
            notes, due_on, ledger_seq, credit_seq, created_at)
            VALUES (?1, ?2, ?3, 'draft', ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
        &rows.invoices,
        |insert, row| {
            insert.execute(params![
                row.id.to_string(),
                row.code.as_str(),
                row.client_id.to_string(),
                row.currency,
                text(row.corrects_invoice_id),
                row.notes,
                row.entered_due_on.map(|day| day.to_string()),
                row.ledger_seq,
                row.credit_seq,
                row.created_at.to_rfc3339(),
            ])
        },
    )?;
    load_invoice_line_rows(database, rows)?;
    load_components(
        database,
        rows.components
            .iter()
            .filter(|row| row.invoice_id.is_some()),
    )?;
    load_job_billing(database, rows)?;
    issue_invoices(database, rows)
}

fn issue_invoices(database: &Connection, rows: &FinanceRows) -> Result<()> {
    let mut issue = prepare(
        database,
        "UPDATE fin_invoice SET status='issued', number_id=?2, issue_on=?3, issued_at=?4,
            scale=?5, base_currency=?6, base_scale=?7, fx_snapshot_id=?8, lines_total_minor=?9,
            net_minor=?10, tax_basis_minor=?11, tax_total_minor=?12, total_minor=?13,
            base_total_minor=?14, calc_policy=?15, due_on=?16, client_name=?17,
            client_company=?18, client_address=?19, client_country=?20, client_vat_id=?21,
            client_tax_code=?22, payment_terms_days=?23 WHERE id=?1",
    )?;
    let mut void = prepare(
        database,
        "UPDATE fin_invoice SET status='void', voided_on=?2, voided_at=?3, void_reason=?4
            WHERE id=?1",
    )?;
    for row in &rows.invoices {
        let Some(issued) = &row.issue else { continue };
        let posting = &issued.posting;
        issue
            .execute(params![
                row.id.to_string(),
                posting.number_id.to_string(),
                posting.issue_on.to_string(),
                posting.issued_at.to_rfc3339(),
                posting.scale,
                posting.base_currency,
                posting.base_scale,
                text(posting.fx_snapshot_id),
                posting.lines_total_minor,
                posting.net_minor,
                posting.tax_basis_minor,
                posting.tax_total_minor,
                posting.total_minor,
                posting.base_total_minor,
                posting.calc_policy,
                issued.due_on.to_string(),
                issued.client_name,
                issued.client_company,
                issued.client_address,
                issued.client_country,
                issued.client_vat_id,
                issued.client_tax_code,
                issued.payment_terms_days,
            ])
            .map_err(sql)?;
        if let Some(voided) = &issued.voided {
            void_document(&mut void, row.id, voided)?;
        }
    }
    Ok(())
}

fn void_document(void: &mut Statement<'_>, id: RecordId, voided: &FinVoidRow) -> Result<()> {
    let values = params![
        id.to_string(),
        voided.on.to_string(),
        voided.at.to_rfc3339(),
        voided.reason,
    ];
    void.execute(values).map_err(sql)?;
    Ok(())
}

fn load_credit_notes(
    database: &Connection,
    rows: &FinanceRows,
    codes: &mut CodeClaims<'_>,
) -> Result<()> {
    for row in &rows.credit_notes {
        codes.claim(&row.code, CodeSeries::CreditNote.name(), row.created_at)?;
    }
    insert_each(
        database,
        "INSERT INTO fin_credit_note(id, code, invoice_id, client_id, status, scope, currency,
            notes, ledger_seq, created_at)
            VALUES (?1, ?2, ?3, ?4, 'draft', ?5, ?6, ?7, ?8, ?9)",
        &rows.credit_notes,
        |insert, row| {
            insert.execute(params![
                row.id.to_string(),
                row.code.as_str(),
                row.invoice_id.to_string(),
                row.client_id.to_string(),
                row.scope,
                row.currency,
                row.notes,
                row.ledger_seq,
                row.created_at.to_rfc3339(),
            ])
        },
    )?;
    load_credit_note_lines(database, rows)?;
    let components = rows.components.iter();
    load_components(
        database,
        components.filter(|row| row.credit_note_id.is_some()),
    )?;
    issue_credit_notes(database, rows)
}

fn issue_credit_notes(database: &Connection, rows: &FinanceRows) -> Result<()> {
    let mut issue = prepare(
        database,
        "UPDATE fin_credit_note SET status='issued', number_id=?2, issue_on=?3, issued_at=?4,
            scale=?5, base_currency=?6, base_scale=?7, fx_snapshot_id=?8, lines_total_minor=?9,
            net_minor=?10, tax_basis_minor=?11, tax_total_minor=?12, total_minor=?13,
            base_total_minor=?14, calc_policy=?15, reduction_minor=?16, refundable_minor=?17,
            credit_seq=?18 WHERE id=?1",
    )?;
    let mut void = prepare(
        database,
        "UPDATE fin_credit_note SET status='void', voided_on=?2, voided_at=?3, void_reason=?4
            WHERE id=?1",
    )?;
    for row in &rows.credit_notes {
        let Some(issued) = &row.issue else { continue };
        let posting: &FinPostingRow = &issued.posting;
        issue
            .execute(params![
                row.id.to_string(),
                posting.number_id.to_string(),
                posting.issue_on.to_string(),
                posting.issued_at.to_rfc3339(),
                posting.scale,
                posting.base_currency,
                posting.base_scale,
                text(posting.fx_snapshot_id),
                posting.lines_total_minor,
                posting.net_minor,
                posting.tax_basis_minor,
                posting.tax_total_minor,
                posting.total_minor,
                posting.base_total_minor,
                posting.calc_policy,
                issued.reduction_minor,
                issued.refundable_minor,
                issued.credit_seq,
            ])
            .map_err(sql)?;
        if let Some(voided) = &issued.voided {
            void_document(&mut void, row.id, voided)?;
        }
    }
    Ok(())
}

/// The components of the documents that are drafts at this point.
fn load_components<'r>(
    database: &Connection,
    rows: impl Iterator<Item = &'r FinComponentRow>,
) -> Result<()> {
    let mut insert = prepare(
        database,
        "INSERT INTO fin_component(id, invoice_id, credit_note_id, position, kind, label,
            percent, fixed_minor, taxable, basis_minor, amount_minor, source_component_id)
            VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)",
    )?;
    for row in rows {
        insert
            .execute(params![
                row.id.to_string(),
                text(row.invoice_id),
                text(row.credit_note_id),
                row.position,
                row.kind,
                row.label,
                row.percent,
                row.fixed_minor,
                row.taxable,
                row.basis_minor,
                row.amount_minor,
                text(row.source_component_id),
            ])
            .map_err(sql)?;
    }
    Ok(())
}

fn load_batch_runs(
    database: &Connection,
    rows: &FinanceRows,
    codes: &mut CodeClaims<'_>,
) -> Result<()> {
    for row in &rows.batch_runs {
        codes.claim(&row.code, CodeSeries::Batch.name(), row.created_at)?;
    }
    insert_each(
        database,
        "INSERT INTO fin_batch_run(id, code, kind, actor, status, item_count, plan_token,
            created_at, finished_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
        &rows.batch_runs,
        |insert, row| {
            insert.execute(params![
                row.id.to_string(),
                row.code.as_str(),
                row.kind,
                row.actor,
                row.status,
                row.item_count,
                row.plan_token,
                row.created_at.to_rfc3339(),
                row.finished_at.map(|at| at.to_rfc3339()),
            ])
        },
    )
}

/// Payments and refunds differ only in their table and date column.
fn load_cash(
    database: &Connection,
    statement: &str,
    series: CodeSeries,
    rows: &[FinCashRow],
    codes: &mut CodeClaims<'_>,
) -> Result<()> {
    for row in rows {
        codes.claim(&row.code, series.name(), row.created_at)?;
    }
    insert_each(database, statement, rows, |insert, row| {
        insert.execute(params![
            row.id.to_string(),
            row.code.as_str(),
            row.client_id.to_string(),
            row.currency,
            row.scale,
            row.completeness,
            row.gross_minor,
            row.observed_net_minor,
            row.base_currency,
            row.base_scale,
            row.base_gross_minor,
            text(row.fx_snapshot_id),
            row.moved_on.to_string(),
            row.method,
            row.reference,
            row.notes,
            row.ledger_seq,
            row.created_at.to_rfc3339(),
        ])
    })
}

fn load_rates(database: &Connection, rows: &FinanceRows) -> Result<()> {
    insert_each(
        database,
        "INSERT INTO fin_exchange_rate(id, currency, base_currency, rate, rate_on, note, supersedes_id, superseded_at, created_at)
            VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
        &rows.exchange_rates,
        |insert, row| {
            insert.execute(params![
                row.id.to_string(),
                row.currency,
                row.base_currency,
                row.rate.to_canonical_string(),
                row.rate_on.to_string(),
                row.note,
                text(row.supersedes_id),
                row.superseded_at.map(|at| at.to_rfc3339()),
                row.created_at.to_rfc3339(),
            ])
        },
    )
}

fn load_rate_snapshots(database: &Connection, rows: &FinanceRows) -> Result<()> {
    insert_each(
        database,
        "INSERT INTO fin_rate_snapshot(id, currency, base_currency, rate, direction, rate_on, source, catalogue_rate_id, created_at)
            VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
        &rows.rate_snapshots,
        |insert, row| {
            insert.execute(params![
                row.id.to_string(),
                row.currency,
                row.base_currency,
                row.rate.to_canonical_string(),
                row.direction,
                row.rate_on.to_string(),
                row.source,
                text(row.catalogue_rate_id),
                row.created_at.to_rfc3339(),
            ])
        },
    )
}

fn load_sequences(database: &Connection, rows: &FinanceRows) -> Result<()> {
    insert_each(
        database,
        "INSERT INTO fin_numbering_sequence(id, document_kind, client_id, prefix, suffix, min_digits, reset_period, archived_at, created_at)
            VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
        &rows.numbering_sequences,
        |insert, row| {
            insert.execute(params![
                row.id.to_string(),
                row.document_kind,
                text(row.client_id),
                row.prefix,
                row.suffix,
                row.min_digits,
                row.reset_period,
                row.archived_at.map(|at| at.to_rfc3339()),
                row.created_at.to_rfc3339(),
            ])
        },
    )
}

fn load_counters(database: &Connection, rows: &FinanceRows) -> Result<()> {
    insert_each(
        database,
        "INSERT INTO fin_numbering_counter(sequence_id, period_key, next_value)
            VALUES (?1, ?2, ?3)",
        &rows.numbering_counters,
        |insert, row| {
            insert.execute(params![
                row.sequence_id.to_string(),
                row.period_key,
                row.next_value,
            ])
        },
    )
}

fn load_document_numbers(
    database: &Connection,
    rows: &FinanceRows,
    audit_seq: AuditSeq,
) -> Result<()> {
    insert_each(
        database,
        "INSERT INTO fin_document_number(id, document_kind, number, origin, sequence_id, period_key, value, allocated_at, audit_seq)
            VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
        &rows.document_numbers,
        |insert, row| {
            insert.execute(params![
                row.id.to_string(),
                row.document_kind,
                row.number,
                row.origin,
                text(row.sequence_id),
                row.period_key,
                row.value,
                row.allocated_at.to_rfc3339(),
                audit_seq.0,
            ])
        },
    )
}

fn load_job_billing(database: &Connection, rows: &FinanceRows) -> Result<()> {
    insert_each(
        database,
        "INSERT INTO fin_job_billing(job_id, invoice_id, line_id, since)
            VALUES (?1, ?2, ?3, ?4)",
        &rows.job_billing,
        |insert, row| {
            insert.execute(params![
                row.job_id.to_string(),
                row.invoice_id.to_string(),
                row.line_id.to_string(),
                row.since.to_rfc3339(),
            ])
        },
    )
}

fn load_credit_note_lines(database: &Connection, rows: &FinanceRows) -> Result<()> {
    insert_each(
        database,
        "INSERT INTO fin_credit_note_line(id, credit_note_id, invoice_line_id, amount_minor)
            VALUES (?1, ?2, ?3, ?4)",
        &rows.credit_note_lines,
        |insert, row| {
            insert.execute(params![
                row.id.to_string(),
                row.credit_note_id.to_string(),
                row.invoice_line_id.to_string(),
                row.amount_minor,
            ])
        },
    )
}

fn load_invoice_line_rows(database: &Connection, rows: &FinanceRows) -> Result<()> {
    insert_each(
        database,
        "INSERT INTO fin_invoice_line(id, invoice_id, position, job_id, job_code, description, pricing_mode, rate, quantity, unit_kind, unit_name, price_source, amount_minor)
            VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13)",
        &rows.invoice_lines,
        |insert, row| {
            insert.execute(params![
                row.id.to_string(),
                row.invoice_id.to_string(),
                row.position,
                row.job_id.to_string(),
                row.job_code.as_str(),
                row.description,
                row.pricing_mode,
                row.rate,
                row.quantity.to_canonical_string(),
                row.unit_kind,
                row.unit_name,
                row.price_source,
                row.amount_minor,
            ])
        },
    )
}

fn load_bank_fees(database: &Connection, rows: &FinanceRows) -> Result<()> {
    insert_each(
        database,
        "INSERT INTO fin_bank_fee(id, payment_id, refund_id, currency, scale, amount_minor, base_currency, base_minor, fx_snapshot_id, fee_on, created_at)
            VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)",
        &rows.bank_fees,
        |insert, row| {
            insert.execute(params![
                row.id.to_string(),
                text(row.payment_id),
                text(row.refund_id),
                row.currency,
                row.scale,
                row.amount_minor,
                row.base_currency,
                row.base_minor,
                text(row.fx_snapshot_id),
                row.fee_on.to_string(),
                row.created_at.to_rfc3339(),
            ])
        },
    )
}

fn load_cash_reversals(
    database: &Connection,
    rows: &FinanceRows,
    audit_seq: AuditSeq,
) -> Result<()> {
    insert_each(
        database,
        "INSERT INTO fin_cash_reversal(id, payment_id, refund_id, reason, effective_on, created_at, audit_seq)
            VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
        &rows.cash_reversals,
        |insert, row| {
            insert.execute(params![
                row.id.to_string(),
                text(row.payment_id),
                text(row.refund_id),
                row.reason,
                row.effective_on.to_string(),
                row.created_at.to_rfc3339(),
                audit_seq.0,
            ])
        },
    )
}

fn load_settlements(database: &Connection, rows: &FinanceRows, audit_seq: AuditSeq) -> Result<()> {
    insert_each(
        database,
        "INSERT INTO fin_settlement(id, kind, client_id, effective_on, base_currency, difference_kind, difference_minor, implied_rate, policy, reason, created_at, audit_seq)
            VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)",
        &rows.settlements,
        |insert, row| {
            insert.execute(params![
                row.id.to_string(),
                row.kind,
                row.client_id.to_string(),
                row.effective_on.to_string(),
                row.base_currency,
                row.difference_kind,
                row.difference_minor,
                row.implied_rate.map(|rate| rate.to_canonical_string()),
                row.policy,
                row.reason,
                row.created_at.to_rfc3339(),
                audit_seq.0,
            ])
        },
    )
}

fn load_settlement_legs(database: &Connection, rows: &FinanceRows) -> Result<()> {
    insert_each(
        database,
        "INSERT INTO fin_settlement_leg(id, settlement_id, role, invoice_id, credit_note_id, payment_id, refund_id, seq, currency, amount_minor, base_minor)
            VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)",
        &rows.settlement_legs,
        |insert, row| {
            insert.execute(params![
                row.id.to_string(),
                row.settlement_id.to_string(),
                row.role,
                text(row.invoice_id),
                text(row.credit_note_id),
                text(row.payment_id),
                text(row.refund_id),
                row.seq,
                row.currency,
                row.amount_minor,
                row.base_minor,
            ])
        },
    )
}

fn load_reversals(database: &Connection, rows: &FinanceRows, audit_seq: AuditSeq) -> Result<()> {
    insert_each(
        database,
        "INSERT INTO fin_reversal(id, settlement_id, cause, reason, effective_on, created_at, audit_seq)
            VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
        &rows.reversals,
        |insert, row| {
            insert.execute(params![
                row.id.to_string(),
                row.settlement_id.to_string(),
                row.cause,
                row.reason,
                row.effective_on.to_string(),
                row.created_at.to_rfc3339(),
                audit_seq.0,
            ])
        },
    )
}

fn load_share_adjustments(
    database: &Connection,
    rows: &FinanceRows,
    audit_seq: AuditSeq,
) -> Result<()> {
    insert_each(
        database,
        "INSERT INTO fin_share_adjustment(id, leg_id, reversal_id, base_delta_minor, difference_delta_minor, effective_on, created_at, audit_seq)
            VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
        &rows.share_adjustments,
        |insert, row| {
            insert.execute(params![
                row.id.to_string(),
                row.leg_id.to_string(),
                row.reversal_id.to_string(),
                row.base_delta_minor,
                row.difference_delta_minor,
                row.effective_on.to_string(),
                row.created_at.to_rfc3339(),
                audit_seq.0,
            ])
        },
    )
}

fn load_batch_items(database: &Connection, rows: &FinanceRows) -> Result<()> {
    insert_each(
        database,
        "INSERT INTO fin_batch_item(run_id, position, status, request, result_ids, outcome_code, finished_at)
            VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
        &rows.batch_items,
        |insert, row| {
            insert.execute(params![
                row.run_id.to_string(),
                row.position,
                row.status,
                row.request,
                row.result_ids.as_deref().map(id_list),
                row.outcome_code,
                row.finished_at.map(|at| at.to_rfc3339()),
            ])
        },
    )
}

#[cfg(test)]
mod tests {
    use rusqlite::Connection;
    use wl_application::{AuditActor, DatasetFiles, DatasetLocation, NewDatasetInfo};
    use wl_backend_api::BackendError;
    use wl_domain::{
        CivilDate, ClientRow, FinBankFeeRow, FinBatchItemRow, FinBatchRunRow, FinCashReversalRow,
        FinCashRow, FinComponentRow, FinCreditNoteIssueRow, FinCreditNoteLineRow, FinCreditNoteRow,
        FinDocumentNumberRow, FinExchangeRateRow, FinInvoiceIssueRow, FinInvoiceLineRow,
        FinInvoiceRow, FinJobBillingRow, FinNumberingCounterRow, FinNumberingSequenceRow,
        FinPostingRow, FinRateSnapshotRow, FinReversalRow, FinSettlementLegRow, FinSettlementRow,
        FinShareAdjustmentRow, FinVoidRow, FixtureBatch, HumanCode, JobRow, Quantity, Rate,
        RecordCounts, RecordId, UtcTimestamp,
    };

    use super::{MUST_BE_EMPTY, bulk_load};
    use crate::{
        SqliteDatasetFiles,
        connection::{self, Access},
    };

    const INVOICE: u8 = 40;
    const PAYMENT: u8 = 60;
    const SETTLEMENT: u8 = 70;

    fn id(byte: u8) -> RecordId {
        RecordId::from_bytes([byte; 16])
    }

    fn code(text: &str) -> HumanCode {
        HumanCode::parse(text).unwrap()
    }

    fn day() -> CivilDate {
        CivilDate::parse("2025-03-01").unwrap()
    }

    fn now() -> UtcTimestamp {
        UtcTimestamp::parse_rfc3339("2026-12-12T10:00:00.000Z").unwrap()
    }

    fn empty_synthetic_store() -> (tempfile::TempDir, Connection) {
        let directory = tempfile::tempdir().unwrap();
        let location = DatasetLocation::new(directory.path());
        let info = NewDatasetInfo {
            lineage_id: id(200),
            synthetic: true,
            created_at: now(),
            created_by_version: "9.9.9".into(),
            actor: AuditActor::Cli,
        };
        SqliteDatasetFiles.create(&location, info).unwrap();
        let database = connection::open(&location.database(), Access::Write).unwrap();
        (directory, database)
    }

    fn load(database: &Connection, batch: &FixtureBatch) -> wl_backend_api::Result<()> {
        bulk_load(database, batch, now(), AuditActor::Diagnostics)
    }

    fn count(database: &Connection, table: &str) -> i64 {
        let query = format!("SELECT COUNT(*) FROM {table}");
        database.query_row(&query, [], |row| row.get(0)).unwrap()
    }

    fn text(database: &Connection, query: &str) -> String {
        database.query_row(query, [], |row| row.get(0)).unwrap()
    }

    fn job(byte: u8, job_code: &str) -> JobRow {
        JobRow {
            id: id(byte),
            code: code(job_code),
            client_id: id(10),
            title: "Perizia".into(),
            status: "completed".into(),
            currency: "EUR".into(),
            quantity: Quantity::parse("1").unwrap(),
            unit_price_minor: 1000,
            amount_minor: 1000,
            created_at: now(),
        }
    }

    fn number(byte: u8, kind: &str, shown: &str) -> FinDocumentNumberRow {
        FinDocumentNumberRow {
            id: id(byte),
            document_kind: kind.into(),
            number: shown.into(),
            origin: "issued".into(),
            sequence_id: None,
            period_key: None,
            value: None,
            allocated_at: now(),
        }
    }

    fn posting(number_id: u8) -> FinPostingRow {
        FinPostingRow {
            number_id: id(number_id),
            issue_on: day(),
            issued_at: now(),
            scale: 2,
            base_currency: "EUR".into(),
            base_scale: 2,
            fx_snapshot_id: None,
            lines_total_minor: 1000,
            net_minor: 1000,
            tax_basis_minor: 1000,
            tax_total_minor: 0,
            total_minor: 1000,
            base_total_minor: 1000,
            calc_policy: "fin-calc/1".into(),
        }
    }

    fn invoice(byte: u8, shown: &str, number_id: u8) -> FinInvoiceRow {
        FinInvoiceRow {
            id: id(byte),
            code: code(shown),
            client_id: id(10),
            currency: "EUR".into(),
            corrects_invoice_id: None,
            notes: None,
            entered_due_on: None,
            ledger_seq: 1,
            credit_seq: 0,
            created_at: now(),
            issue: Some(FinInvoiceIssueRow {
                posting: posting(number_id),
                due_on: day(),
                client_name: "Zeta Sintetica".into(),
                client_company: None,
                client_address: None,
                client_country: None,
                client_vat_id: None,
                client_tax_code: None,
                payment_terms_days: Some(30),
                voided: None,
            }),
        }
    }

    fn invoice_line(byte: u8, invoice_id: u8, job_id: u8) -> FinInvoiceLineRow {
        FinInvoiceLineRow {
            id: id(byte),
            invoice_id: id(invoice_id),
            position: 1,
            job_id: id(job_id),
            job_code: code("JB-000001"),
            description: "Perizia".into(),
            pricing_mode: None,
            rate: None,
            quantity: Quantity::parse("1").unwrap(),
            unit_kind: None,
            unit_name: None,
            price_source: "manual".into(),
            amount_minor: 1000,
        }
    }

    fn cash(byte: u8, shown: &str) -> FinCashRow {
        FinCashRow {
            id: id(byte),
            code: code(shown),
            client_id: id(10),
            currency: "EUR".into(),
            scale: 2,
            completeness: "complete".into(),
            gross_minor: Some(1000),
            observed_net_minor: None,
            base_currency: "EUR".into(),
            base_scale: 2,
            base_gross_minor: Some(1000),
            fx_snapshot_id: None,
            moved_on: day(),
            method: None,
            reference: None,
            notes: None,
            ledger_seq: 1,
            created_at: now(),
        }
    }

    fn leg(byte: u8, role: &str) -> FinSettlementLegRow {
        FinSettlementLegRow {
            id: id(byte),
            settlement_id: id(SETTLEMENT),
            role: role.into(),
            invoice_id: None,
            credit_note_id: None,
            payment_id: None,
            refund_id: None,
            seq: 1,
            currency: "EUR".into(),
            amount_minor: 1000,
            base_minor: Some(1000),
        }
    }

    /// One issued invoice, one payment and the settlement between them.
    fn settled_invoice() -> FixtureBatch {
        let mut batch = FixtureBatch {
            lineage_id: id(77),
            clients: vec![ClientRow {
                id: id(10),
                code: code("CL-000001"),
                display_name: "Zeta Sintetica".into(),
                default_currency: "EUR".into(),
                created_at: now(),
            }],
            jobs: vec![job(20, "JB-000001")],
            invoices: Vec::new(),
            invoice_lines: Vec::new(),
            payments: Vec::new(),
            allocations: Vec::new(),
            files: Vec::new(),
            business: Default::default(),
        };
        let finance = &mut batch.business.finance;
        finance.document_numbers = vec![number(30, "invoice", "2025-1")];
        finance.invoices = vec![invoice(INVOICE, "IV-000001", 30)];
        finance.invoice_lines = vec![invoice_line(41, INVOICE, 20)];
        finance.payments = vec![cash(PAYMENT, "PM-000001")];
        finance.settlements = vec![FinSettlementRow {
            id: id(SETTLEMENT),
            kind: "payment_allocation".into(),
            client_id: id(10),
            effective_on: day(),
            base_currency: "EUR".into(),
            difference_kind: "none".into(),
            difference_minor: None,
            implied_rate: None,
            policy: "fin-alloc/1".into(),
            reason: None,
            created_at: now(),
        }];
        finance.settlement_legs = vec![
            FinSettlementLegRow {
                invoice_id: Some(id(INVOICE)),
                ..leg(71, "target")
            },
            FinSettlementLegRow {
                payment_id: Some(id(PAYMENT)),
                ..leg(72, "source")
            },
        ];
        batch
    }

    fn voided() -> FinVoidRow {
        FinVoidRow {
            on: day(),
            at: now(),
            reason: "synthetic".into(),
        }
    }

    fn component(byte: u8) -> FinComponentRow {
        FinComponentRow {
            id: id(byte),
            invoice_id: None,
            credit_note_id: None,
            position: 1,
            kind: "tax".into(),
            label: "IVA".into(),
            percent: Some("22".into()),
            fixed_minor: None,
            taxable: false,
            basis_minor: Some(1000),
            amount_minor: Some(220),
            source_component_id: None,
        }
    }

    /// A row for each finance table: a voided and rebilled invoice, a voided
    /// credit note, a refund, a fee, reversals, rates, numbering and a batch.
    fn every_finance_table() -> FixtureBatch {
        let mut batch = settled_invoice();
        let finance = &mut batch.business.finance;
        finance.exchange_rates = vec![FinExchangeRateRow {
            id: id(100),
            currency: "USD".into(),
            base_currency: "EUR".into(),
            rate: Rate::parse("0.9").unwrap(),
            rate_on: day(),
            note: None,
            supersedes_id: None,
            superseded_at: None,
            created_at: now(),
        }];
        finance.rate_snapshots = vec![FinRateSnapshotRow {
            id: id(101),
            currency: "USD".into(),
            base_currency: "EUR".into(),
            rate: Rate::parse("0.9").unwrap(),
            direction: "base_per_unit".into(),
            rate_on: day(),
            source: "catalogue".into(),
            catalogue_rate_id: Some(id(100)),
            created_at: now(),
        }];
        finance.numbering_sequences = vec![FinNumberingSequenceRow {
            id: id(102),
            document_kind: "invoice".into(),
            client_id: None,
            prefix: "".into(),
            suffix: "".into(),
            min_digits: 1,
            reset_period: "yearly".into(),
            archived_at: None,
            created_at: now(),
        }];
        finance.numbering_counters = vec![FinNumberingCounterRow {
            sequence_id: id(102),
            period_key: "2025".into(),
            next_value: 3,
        }];
        finance
            .document_numbers
            .push(number(31, "invoice", "2025-2"));
        finance
            .document_numbers
            .push(number(32, "credit_note", "CN-1"));

        // Invoice 45 billed the job first, was voided and is corrected by the other.
        let mut replaced = invoice(45, "IV-000002", 31);
        replaced.ledger_seq = 0;
        if let Some(issue) = replaced.issue.as_mut() {
            issue.voided = Some(voided());
        }
        finance.invoices[0].corrects_invoice_id = Some(id(45));
        finance.invoices.insert(0, replaced);
        finance.invoice_lines.push(invoice_line(46, 45, 20));
        finance.job_billing = vec![FinJobBillingRow {
            job_id: id(20),
            invoice_id: id(INVOICE),
            line_id: id(41),
            since: now(),
        }];
        finance.credit_notes = vec![FinCreditNoteRow {
            id: id(50),
            code: code("CN-000001"),
            invoice_id: id(INVOICE),
            client_id: id(10),
            scope: "lines".into(),
            currency: "EUR".into(),
            notes: None,
            ledger_seq: 0,
            created_at: now(),
            issue: Some(FinCreditNoteIssueRow {
                posting: posting(32),
                reduction_minor: 1000,
                refundable_minor: 0,
                credit_seq: 1,
                voided: Some(voided()),
            }),
        }];
        finance.credit_note_lines = vec![FinCreditNoteLineRow {
            id: id(51),
            credit_note_id: id(50),
            invoice_line_id: id(41),
            amount_minor: 1000,
        }];
        finance.components = vec![
            FinComponentRow {
                invoice_id: Some(id(INVOICE)),
                ..component(52)
            },
            FinComponentRow {
                credit_note_id: Some(id(50)),
                source_component_id: Some(id(52)),
                ..component(53)
            },
        ];
        finance.refunds = vec![cash(61, "RF-000001")];
        finance.bank_fees = vec![FinBankFeeRow {
            id: id(62),
            payment_id: Some(id(PAYMENT)),
            refund_id: None,
            currency: "EUR".into(),
            scale: 2,
            amount_minor: 3,
            base_currency: "EUR".into(),
            base_minor: 3,
            fx_snapshot_id: None,
            fee_on: day(),
            created_at: now(),
        }];
        finance.cash_reversals = vec![FinCashReversalRow {
            id: id(63),
            payment_id: None,
            refund_id: Some(id(61)),
            reason: "synthetic".into(),
            effective_on: day(),
            created_at: now(),
        }];
        finance.reversals = vec![FinReversalRow {
            id: id(73),
            settlement_id: id(SETTLEMENT),
            cause: "reversal".into(),
            reason: "synthetic".into(),
            effective_on: day(),
            created_at: now(),
        }];
        finance.share_adjustments = vec![FinShareAdjustmentRow {
            id: id(74),
            leg_id: id(71),
            reversal_id: id(73),
            base_delta_minor: -1,
            difference_delta_minor: None,
            effective_on: day(),
            created_at: now(),
        }];
        finance.batch_runs = vec![FinBatchRunRow {
            id: id(80),
            code: code("BT-000001"),
            kind: "payments".into(),
            actor: "cli".into(),
            status: "finished".into(),
            item_count: 1,
            plan_token: "a".repeat(64),
            created_at: now(),
            finished_at: Some(now()),
        }];
        finance.batch_items = vec![FinBatchItemRow {
            run_id: id(80),
            position: 1,
            status: "applied".into(),
            request: "{}".into(),
            result_ids: Some(vec![id(PAYMENT)]),
            outcome_code: None,
            finished_at: Some(now()),
        }];
        batch
    }

    fn counted_tables() -> Vec<String> {
        let counts = serde_json::to_value(RecordCounts::default()).unwrap();
        let names = counts.as_object().unwrap().keys();
        names
            .filter(|name| *name != "audit_event")
            .cloned()
            .collect()
    }

    fn finance_tables() -> Vec<String> {
        let mut tables = counted_tables();
        tables.retain(|name| name.starts_with("fin_"));
        tables
    }

    #[test]
    fn an_issued_invoice_and_its_settlement_load_through_the_triggers() {
        let (_directory, database) = empty_synthetic_store();
        load(&database, &settled_invoice()).unwrap();

        let loaded = [
            "fin_invoice",
            "fin_payment",
            "fin_settlement",
            "fin_settlement_leg",
        ]
        .map(|table| count(&database, table));
        assert_eq!(loaded, [1, 1, 1, 2]);
        assert_eq!(text(&database, "SELECT status FROM fin_invoice"), "issued");
    }

    #[test]
    fn every_finance_table_has_a_loader_and_documents_reach_their_status() {
        let (_directory, database) = empty_synthetic_store();
        load(&database, &every_finance_table()).unwrap();

        let tables = finance_tables();
        assert_eq!(tables.len(), 21);
        for table in tables {
            assert!(count(&database, &table) >= 1, "{table}");
        }
        for (query, expected) in [
            (
                "SELECT group_concat(status, ' ') FROM
                    (SELECT status FROM fin_invoice ORDER BY code)",
                "issued void",
            ),
            ("SELECT status FROM fin_credit_note", "void"),
            (
                "SELECT result_ids FROM fin_batch_item",
                r#"["3c3c3c3c3c3c3c3c3c3c3c3c3c3c3c3c"]"#,
            ),
        ] {
            assert_eq!(text(&database, query), expected, "{query}");
        }
    }

    #[test]
    fn a_draft_stays_a_draft_without_posting_facts() {
        let (_directory, database) = empty_synthetic_store();
        let mut batch = settled_invoice();
        let finance = &mut batch.business.finance;
        finance.invoices[0].issue = None;
        finance.invoices[0].entered_due_on = Some(day());
        finance.settlements.clear();
        finance.settlement_legs.clear();
        load(&database, &batch).unwrap();

        assert_eq!(
            text(
                &database,
                "SELECT status || ' ' || due_on || ' ' || coalesce(number_id, '-') FROM fin_invoice"
            ),
            "draft 2025-03-01 -"
        );
    }

    #[test]
    fn every_counted_table_must_be_empty() {
        for table in counted_tables() {
            let query = format!("SELECT EXISTS(SELECT 1 FROM {table})");
            assert!(MUST_BE_EMPTY.contains(&query.as_str()), "{table}");
        }
    }

    #[test]
    fn a_dataset_with_a_finance_invoice_is_not_loaded_into() {
        let (_directory, database) = empty_synthetic_store();
        // Only the invoice itself, so that no other table can cause the refusal.
        database
            .execute_batch(
                "PRAGMA foreign_keys=OFF;
                INSERT INTO fin_invoice(id, code, client_id, status, currency, created_at)
                    VALUES (printf('%032d', 1), 'IV-000009', 'x', 'draft', 'EUR', 't');",
            )
            .unwrap();

        assert_eq!(
            load(&database, &settled_invoice()),
            Err(BackendError::DatasetNotEmpty)
        );
        assert_eq!(count(&database, "client"), 0);
    }
}
