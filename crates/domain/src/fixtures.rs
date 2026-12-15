//! Synthetic fixture data exchanged between the generator and the business
//! store: one row type per business table, and probes that read one known value.
//!
//! Status, currency and fee kind are the stored raw codes, so that rows can
//! carry values this version does not recognise.

use serde::{Deserialize, Serialize};

use crate::{
    CivilDate, CivilDateTime, DomainError, HumanCode, Quantity, Rate, RecordId, UtcTimestamp,
    decimal_string,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FixtureSize {
    Small,
    Medium,
    Large,
}

/// Every row of one synthetic dataset, each list in generation order.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FixtureBatch {
    pub lineage_id: RecordId,
    pub clients: Vec<ClientRow>,
    pub jobs: Vec<JobRow>,
    pub invoices: Vec<InvoiceRow>,
    pub invoice_lines: Vec<InvoiceLineRow>,
    pub payments: Vec<PaymentRow>,
    pub allocations: Vec<AllocationRow>,
    pub files: Vec<FileRow>,
    pub business: BusinessRows,
}

/// The rows of the business workflow tables, and what they add to clients and
/// jobs. A row refers only to rows of the lists before its own, except that a
/// converted quote and its project refer to each other.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BusinessRows {
    pub contacts: Vec<ContactRow>,
    pub client_details: Vec<ClientDetailRow>,
    pub party_channels: Vec<PartyChannelRow>,
    pub client_categories: Vec<ClientCategoryRow>,
    pub client_history: Vec<ClientHistoryRow>,
    pub service_groups: Vec<ServiceGroupRow>,
    pub services: Vec<ServiceRow>,
    pub units: Vec<UnitRow>,
    pub unit_ratios: Vec<UnitRatioRow>,
    pub prices: Vec<PriceRow>,
    pub special_statuses: Vec<SpecialStatusRow>,
    pub quotes: Vec<QuoteRow>,
    pub quote_items: Vec<QuoteItemRow>,
    pub projects: Vec<ProjectRow>,
    /// Jobs without a detail keep the shape of an earlier schema.
    pub job_details: Vec<JobDetailRow>,
    pub job_special_statuses: Vec<SpecialStatusLink>,
    pub project_special_statuses: Vec<SpecialStatusLink>,
    pub membership_changes: Vec<MembershipChangeRow>,
    pub idempotency_records: Vec<IdempotencyRow>,
    pub finance: FinanceRows,
    /// Absent from a batch made before documents were generated.
    #[serde(default)]
    pub issuer: Option<IssuerRow>,
}

/// The single issuer a fixture carries: synthetic, and without a logo.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct IssuerRow {
    pub legal_name: String,
    pub address: String,
    pub country: Option<String>,
    pub vat_id: Option<String>,
    pub tax_code: Option<String>,
    pub email: Option<String>,
    pub phone: Option<String>,
    pub payment_details: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ContactRow {
    pub id: RecordId,
    pub client_id: RecordId,
    pub name: String,
    pub role: Option<String>,
    pub created_at: UtcTimestamp,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ClientDetailRow {
    pub client_id: RecordId,
    pub company: Option<String>,
    pub country: Option<String>,
    pub vat_id: Option<String>,
    pub locale: Option<String>,
    #[serde(with = "decimal_string::optional")]
    pub minimum_fee_minor: Option<i64>,
    pub minimum_fee_scope: Option<String>,
    #[serde(with = "decimal_string::optional")]
    pub invoice_threshold_minor: Option<i64>,
    pub invoice_period: Option<String>,
    pub pm_contact_id: Option<RecordId>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PartyChannelRow {
    pub id: RecordId,
    pub client_id: RecordId,
    pub contact_id: Option<RecordId>,
    pub kind: String,
    pub value: String,
    pub primary: bool,
    #[serde(with = "decimal_string")]
    pub position: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ClientCategoryRow {
    pub client_id: RecordId,
    pub category: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ClientHistoryRow {
    pub id: RecordId,
    pub client_id: RecordId,
    pub kind: String,
    pub occurred_on: CivilDate,
    pub text: String,
    pub due_on: Option<CivilDate>,
    pub created_at: UtcTimestamp,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ServiceGroupRow {
    pub id: RecordId,
    pub parent_id: Option<RecordId>,
    pub name: String,
    pub created_at: UtcTimestamp,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ServiceRow {
    pub id: RecordId,
    pub group_id: RecordId,
    pub name: String,
    pub service_type: String,
    pub source_language: Option<String>,
    pub target_language: Option<String>,
    pub created_at: UtcTimestamp,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UnitRow {
    pub id: RecordId,
    pub kind: String,
    pub name: String,
    pub created_at: UtcTimestamp,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UnitRatioRow {
    pub id: RecordId,
    pub from_unit_id: RecordId,
    pub to_unit_id: RecordId,
    pub ratio: Quantity,
    pub created_at: UtcTimestamp,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PriceRow {
    pub id: RecordId,
    /// Absent for a general price.
    pub client_id: Option<RecordId>,
    pub service_id: RecordId,
    pub unit_id: RecordId,
    pub currency: String,
    /// Canonical decimal text.
    pub unit_price: String,
    pub copied_from_id: Option<RecordId>,
    pub created_at: UtcTimestamp,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SpecialStatusRow {
    pub id: RecordId,
    pub name: String,
    pub colour: String,
    pub applies_to: String,
    pub created_at: UtcTimestamp,
}

/// A unit as it was when an item was priced.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UnitSnapshotRow {
    pub id: RecordId,
    pub kind: String,
    pub name: String,
}

/// The quantity an item was converted from.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ConversionRow {
    pub source_quantity: Quantity,
    pub source_unit: UnitSnapshotRow,
    pub ratio: Quantity,
}

/// The pricing snapshot of a job or quote item, besides its quantity and amount.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PricingRow {
    pub mode: String,
    /// Canonical decimal text.
    pub rate: Option<String>,
    pub unit: Option<UnitSnapshotRow>,
    pub conversion: Option<ConversionRow>,
    pub price_source: String,
    pub price_id: Option<RecordId>,
    #[serde(with = "decimal_string::optional")]
    pub minimum_fee_minor: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct QuoteRow {
    pub id: RecordId,
    pub code: HumanCode,
    pub client_id: RecordId,
    pub contact_id: Option<RecordId>,
    pub title: String,
    pub currency: String,
    pub status: String,
    pub requested_on: Option<CivilDate>,
    pub answered_on: Option<CivilDate>,
    #[serde(with = "decimal_string")]
    pub total_minor: i64,
    pub converted_at: Option<UtcTimestamp>,
    pub conversion_target: Option<String>,
    pub project_id: Option<RecordId>,
    pub created_at: UtcTimestamp,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct QuoteItemRow {
    pub id: RecordId,
    pub quote_id: RecordId,
    #[serde(with = "decimal_string")]
    pub position: u32,
    pub name: String,
    pub service_group_id: Option<RecordId>,
    pub service_id: Option<RecordId>,
    pub quantity: Quantity,
    pub pricing: PricingRow,
    #[serde(with = "decimal_string")]
    pub amount_minor: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProjectRow {
    pub id: RecordId,
    pub code: HumanCode,
    pub client_id: RecordId,
    pub name: String,
    pub start_at: Option<CivilDateTime>,
    pub deadline_at: Option<CivilDateTime>,
    pub completed_at: Option<CivilDateTime>,
    pub status: String,
    pub origin_quote_id: Option<RecordId>,
    pub created_at: UtcTimestamp,
}

/// What a job written by this schema holds beyond a [`JobRow`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct JobDetailRow {
    pub job_id: RecordId,
    pub project_id: Option<RecordId>,
    pub contact_id: Option<RecordId>,
    pub po_number: Option<String>,
    pub service_group_id: Option<RecordId>,
    pub service_id: Option<RecordId>,
    pub assigned_at: Option<CivilDateTime>,
    pub deadline_at: Option<CivilDateTime>,
    pub completed_at: Option<CivilDateTime>,
    pub cancelled_at: Option<UtcTimestamp>,
    pub origin_quote_id: Option<RecordId>,
    pub origin_quote_item_id: Option<RecordId>,
    pub pricing: PricingRow,
}

/// A special status assigned to the job or project `owner_id`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SpecialStatusLink {
    pub owner_id: RecordId,
    pub special_status_id: RecordId,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MembershipChangeRow {
    pub id: RecordId,
    pub job_id: RecordId,
    pub from_project_id: Option<RecordId>,
    pub to_project_id: Option<RecordId>,
    pub changed_at: UtcTimestamp,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct IdempotencyRow {
    pub actor: String,
    pub operation: String,
    pub key: String,
    pub payload_sha256: String,
    pub result_ids: Vec<RecordId>,
    pub created_at: UtcTimestamp,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ClientRow {
    pub id: RecordId,
    pub code: HumanCode,
    pub display_name: String,
    pub default_currency: String,
    pub created_at: UtcTimestamp,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct JobRow {
    pub id: RecordId,
    pub code: HumanCode,
    pub client_id: RecordId,
    pub title: String,
    pub status: String,
    pub currency: String,
    pub quantity: Quantity,
    #[serde(with = "decimal_string")]
    pub unit_price_minor: i64,
    #[serde(with = "decimal_string")]
    pub amount_minor: i64,
    pub created_at: UtcTimestamp,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct InvoiceRow {
    pub id: RecordId,
    pub code: HumanCode,
    pub client_id: RecordId,
    pub status: String,
    pub currency: String,
    pub issue_date: CivilDate,
    #[serde(with = "decimal_string")]
    pub total_minor: i64,
    pub base_currency: String,
    #[serde(with = "decimal_string")]
    pub base_total_minor: i64,
    /// Absent when the invoice is in its base currency.
    pub fx_rate: Option<Rate>,
    pub created_at: UtcTimestamp,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct InvoiceLineRow {
    pub id: RecordId,
    pub invoice_id: RecordId,
    #[serde(with = "decimal_string")]
    pub line_no: u32,
    pub job_id: Option<RecordId>,
    pub description: String,
    pub quantity: Quantity,
    #[serde(with = "decimal_string")]
    pub unit_price_minor: i64,
    #[serde(with = "decimal_string")]
    pub amount_minor: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PaymentRow {
    pub id: RecordId,
    pub code: HumanCode,
    pub client_id: RecordId,
    pub currency: String,
    #[serde(with = "decimal_string")]
    pub amount_minor: i64,
    pub received_on: CivilDate,
    pub fee_kind: Option<String>,
    #[serde(with = "decimal_string::optional")]
    pub fee_minor: Option<i64>,
    pub created_at: UtcTimestamp,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AllocationRow {
    pub id: RecordId,
    pub payment_id: RecordId,
    pub invoice_id: RecordId,
    /// The payment currency.
    pub currency: String,
    #[serde(with = "decimal_string")]
    pub amount_minor: i64,
    /// In the invoice base currency.
    #[serde(with = "decimal_string")]
    pub base_amount_minor: i64,
    pub created_at: UtcTimestamp,
}

/// Metadata of one managed file; its contents are stored by `sha256`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FileRow {
    pub id: RecordId,
    pub sha256: String,
    #[serde(with = "decimal_string")]
    pub byte_len: u64,
    pub media_type: String,
    pub original_name: String,
    pub owner_kind: Option<String>,
    pub owner_id: Option<RecordId>,
    pub created_at: UtcTimestamp,
}

/// The rows of the finance tables, one list per table. A row refers only to
/// rows of the lists before its own, or to earlier rows of its own list.
/// Unlike the legacy invoice and payment rows they satisfy the posting rules of
/// the schema: a document's state is what its issue and void facts say.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FinanceRows {
    pub exchange_rates: Vec<FinExchangeRateRow>,
    pub rate_snapshots: Vec<FinRateSnapshotRow>,
    pub numbering_sequences: Vec<FinNumberingSequenceRow>,
    pub numbering_counters: Vec<FinNumberingCounterRow>,
    pub document_numbers: Vec<FinDocumentNumberRow>,
    pub invoices: Vec<FinInvoiceRow>,
    pub invoice_lines: Vec<FinInvoiceLineRow>,
    pub job_billing: Vec<FinJobBillingRow>,
    pub credit_notes: Vec<FinCreditNoteRow>,
    pub credit_note_lines: Vec<FinCreditNoteLineRow>,
    /// Those of invoices and those of credit notes.
    pub components: Vec<FinComponentRow>,
    pub payments: Vec<FinCashRow>,
    pub refunds: Vec<FinCashRow>,
    pub bank_fees: Vec<FinBankFeeRow>,
    pub cash_reversals: Vec<FinCashReversalRow>,
    pub settlements: Vec<FinSettlementRow>,
    pub settlement_legs: Vec<FinSettlementLegRow>,
    pub reversals: Vec<FinReversalRow>,
    pub share_adjustments: Vec<FinShareAdjustmentRow>,
    pub batch_runs: Vec<FinBatchRunRow>,
    pub batch_items: Vec<FinBatchItemRow>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FinExchangeRateRow {
    pub id: RecordId,
    pub currency: String,
    pub base_currency: String,
    /// Base units per one currency unit.
    pub rate: Rate,
    pub rate_on: CivilDate,
    pub note: Option<String>,
    pub supersedes_id: Option<RecordId>,
    pub superseded_at: Option<UtcTimestamp>,
    pub created_at: UtcTimestamp,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FinRateSnapshotRow {
    pub id: RecordId,
    pub currency: String,
    pub base_currency: String,
    pub rate: Rate,
    pub direction: String,
    pub rate_on: CivilDate,
    pub source: String,
    pub catalogue_rate_id: Option<RecordId>,
    pub created_at: UtcTimestamp,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FinNumberingSequenceRow {
    pub id: RecordId,
    pub document_kind: String,
    /// Absent for the global sequence.
    pub client_id: Option<RecordId>,
    pub prefix: String,
    pub suffix: String,
    #[serde(with = "decimal_string")]
    pub min_digits: u8,
    pub reset_period: String,
    pub archived_at: Option<UtcTimestamp>,
    pub created_at: UtcTimestamp,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FinNumberingCounterRow {
    pub sequence_id: RecordId,
    pub period_key: String,
    #[serde(with = "decimal_string")]
    pub next_value: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FinDocumentNumberRow {
    pub id: RecordId,
    pub document_kind: String,
    pub number: String,
    pub origin: String,
    pub sequence_id: Option<RecordId>,
    pub period_key: Option<String>,
    #[serde(with = "decimal_string::optional")]
    pub value: Option<i64>,
    pub allocated_at: UtcTimestamp,
}

/// What issuing writes on an invoice or a credit note.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FinPostingRow {
    pub number_id: RecordId,
    pub issue_on: CivilDate,
    pub issued_at: UtcTimestamp,
    #[serde(with = "decimal_string")]
    pub scale: u8,
    pub base_currency: String,
    #[serde(with = "decimal_string")]
    pub base_scale: u8,
    /// Absent when the document is in the base currency.
    pub fx_snapshot_id: Option<RecordId>,
    #[serde(with = "decimal_string")]
    pub lines_total_minor: i64,
    #[serde(with = "decimal_string")]
    pub net_minor: i64,
    #[serde(with = "decimal_string")]
    pub tax_basis_minor: i64,
    #[serde(with = "decimal_string")]
    pub tax_total_minor: i64,
    #[serde(with = "decimal_string")]
    pub total_minor: i64,
    #[serde(with = "decimal_string")]
    pub base_total_minor: i64,
    pub calc_policy: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FinVoidRow {
    pub on: CivilDate,
    pub at: UtcTimestamp,
    pub reason: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FinInvoiceRow {
    pub id: RecordId,
    /// The internal code, not the legal number.
    pub code: HumanCode,
    pub client_id: RecordId,
    pub currency: String,
    pub corrects_invoice_id: Option<RecordId>,
    pub notes: Option<String>,
    /// The due date a draft was given.
    pub entered_due_on: Option<CivilDate>,
    #[serde(with = "decimal_string")]
    pub ledger_seq: u32,
    #[serde(with = "decimal_string")]
    pub credit_seq: u32,
    pub created_at: UtcTimestamp,
    /// Absent for a draft.
    pub issue: Option<FinInvoiceIssueRow>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FinInvoiceIssueRow {
    pub posting: FinPostingRow,
    pub due_on: CivilDate,
    pub client_name: String,
    pub client_company: Option<String>,
    pub client_address: Option<String>,
    pub client_country: Option<String>,
    pub client_vat_id: Option<String>,
    pub client_tax_code: Option<String>,
    #[serde(with = "decimal_string::optional")]
    pub payment_terms_days: Option<u32>,
    pub voided: Option<FinVoidRow>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FinInvoiceLineRow {
    pub id: RecordId,
    pub invoice_id: RecordId,
    #[serde(with = "decimal_string")]
    pub position: u32,
    pub job_id: RecordId,
    pub job_code: HumanCode,
    pub description: String,
    pub pricing_mode: Option<String>,
    /// Canonical decimal text.
    pub rate: Option<String>,
    pub quantity: Quantity,
    pub unit_kind: Option<String>,
    pub unit_name: Option<String>,
    pub price_source: String,
    #[serde(with = "decimal_string")]
    pub amount_minor: i64,
}

/// A job as billed by a draft or issued invoice.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FinJobBillingRow {
    pub job_id: RecordId,
    pub invoice_id: RecordId,
    pub line_id: RecordId,
    pub since: UtcTimestamp,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FinCreditNoteRow {
    pub id: RecordId,
    pub code: HumanCode,
    pub invoice_id: RecordId,
    pub client_id: RecordId,
    pub scope: String,
    pub currency: String,
    pub notes: Option<String>,
    #[serde(with = "decimal_string")]
    pub ledger_seq: u32,
    pub created_at: UtcTimestamp,
    /// Absent for a draft.
    pub issue: Option<FinCreditNoteIssueRow>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FinCreditNoteIssueRow {
    pub posting: FinPostingRow,
    #[serde(with = "decimal_string")]
    pub reduction_minor: i64,
    #[serde(with = "decimal_string")]
    pub refundable_minor: i64,
    #[serde(with = "decimal_string")]
    pub credit_seq: u32,
    pub voided: Option<FinVoidRow>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FinCreditNoteLineRow {
    pub id: RecordId,
    pub credit_note_id: RecordId,
    pub invoice_line_id: RecordId,
    #[serde(with = "decimal_string")]
    pub amount_minor: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FinComponentRow {
    pub id: RecordId,
    /// Exactly one of the two documents owns the component.
    pub invoice_id: Option<RecordId>,
    pub credit_note_id: Option<RecordId>,
    #[serde(with = "decimal_string")]
    pub position: u32,
    pub kind: String,
    pub label: String,
    /// Canonical decimal text; absent for a fixed amount.
    pub percent: Option<String>,
    #[serde(with = "decimal_string::optional")]
    pub fixed_minor: Option<i64>,
    pub taxable: bool,
    #[serde(with = "decimal_string::optional")]
    pub basis_minor: Option<i64>,
    #[serde(with = "decimal_string::optional")]
    pub amount_minor: Option<i64>,
    pub source_component_id: Option<RecordId>,
}

/// A payment or a refund.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FinCashRow {
    pub id: RecordId,
    pub code: HumanCode,
    pub client_id: RecordId,
    pub currency: String,
    #[serde(with = "decimal_string")]
    pub scale: u8,
    pub completeness: String,
    #[serde(with = "decimal_string::optional")]
    pub gross_minor: Option<i64>,
    #[serde(with = "decimal_string::optional")]
    pub observed_net_minor: Option<i64>,
    pub base_currency: String,
    #[serde(with = "decimal_string")]
    pub base_scale: u8,
    #[serde(with = "decimal_string::optional")]
    pub base_gross_minor: Option<i64>,
    pub fx_snapshot_id: Option<RecordId>,
    /// The day a payment was received or a refund paid.
    pub moved_on: CivilDate,
    pub method: Option<String>,
    pub reference: Option<String>,
    pub notes: Option<String>,
    #[serde(with = "decimal_string")]
    pub ledger_seq: u32,
    pub created_at: UtcTimestamp,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FinBankFeeRow {
    pub id: RecordId,
    pub payment_id: Option<RecordId>,
    pub refund_id: Option<RecordId>,
    pub currency: String,
    #[serde(with = "decimal_string")]
    pub scale: u8,
    #[serde(with = "decimal_string")]
    pub amount_minor: i64,
    pub base_currency: String,
    #[serde(with = "decimal_string")]
    pub base_minor: i64,
    pub fx_snapshot_id: Option<RecordId>,
    pub fee_on: CivilDate,
    pub created_at: UtcTimestamp,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FinCashReversalRow {
    pub id: RecordId,
    pub payment_id: Option<RecordId>,
    pub refund_id: Option<RecordId>,
    pub reason: String,
    pub effective_on: CivilDate,
    pub created_at: UtcTimestamp,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FinSettlementRow {
    pub id: RecordId,
    pub kind: String,
    pub client_id: RecordId,
    pub effective_on: CivilDate,
    pub base_currency: String,
    pub difference_kind: String,
    #[serde(with = "decimal_string::optional")]
    pub difference_minor: Option<i64>,
    pub implied_rate: Option<Rate>,
    pub policy: String,
    pub reason: Option<String>,
    pub created_at: UtcTimestamp,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FinSettlementLegRow {
    pub id: RecordId,
    pub settlement_id: RecordId,
    pub role: String,
    pub invoice_id: Option<RecordId>,
    pub credit_note_id: Option<RecordId>,
    pub payment_id: Option<RecordId>,
    pub refund_id: Option<RecordId>,
    #[serde(with = "decimal_string")]
    pub seq: u32,
    pub currency: String,
    #[serde(with = "decimal_string")]
    pub amount_minor: i64,
    #[serde(with = "decimal_string::optional")]
    pub base_minor: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FinReversalRow {
    pub id: RecordId,
    pub settlement_id: RecordId,
    pub cause: String,
    pub reason: String,
    pub effective_on: CivilDate,
    pub created_at: UtcTimestamp,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FinShareAdjustmentRow {
    pub id: RecordId,
    pub leg_id: RecordId,
    pub reversal_id: RecordId,
    #[serde(with = "decimal_string")]
    pub base_delta_minor: i64,
    #[serde(with = "decimal_string::optional")]
    pub difference_delta_minor: Option<i64>,
    pub effective_on: CivilDate,
    pub created_at: UtcTimestamp,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FinBatchRunRow {
    pub id: RecordId,
    pub code: HumanCode,
    pub kind: String,
    pub actor: String,
    pub status: String,
    #[serde(with = "decimal_string")]
    pub item_count: u32,
    pub plan_token: String,
    pub created_at: UtcTimestamp,
    pub finished_at: Option<UtcTimestamp>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FinBatchItemRow {
    pub run_id: RecordId,
    #[serde(with = "decimal_string")]
    pub position: u32,
    pub status: String,
    /// The item request as canonical JSON.
    pub request: String,
    pub result_ids: Option<Vec<RecordId>>,
    pub outcome_code: Option<String>,
    pub finished_at: Option<UtcTimestamp>,
}

/// Records that carry a human code and can therefore be probed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProbeEntity {
    Client,
    Job,
    Invoice,
    Payment,
}

/// The closed set of values a probe may read; no other column is reachable.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProbeField {
    ClientDisplayName,
    ClientDefaultCurrency,
    JobTitle,
    JobStatus,
    JobCurrency,
    JobQuantity,
    JobAmountMinor,
    InvoiceStatus,
    InvoiceCurrency,
    InvoiceTotalMinor,
    InvoiceBaseTotalMinor,
    PaymentCurrency,
    PaymentAmountMinor,
    PaymentFeeKind,
}

impl ProbeField {
    pub const ALL: [ProbeField; 14] = [
        Self::ClientDisplayName,
        Self::ClientDefaultCurrency,
        Self::JobTitle,
        Self::JobStatus,
        Self::JobCurrency,
        Self::JobQuantity,
        Self::JobAmountMinor,
        Self::InvoiceStatus,
        Self::InvoiceCurrency,
        Self::InvoiceTotalMinor,
        Self::InvoiceBaseTotalMinor,
        Self::PaymentCurrency,
        Self::PaymentAmountMinor,
        Self::PaymentFeeKind,
    ];

    pub fn entity(self) -> ProbeEntity {
        match self {
            Self::ClientDisplayName | Self::ClientDefaultCurrency => ProbeEntity::Client,
            Self::JobTitle
            | Self::JobStatus
            | Self::JobCurrency
            | Self::JobQuantity
            | Self::JobAmountMinor => ProbeEntity::Job,
            Self::InvoiceStatus
            | Self::InvoiceCurrency
            | Self::InvoiceTotalMinor
            | Self::InvoiceBaseTotalMinor => ProbeEntity::Invoice,
            Self::PaymentCurrency | Self::PaymentAmountMinor | Self::PaymentFeeKind => {
                ProbeEntity::Payment
            }
        }
    }

    /// The field name within its entity, as the manifest writes it.
    pub fn name(self) -> &'static str {
        match self {
            Self::ClientDisplayName => "display_name",
            Self::ClientDefaultCurrency => "default_currency",
            Self::JobTitle => "title",
            Self::JobStatus | Self::InvoiceStatus => "status",
            Self::JobCurrency | Self::InvoiceCurrency | Self::PaymentCurrency => "currency",
            Self::JobQuantity => "quantity",
            Self::JobAmountMinor | Self::PaymentAmountMinor => "amount_minor",
            Self::InvoiceTotalMinor => "total_minor",
            Self::InvoiceBaseTotalMinor => "base_total_minor",
            Self::PaymentFeeKind => "fee_kind",
        }
    }

    pub fn parse(entity: ProbeEntity, name: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|field| field.entity() == entity && field.name() == name)
    }
}

/// Asks for one value of the record with this code.
/// Serialized as `{"entity":"job","code":"JB-000001","field":"quantity"}`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "ProbeText", into = "ProbeText")]
pub struct KnownValueProbe {
    pub field: ProbeField,
    pub code: HumanCode,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct ProbeText {
    entity: ProbeEntity,
    code: HumanCode,
    field: String,
}

impl TryFrom<ProbeText> for KnownValueProbe {
    type Error = DomainError;

    fn try_from(text: ProbeText) -> Result<Self, DomainError> {
        let field = ProbeField::parse(text.entity, &text.field).ok_or(DomainError::InvalidValue)?;
        Ok(Self {
            field,
            code: text.code,
        })
    }
}

impl From<KnownValueProbe> for ProbeText {
    fn from(probe: KnownValueProbe) -> Self {
        Self {
            entity: probe.field.entity(),
            code: probe.code,
            field: probe.field.name().to_owned(),
        }
    }
}
