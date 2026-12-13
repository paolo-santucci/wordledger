//! Code allocation and the reads over business records, inside one transaction. Money is summed in Rust with domain
//! arithmetic, never by SQLite.

use crate::{
    audit, dictionary,
    error::sql,
    migrations::{SUPPORTED_SCHEMA, hex},
};
use rusqlite::{Connection, OptionalExtension, Row, params, types::Value};
use sha2::{Digest, Sha256};
use wl_application::{AuditAction, AuditActor, AuditEntry, CodeSeries};
use wl_backend_api::{BackendError, Result};
use wl_domain::{
    ChannelKind, CodeSet, ColumnTotals, CurrencyTable, DatasetSummary, FeeKind, FileSummary,
    HistoryKind, HumanCode, InvoicePeriod, InvoiceStatus, JobStatus, KnownValueProbe,
    MinimumFeeScope, PartyKind, PriceSource, PricingMode, ProbeField, QuoteStatus, RecordCounts,
    UnitKind, UtcTimestamp, WorkStatus, WorkflowMode,
};

/// Each money column with the currency of every one of its values.
const TOTALS: [(&str, &str); 14] = [
    (
        "client.minimum_fee_minor",
        "SELECT default_currency, minimum_fee_minor FROM client WHERE minimum_fee_minor IS NOT NULL",
    ),
    (
        "client.invoice_threshold_minor",
        "SELECT default_currency, invoice_threshold_minor FROM client
            WHERE invoice_threshold_minor IS NOT NULL",
    ),
    ("job.amount_minor", "SELECT currency, amount_minor FROM job"),
    (
        "job.minimum_fee_minor",
        "SELECT currency, minimum_fee_minor FROM job WHERE minimum_fee_minor IS NOT NULL",
    ),
    (
        "quote.total_minor",
        "SELECT currency, total_minor FROM quote",
    ),
    (
        "quote_item.amount_minor",
        "SELECT q.currency, i.amount_minor FROM quote_item i JOIN quote q ON q.id=i.quote_id",
    ),
    (
        "quote_item.minimum_fee_minor",
        "SELECT q.currency, i.minimum_fee_minor FROM quote_item i JOIN quote q ON q.id=i.quote_id
            WHERE i.minimum_fee_minor IS NOT NULL",
    ),
    (
        "invoice.total_minor",
        "SELECT currency, total_minor FROM invoice",
    ),
    (
        "invoice.base_total_minor",
        "SELECT base_currency, base_total_minor FROM invoice",
    ),
    (
        "invoice_line.amount_minor",
        "SELECT i.currency, l.amount_minor FROM invoice_line l JOIN invoice i ON i.id=l.invoice_id",
    ),
    (
        "payment.amount_minor",
        "SELECT currency, amount_minor FROM payment",
    ),
    (
        "payment.fee_minor",
        "SELECT currency, fee_minor FROM payment WHERE fee_minor IS NOT NULL",
    ),
    (
        "allocation.amount_minor",
        "SELECT currency, amount_minor FROM allocation",
    ),
    (
        "allocation.base_amount_minor",
        "SELECT i.base_currency, a.base_amount_minor FROM allocation a
            JOIN invoice i ON i.id=a.invoice_id",
    ),
];

/// Whether this version recognises a stored code.
type IsKnown = fn(&str) -> bool;

/// Every column holding a code this version may not recognise, with its test.
const CODED: [(&str, IsKnown); 33] = [
    ("business_setting.default_currency", is_currency),
    ("business_setting.workflow_mode", is_code::<WorkflowMode>),
    ("client.default_currency", is_currency),
    ("client.kind", is_code::<PartyKind>),
    ("client.locale", is_locale),
    ("client.minimum_fee_scope", is_code::<MinimumFeeScope>),
    ("client.invoice_period", is_code::<InvoicePeriod>),
    ("client_history.kind", is_code::<HistoryKind>),
    ("party_channel.kind", is_code::<ChannelKind>),
    ("unit.kind", is_code::<UnitKind>),
    ("price.currency", is_currency),
    ("special_status.colour", is_colour),
    ("special_status.applies_to", is_applies_to),
    ("project.status", is_code::<WorkStatus>),
    ("quote.currency", is_currency),
    ("quote.status", is_code::<QuoteStatus>),
    ("quote.conversion_target", is_conversion_target),
    ("quote_item.pricing_mode", is_code::<PricingMode>),
    ("quote_item.unit_kind", is_code::<UnitKind>),
    ("quote_item.source_unit_kind", is_code::<UnitKind>),
    ("quote_item.price_source", is_code::<PriceSource>),
    ("job.status", is_code::<JobStatus>),
    ("job.currency", is_currency),
    ("job.pricing_mode", is_code::<PricingMode>),
    ("job.unit_kind", is_code::<UnitKind>),
    ("job.source_unit_kind", is_code::<UnitKind>),
    ("job.price_source", is_code::<PriceSource>),
    ("invoice.status", is_code::<InvoiceStatus>),
    ("invoice.currency", is_currency),
    ("invoice.base_currency", is_currency),
    ("payment.currency", is_currency),
    ("payment.fee_kind", is_code::<FeeKind>),
    ("allocation.currency", is_currency),
];

pub(crate) fn allocate_code(
    database: &Connection,
    series: CodeSeries,
    at: UtcTimestamp,
    actor: AuditActor,
) -> Result<HumanCode> {
    let entry = AuditEntry {
        detail_code: Some(series.name()),
        ..AuditEntry::succeeded(at, actor, AuditAction::CodeAllocate)
    };
    let audit_seq = audit::append_audit(database, &entry)?;
    let (prefix, number): (String, i64) = database
        .query_row(
            "UPDATE code_series SET next_value = next_value + 1 WHERE series = ?1
                RETURNING prefix, next_value - 1",
            [series.name()],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .map_err(sql)?;
    let number = u64::try_from(number).map_err(|_| BackendError::DatasetDamaged)?;
    let code = HumanCode::new(&prefix, number)?;
    database
        .execute(
            INSERT_ALLOCATION,
            params![code.as_str(), series.name(), at.to_rfc3339(), audit_seq.0],
        )
        .map_err(sql)?;
    Ok(code)
}

pub(crate) const INSERT_ALLOCATION: &str =
    "INSERT INTO code_allocation(code, series, allocated_at, audit_seq)
    VALUES (?1, ?2, ?3, ?4)";

/// The summary of a store at the current schema.
pub(crate) fn summary(database: &Connection) -> Result<DatasetSummary> {
    summary_at(database, SUPPORTED_SCHEMA)
}

/// The summary of a store of `schema`: what it does not have yet counts as
/// empty.
pub(crate) fn summary_at(database: &Connection, schema: u32) -> Result<DatasetSummary> {
    Ok(DatasetSummary {
        counts: counts(database, schema)?,
        totals: totals(database, schema)?,
        files: files(database)?,
        unknown_values: unknown_values(database, schema)?,
    })
}

fn counts(database: &Connection, schema: u32) -> Result<RecordCounts> {
    let count = |name| -> Result<u64> {
        if !dictionary::tables_at(schema).any(|table| table.name == name) {
            return Ok(0);
        }
        // A name of the dictionary, never text from outside.
        let rows: i64 = database
            .query_row(&format!("SELECT COUNT(*) FROM {name}"), [], |row| {
                row.get(0)
            })
            .map_err(sql)?;
        u64::try_from(rows).map_err(|_| BackendError::Storage)
    };
    Ok(RecordCounts {
        client: count("client")?,
        job: count("job")?,
        invoice: count("invoice")?,
        invoice_line: count("invoice_line")?,
        payment: count("payment")?,
        allocation: count("allocation")?,
        file: count("file")?,
        audit_event: count("audit_event")?,
        contact: count("contact")?,
        party_channel: count("party_channel")?,
        client_category: count("client_category")?,
        client_history: count("client_history")?,
        service_group: count("service_group")?,
        service: count("service")?,
        unit: count("unit")?,
        unit_ratio: count("unit_ratio")?,
        price: count("price")?,
        special_status: count("special_status")?,
        project: count("project")?,
        quote: count("quote")?,
        quote_item: count("quote_item")?,
        job_special_status: count("job_special_status")?,
        project_special_status: count("project_special_status")?,
        job_membership_change: count("job_membership_change")?,
        idempotency_record: count("idempotency_record")?,
    })
}

/// Runs `visit` on one row at a time, so no table is held in memory.
fn for_each_row(
    database: &Connection,
    query: &str,
    mut visit: impl FnMut(&Row<'_>) -> Result<()>,
) -> Result<()> {
    let mut statement = database.prepare(query).map_err(sql)?;
    let mut rows = statement.query([]).map_err(sql)?;
    while let Some(row) = rows.next().map_err(sql)? {
        visit(row)?;
    }
    Ok(())
}

fn totals(database: &Connection, schema: u32) -> Result<ColumnTotals> {
    let mut totals = ColumnTotals::default();
    let present = TOTALS
        .into_iter()
        .filter(|(column, _)| dictionary::has_column(schema, column));
    for (column, query) in present {
        for_each_row(database, query, |row| {
            let currency: String = row.get(0).map_err(sql)?;
            let minor: i64 = row.get(1).map_err(sql)?;
            Ok(totals.add(column, &currency, minor.into())?)
        })?;
    }
    Ok(totals)
}

/// The digest covers one `<sha256> <byte_len>` line per file, in line order.
fn files(database: &Connection) -> Result<FileSummary> {
    let mut summary = FileSummary::default();
    let mut digest = Sha256::new();
    for_each_row(
        database,
        "SELECT sha256, byte_len FROM file ORDER BY sha256, CAST(byte_len AS TEXT)",
        |row| {
            let sha256: String = row.get(0).map_err(sql)?;
            let byte_len: i64 = row.get(1).map_err(sql)?;
            let bytes = u64::try_from(byte_len).map_err(|_| BackendError::DatasetDamaged)?;
            summary.count += 1;
            summary.bytes = summary
                .bytes
                .checked_add(bytes)
                .ok_or(BackendError::ArithmeticOverflow)?;
            digest.update(format!("{sha256} {bytes}\n"));
            Ok(())
        },
    )?;
    summary.digest = hex(&digest.finalize());
    Ok(summary)
}

fn is_currency(raw: &str) -> bool {
    CurrencyTable::builtin().get(raw).is_ok()
}

fn is_code<T: CodeSet>(raw: &str) -> bool {
    T::parse_code(raw).is_some()
}

fn is_locale(raw: &str) -> bool {
    matches!(raw, "it" | "en")
}

fn is_colour(raw: &str) -> bool {
    matches!(raw, "amber" | "blue" | "green" | "red" | "violet" | "grey")
}

fn is_applies_to(raw: &str) -> bool {
    matches!(raw, "jobs" | "projects" | "both")
}

fn is_conversion_target(raw: &str) -> bool {
    matches!(raw, "project" | "independent")
}

/// The money columns a total is kept of.
#[cfg(test)]
pub(crate) fn totalled_columns() -> impl Iterator<Item = &'static str> {
    TOTALS.iter().map(|(column, _)| *column)
}

/// The columns checked for codes this version does not recognise.
#[cfg(test)]
pub(crate) fn coded_columns() -> impl Iterator<Item = &'static str> {
    CODED.iter().map(|(column, _)| *column)
}

fn unknown_values(database: &Connection, schema: u32) -> Result<u64> {
    let mut unknown = 0;
    let present = CODED
        .into_iter()
        .filter(|(column, _)| dictionary::has_column(schema, column));
    for (column, is_known) in present {
        let (table, name) = column.split_once('.').ok_or(BackendError::Storage)?;
        // Constants of this file, never text from outside.
        let query = format!("SELECT {name} FROM {table} WHERE {name} IS NOT NULL");
        for_each_row(database, &query, |row| {
            let raw: String = row.get(0).map_err(sql)?;
            unknown += u64::from(!is_known(&raw));
            Ok(())
        })?;
    }
    Ok(unknown)
}

/// The closed set of statements a probe can reach.
fn probe_query(field: ProbeField) -> &'static str {
    match field {
        ProbeField::ClientDisplayName => "SELECT display_name FROM client WHERE code=?1",
        ProbeField::ClientDefaultCurrency => "SELECT default_currency FROM client WHERE code=?1",
        ProbeField::JobTitle => "SELECT title FROM job WHERE code=?1",
        ProbeField::JobStatus => "SELECT status FROM job WHERE code=?1",
        ProbeField::JobCurrency => "SELECT currency FROM job WHERE code=?1",
        ProbeField::JobQuantity => "SELECT quantity FROM job WHERE code=?1",
        ProbeField::JobAmountMinor => "SELECT amount_minor FROM job WHERE code=?1",
        ProbeField::InvoiceStatus => "SELECT status FROM invoice WHERE code=?1",
        ProbeField::InvoiceCurrency => "SELECT currency FROM invoice WHERE code=?1",
        ProbeField::InvoiceTotalMinor => "SELECT total_minor FROM invoice WHERE code=?1",
        ProbeField::InvoiceBaseTotalMinor => "SELECT base_total_minor FROM invoice WHERE code=?1",
        ProbeField::PaymentCurrency => "SELECT currency FROM payment WHERE code=?1",
        ProbeField::PaymentAmountMinor => "SELECT amount_minor FROM payment WHERE code=?1",
        ProbeField::PaymentFeeKind => "SELECT fee_kind FROM payment WHERE code=?1",
    }
}

pub(crate) fn known_value(
    database: &Connection,
    probe: &KnownValueProbe,
) -> Result<Option<String>> {
    let value = database
        .query_row(probe_query(probe.field), [probe.code.as_str()], |row| {
            row.get(0)
        })
        .optional()
        .map_err(sql)?;
    match value {
        None | Some(Value::Null) => Ok(None),
        Some(Value::Text(text)) => Ok(Some(text)),
        Some(Value::Integer(number)) => Ok(Some(number.to_string())),
        Some(Value::Real(_) | Value::Blob(_)) => Err(BackendError::DatasetDamaged),
    }
}
