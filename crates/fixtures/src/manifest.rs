//! The fixture manifest: what a dataset loaded from a fixture must still hold.
//! Integers that can grow are decimal strings; arrays are sorted.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use wl_domain::{
    CodeSet, ColumnTotals, CurrencyTable, DomainError, FeeKind, FileSummary, FixtureBatch,
    FixtureSize, HumanCode, InvoiceStatus, JobStatus, KnownValueProbe, ProbeEntity, ProbeField,
    RecordCounts, RecordId,
};

use crate::attachments::sha256_hex;
use crate::finance_totals::finance_totals;

pub const GENERATOR_VERSION: u32 = 4;
const FORMAT: &str = "wordlegger-fixture-manifest";
const FORMAT_VERSION: u32 = 1;
const SCHEMA_VERSION: u32 = 7;

/// Field order is the key order of the file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FixtureManifest {
    pub format: String,
    pub format_version: u32,
    pub generator_version: u32,
    pub size: FixtureSize,
    #[serde(with = "text")]
    pub seed: u64,
    pub schema_version: u32,
    pub lineage_id: RecordId,
    pub counts: ManifestCounts,
    pub totals: ColumnTotals,
    pub files: FileSummary,
    #[serde(with = "text")]
    pub unknown_values: u64,
    pub known_values: Vec<KnownValue>,
}

/// Generated rows per table. Audit events are not generated, so they are not
/// part of the oracle.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ManifestCounts {
    #[serde(with = "text")]
    pub client: u64,
    #[serde(with = "text")]
    pub job: u64,
    #[serde(with = "text")]
    pub invoice: u64,
    #[serde(with = "text")]
    pub invoice_line: u64,
    #[serde(with = "text")]
    pub payment: u64,
    #[serde(with = "text")]
    pub allocation: u64,
    #[serde(with = "text")]
    pub file: u64,
    #[serde(default, with = "text")]
    pub contact: u64,
    #[serde(default, with = "text")]
    pub party_channel: u64,
    #[serde(default, with = "text")]
    pub client_category: u64,
    #[serde(default, with = "text")]
    pub client_history: u64,
    #[serde(default, with = "text")]
    pub service_group: u64,
    #[serde(default, with = "text")]
    pub service: u64,
    #[serde(default, with = "text")]
    pub unit: u64,
    #[serde(default, with = "text")]
    pub unit_ratio: u64,
    #[serde(default, with = "text")]
    pub price: u64,
    #[serde(default, with = "text")]
    pub special_status: u64,
    #[serde(default, with = "text")]
    pub project: u64,
    #[serde(default, with = "text")]
    pub quote: u64,
    #[serde(default, with = "text")]
    pub quote_item: u64,
    #[serde(default, with = "text")]
    pub job_special_status: u64,
    #[serde(default, with = "text")]
    pub project_special_status: u64,
    #[serde(default, with = "text")]
    pub job_membership_change: u64,
    #[serde(default, with = "text")]
    pub idempotency_record: u64,
    #[serde(default, with = "text")]
    pub fin_bank_fee: u64,
    #[serde(default, with = "text")]
    pub fin_batch_item: u64,
    #[serde(default, with = "text")]
    pub fin_batch_run: u64,
    #[serde(default, with = "text")]
    pub fin_cash_reversal: u64,
    #[serde(default, with = "text")]
    pub fin_component: u64,
    #[serde(default, with = "text")]
    pub fin_credit_note: u64,
    #[serde(default, with = "text")]
    pub fin_credit_note_line: u64,
    #[serde(default, with = "text")]
    pub fin_document_number: u64,
    #[serde(default, with = "text")]
    pub fin_exchange_rate: u64,
    #[serde(default, with = "text")]
    pub fin_invoice: u64,
    #[serde(default, with = "text")]
    pub fin_invoice_line: u64,
    #[serde(default, with = "text")]
    pub fin_job_billing: u64,
    #[serde(default, with = "text")]
    pub fin_numbering_counter: u64,
    #[serde(default, with = "text")]
    pub fin_numbering_sequence: u64,
    #[serde(default, with = "text")]
    pub fin_payment: u64,
    #[serde(default, with = "text")]
    pub fin_rate_snapshot: u64,
    #[serde(default, with = "text")]
    pub fin_refund: u64,
    #[serde(default, with = "text")]
    pub fin_reversal: u64,
    #[serde(default, with = "text")]
    pub fin_settlement: u64,
    #[serde(default, with = "text")]
    pub fin_settlement_leg: u64,
    #[serde(default, with = "text")]
    pub fin_share_adjustment: u64,
    #[serde(default, with = "text")]
    pub doc_issuer: u64,
}

impl From<RecordCounts> for ManifestCounts {
    fn from(counts: RecordCounts) -> Self {
        Self {
            client: counts.client,
            job: counts.job,
            invoice: counts.invoice,
            invoice_line: counts.invoice_line,
            payment: counts.payment,
            allocation: counts.allocation,
            file: counts.file,
            contact: counts.contact,
            party_channel: counts.party_channel,
            client_category: counts.client_category,
            client_history: counts.client_history,
            service_group: counts.service_group,
            service: counts.service,
            unit: counts.unit,
            unit_ratio: counts.unit_ratio,
            price: counts.price,
            special_status: counts.special_status,
            project: counts.project,
            quote: counts.quote,
            quote_item: counts.quote_item,
            job_special_status: counts.job_special_status,
            project_special_status: counts.project_special_status,
            job_membership_change: counts.job_membership_change,
            idempotency_record: counts.idempotency_record,
            fin_bank_fee: counts.fin_bank_fee,
            fin_batch_item: counts.fin_batch_item,
            fin_batch_run: counts.fin_batch_run,
            fin_cash_reversal: counts.fin_cash_reversal,
            fin_component: counts.fin_component,
            fin_credit_note: counts.fin_credit_note,
            fin_credit_note_line: counts.fin_credit_note_line,
            fin_document_number: counts.fin_document_number,
            fin_exchange_rate: counts.fin_exchange_rate,
            fin_invoice: counts.fin_invoice,
            fin_invoice_line: counts.fin_invoice_line,
            fin_job_billing: counts.fin_job_billing,
            fin_numbering_counter: counts.fin_numbering_counter,
            fin_numbering_sequence: counts.fin_numbering_sequence,
            fin_payment: counts.fin_payment,
            fin_rate_snapshot: counts.fin_rate_snapshot,
            fin_refund: counts.fin_refund,
            fin_reversal: counts.fin_reversal,
            fin_settlement: counts.fin_settlement,
            fin_settlement_leg: counts.fin_settlement_leg,
            fin_share_adjustment: counts.fin_share_adjustment,
            doc_issuer: counts.doc_issuer,
        }
    }
}

/// What a freshly loaded dataset holds: the audit trail is not generated.
impl From<ManifestCounts> for RecordCounts {
    fn from(counts: ManifestCounts) -> Self {
        Self {
            audit_event: 0,
            client: counts.client,
            job: counts.job,
            invoice: counts.invoice,
            invoice_line: counts.invoice_line,
            payment: counts.payment,
            allocation: counts.allocation,
            file: counts.file,
            contact: counts.contact,
            party_channel: counts.party_channel,
            client_category: counts.client_category,
            client_history: counts.client_history,
            service_group: counts.service_group,
            service: counts.service,
            unit: counts.unit,
            unit_ratio: counts.unit_ratio,
            price: counts.price,
            special_status: counts.special_status,
            project: counts.project,
            quote: counts.quote,
            quote_item: counts.quote_item,
            job_special_status: counts.job_special_status,
            project_special_status: counts.project_special_status,
            job_membership_change: counts.job_membership_change,
            idempotency_record: counts.idempotency_record,
            fin_bank_fee: counts.fin_bank_fee,
            fin_batch_item: counts.fin_batch_item,
            fin_batch_run: counts.fin_batch_run,
            fin_cash_reversal: counts.fin_cash_reversal,
            fin_component: counts.fin_component,
            fin_credit_note: counts.fin_credit_note,
            fin_credit_note_line: counts.fin_credit_note_line,
            fin_document_number: counts.fin_document_number,
            fin_exchange_rate: counts.fin_exchange_rate,
            fin_invoice: counts.fin_invoice,
            fin_invoice_line: counts.fin_invoice_line,
            fin_job_billing: counts.fin_job_billing,
            fin_numbering_counter: counts.fin_numbering_counter,
            fin_numbering_sequence: counts.fin_numbering_sequence,
            fin_payment: counts.fin_payment,
            fin_rate_snapshot: counts.fin_rate_snapshot,
            fin_refund: counts.fin_refund,
            fin_reversal: counts.fin_reversal,
            fin_settlement: counts.fin_settlement,
            fin_settlement_leg: counts.fin_settlement_leg,
            fin_share_adjustment: counts.fin_share_adjustment,
            doc_issuer: counts.doc_issuer,
            // The generator seeds no rendition, folder or template.
            ..Self::default()
        }
    }
}

/// The value one probe must read, as text.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "KnownValueText", into = "KnownValueText")]
pub struct KnownValue {
    pub probe: KnownValueProbe,
    pub value: String,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct KnownValueText {
    entity: ProbeEntity,
    code: HumanCode,
    field: String,
    value: String,
}

impl TryFrom<KnownValueText> for KnownValue {
    type Error = DomainError;

    fn try_from(text: KnownValueText) -> Result<Self, DomainError> {
        let field = ProbeField::parse(text.entity, &text.field).ok_or(DomainError::InvalidValue)?;
        Ok(Self {
            probe: KnownValueProbe {
                field,
                code: text.code,
            },
            value: text.value,
        })
    }
}

impl From<KnownValue> for KnownValueText {
    fn from(known: KnownValue) -> Self {
        Self {
            entity: known.probe.field.entity(),
            code: known.probe.code,
            field: known.probe.field.name().to_owned(),
            value: known.value,
        }
    }
}

impl FixtureManifest {
    /// The exact bytes of `fixture-manifest.json`: UTF-8 without BOM, LF ends.
    pub fn to_bytes(&self) -> serde_json::Result<Vec<u8>> {
        let mut bytes = serde_json::to_vec_pretty(self)?;
        bytes.push(b'\n');
        Ok(bytes)
    }

    pub fn parse(bytes: &[u8]) -> serde_json::Result<Self> {
        serde_json::from_slice(bytes)
    }

    pub(crate) fn describe(
        size: FixtureSize,
        seed: u64,
        batch: &FixtureBatch,
    ) -> Result<Self, DomainError> {
        Ok(Self {
            format: FORMAT.to_owned(),
            format_version: FORMAT_VERSION,
            generator_version: GENERATOR_VERSION,
            size,
            seed,
            schema_version: SCHEMA_VERSION,
            lineage_id: batch.lineage_id,
            counts: counts(batch),
            totals: totals(batch)?,
            files: file_summary(batch),
            unknown_values: unknown_values(batch),
            known_values: known_values(batch),
        })
    }
}

fn counts(batch: &FixtureBatch) -> ManifestCounts {
    let business = &batch.business;
    let finance = &business.finance;
    ManifestCounts {
        client: batch.clients.len() as u64,
        job: batch.jobs.len() as u64,
        invoice: batch.invoices.len() as u64,
        invoice_line: batch.invoice_lines.len() as u64,
        payment: batch.payments.len() as u64,
        allocation: batch.allocations.len() as u64,
        file: batch.files.len() as u64,
        contact: business.contacts.len() as u64,
        party_channel: business.party_channels.len() as u64,
        client_category: business.client_categories.len() as u64,
        client_history: business.client_history.len() as u64,
        service_group: business.service_groups.len() as u64,
        service: business.services.len() as u64,
        unit: business.units.len() as u64,
        unit_ratio: business.unit_ratios.len() as u64,
        price: business.prices.len() as u64,
        special_status: business.special_statuses.len() as u64,
        project: business.projects.len() as u64,
        quote: business.quotes.len() as u64,
        quote_item: business.quote_items.len() as u64,
        job_special_status: business.job_special_statuses.len() as u64,
        project_special_status: business.project_special_statuses.len() as u64,
        job_membership_change: business.membership_changes.len() as u64,
        idempotency_record: business.idempotency_records.len() as u64,
        fin_bank_fee: finance.bank_fees.len() as u64,
        fin_batch_item: finance.batch_items.len() as u64,
        fin_batch_run: finance.batch_runs.len() as u64,
        fin_cash_reversal: finance.cash_reversals.len() as u64,
        fin_component: finance.components.len() as u64,
        fin_credit_note: finance.credit_notes.len() as u64,
        fin_credit_note_line: finance.credit_note_lines.len() as u64,
        fin_document_number: finance.document_numbers.len() as u64,
        fin_exchange_rate: finance.exchange_rates.len() as u64,
        fin_invoice: finance.invoices.len() as u64,
        fin_invoice_line: finance.invoice_lines.len() as u64,
        fin_job_billing: finance.job_billing.len() as u64,
        fin_numbering_counter: finance.numbering_counters.len() as u64,
        fin_numbering_sequence: finance.numbering_sequences.len() as u64,
        fin_payment: finance.payments.len() as u64,
        fin_rate_snapshot: finance.rate_snapshots.len() as u64,
        fin_refund: finance.refunds.len() as u64,
        fin_reversal: finance.reversals.len() as u64,
        fin_settlement: finance.settlements.len() as u64,
        fin_settlement_leg: finance.settlement_legs.len() as u64,
        fin_share_adjustment: finance.share_adjustments.len() as u64,
        doc_issuer: u64::from(business.issuer.is_some()),
    }
}

/// Lines are in their invoice's currency and base amounts in its base currency.
fn totals(batch: &FixtureBatch) -> Result<ColumnTotals, DomainError> {
    let mut totals = ColumnTotals::default();
    let mut add =
        |column: &str, currency: &str, minor: i64| totals.add(column, currency, i128::from(minor));
    business_totals(batch, &mut add)?;
    finance_totals(&batch.business.finance, &mut add)?;
    let mut invoices = BTreeMap::new();
    for row in &batch.invoices {
        add("invoice.total_minor", &row.currency, row.total_minor)?;
        add(
            "invoice.base_total_minor",
            &row.base_currency,
            row.base_total_minor,
        )?;
        invoices.insert(row.id, row);
    }
    let invoice = |id| invoices.get(&id).ok_or(DomainError::InvalidValue);
    for line in &batch.invoice_lines {
        let currency = &invoice(line.invoice_id)?.currency;
        add("invoice_line.amount_minor", currency, line.amount_minor)?;
    }
    for payment in &batch.payments {
        add(
            "payment.amount_minor",
            &payment.currency,
            payment.amount_minor,
        )?;
        if let Some(fee) = payment.fee_minor {
            add("payment.fee_minor", &payment.currency, fee)?;
        }
    }
    for row in &batch.allocations {
        add("allocation.amount_minor", &row.currency, row.amount_minor)?;
        let base_currency = &invoice(row.invoice_id)?.base_currency;
        add(
            "allocation.base_amount_minor",
            base_currency,
            row.base_amount_minor,
        )?;
    }
    Ok(totals)
}

/// The money of jobs and of the business rows, under the currency of the job,
/// client or quote that holds it.
fn business_totals(
    batch: &FixtureBatch,
    add: &mut impl FnMut(&str, &str, i64) -> Result<(), DomainError>,
) -> Result<(), DomainError> {
    let business = &batch.business;
    let mut jobs = BTreeMap::new();
    for job in &batch.jobs {
        add("job.amount_minor", &job.currency, job.amount_minor)?;
        jobs.insert(job.id, job.currency.as_str());
    }
    for detail in &business.job_details {
        if let Some(fee) = detail.pricing.minimum_fee_minor {
            let currency = jobs.get(&detail.job_id).ok_or(DomainError::InvalidValue)?;
            add("job.minimum_fee_minor", currency, fee)?;
        }
    }
    let clients: BTreeMap<_, _> = (batch.clients.iter())
        .map(|client| (client.id, client.default_currency.as_str()))
        .collect();
    for detail in &business.client_details {
        let currency = clients
            .get(&detail.client_id)
            .ok_or(DomainError::InvalidValue)?;
        if let Some(fee) = detail.minimum_fee_minor {
            add("client.minimum_fee_minor", currency, fee)?;
        }
        if let Some(threshold) = detail.invoice_threshold_minor {
            add("client.invoice_threshold_minor", currency, threshold)?;
        }
    }
    let mut quotes = BTreeMap::new();
    for quote in &business.quotes {
        add("quote.total_minor", &quote.currency, quote.total_minor)?;
        quotes.insert(quote.id, quote.currency.as_str());
    }
    for item in &business.quote_items {
        let currency = quotes
            .get(&item.quote_id)
            .ok_or(DomainError::InvalidValue)?;
        add("quote_item.amount_minor", currency, item.amount_minor)?;
        if let Some(fee) = item.pricing.minimum_fee_minor {
            add("quote_item.minimum_fee_minor", currency, fee)?;
        }
    }
    Ok(())
}

/// The digest covers one sorted `<sha256> <byte_len>` line per file.
fn file_summary(batch: &FixtureBatch) -> FileSummary {
    let mut lines: Vec<String> = (batch.files.iter())
        .map(|file| format!("{} {}\n", file.sha256, file.byte_len))
        .collect();
    lines.sort_unstable();
    FileSummary {
        count: batch.files.len() as u64,
        bytes: batch.files.iter().map(|file| file.byte_len).sum(),
        digest: sha256_hex(lines.concat().as_bytes()),
    }
}

fn unknown_currency(code: &str) -> bool {
    CurrencyTable::builtin().get(code).is_err()
}

fn unknown_code<T: CodeSet>(code: &str) -> bool {
    T::parse_code(code).is_none()
}

/// Every stored status, currency and fee kind this version does not recognise.
fn unknown_values(batch: &FixtureBatch) -> u64 {
    let currencies = (batch.clients.iter().map(|row| &row.default_currency))
        .chain(batch.jobs.iter().map(|row| &row.currency))
        .chain(batch.invoices.iter().map(|row| &row.currency))
        .chain(batch.invoices.iter().map(|row| &row.base_currency))
        .chain(batch.payments.iter().map(|row| &row.currency))
        .chain(batch.allocations.iter().map(|row| &row.currency))
        .filter(|code| unknown_currency(code))
        .count();
    let job_statuses = (batch.jobs.iter())
        .filter(|row| unknown_code::<JobStatus>(&row.status))
        .count();
    let invoice_statuses = (batch.invoices.iter())
        .filter(|row| unknown_code::<InvoiceStatus>(&row.status))
        .count();
    let fee_kinds = (batch.payments.iter())
        .filter_map(|row| row.fee_kind.as_deref())
        .filter(|code| unknown_code::<FeeKind>(code))
        .count();
    (currencies + job_statuses + invoice_statuses + fee_kinds) as u64
}

/// For every probe field, the first, middle and last record holding a value and
/// every record holding an unrecognised one, ordered by entity, code and field.
fn known_values(batch: &FixtureBatch) -> Vec<KnownValue> {
    let mut sorted = BTreeMap::new();
    for field in ProbeField::ALL {
        let held: Vec<KnownValue> = (0..rows(batch, field.entity()))
            .filter_map(|index| read(batch, field, index))
            .collect();
        let sampled = [0, held.len() / 2, held.len().saturating_sub(1)];
        for (index, known) in held.into_iter().enumerate() {
            if sampled.contains(&index) || unrecognised(field, &known.value) {
                let entity = entity_name(field.entity());
                sorted.insert((entity, known.probe.code.clone(), field.name()), known);
            }
        }
    }
    sorted.into_values().collect()
}

fn entity_name(entity: ProbeEntity) -> &'static str {
    match entity {
        ProbeEntity::Client => "client",
        ProbeEntity::Job => "job",
        ProbeEntity::Invoice => "invoice",
        ProbeEntity::Payment => "payment",
    }
}

fn unrecognised(field: ProbeField, value: &str) -> bool {
    use ProbeField as F;
    match field {
        F::ClientDefaultCurrency | F::JobCurrency | F::InvoiceCurrency | F::PaymentCurrency => {
            unknown_currency(value)
        }
        F::JobStatus => unknown_code::<JobStatus>(value),
        F::InvoiceStatus => unknown_code::<InvoiceStatus>(value),
        F::PaymentFeeKind => unknown_code::<FeeKind>(value),
        F::ClientDisplayName
        | F::JobTitle
        | F::JobQuantity
        | F::JobAmountMinor
        | F::InvoiceTotalMinor
        | F::InvoiceBaseTotalMinor
        | F::PaymentAmountMinor => false,
    }
}

fn rows(batch: &FixtureBatch, entity: ProbeEntity) -> usize {
    match entity {
        ProbeEntity::Client => batch.clients.len(),
        ProbeEntity::Job => batch.jobs.len(),
        ProbeEntity::Invoice => batch.invoices.len(),
        ProbeEntity::Payment => batch.payments.len(),
    }
}

/// `None` when the record holds no value in this field.
fn read(batch: &FixtureBatch, field: ProbeField, index: usize) -> Option<KnownValue> {
    use ProbeField as F;
    let (code, value) = match field {
        F::ClientDisplayName | F::ClientDefaultCurrency => {
            let row = batch.clients.get(index)?;
            let value = match field {
                F::ClientDisplayName => row.display_name.clone(),
                _ => row.default_currency.clone(),
            };
            (&row.code, value)
        }
        F::JobTitle | F::JobStatus | F::JobCurrency | F::JobQuantity | F::JobAmountMinor => {
            let row = batch.jobs.get(index)?;
            let value = match field {
                F::JobTitle => row.title.clone(),
                F::JobStatus => row.status.clone(),
                F::JobCurrency => row.currency.clone(),
                F::JobQuantity => row.quantity.to_canonical_string(),
                _ => row.amount_minor.to_string(),
            };
            (&row.code, value)
        }
        F::InvoiceStatus | F::InvoiceCurrency | F::InvoiceTotalMinor | F::InvoiceBaseTotalMinor => {
            let row = batch.invoices.get(index)?;
            let value = match field {
                F::InvoiceStatus => row.status.clone(),
                F::InvoiceCurrency => row.currency.clone(),
                F::InvoiceTotalMinor => row.total_minor.to_string(),
                _ => row.base_total_minor.to_string(),
            };
            (&row.code, value)
        }
        F::PaymentCurrency | F::PaymentAmountMinor | F::PaymentFeeKind => {
            let row = batch.payments.get(index)?;
            let value = match field {
                F::PaymentCurrency => row.currency.clone(),
                F::PaymentAmountMinor => row.amount_minor.to_string(),
                _ => row.fee_kind.clone()?,
            };
            (&row.code, value)
        }
    };
    Some(KnownValue {
        probe: KnownValueProbe {
            field,
            code: code.clone(),
        },
        value,
    })
}

/// Unsigned integers as canonical decimal text.
mod text {
    use serde::de::Error;
    use serde::{Deserialize, Deserializer, Serializer};

    pub fn serialize<S: Serializer>(value: &u64, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_str(value)
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(deserializer: D) -> Result<u64, D::Error> {
        let text = String::deserialize(deserializer)?;
        text.parse::<u64>()
            .ok()
            .filter(|value| value.to_string() == text)
            .ok_or_else(|| D::Error::custom("not a canonical integer"))
    }
}
