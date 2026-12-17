//! The ports of the financial use cases: one per aggregate, without default
//! bodies, and the stored rows they carry. The rows mirror the `fin_*` tables
//! and the schema-3 finance tables: typed identifiers, stored code text, exact
//! decimals as text and amounts in minor units. Nothing is summed by a port.

use wl_backend_api::{
    BatchId, BillableQuery, CashQuery, ClientId, CreditNoteId, CreditNoteQuery, DocumentKind,
    DocumentTarget, ExchangeRateId, InvoiceId, InvoiceLineId, InvoiceQuery, JobId, LegacyInvoiceId,
    LegacyPaymentId, NumberingId, PaymentId, RateQuery, RecordId, RefundId, Result, SettlementId,
};
use wl_domain::{CivilDate, HumanCode, UtcTimestamp};

use crate::{
    AuditActor, AuditSeq, StoredJob,
    query::{Keyset, ListAfter, Listing},
};

// Documents.

/// A document number as the document that holds it shows it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredNumberRef {
    pub id: RecordId,
    pub text: String,
}

/// What issuing freezes on an invoice or a credit note.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredPosting {
    pub number: StoredNumberRef,
    pub issue_on: CivilDate,
    pub issued_at: UtcTimestamp,
    pub scale: u8,
    pub base_currency: String,
    pub base_scale: u8,
    /// `None` when the document is in the base currency.
    pub fx_snapshot: Option<RecordId>,
    pub lines_total_minor: i64,
    pub net_minor: i64,
    pub tax_basis_minor: i64,
    pub tax_total_minor: i64,
    pub total_minor: i64,
    pub base_total_minor: i64,
    pub calc_policy: String,
}

/// The client as it was when the invoice was issued.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredClientFacts {
    pub name: String,
    pub company: Option<String>,
    pub address: Option<String>,
    pub country: Option<String>,
    pub vat_id: Option<String>,
    pub tax_code: Option<String>,
    pub payment_terms_days: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredVoid {
    pub voided_on: CivilDate,
    pub voided_at: UtcTimestamp,
    pub reason: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredInvoice {
    pub id: InvoiceId,
    pub code: HumanCode,
    pub client: ClientId,
    pub status: String,
    pub currency: String,
    pub corrects: Option<InvoiceId>,
    pub notes: Option<String>,
    /// The entered due date of a draft, the due date of an issued invoice.
    pub due_on: Option<CivilDate>,
    pub posting: Option<StoredPosting>,
    pub client_facts: Option<StoredClientFacts>,
    pub void: Option<StoredVoid>,
    pub ledger_seq: i64,
    pub credit_seq: i64,
    pub created_at: UtcTimestamp,
    pub revision: i64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredInvoiceLine {
    pub id: InvoiceLineId,
    pub invoice: InvoiceId,
    pub position: u16,
    pub job: JobId,
    pub job_code: String,
    pub description: String,
    pub pricing_mode: Option<String>,
    pub rate: Option<String>,
    pub quantity: String,
    pub unit_kind: Option<String>,
    pub unit_name: Option<String>,
    pub price_source: String,
    pub amount_minor: i64,
}

/// A component of an invoice or of a credit note.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredComponent {
    pub id: RecordId,
    pub owner: DocumentTarget,
    pub position: u16,
    pub kind: String,
    pub label: String,
    pub percent: Option<String>,
    pub fixed_minor: Option<i64>,
    pub taxable: bool,
    /// Written at issue.
    pub basis_minor: Option<i64>,
    /// Written at issue.
    pub amount_minor: Option<i64>,
    /// On a credit note, the invoice component it reverses.
    pub source: Option<RecordId>,
}

/// The job that an invoice line bills.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredJobBilling {
    pub job: JobId,
    pub invoice: InvoiceId,
    pub line: InvoiceLineId,
    pub since: UtcTimestamp,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IssueStamp {
    pub invoice: InvoiceId,
    pub due_on: CivilDate,
    pub posting: StoredPosting,
    pub client_facts: StoredClientFacts,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VoidStamp {
    pub invoice: InvoiceId,
    pub void: StoredVoid,
}

/// How an issued credit note was split, and its place among those of its invoice.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StoredCreditSplit {
    pub reduction_minor: i64,
    pub refundable_minor: i64,
    pub credit_seq: i64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredCreditNote {
    pub id: CreditNoteId,
    pub code: HumanCode,
    pub invoice: InvoiceId,
    pub client: ClientId,
    pub status: String,
    pub scope: String,
    pub currency: String,
    pub notes: Option<String>,
    pub posting: Option<StoredPosting>,
    pub split: Option<StoredCreditSplit>,
    pub ledger_seq: i64,
    pub void: Option<StoredVoid>,
    pub created_at: UtcTimestamp,
    pub revision: i64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredCreditLine {
    pub id: RecordId,
    pub credit_note: CreditNoteId,
    pub invoice_line: InvoiceLineId,
    pub amount_minor: i64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CreditIssueStamp {
    pub credit_note: CreditNoteId,
    pub posting: StoredPosting,
    pub split: StoredCreditSplit,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CreditVoidStamp {
    pub credit_note: CreditNoteId,
    pub void: StoredVoid,
}

/// An invoice of a sorted list, whichever schema holds it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ListedInvoice {
    New(InvoiceId),
    Legacy(LegacyInvoiceId),
}

pub trait InvoiceTx {
    fn invoice(&mut self, id: InvoiceId) -> Result<Option<StoredInvoice>>;
    /// In position order.
    fn invoice_lines(&mut self, id: InvoiceId) -> Result<Vec<StoredInvoiceLine>>;
    /// In position order.
    fn components(&mut self, owner: DocumentTarget) -> Result<Vec<StoredComponent>>;
    fn list_invoices(
        &mut self,
        filter: &InvoiceQuery,
        after: Option<&Keyset>,
        limit: u16,
    ) -> Result<Vec<StoredInvoice>>;
    /// The invoices of both schemas that `filter` selects, in the order of its
    /// sort, search text and date range applied by the store, after the
    /// position `after`, with the count of every invoice it selects. Creation
    /// order breaks every tie, ascending. A schema-3 invoice has no due date and no
    /// legal number; the status of one is read as a document status.
    fn list_invoices_sorted(
        &mut self,
        filter: &InvoiceQuery,
        after: Option<&ListAfter>,
        limit: u16,
    ) -> Result<Listing<ListedInvoice>>;
    fn insert_invoice_draft(&mut self, draft: &StoredInvoice) -> Result<()>;
    fn replace_draft_lines(
        &mut self,
        invoice: InvoiceId,
        lines: &[StoredInvoiceLine],
    ) -> Result<()>;
    fn replace_components(
        &mut self,
        owner: DocumentTarget,
        components: &[StoredComponent],
    ) -> Result<()>;
    /// Writes the editable columns of a draft. The revision is left to
    /// [`InvoiceTx::bump_invoice`].
    fn update_draft_header(&mut self, draft: &StoredInvoice) -> Result<()>;
    /// Removes a draft with its lines, components and job billing.
    fn delete_draft(&mut self, id: InvoiceId) -> Result<()>;
    /// Answers `false` if the invoice is not a draft.
    fn mark_issued(&mut self, stamp: &IssueStamp) -> Result<bool>;
    /// Answers `false` if the invoice is not issued.
    fn mark_void(&mut self, stamp: &VoidStamp) -> Result<bool>;
    /// Advances the revision from `expected`, or answers `false`.
    fn bump_invoice(&mut self, id: InvoiceId, expected: i64) -> Result<bool>;
    fn job_billing(&mut self, job: JobId) -> Result<Option<StoredJobBilling>>;
    fn insert_job_billing(&mut self, billing: &StoredJobBilling) -> Result<()>;
    fn delete_job_billing(&mut self, job: JobId) -> Result<()>;
    /// The jobs an invoice could bill, whether or not they are eligible.
    fn billable_candidates(
        &mut self,
        filter: &BillableQuery,
        after: Option<&Keyset>,
        limit: u16,
    ) -> Result<Vec<StoredJob>>;
    /// [`billable_candidates`](Self::billable_candidates) without the jobs
    /// that are not delivered, are cancelled or are already billed. It may
    /// still hold ineligible jobs: the caller applies every rule.
    fn open_billable_candidates(
        &mut self,
        filter: &BillableQuery,
        after: Option<&Keyset>,
        limit: u16,
    ) -> Result<Vec<StoredJob>>;
}

pub trait CreditTx {
    fn credit_note(&mut self, id: CreditNoteId) -> Result<Option<StoredCreditNote>>;
    fn credit_lines(&mut self, id: CreditNoteId) -> Result<Vec<StoredCreditLine>>;
    fn credits_of_invoice(&mut self, invoice: InvoiceId) -> Result<Vec<StoredCreditNote>>;
    fn list_credit_notes(
        &mut self,
        filter: &CreditNoteQuery,
        after: Option<&Keyset>,
        limit: u16,
    ) -> Result<Vec<StoredCreditNote>>;
    fn insert_credit_draft(&mut self, draft: &StoredCreditNote) -> Result<()>;
    /// Writes the editable columns of a draft. The revision is left to
    /// [`CreditTx::bump_credit`].
    fn update_credit_header(&mut self, draft: &StoredCreditNote) -> Result<()>;
    fn replace_credit_lines(
        &mut self,
        credit_note: CreditNoteId,
        lines: &[StoredCreditLine],
    ) -> Result<()>;
    /// Removes a draft with its lines and components.
    fn delete_credit_draft(&mut self, id: CreditNoteId) -> Result<()>;
    /// Also advances the credit position of the invoice. Answers `false` if the
    /// credit note is not a draft.
    fn mark_credit_issued(&mut self, stamp: &CreditIssueStamp) -> Result<bool>;
    /// Answers `false` if the credit note is not issued.
    fn mark_credit_void(&mut self, stamp: &CreditVoidStamp) -> Result<bool>;
    /// Advances the revision from `expected`, or answers `false`.
    fn bump_credit(&mut self, id: CreditNoteId, expected: i64) -> Result<bool>;
}

// Cash.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CashKind {
    Payment,
    Refund,
}

/// A payment or a refund.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CashRef {
    Payment(PaymentId),
    Refund(RefundId),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredCash {
    pub movement: CashRef,
    pub code: HumanCode,
    pub client: ClientId,
    pub currency: String,
    pub scale: u8,
    pub completeness: String,
    pub gross_minor: Option<i64>,
    pub observed_net_minor: Option<i64>,
    pub base_currency: String,
    pub base_scale: u8,
    pub base_gross_minor: Option<i64>,
    pub fx_snapshot: Option<RecordId>,
    /// Received for a payment, paid for a refund.
    pub date: CivilDate,
    pub method: Option<String>,
    pub reference: Option<String>,
    pub notes: Option<String>,
    pub ledger_seq: i64,
    pub created_at: UtcTimestamp,
    pub revision: i64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredFee {
    pub id: RecordId,
    pub movement: CashRef,
    pub currency: String,
    pub scale: u8,
    pub amount_minor: i64,
    pub base_currency: String,
    pub base_minor: i64,
    pub fx_snapshot: Option<RecordId>,
    pub fee_on: CivilDate,
    pub created_at: UtcTimestamp,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredCashReversal {
    pub id: RecordId,
    pub movement: CashRef,
    pub reason: String,
    pub effective_on: CivilDate,
    pub created_at: UtcTimestamp,
    pub audit_seq: AuditSeq,
}

pub trait CashTx {
    fn payment(&mut self, id: PaymentId) -> Result<Option<StoredCash>>;
    fn refund(&mut self, id: RefundId) -> Result<Option<StoredCash>>;
    fn list_cash(
        &mut self,
        kind: CashKind,
        filter: &CashQuery,
        after: Option<&Keyset>,
        limit: u16,
    ) -> Result<Vec<StoredCash>>;
    fn insert_payment(&mut self, payment: &StoredCash) -> Result<()>;
    fn insert_refund(&mut self, refund: &StoredCash) -> Result<()>;
    fn insert_fee(&mut self, fee: &StoredFee) -> Result<()>;
    fn fee_of(&mut self, movement: CashRef) -> Result<Option<StoredFee>>;
    fn insert_cash_reversal(&mut self, reversal: &StoredCashReversal) -> Result<()>;
    fn cash_reversal_of(&mut self, movement: CashRef) -> Result<Option<StoredCashReversal>>;
    /// Advances the revision from `expected`, or answers `false`.
    fn bump_cash(&mut self, movement: CashRef, expected: i64) -> Result<bool>;
}

// Settlements.

/// A record that keeps a ledger of settlement legs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LedgerRef {
    Invoice(InvoiceId),
    CreditNote(CreditNoteId),
    Payment(PaymentId),
    Refund(RefundId),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredLeg {
    pub id: RecordId,
    pub role: String,
    pub record: LedgerRef,
    /// The position on the ledger of `record`.
    pub seq: i64,
    pub currency: String,
    pub amount_minor: i64,
    /// `None` when the base value is unavailable.
    pub base_minor: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredSettlement {
    pub id: SettlementId,
    pub kind: String,
    pub client: ClientId,
    pub effective_on: CivilDate,
    pub base_currency: String,
    pub difference_kind: String,
    pub difference_minor: Option<i64>,
    pub implied_rate: Option<String>,
    pub policy: String,
    pub reason: Option<String>,
    pub created_at: UtcTimestamp,
    pub audit_seq: AuditSeq,
    /// One or two.
    pub legs: Vec<StoredLeg>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredReversal {
    pub id: RecordId,
    pub settlement: SettlementId,
    pub cause: String,
    pub reason: String,
    pub effective_on: CivilDate,
    pub created_at: UtcTimestamp,
    pub audit_seq: AuditSeq,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredShareAdjustment {
    pub id: RecordId,
    pub leg: RecordId,
    pub reversal: RecordId,
    pub base_delta_minor: i64,
    pub difference_delta_minor: Option<i64>,
    pub effective_on: CivilDate,
    pub created_at: UtcTimestamp,
    pub audit_seq: AuditSeq,
}

/// One leg of a ledger with what happened to it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredLedgerLeg {
    pub leg: StoredLeg,
    pub settlement: SettlementId,
    pub kind: String,
    pub effective_on: CivilDate,
    pub reversal: Option<StoredReversal>,
    pub adjustments: Vec<StoredShareAdjustment>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredLedger {
    pub owner: LedgerRef,
    pub currency: String,
    pub base_currency: String,
    /// The observed amount of a net-only movement.
    pub total_minor: i64,
    pub base_total_minor: Option<i64>,
    /// In `seq` order.
    pub legs: Vec<StoredLedgerLeg>,
}

pub trait LedgerTx {
    /// `None` if there is no such record or it has no ledger yet.
    fn ledger(&mut self, owner: LedgerRef) -> Result<Option<StoredLedger>>;
    fn settlement(&mut self, id: SettlementId) -> Result<Option<StoredSettlement>>;
    /// Advances and returns the last leg position of `owner`.
    fn next_seq(&mut self, owner: LedgerRef) -> Result<i64>;
    fn insert_settlement(&mut self, settlement: &StoredSettlement) -> Result<()>;
    fn insert_reversal(&mut self, reversal: &StoredReversal) -> Result<()>;
    fn insert_share_adjustments(&mut self, adjustments: &[StoredShareAdjustment]) -> Result<()>;
}

// Numbering.

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredSequence {
    pub id: NumberingId,
    pub kind: String,
    /// `None` is the global sequence.
    pub client: Option<ClientId>,
    pub prefix: String,
    pub suffix: String,
    pub min_digits: u8,
    pub reset: String,
    pub archived_at: Option<UtcTimestamp>,
    pub created_at: UtcTimestamp,
    pub revision: i64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredCounter {
    pub sequence: NumberingId,
    pub period: String,
    pub next_value: u64,
    pub revision: i64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredDocumentNumber {
    pub id: RecordId,
    pub kind: String,
    pub number: String,
    pub origin: String,
    pub sequence: Option<NumberingId>,
    pub period: Option<String>,
    pub value: Option<u64>,
    pub allocated_at: UtcTimestamp,
    pub audit_seq: AuditSeq,
}

pub trait NumberingTx {
    /// The sequence of `client`, or the global one when `client` is `None`.
    fn active_sequence(
        &mut self,
        kind: DocumentKind,
        client: Option<ClientId>,
    ) -> Result<Option<StoredSequence>>;
    fn sequences(&mut self) -> Result<Vec<StoredSequence>>;
    fn insert_sequence(&mut self, sequence: &StoredSequence) -> Result<()>;
    fn update_sequence(&mut self, sequence: &StoredSequence) -> Result<()>;
    fn counter(&mut self, sequence: NumberingId, period: &str) -> Result<Option<StoredCounter>>;
    /// Takes the next value of a period, creating its counter if needed.
    fn take_number(&mut self, sequence: NumberingId, period: &str) -> Result<u64>;
    fn set_counter(&mut self, sequence: NumberingId, period: &str, next_value: u64) -> Result<()>;
    fn max_used(&mut self, sequence: NumberingId, period: &str) -> Result<Option<u64>>;
    fn number_taken(&mut self, kind: DocumentKind, number: &str) -> Result<bool>;
    /// Whether an internal code has this text.
    fn code_exists(&mut self, text: &str) -> Result<bool>;
    fn insert_document_number(&mut self, number: &StoredDocumentNumber) -> Result<()>;
}

// Rates.

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredRateSnapshot {
    pub id: RecordId,
    pub currency: String,
    pub base_currency: String,
    pub rate: String,
    pub direction: String,
    pub rate_on: CivilDate,
    pub source: String,
    pub catalogue_rate: Option<ExchangeRateId>,
    pub created_at: UtcTimestamp,
}

/// A catalogue rate.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredRate {
    pub id: ExchangeRateId,
    pub currency: String,
    pub base_currency: String,
    pub rate: String,
    pub rate_on: CivilDate,
    pub note: Option<String>,
    pub supersedes: Option<ExchangeRateId>,
    pub superseded_at: Option<UtcTimestamp>,
    pub created_at: UtcTimestamp,
    pub revision: i64,
}

pub trait RateTx {
    fn insert_snapshot(&mut self, snapshot: &StoredRateSnapshot) -> Result<()>;
    fn snapshot(&mut self, id: RecordId) -> Result<Option<StoredRateSnapshot>>;
    fn rate(&mut self, id: ExchangeRateId) -> Result<Option<StoredRate>>;
    fn list_rates(
        &mut self,
        filter: &RateQuery,
        after: Option<&Keyset>,
        limit: u16,
    ) -> Result<Vec<StoredRate>>;
    /// The active rate of the latest date not after `on_or_before`.
    fn latest_rate(
        &mut self,
        currency: &str,
        base_currency: &str,
        on_or_before: CivilDate,
    ) -> Result<Option<StoredRate>>;
    fn insert_rate(&mut self, rate: &StoredRate) -> Result<()>;
    /// Answers `false` if the rate was already superseded.
    fn mark_superseded(
        &mut self,
        id: ExchangeRateId,
        by: ExchangeRateId,
        at: UtcTimestamp,
    ) -> Result<bool>;
}

// Reports.

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StoredDocument {
    Invoice(Box<StoredInvoice>),
    CreditNote(Box<StoredCreditNote>),
}

/// A settlement row with its own effective date.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StoredSettlementRow {
    Posting(StoredSettlement),
    Reversal {
        reversal: StoredReversal,
        of: StoredSettlement,
    },
    Adjustment {
        adjustment: StoredShareAdjustment,
        of: StoredSettlement,
    },
}

/// Where a difference stands in its report: what a settlement posted, or what
/// one reversal changed of a settlement. Positions are ordered by their fields,
/// as declared.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct DifferencePosition {
    pub effective_on: CivilDate,
    pub audit_seq: AuditSeq,
    pub settlement: SettlementId,
    /// `None` for the posting itself.
    pub reversal: Option<RecordId>,
}

/// Rows of one client, or of every client, for the reports. Totals are computed
/// by the caller (AD-17).
pub trait FinanceReportTx {
    fn documents_in(
        &mut self,
        from: CivilDate,
        to: CivilDate,
        client: Option<ClientId>,
    ) -> Result<Vec<StoredDocument>>;
    fn movements_in(
        &mut self,
        from: CivilDate,
        to: CivilDate,
        client: Option<ClientId>,
    ) -> Result<Vec<StoredCash>>;
    fn settlement_rows_in(
        &mut self,
        from: CivilDate,
        to: CivilDate,
        client: Option<ClientId>,
    ) -> Result<Vec<StoredSettlementRow>>;
    fn open_documents(
        &mut self,
        as_of: CivilDate,
        client: Option<ClientId>,
    ) -> Result<Vec<StoredDocument>>;
    /// At most `limit` positions after `after` of the differences of `kind`
    /// dated in the period, in order. A reversal whose changes add up to
    /// nothing has a position too.
    fn difference_positions(
        &mut self,
        kind: &str,
        from: CivilDate,
        to: CivilDate,
        client: Option<ClientId>,
        after: Option<&DifferencePosition>,
        limit: u16,
    ) -> Result<Vec<DifferencePosition>>;
    /// The rows of the difference at `at`, as
    /// [`settlement_rows_in`](Self::settlement_rows_in) gives them: the
    /// posting, or the reversal and its share adjustments of the settlement.
    fn difference_rows(&mut self, at: &DifferencePosition) -> Result<Vec<StoredSettlementRow>>;
}

// Batches.

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredBatchRun {
    pub id: BatchId,
    pub code: HumanCode,
    pub kind: String,
    pub actor: AuditActor,
    pub status: String,
    pub item_count: u32,
    pub plan_token: String,
    pub created_at: UtcTimestamp,
    pub finished_at: Option<UtcTimestamp>,
    pub revision: i64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredBatchItem {
    pub run: BatchId,
    pub position: u32,
    pub status: String,
    /// The item request as canonical JSON.
    pub request: String,
    pub result_ids: Option<Vec<RecordId>>,
    pub outcome_code: Option<String>,
    pub finished_at: Option<UtcTimestamp>,
}

/// A run with all its items, in position order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredBatch {
    pub run: StoredBatchRun,
    pub items: Vec<StoredBatchItem>,
}

pub trait BatchTx {
    fn insert_run(&mut self, run: &StoredBatchRun) -> Result<()>;
    fn insert_items(&mut self, items: &[StoredBatchItem]) -> Result<()>;
    fn run(&mut self, id: BatchId) -> Result<Option<StoredBatch>>;
    fn pending_items(&mut self, run: BatchId) -> Result<Vec<StoredBatchItem>>;
    /// Writes the outcome of one item.
    fn mark_item(&mut self, item: &StoredBatchItem) -> Result<()>;
    fn finish_run(&mut self, id: BatchId, at: UtcTimestamp) -> Result<()>;
}

// Schema-3 evidence, read only.

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredLegacyInvoice {
    pub id: LegacyInvoiceId,
    pub code: HumanCode,
    pub client: ClientId,
    pub status: String,
    pub currency: String,
    pub issue_on: CivilDate,
    pub total_minor: i64,
    pub base_currency: String,
    pub base_total_minor: i64,
    pub fx_rate: Option<String>,
    pub created_at: UtcTimestamp,
    pub revision: i64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredLegacyLine {
    pub position: u32,
    pub job: Option<JobId>,
    pub description: String,
    pub quantity: String,
    pub unit_price_minor: i64,
    pub amount_minor: i64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredLegacyAllocation {
    pub id: RecordId,
    pub payment: LegacyPaymentId,
    pub invoice: LegacyInvoiceId,
    pub currency: String,
    pub amount_minor: i64,
    pub base_amount_minor: i64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredLegacyPayment {
    pub id: LegacyPaymentId,
    pub code: HumanCode,
    pub client: ClientId,
    pub currency: String,
    pub amount_minor: i64,
    pub received_on: CivilDate,
    pub fee_kind: Option<String>,
    pub fee_minor: Option<i64>,
    pub created_at: UtcTimestamp,
    pub revision: i64,
}

/// The record whose schema-3 allocations are read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LegacyOwner {
    Invoice(LegacyInvoiceId),
    Payment(LegacyPaymentId),
}

pub trait LegacyFinanceTx {
    fn legacy_invoice(&mut self, id: LegacyInvoiceId) -> Result<Option<StoredLegacyInvoice>>;
    fn legacy_lines(&mut self, id: LegacyInvoiceId) -> Result<Vec<StoredLegacyLine>>;
    fn legacy_allocations(&mut self, owner: LegacyOwner) -> Result<Vec<StoredLegacyAllocation>>;
    fn legacy_payment(&mut self, id: LegacyPaymentId) -> Result<Option<StoredLegacyPayment>>;
    fn list_legacy_invoices(
        &mut self,
        client: Option<ClientId>,
        after: Option<&Keyset>,
        limit: u16,
    ) -> Result<Vec<StoredLegacyInvoice>>;
    fn list_legacy_payments(
        &mut self,
        client: Option<ClientId>,
        after: Option<&Keyset>,
        limit: u16,
    ) -> Result<Vec<StoredLegacyPayment>>;
    /// The schema-3 invoices that are not void and hold `job`.
    fn legacy_billing(&mut self, job: JobId) -> Result<Vec<LegacyInvoiceId>>;
    /// The jobs that more than one such invoice holds, after `after`.
    fn duplicate_billed_jobs(
        &mut self,
        after: Option<JobId>,
        limit: u16,
    ) -> Result<Vec<(JobId, Vec<LegacyInvoiceId>)>>;
}

// Not transaction ports.

/// The calendar date, in the time zone of the machine, of an instant (AD-13).
pub trait LocalCalendar: Send + Sync {
    fn local_date(&self, at: UtcTimestamp) -> Result<CivilDate>;
}

/// Encodes report rows as CSV text (RFC 4180, CRLF rows). Neutralizing formulas
/// is the caller's, which knows the text columns from the numeric ones (OQ-50).
pub trait CsvRenderer: Send + Sync {
    fn render_csv(&self, rows: &[Vec<String>]) -> Result<String>;
}
