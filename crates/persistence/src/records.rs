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
    CodeSet, ColumnTotals, CurrencyTable, DatasetSummary, FeeKind, FileSummary, HumanCode,
    InvoiceStatus, JobStatus, KnownValueProbe, ProbeField, RecordCounts, UtcTimestamp,
};

/// Each money column with the currency of every one of its values.
const TOTALS: [(&str, &str); 8] = [
    ("job.amount_minor", "SELECT currency, amount_minor FROM job"),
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

/// Every stored code this version may not recognise, with its test.
const CODED: [(&str, IsKnown); 9] = [
    ("SELECT default_currency FROM client", is_currency),
    ("SELECT currency FROM job", is_currency),
    ("SELECT currency FROM invoice", is_currency),
    ("SELECT base_currency FROM invoice", is_currency),
    ("SELECT currency FROM payment", is_currency),
    ("SELECT currency FROM allocation", is_currency),
    ("SELECT status FROM job", is_code::<JobStatus>),
    ("SELECT status FROM invoice", is_code::<InvoiceStatus>),
    (
        "SELECT fee_kind FROM payment WHERE fee_kind IS NOT NULL",
        is_code::<FeeKind>,
    ),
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

/// The summary of a store of `schema`: a table it does not have yet counts as
/// empty. [`TOTALS`] and [`CODED`] name only columns every archivable schema has.
pub(crate) fn summary_at(database: &Connection, schema: u32) -> Result<DatasetSummary> {
    Ok(DatasetSummary {
        counts: counts(database, schema)?,
        totals: totals(database)?,
        files: files(database)?,
        unknown_values: unknown_values(database)?,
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

fn totals(database: &Connection) -> Result<ColumnTotals> {
    let mut totals = ColumnTotals::default();
    for (column, query) in TOTALS {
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

fn unknown_values(database: &Connection) -> Result<u64> {
    let mut unknown = 0;
    for (query, is_known) in CODED {
        for_each_row(database, query, |row| {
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
