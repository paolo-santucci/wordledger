//! Code allocation and the reads over business records, inside one transaction. Money is summed in Rust with domain
//! arithmetic, never by SQLite.

use crate::{
    audit, dictionary,
    error::sql,
    inspection::has_table,
    migrations::{SUPPORTED_SCHEMA, hex},
};
use rusqlite::{Connection, OptionalExtension, Row, params, types::Value};
use sha2::{Digest, Sha256};
use wl_application::{AuditAction, AuditActor, AuditEntry, CodeSeries};
use wl_backend_api::{
    BackendError, BlobHash, ExclusionReason, FieldError, FieldId, FieldReason, Result,
    RuleViolation,
};
use wl_domain::finance::codes::{
    BatchItemStatus, BatchKind, BatchStatus, Completeness, ComponentKind, CreditScopeKind,
    DifferenceKind, DocumentKind, DocumentStatus, LegRole, NumberOrigin, RateDirection, RateSource,
    ResetPeriod, ReversalCause, SettlementKind,
};
use wl_domain::{
    ChannelKind, CodeSet, ColumnTotals, CurrencyTable, DatasetSummary, FeeKind, FileSummary,
    HistoryKind, HumanCode, InvoicePeriod, InvoiceStatus, JobStatus, KnownValueProbe,
    MinimumFeeScope, PartyKind, PriceSource, PricingMode, ProbeField, QuoteStatus, RecordCounts,
    UnitKind, UtcTimestamp, WorkStatus, WorkflowMode,
};

/// Each money column with the currency of every one of its values.
const TOTALS: [(&str, &str); 46] = [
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
    (
        "fin_invoice.lines_total_minor",
        "SELECT currency, lines_total_minor FROM fin_invoice WHERE lines_total_minor IS NOT NULL",
    ),
    (
        "fin_invoice.net_minor",
        "SELECT currency, net_minor FROM fin_invoice WHERE net_minor IS NOT NULL",
    ),
    (
        "fin_invoice.tax_basis_minor",
        "SELECT currency, tax_basis_minor FROM fin_invoice WHERE tax_basis_minor IS NOT NULL",
    ),
    (
        "fin_invoice.tax_total_minor",
        "SELECT currency, tax_total_minor FROM fin_invoice WHERE tax_total_minor IS NOT NULL",
    ),
    (
        "fin_invoice.total_minor",
        "SELECT currency, total_minor FROM fin_invoice WHERE total_minor IS NOT NULL",
    ),
    (
        "fin_invoice.base_total_minor",
        "SELECT base_currency, base_total_minor FROM fin_invoice WHERE base_total_minor IS NOT NULL",
    ),
    (
        "fin_invoice_line.amount_minor",
        "SELECT i.currency, l.amount_minor FROM fin_invoice_line l JOIN fin_invoice i ON i.id=l.invoice_id WHERE l.amount_minor IS NOT NULL",
    ),
    (
        "fin_component.fixed_minor",
        "SELECT coalesce(i.currency, n.currency), c.fixed_minor FROM fin_component c LEFT JOIN fin_invoice i ON i.id=c.invoice_id LEFT JOIN fin_credit_note n ON n.id=c.credit_note_id WHERE c.fixed_minor IS NOT NULL",
    ),
    (
        "fin_component.basis_minor",
        "SELECT coalesce(i.currency, n.currency), c.basis_minor FROM fin_component c LEFT JOIN fin_invoice i ON i.id=c.invoice_id LEFT JOIN fin_credit_note n ON n.id=c.credit_note_id WHERE c.basis_minor IS NOT NULL",
    ),
    (
        "fin_component.amount_minor",
        "SELECT coalesce(i.currency, n.currency), c.amount_minor FROM fin_component c LEFT JOIN fin_invoice i ON i.id=c.invoice_id LEFT JOIN fin_credit_note n ON n.id=c.credit_note_id WHERE c.amount_minor IS NOT NULL",
    ),
    (
        "fin_credit_note.lines_total_minor",
        "SELECT currency, lines_total_minor FROM fin_credit_note WHERE lines_total_minor IS NOT NULL",
    ),
    (
        "fin_credit_note.net_minor",
        "SELECT currency, net_minor FROM fin_credit_note WHERE net_minor IS NOT NULL",
    ),
    (
        "fin_credit_note.tax_basis_minor",
        "SELECT currency, tax_basis_minor FROM fin_credit_note WHERE tax_basis_minor IS NOT NULL",
    ),
    (
        "fin_credit_note.tax_total_minor",
        "SELECT currency, tax_total_minor FROM fin_credit_note WHERE tax_total_minor IS NOT NULL",
    ),
    (
        "fin_credit_note.total_minor",
        "SELECT currency, total_minor FROM fin_credit_note WHERE total_minor IS NOT NULL",
    ),
    (
        "fin_credit_note.reduction_minor",
        "SELECT currency, reduction_minor FROM fin_credit_note WHERE reduction_minor IS NOT NULL",
    ),
    (
        "fin_credit_note.refundable_minor",
        "SELECT currency, refundable_minor FROM fin_credit_note WHERE refundable_minor IS NOT NULL",
    ),
    (
        "fin_credit_note.base_total_minor",
        "SELECT base_currency, base_total_minor FROM fin_credit_note WHERE base_total_minor IS NOT NULL",
    ),
    (
        "fin_credit_note_line.amount_minor",
        "SELECT n.currency, l.amount_minor FROM fin_credit_note_line l JOIN fin_credit_note n ON n.id=l.credit_note_id WHERE l.amount_minor IS NOT NULL",
    ),
    (
        "fin_payment.gross_minor",
        "SELECT currency, gross_minor FROM fin_payment WHERE gross_minor IS NOT NULL",
    ),
    (
        "fin_payment.observed_net_minor",
        "SELECT currency, observed_net_minor FROM fin_payment WHERE observed_net_minor IS NOT NULL",
    ),
    (
        "fin_payment.base_gross_minor",
        "SELECT base_currency, base_gross_minor FROM fin_payment WHERE base_gross_minor IS NOT NULL",
    ),
    (
        "fin_refund.gross_minor",
        "SELECT currency, gross_minor FROM fin_refund WHERE gross_minor IS NOT NULL",
    ),
    (
        "fin_refund.observed_net_minor",
        "SELECT currency, observed_net_minor FROM fin_refund WHERE observed_net_minor IS NOT NULL",
    ),
    (
        "fin_refund.base_gross_minor",
        "SELECT base_currency, base_gross_minor FROM fin_refund WHERE base_gross_minor IS NOT NULL",
    ),
    (
        "fin_bank_fee.amount_minor",
        "SELECT currency, amount_minor FROM fin_bank_fee WHERE amount_minor IS NOT NULL",
    ),
    (
        "fin_bank_fee.base_minor",
        "SELECT base_currency, base_minor FROM fin_bank_fee WHERE base_minor IS NOT NULL",
    ),
    (
        "fin_settlement.difference_minor",
        "SELECT base_currency, difference_minor FROM fin_settlement WHERE difference_minor IS NOT NULL",
    ),
    (
        "fin_settlement_leg.amount_minor",
        "SELECT currency, amount_minor FROM fin_settlement_leg WHERE amount_minor IS NOT NULL",
    ),
    (
        "fin_settlement_leg.base_minor",
        "SELECT s.base_currency, l.base_minor FROM fin_settlement_leg l JOIN fin_settlement s ON s.id=l.settlement_id WHERE l.base_minor IS NOT NULL",
    ),
    (
        "fin_share_adjustment.base_delta_minor",
        "SELECT s.base_currency, a.base_delta_minor FROM fin_share_adjustment a JOIN fin_settlement_leg l ON l.id=a.leg_id JOIN fin_settlement s ON s.id=l.settlement_id WHERE a.base_delta_minor IS NOT NULL",
    ),
    (
        "fin_share_adjustment.difference_delta_minor",
        "SELECT s.base_currency, a.difference_delta_minor FROM fin_share_adjustment a JOIN fin_settlement_leg l ON l.id=a.leg_id JOIN fin_settlement s ON s.id=l.settlement_id WHERE a.difference_delta_minor IS NOT NULL",
    ),
];

/// Whether this version recognises a stored code.
type IsKnown = fn(&str) -> bool;

/// Every column holding a code this version may not recognise, with its test.
const CODED: [(&str, IsKnown); 73] = [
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
    ("fin_exchange_rate.currency", is_currency),
    ("fin_exchange_rate.base_currency", is_currency),
    ("fin_rate_snapshot.currency", is_currency),
    ("fin_rate_snapshot.base_currency", is_currency),
    ("fin_rate_snapshot.direction", is_code::<RateDirection>),
    ("fin_rate_snapshot.source", is_code::<RateSource>),
    (
        "fin_numbering_sequence.document_kind",
        is_code::<DocumentKind>,
    ),
    (
        "fin_numbering_sequence.reset_period",
        is_code::<ResetPeriod>,
    ),
    ("fin_document_number.document_kind", is_code::<DocumentKind>),
    ("fin_document_number.origin", is_code::<NumberOrigin>),
    ("fin_invoice.status", is_code::<DocumentStatus>),
    ("fin_invoice.currency", is_currency),
    ("fin_invoice.base_currency", is_currency),
    ("fin_invoice_line.pricing_mode", is_code::<PricingMode>),
    ("fin_invoice_line.unit_kind", is_code::<UnitKind>),
    ("fin_invoice_line.price_source", is_code::<PriceSource>),
    ("fin_credit_note.status", is_code::<DocumentStatus>),
    ("fin_credit_note.scope", is_code::<CreditScopeKind>),
    ("fin_credit_note.currency", is_currency),
    ("fin_credit_note.base_currency", is_currency),
    ("fin_component.kind", is_code::<ComponentKind>),
    ("fin_payment.currency", is_currency),
    ("fin_payment.base_currency", is_currency),
    ("fin_payment.completeness", is_code::<Completeness>),
    ("fin_refund.currency", is_currency),
    ("fin_refund.base_currency", is_currency),
    ("fin_refund.completeness", is_code::<Completeness>),
    ("fin_bank_fee.currency", is_currency),
    ("fin_bank_fee.base_currency", is_currency),
    ("fin_settlement.kind", is_code::<SettlementKind>),
    ("fin_settlement.base_currency", is_currency),
    ("fin_settlement.difference_kind", is_code::<DifferenceKind>),
    ("fin_settlement_leg.role", is_code::<LegRole>),
    ("fin_settlement_leg.currency", is_currency),
    ("fin_reversal.cause", is_code::<ReversalCause>),
    ("fin_batch_run.kind", is_code::<BatchKind>),
    ("fin_batch_run.actor", is_audit_actor),
    ("fin_batch_run.status", is_code::<BatchStatus>),
    ("fin_batch_item.status", is_code::<BatchItemStatus>),
    ("fin_batch_item.outcome_code", is_outcome_code),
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
        fin_bank_fee: count("fin_bank_fee")?,
        fin_batch_item: count("fin_batch_item")?,
        fin_batch_run: count("fin_batch_run")?,
        fin_cash_reversal: count("fin_cash_reversal")?,
        fin_component: count("fin_component")?,
        fin_credit_note: count("fin_credit_note")?,
        fin_credit_note_line: count("fin_credit_note_line")?,
        fin_document_number: count("fin_document_number")?,
        fin_exchange_rate: count("fin_exchange_rate")?,
        fin_invoice: count("fin_invoice")?,
        fin_invoice_line: count("fin_invoice_line")?,
        fin_job_billing: count("fin_job_billing")?,
        fin_numbering_counter: count("fin_numbering_counter")?,
        fin_numbering_sequence: count("fin_numbering_sequence")?,
        fin_payment: count("fin_payment")?,
        fin_rate_snapshot: count("fin_rate_snapshot")?,
        fin_refund: count("fin_refund")?,
        fin_reversal: count("fin_reversal")?,
        fin_settlement: count("fin_settlement")?,
        fin_settlement_leg: count("fin_settlement_leg")?,
        fin_share_adjustment: count("fin_share_adjustment")?,
        doc_facts: count("doc_facts")?,
        doc_issue_journal: count("doc_issue_journal")?,
        doc_issuer: count("doc_issuer")?,
        doc_rendition: count("doc_rendition")?,
        fs_entry: count("fs_entry")?,
        fs_entry_version: count("fs_entry_version")?,
        fs_folder_template: count("fs_folder_template")?,
        fs_incident: count("fs_incident")?,
        fs_operation: count("fs_operation")?,
        fs_operation_step: count("fs_operation_step")?,
        fs_record_folder: count("fs_record_folder")?,
        tpl_default: count("tpl_default")?,
        tpl_legacy_source: count("tpl_legacy_source")?,
        tpl_template: count("tpl_template")?,
        tpl_version: count("tpl_version")?,
        tpl_version_file: count("tpl_version_file")?,
        act_proposal: count("act_proposal")?,
        act_proposal_target: count("act_proposal_target")?,
        ui_saved_view: count("ui_saved_view")?,
        time_session: count("time_session")?,
        time_interval: count("time_interval")?,
        time_entry: count("time_entry")?,
        time_entry_correction: count("time_entry_correction")?,
        kb_article: count("kb_article")?,
        kb_attachment: count("kb_attachment")?,
        cal_reminder: count("cal_reminder")?,
        imp_run: count("imp_run")?,
        imp_row: count("imp_row")?,
        mig_run: count("mig_run")?,
        mig_source_file: count("mig_source_file")?,
        mig_id_map: count("mig_id_map")?,
        mig_payload: count("mig_payload")?,
        mig_skipped: count("mig_skipped")?,
        mig_signoff: count("mig_signoff")?,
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

/// One blob the database refers to, and how many `file` rows name it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReferencedBlob {
    pub sha256: String,
    pub byte_len: u64,
    pub file_rows: u64,
}

/// The distinct blobs of a store, ordered by digest: those of the `blob` table,
/// where the schema has one, and of every `file` row.
pub(crate) fn referenced_blobs(database: &Connection) -> Result<Vec<ReferencedBlob>> {
    let registered = if has_table(database, "blob")? {
        "SELECT sha256, byte_len, NULL AS file_row FROM blob UNION ALL "
    } else {
        ""
    };
    // Constants of this file, never text from outside.
    let query = format!(
        "SELECT sha256, byte_len, count(file_row) FROM
            ({registered}SELECT sha256, byte_len, 1 AS file_row FROM file)
            GROUP BY sha256, byte_len ORDER BY sha256"
    );
    let mut blobs: Vec<ReferencedBlob> = Vec::new();
    for_each_row(database, &query, |row| {
        let sha256: String = row.get(0).map_err(sql)?;
        let byte_len: i64 = row.get(1).map_err(sql)?;
        let file_rows: i64 = row.get(2).map_err(sql)?;
        // The digest becomes a file name, and names one length only.
        if BlobHash::from_hex(&sha256).is_none()
            || blobs.last().is_some_and(|last| last.sha256 == sha256)
        {
            return Err(BackendError::DatasetDamaged);
        }
        blobs.push(ReferencedBlob {
            sha256,
            byte_len: u64::try_from(byte_len).map_err(|_| BackendError::DatasetDamaged)?,
            file_rows: u64::try_from(file_rows).map_err(|_| BackendError::DatasetDamaged)?,
        });
        Ok(())
    })?;
    Ok(blobs)
}

fn is_currency(raw: &str) -> bool {
    CurrencyTable::builtin().get(raw).is_ok()
}

fn is_code<T: CodeSet>(raw: &str) -> bool {
    T::parse_code(raw).is_some()
}

fn is_audit_actor(raw: &str) -> bool {
    use AuditActor as A;
    [A::Gui, A::Cli, A::Mcp, A::Diagnostics, A::System]
        .into_iter()
        .any(|actor| actor.code() == raw)
}

/// Why a batch item was left out or refused: the stable reason code of the
/// refusal, or its code when it has no reason.
fn is_outcome_code(raw: &str) -> bool {
    use BackendError as B;
    use ExclusionReason as E;
    let excluded = [
        E::NotCompleted,
        E::Cancelled,
        E::AlreadyBilled,
        E::LegacyBilled,
        E::UnknownCurrency,
        E::NoAmount,
        E::ClientMismatch,
        E::CurrencyMismatch,
        E::AmountRequired,
    ];
    let failed = [
        B::Conflict,
        B::InvalidValue,
        B::Storage,
        B::Busy,
        B::NeedsReview,
        B::ArithmeticOverflow,
        B::UnknownCurrency,
        B::CurrencyMismatch,
        B::AccessDenied,
        B::NotFound,
        B::PlanStale,
    ];
    excluded.into_iter().any(|reason| reason.code() == raw)
        || failed.into_iter().any(|error| error.code() == raw)
        || RULES
            .into_iter()
            .any(|rule| B::Rule(rule).reason_code() == Some(raw))
        || FIELD_REASONS.into_iter().any(|reason| {
            let error = FieldError {
                field: FieldId::InvoiceComponents,
                reason,
            };
            B::Validation(error).reason_code() == Some(raw)
        })
}

const FIELD_REASONS: [FieldReason; 11] = [
    FieldReason::Required,
    FieldReason::TooLong,
    FieldReason::Malformed,
    FieldReason::OutOfRange,
    FieldReason::ExcessScale,
    FieldReason::DateOrder,
    FieldReason::Duplicate,
    FieldReason::UnknownCode,
    FieldReason::Negative,
    FieldReason::NotPositive,
    FieldReason::PercentNotAllowed,
];

const RULES: [RuleViolation; 64] = [
    RuleViolation::ArchivedReference,
    RuleViolation::ProspectNotAllowed,
    RuleViolation::NotAProspect,
    RuleViolation::ClientMismatch,
    RuleViolation::ModeForbidsProject,
    RuleViolation::ModeForbidsProjectJob,
    RuleViolation::ModeRequiresProject,
    RuleViolation::ModeForbidsDetach,
    RuleViolation::QuoteNotEditable,
    RuleViolation::QuoteNotAccepted,
    RuleViolation::QuoteAlreadyConverted,
    RuleViolation::QuoteEmpty,
    RuleViolation::NoPrice,
    RuleViolation::UnitMismatch,
    RuleViolation::DuplicateActivePrice,
    RuleViolation::DuplicateActiveRatio,
    RuleViolation::DuplicateName,
    RuleViolation::PrimaryChannelRequired,
    RuleViolation::HierarchyCycle,
    RuleViolation::InvalidTransition,
    RuleViolation::RecordCancelled,
    RuleViolation::FinancialRestatementRequired,
    RuleViolation::JobNotCompleted,
    RuleViolation::JobAlreadyBilled,
    RuleViolation::JobBilled,
    RuleViolation::JobLegacyBilled,
    RuleViolation::JobHasNoAmount,
    RuleViolation::NotADraft,
    RuleViolation::DraftEmpty,
    RuleViolation::TotalNotPositive,
    RuleViolation::NegativeNet,
    RuleViolation::NegativeTaxBasis,
    RuleViolation::DueBeforeIssue,
    RuleViolation::RateRequired,
    RuleViolation::RateNotAllowed,
    RuleViolation::DocumentNotIssued,
    RuleViolation::DocumentVoid,
    RuleViolation::VoidBlocked,
    RuleViolation::NotVoided,
    RuleViolation::LegacyReadOnly,
    RuleViolation::CreditExceedsInvoice,
    RuleViolation::CreditExceedsRefundable,
    RuleViolation::CreditLineExceeded,
    RuleViolation::CreditVoidOrder,
    RuleViolation::CreditNothingLeft,
    RuleViolation::NumberCollision,
    RuleViolation::SequenceOverlap,
    RuleViolation::SequenceFormat,
    RuleViolation::NextValueUsed,
    RuleViolation::NumberingNotConfigured,
    RuleViolation::BaseCurrencyLocked,
    RuleViolation::OverAllocatedDocument,
    RuleViolation::OverAllocatedCash,
    RuleViolation::AllocationBeforePosting,
    RuleViolation::AmountsRequired,
    RuleViolation::SameCurrencyAmountsDiffer,
    RuleViolation::AlreadyReversed,
    RuleViolation::ReversalBeforePosting,
    RuleViolation::ActiveAllocations,
    RuleViolation::CreditDependsOnPayment,
    RuleViolation::RefundExceedsCredit,
    RuleViolation::NetOnlyNotAllowed,
    RuleViolation::BatchTooLarge,
    RuleViolation::BatchEmpty,
];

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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_batch_item_outcome_is_an_exclusion_or_a_refusal_code() {
        for known in [
            ExclusionReason::AmountRequired.code(),
            ExclusionReason::Cancelled.code(),
            BackendError::Rule(RuleViolation::OverAllocatedCash)
                .reason_code()
                .unwrap(),
            BackendError::PlanStale.code(),
        ] {
            assert!(is_outcome_code(known), "{known}");
        }
        for unknown in ["", "RULE_VIOLATION_X", "over_allocated_cash"] {
            assert!(!is_outcome_code(unknown), "{unknown}");
        }
        assert!(is_audit_actor("cli"));
        assert!(!is_audit_actor("web"));
    }
}
