//! The finance side of the contract: requests, views, confirmation previews
//! and the [`FinanceBackend`] and [`FinanceSettingsAdmin`] traits of SP-spec M4
//! 5.1.5 and 5.1.6.
//!
//! A rate is always base-currency units per one unit of the other currency. A
//! value that cannot be known is [`Availability::Unavailable`], never zero.
//! A list that grows with the data is paged or capped at 500 rows.

use std::path::Path;

use serde::{Deserialize, Serialize};
use wl_domain::{CivilDate, FeeKind, InvoiceStatus, PriceSource, PricingMode, UtcTimestamp};

use crate::{
    Amount, Availability, BatchId, BatchItemStatus, BatchKind, CancelToken, CashQuery, ClientId,
    Coded, ComponentKindView, CreditNoteId, CreditNoteQuery, CreditScopeView, DifferenceKind,
    DocumentKind, DocumentStatus, ExchangeRateId, Execution, FieldId, Fields, IdempotencyKey,
    InvoiceId, InvoiceLineId, InvoiceQuery, IssueDocumentOptions, IssuedDocument, JobId, LegRole,
    LegacyInvoiceId, LegacyPaymentId, NumberingId, Outcome, Page, PageRequest, Patch, PaymentId,
    ProjectId, RateInput, RateQuery, RateSnapshotView, RecordRef, RefundId, ResetPeriod, Result,
    SettlementId, SettlementKindView, reported,
};

pub type Key<'a> = Option<&'a IdempotencyKey>;

// Requests.

/// A component a user enters. The minimum fee is derived, never entered.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ComponentKind {
    Discount,
    Markup,
    Adjustment,
    Expense,
    Tax,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ComponentValue {
    /// From 0 to 100, with a scale of at most 6.
    Percent(String),
    /// In the document currency.
    Fixed(String),
}
/// Discounts and markups are a percentage or a fixed amount, taxes a percentage,
/// adjustments (signed) and expenses a fixed amount.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ComponentInput {
    pub kind: ComponentKind,
    /// From 1 to 120 characters.
    pub label: String,
    pub value: ComponentValue,
    /// Read for adjustments and expenses only.
    pub taxable: bool,
}
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BillableQuery {
    pub client: Option<ClientId>,
    pub project: Option<ProjectId>,
    pub currency: Option<String>,
    #[serde(default)]
    pub include_excluded: bool,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NewInvoiceDraft {
    pub client: ClientId,
    pub currency: String,
    /// From 1 to 500.
    pub jobs: Vec<JobId>,
    /// At most 20.
    #[serde(default)]
    pub components: Vec<ComponentInput>,
    pub notes: Option<String>,
    pub due_on: Option<CivilDate>,
}

impl Fields for NewInvoiceDraft {
    fn fields(&self) -> Vec<FieldId> {
        let Self {
            client: _,
            currency: _,
            jobs: _,
            components,
            notes,
            due_on,
        } = self;
        reported(
            &[
                FieldId::InvoiceClient,
                FieldId::InvoiceCurrency,
                FieldId::InvoiceJobs,
            ],
            &[
                (!components.is_empty(), FieldId::InvoiceComponents),
                (notes.is_some(), FieldId::InvoiceNotes),
                (due_on.is_some(), FieldId::InvoiceDueOn),
            ],
        )
    }
}
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct InvoiceDraftPatch {
    #[serde(default)]
    pub add_jobs: Vec<JobId>,
    #[serde(default)]
    pub remove_jobs: Vec<JobId>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub components: Option<Vec<ComponentInput>>,
    #[serde(default, skip_serializing_if = "Patch::is_keep")]
    pub notes: Patch<String>,
    #[serde(default, skip_serializing_if = "Patch::is_keep")]
    pub due_on: Patch<CivilDate>,
}

impl Fields for InvoiceDraftPatch {
    fn fields(&self) -> Vec<FieldId> {
        let Self {
            add_jobs,
            remove_jobs,
            components,
            notes,
            due_on,
        } = self;
        reported(
            &[],
            &[
                (
                    !add_jobs.is_empty() || !remove_jobs.is_empty(),
                    FieldId::InvoiceJobs,
                ),
                (components.is_some(), FieldId::InvoiceComponents),
                (!notes.is_keep(), FieldId::InvoiceNotes),
                (!due_on.is_keep(), FieldId::InvoiceDueOn),
            ],
        )
    }
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum CalculateInvoice {
    Draft(InvoiceId),
    Proposed {
        client: ClientId,
        currency: String,
        jobs: Vec<JobId>,
        components: Vec<ComponentInput>,
    },
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct IssueInvoice {
    pub issue_on: CivilDate,
    pub due_on: Option<CivilDate>,
    pub rate: Option<RateInput>,
    #[serde(default, skip_serializing_if = "IssueDocumentOptions::is_default")]
    pub document: IssueDocumentOptions,
}

impl Fields for IssueInvoice {
    fn fields(&self) -> Vec<FieldId> {
        let Self {
            issue_on: _,
            due_on,
            rate,
            document,
        } = self;
        let mut fields = reported(
            &[FieldId::InvoiceIssueOn],
            &[
                (due_on.is_some(), FieldId::InvoiceDueOn),
                (rate.is_some(), FieldId::InvoiceRate),
            ],
        );
        fields.extend(document.fields());
        fields
    }
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct VoidDocument {
    /// Not before the issue date of the document.
    pub voided_on: CivilDate,
    /// From 1 to 512 characters.
    pub reason: String,
}

impl Fields for VoidDocument {
    fn fields(&self) -> Vec<FieldId> {
        let Self {
            voided_on: _,
            reason: _,
        } = self;
        vec![FieldId::DocumentVoidedOn, FieldId::DocumentVoidReason]
    }
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum CreditScope {
    /// Everything not yet credited.
    Remainder,
    Lines(Vec<CreditLineInput>),
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CreditLineInput {
    pub invoice_line: InvoiceLineId,
    /// Above zero.
    pub amount: String,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NewCreditNoteDraft {
    pub invoice: InvoiceId,
    pub scope: CreditScope,
    pub notes: Option<String>,
}

impl Fields for NewCreditNoteDraft {
    fn fields(&self) -> Vec<FieldId> {
        let Self {
            invoice: _,
            scope,
            notes,
        } = self;
        reported(
            &[FieldId::CreditNoteInvoice, FieldId::CreditNoteScope],
            &[
                (
                    matches!(scope, CreditScope::Lines(_)),
                    FieldId::CreditNoteLines,
                ),
                (notes.is_some(), FieldId::CreditNoteNotes),
            ],
        )
    }
}
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CreditNotePatch {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub scope: Option<CreditScope>,
    #[serde(default, skip_serializing_if = "Patch::is_keep")]
    pub notes: Patch<String>,
}

impl Fields for CreditNotePatch {
    fn fields(&self) -> Vec<FieldId> {
        let Self { scope, notes } = self;
        reported(
            &[],
            &[
                (scope.is_some(), FieldId::CreditNoteScope),
                (
                    matches!(scope, Some(CreditScope::Lines(_))),
                    FieldId::CreditNoteLines,
                ),
                (!notes.is_keep(), FieldId::CreditNoteNotes),
            ],
        )
    }
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct IssueCreditNote {
    /// Not before the issue date of the invoice.
    pub issue_on: CivilDate,
    #[serde(default, skip_serializing_if = "IssueDocumentOptions::is_default")]
    pub document: IssueDocumentOptions,
}

impl Fields for IssueCreditNote {
    fn fields(&self) -> Vec<FieldId> {
        let Self {
            issue_on: _,
            document,
        } = self;
        let mut fields = vec![FieldId::CreditNoteIssueOn];
        fields.extend(document.fields());
        fields
    }
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum CashAmounts {
    /// Above zero.
    Gross(String),
    /// The observed amount, above zero; the gross is unknown.
    NetOnly(String),
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FeeInput {
    pub currency: String,
    /// Above zero.
    pub amount: String,
    pub rate: Option<RateInput>,
    pub fee_on: CivilDate,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DocumentTarget {
    Invoice(InvoiceId),
    CreditNote(CreditNoteId),
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AllocationInput {
    pub document: DocumentTarget,
    /// Above zero, in the document currency.
    pub document_amount: String,
    /// Required when the currencies differ; otherwise equal to `document_amount`.
    pub cash_amount: Option<String>,
    /// Absent takes the later of the movement date and the document issue date.
    pub effective_on: Option<CivilDate>,
}

/// The allocations of one request.
impl Fields for [AllocationInput] {
    fn fields(&self) -> Vec<FieldId> {
        let cash = self
            .iter()
            .any(|allocation| allocation.cash_amount.is_some());
        let dated = self
            .iter()
            .any(|allocation| allocation.effective_on.is_some());
        reported(
            &[
                FieldId::AllocationDocument,
                FieldId::AllocationDocumentAmount,
            ],
            &[
                (cash, FieldId::AllocationCashAmount),
                (dated, FieldId::AllocationEffectiveOn),
            ],
        )
    }
}

/// A payment or a refund.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NewCashMovement {
    pub client: ClientId,
    pub currency: String,
    /// The day the money was received or paid.
    pub date: CivilDate,
    pub amounts: CashAmounts,
    pub rate: Option<RateInput>,
    pub fee: Option<FeeInput>,
    pub method: Option<String>,
    pub reference: Option<String>,
    pub notes: Option<String>,
    /// At most 50; invoices for a payment, credit notes for a refund.
    #[serde(default)]
    pub allocations: Vec<AllocationInput>,
}

impl Fields for NewCashMovement {
    fn fields(&self) -> Vec<FieldId> {
        let Self {
            client: _,
            currency: _,
            date: _,
            amounts: _,
            rate,
            fee,
            method,
            reference,
            notes,
            allocations,
        } = self;
        reported(
            &[
                FieldId::CashClient,
                FieldId::CashCurrency,
                FieldId::CashDate,
                FieldId::CashAmounts,
            ],
            &[
                (rate.is_some(), FieldId::CashRate),
                (fee.is_some(), FieldId::CashFee),
                (method.is_some(), FieldId::CashMethod),
                (reference.is_some(), FieldId::CashReference),
                (notes.is_some(), FieldId::CashNotes),
                (!allocations.is_empty(), FieldId::CashAllocations),
            ],
        )
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AdjustmentKind {
    WriteOff,
    Rounding,
    LegacyPhantom,
}
/// A non-cash reduction of an open invoice.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NewAdjustment {
    pub invoice: InvoiceId,
    pub kind: AdjustmentKind,
    /// Above zero.
    pub amount: String,
    pub effective_on: CivilDate,
    /// From 1 to 512 characters.
    pub reason: String,
}

impl Fields for NewAdjustment {
    fn fields(&self) -> Vec<FieldId> {
        let Self {
            invoice: _,
            kind: _,
            amount: _,
            effective_on: _,
            reason: _,
        } = self;
        vec![
            FieldId::AdjustmentInvoice,
            FieldId::AdjustmentKind,
            FieldId::AdjustmentAmount,
            FieldId::AdjustmentEffectiveOn,
            FieldId::AdjustmentReason,
        ]
    }
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Reversal {
    pub effective_on: CivilDate,
    /// From 1 to 512 characters.
    pub reason: String,
}

impl Fields for Reversal {
    fn fields(&self) -> Vec<FieldId> {
        let Self {
            effective_on: _,
            reason: _,
        } = self;
        vec![FieldId::ReversalEffectiveOn, FieldId::ReversalReason]
    }
}
/// A posting to simulate. Nothing is stored and no number is taken.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum SettlementProposal {
    Allocate {
        cash: CashSource,
        allocations: Vec<AllocationInput>,
    },
    Adjust(NewAdjustment),
    Reverse {
        settlement: SettlementId,
        effective_on: CivilDate,
    },
    Credit {
        draft: CreditNoteId,
        issue_on: CivilDate,
    },
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum CashSource {
    Payment(PaymentId),
    Refund(RefundId),
    ProposedPayment(Box<NewCashMovement>),
    ProposedRefund(Box<NewCashMovement>),
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AccountQuery {
    pub client: ClientId,
    /// Absent is today.
    pub as_of: Option<CivilDate>,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SummaryQuery {
    pub from: CivilDate,
    /// Not before `from`.
    pub to: CivilDate,
    pub client: Option<ClientId>,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RateOverride {
    pub currency: String,
    pub rate: String,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ValuationQuery {
    pub as_of: CivilDate,
    pub client: Option<ClientId>,
    /// Rates to value with. They are not stored.
    #[serde(default)]
    pub overrides: Vec<RateOverride>,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum ReportKind {
    Account(AccountQuery),
    Summary(SummaryQuery),
    RealizedFx(SummaryQuery),
    Valuation(ValuationQuery),
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ExportFormat {
    Csv,
    Json,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ExportRequest {
    pub report: ReportKind,
    pub format: ExportFormat,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NewExchangeRate {
    pub currency: String,
    pub rate: String,
    pub rate_on: CivilDate,
    pub note: Option<String>,
}

impl Fields for NewExchangeRate {
    fn fields(&self) -> Vec<FieldId> {
        let Self {
            currency: _,
            rate: _,
            rate_on: _,
            note,
        } = self;
        reported(
            &[FieldId::RateCurrency, FieldId::RateValue, FieldId::RateOn],
            &[(note.is_some(), FieldId::RateNote)],
        )
    }
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RateKey {
    pub currency: String,
    pub on: CivilDate,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NumberingInput {
    pub kind: DocumentKind,
    pub client: Option<ClientId>,
    /// At most 24 characters.
    pub prefix: String,
    /// At most 24 characters.
    pub suffix: String,
    /// From 1 to 12.
    pub min_digits: u8,
    pub reset: ResetPeriod,
}
/// The union of the three lists.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BatchSelection {
    #[serde(default)]
    pub clients: Vec<ClientId>,
    #[serde(default)]
    pub projects: Vec<ProjectId>,
    #[serde(default)]
    pub jobs: Vec<JobId>,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct InvoiceBatchRequest {
    pub selection: BatchSelection,
    #[serde(default)]
    pub components: Vec<ComponentInput>,
}

impl Fields for InvoiceBatchRequest {
    fn fields(&self) -> Vec<FieldId> {
        let Self {
            selection: _,
            components,
        } = self;
        reported(
            &[FieldId::BatchSelection],
            &[(!components.is_empty(), FieldId::BatchComponents)],
        )
    }
}
/// As [`NewCashMovement`], but a missing amount makes an excluded batch item.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NewCashMovementDraft {
    pub client: ClientId,
    pub currency: String,
    pub date: CivilDate,
    pub amounts: Option<CashAmounts>,
    pub rate: Option<RateInput>,
    pub fee: Option<FeeInput>,
    pub method: Option<String>,
    pub reference: Option<String>,
    #[serde(default)]
    pub allocations: Vec<AllocationInput>,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum PaymentBatchItem {
    New {
        movement: Box<NewCashMovementDraft>,
    },
    Existing {
        payment: PaymentId,
        allocations: Vec<AllocationInput>,
    },
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PaymentBatchRequest {
    /// From 1 to 500.
    pub items: Vec<PaymentBatchItem>,
}

impl Fields for PaymentBatchRequest {
    fn fields(&self) -> Vec<FieldId> {
        let Self { items: _ } = self;
        vec![FieldId::BatchItems]
    }
}

// Views.

/// Derived from the ledger, never stored.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum SettlementState {
    Open,
    PartiallySettled,
    Settled,
}
/// Why a job or a batch item is left out.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ExclusionReason {
    NotCompleted,
    Cancelled,
    AlreadyBilled,
    LegacyBilled,
    UnknownCurrency,
    NoAmount,
    ClientMismatch,
    CurrencyMismatch,
    AmountRequired,
}

impl ExclusionReason {
    /// The stable code of the reason, shared with the rule that refuses it.
    pub fn code(self) -> &'static str {
        match self {
            Self::NotCompleted => "JOB_NOT_COMPLETED",
            Self::Cancelled => "RECORD_CANCELLED",
            Self::AlreadyBilled => "JOB_ALREADY_BILLED",
            Self::LegacyBilled => "JOB_LEGACY_BILLED",
            Self::UnknownCurrency => "UNKNOWN_CURRENCY",
            Self::NoAmount => "JOB_HAS_NO_AMOUNT",
            Self::ClientMismatch => "CLIENT_MISMATCH",
            Self::CurrencyMismatch => "CURRENCY_MISMATCH",
            Self::AmountRequired => "AMOUNT_REQUIRED",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum JobBilling {
    Unbilled,
    Draft {
        invoice: InvoiceId,
    },
    Issued {
        invoice: InvoiceId,
        number: String,
    },
    Legacy {
        invoice: LegacyInvoiceId,
        code: String,
    },
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum FinanceFlag {
    LegacyRecord,
    MissingRate,
    DuplicateBilling,
    BilledWhileCancelled,
    LegacyPaidStatus,
    IncompleteMovement,
    UnknownCode,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct BillableJob {
    pub job: JobId,
    pub code: String,
    pub client: ClientId,
    pub client_name: String,
    pub project: Option<ProjectId>,
    pub currency: String,
    pub amount: Option<Amount>,
    pub eligible: bool,
    pub reason: Option<ExclusionReason>,
    pub billing: JobBilling,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct InvoiceRow {
    /// An invoice or a legacy invoice.
    pub id: RecordRef,
    pub client: ClientId,
    pub client_name: String,
    pub status: DocumentStatus,
    pub settlement: Option<SettlementState>,
    pub overdue: bool,
    pub currency: String,
    pub issue_on: Option<CivilDate>,
    pub due_on: Option<CivilDate>,
    pub total: Option<Amount>,
    pub outstanding: Option<Amount>,
    pub flags: Vec<FinanceFlag>,
    pub revision: i64,
}
/// The client as written on an issued document.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ClientSnapshot {
    pub name: String,
    pub company: Option<String>,
    pub address: Option<String>,
    pub country: Option<String>,
    pub vat_id: Option<String>,
    pub tax_code: Option<String>,
    pub payment_terms_days: Option<u32>,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct InvoiceLineView {
    pub id: InvoiceLineId,
    pub position: u32,
    pub job: JobId,
    pub job_code: String,
    pub description: String,
    pub pricing_mode: Option<PricingMode>,
    pub rate: Option<String>,
    pub quantity: String,
    pub unit: Option<String>,
    pub price_source: PriceSource,
    pub amount: Amount,
    pub credited: Amount,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ComponentView {
    pub position: u32,
    pub kind: ComponentKindView,
    pub label: String,
    pub percent: Option<String>,
    pub fixed: Option<Amount>,
    pub taxable: bool,
    pub basis: Amount,
    pub amount: Amount,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct InvoiceTotalsView {
    pub lines_total: Amount,
    pub components: Vec<ComponentView>,
    pub net: Amount,
    pub tax_basis: Amount,
    pub tax_total: Amount,
    pub total: Amount,
    pub calc_policy: String,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct BalanceView {
    pub as_of: CivilDate,
    pub outstanding: Amount,
    pub paid: Amount,
    pub credited_reduction: Amount,
    pub adjusted: Amount,
    pub refundable_credit: Amount,
    pub historical_base_remaining: Amount,
    /// The amounts of the active payment allocations.
    pub cash_received: Amount,
    /// `cash_received` less the refundable credit already granted.
    pub refundable_capacity: Amount,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct InvoiceDetail {
    pub id: InvoiceId,
    pub code: String,
    pub number: Option<String>,
    pub client: ClientId,
    /// Frozen at issue.
    pub client_snapshot: Option<ClientSnapshot>,
    pub status: DocumentStatus,
    pub settlement: Option<SettlementState>,
    pub overdue: bool,
    pub currency: String,
    pub issue_on: Option<CivilDate>,
    pub due_on: Option<CivilDate>,
    pub lines: Vec<InvoiceLineView>,
    /// Computed for a draft, stored for an issued document.
    pub totals: InvoiceTotalsView,
    pub base_total: Option<Amount>,
    pub rate: Option<RateSnapshotView>,
    pub balance: Option<BalanceView>,
    pub credit_notes: Vec<RecordRef>,
    pub settlements: Vec<RecordRef>,
    pub void_blockers: Vec<RecordRef>,
    pub void: Option<VoidView>,
    pub corrects: Option<RecordRef>,
    pub corrected_by: Vec<RecordRef>,
    /// The jobs a correction draft could not take over.
    pub excluded_jobs: Vec<(JobId, ExclusionReason)>,
    pub flags: Vec<FinanceFlag>,
    /// The issued PDF; `None` before issue and for records without documents.
    pub original: Option<IssuedDocument>,
    pub revision: i64,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct VoidView {
    pub voided_on: CivilDate,
    pub voided_at: UtcTimestamp,
    pub reason: String,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct DiscardedDraft {
    pub id: RecordRef,
    pub released_jobs: Vec<JobId>,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct CreditNoteRow {
    pub id: RecordRef,
    pub invoice: RecordRef,
    pub client: ClientId,
    pub status: DocumentStatus,
    pub issue_on: Option<CivilDate>,
    pub total: Option<Amount>,
    pub reduction: Option<Amount>,
    pub refundable: Option<Amount>,
    pub unrefunded: Option<Amount>,
    pub revision: i64,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct CreditLineView {
    pub invoice_line: InvoiceLineId,
    pub description: String,
    pub amount: Amount,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct CreditNoteView {
    pub row: CreditNoteRow,
    pub code: String,
    pub number: Option<String>,
    pub scope: CreditScopeView,
    pub lines: Vec<CreditLineView>,
    pub totals: InvoiceTotalsView,
    pub base_total: Option<Amount>,
    pub rate: Option<RateSnapshotView>,
    pub reduction_settlement: Option<RecordRef>,
    pub refunds: Vec<RecordRef>,
    pub void: Option<VoidView>,
    /// The issued PDF; `None` before issue and for records without documents.
    pub original: Option<IssuedDocument>,
    pub void_blockers: Vec<RecordRef>,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum CashKind {
    Payment,
    Refund,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct CashRow {
    pub id: RecordRef,
    pub kind: CashKind,
    pub client: ClientId,
    pub currency: String,
    pub date: CivilDate,
    pub gross: Availability<Amount>,
    pub fee: Option<Amount>,
    pub net: Availability<Amount>,
    pub unallocated: Amount,
    pub reversed: bool,
    pub flags: Vec<FinanceFlag>,
    pub revision: i64,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct FeeView {
    pub amount: Amount,
    pub base: Amount,
    pub rate: Option<RateSnapshotView>,
    pub fee_on: CivilDate,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct CashView {
    pub row: CashRow,
    pub code: String,
    pub base_gross: Availability<Amount>,
    pub rate: Option<RateSnapshotView>,
    pub fee: Option<FeeView>,
    pub observed_net: Option<Amount>,
    pub method: Option<String>,
    pub reference: Option<String>,
    pub notes: Option<String>,
    pub settlements: Vec<SettlementView>,
    pub reversal: Option<ReversalView>,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum RealizedCause {
    Posting,
    Conguaglio,
    Reversal,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct LegView {
    pub role: LegRole,
    pub record: RecordRef,
    pub seq: u32,
    pub amount: Amount,
    pub posted_share: Availability<Amount>,
    pub effective_share: Availability<Amount>,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ShareAdjustmentView {
    pub leg: LegRole,
    pub settlement: SettlementId,
    pub base_delta: Amount,
    pub difference_delta: Availability<Amount>,
    pub effective_on: CivilDate,
    pub cause: SettlementId,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SettlementView {
    /// `None` in a preview.
    pub id: Option<SettlementId>,
    pub kind: SettlementKindView,
    pub client: ClientId,
    pub effective_on: CivilDate,
    pub legs: Vec<LegView>,
    pub difference_kind: DifferenceKind,
    pub posted_difference: Availability<Amount>,
    pub effective_difference: Availability<Amount>,
    pub implied_rate: Option<String>,
    pub rates: Vec<RateSnapshotView>,
    pub policy: String,
    pub reason: Option<String>,
    pub reversal: Option<ReversalView>,
    pub adjustments: Vec<ShareAdjustmentView>,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ReversalView {
    pub effective_on: CivilDate,
    pub reason: String,
    pub at: UtcTimestamp,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct LegacyInvoiceLineView {
    pub position: u32,
    pub job: Option<JobId>,
    pub description: String,
    pub quantity: String,
    pub unit_price: Availability<Amount>,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct LegacyAllocationView {
    pub invoice: LegacyInvoiceId,
    pub payment: LegacyPaymentId,
    /// In the payment currency.
    pub amount: Availability<Amount>,
    pub base_amount: Availability<Amount>,
}
/// A schema-3 invoice, shown as it was stored and never written.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct LegacyInvoiceView {
    pub id: LegacyInvoiceId,
    pub code: String,
    pub client: ClientId,
    pub status: Coded<InvoiceStatus>,
    pub currency: String,
    pub issue_on: CivilDate,
    pub total: Availability<Amount>,
    pub base_total: Availability<Amount>,
    pub fx_rate: Option<String>,
    pub lines: Vec<LegacyInvoiceLineView>,
    pub allocations: Vec<LegacyAllocationView>,
    pub flags: Vec<FinanceFlag>,
    pub revision: i64,
}
/// A schema-3 payment, shown as it was stored and never written.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct LegacyPaymentView {
    pub id: LegacyPaymentId,
    pub code: String,
    pub client: ClientId,
    pub currency: String,
    pub amount: Availability<Amount>,
    pub received_on: CivilDate,
    pub fee_kind: Option<Coded<FeeKind>>,
    pub fee: Option<Availability<Amount>>,
    pub allocations: Vec<LegacyAllocationView>,
    pub flags: Vec<FinanceFlag>,
    pub revision: i64,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct BalanceChange {
    pub record: RecordRef,
    pub before: BalanceView,
    pub after: BalanceView,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SettlementPreview {
    pub settlements: Vec<SettlementView>,
    pub adjustments: Vec<ShareAdjustmentView>,
    pub balances: Vec<BalanceChange>,
    pub unallocated_before: Option<Amount>,
    pub unallocated_after: Option<Amount>,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum IssueWarning {
    IssueDateBeforeLastNumber,
    RateDateAfterIssueDate,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct IssuePreview {
    pub totals: InvoiceTotalsView,
    pub base_total: Amount,
    pub rate: Option<RateSnapshotView>,
    pub issue_on: CivilDate,
    pub due_on: CivilDate,
    pub client_snapshot: ClientSnapshot,
    pub warnings: Vec<IssueWarning>,
    /// The document options the confirmation is bound to.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub document: Option<IssueDocumentOptions>,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct VoidPreview {
    pub released_jobs: Vec<JobId>,
    pub turnover_removed: Amount,
    pub base_removed: Amount,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct CreditIssuePreview {
    pub totals: InvoiceTotalsView,
    pub base_total: Amount,
    pub reduction: Amount,
    pub refundable: Amount,
    pub reduction_settlement: SettlementView,
    pub invoice_after: BalanceView,
    /// The document options the confirmation is bound to.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub document: Option<IssueDocumentOptions>,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct CashPreview {
    pub movement: CashRow,
    pub base_gross: Availability<Amount>,
    pub fee: Option<FeeView>,
    pub settlements: SettlementPreview,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct CashReversalPreview {
    pub movement: CashRow,
    pub excluded_from: CivilDate,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct RatePreview {
    pub rate: ExchangeRateView,
    pub superseded: Option<ExchangeRateView>,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct AccountCounts {
    pub invoices: u32,
    pub credit_notes: u32,
    pub payments: u32,
    pub refunds: u32,
    pub adjustments: u32,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct CurrencyBalance {
    pub currency: String,
    pub open_receivable: Amount,
    pub overdue: Amount,
    pub unallocated_cash: Amount,
    pub unrefunded_credit: Amount,
    pub base_open_receivable: Amount,
    pub base_unrefunded_credit: Amount,
    pub complete: bool,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ClientAccountView {
    pub client: ClientId,
    pub base_currency: String,
    pub as_of: CivilDate,
    pub balances: Vec<CurrencyBalance>,
    pub counts: AccountCounts,
    pub complete: bool,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct AccountEntry {
    pub record: RecordRef,
    pub date: CivilDate,
    pub native: Availability<Amount>,
    pub base: Availability<Amount>,
    pub open: Option<Amount>,
    pub flags: Vec<FinanceFlag>,
}
/// One summary figure in native and base currency.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Figure {
    pub by_currency: Vec<Amount>,
    pub base: Availability<Amount>,
    pub complete: bool,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct FinancialSummaryView {
    pub from: CivilDate,
    pub to: CivilDate,
    pub base_currency: String,
    pub net_turnover: Figure,
    pub gross_receipts: Figure,
    pub net_receipts: Figure,
    pub refunds: Figure,
    pub bank_fees: Figure,
    pub non_cash_adjustments: Figure,
    pub realized_gains: Figure,
    pub realized_losses: Figure,
    pub realized_net: Figure,
    /// The rounding residuals of credit reductions, never exchange differences.
    pub credit_rounding_residual: Figure,
    pub potential: ValuationTotals,
    pub policy: String,
    pub complete: bool,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct RealizedFxRow {
    pub settlement: SettlementId,
    pub kind: SettlementKindView,
    pub client: ClientId,
    pub effective_on: CivilDate,
    pub document: RecordRef,
    pub movement: Option<RecordRef>,
    pub document_rate: Option<RateSnapshotView>,
    pub movement_rate: Option<RateSnapshotView>,
    pub amount: Availability<Amount>,
    pub cause: RealizedCause,
    pub policy: String,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum PositionKind {
    Receivable,
    RefundableCredit,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ValuationRateSource {
    Catalogue(ExchangeRateId),
    Override,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ValuationRate {
    pub rate: String,
    pub rate_on: Option<CivilDate>,
    pub source: ValuationRateSource,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ValuationPosition {
    pub record: RecordRef,
    pub kind: PositionKind,
    pub currency: String,
    pub native_exposure: Amount,
    pub historical_base: Amount,
    pub rate: Option<ValuationRate>,
    pub current_base: Availability<Amount>,
    pub potential: Availability<Amount>,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct CurrencyExposure {
    pub currency: String,
    pub receivable: Amount,
    pub refundable: Amount,
    pub rate: Option<ValuationRate>,
    pub potential: Availability<Amount>,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ValuationTotals {
    pub as_of: CivilDate,
    pub by_currency: Vec<CurrencyExposure>,
    pub potential: Availability<Amount>,
    pub valued: u32,
    pub unavailable: u32,
    pub complete: bool,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ValuationView {
    pub totals: ValuationTotals,
    /// At most 500; `truncated` says that there are more.
    pub positions: Vec<ValuationPosition>,
    pub truncated: bool,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ExportDocument {
    pub file_name: String,
    pub media_type: String,
    pub content: String,
    pub policy: String,
    pub generated_at: UtcTimestamp,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ExportSaved {
    pub file_name: String,
    pub bytes: u64,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ExchangeRateView {
    pub id: ExchangeRateId,
    pub currency: String,
    pub base_currency: String,
    pub rate: String,
    pub rate_on: CivilDate,
    pub note: Option<String>,
    pub superseded: Option<ExchangeRateId>,
    pub revision: i64,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum NumberingState {
    DefaultNotCreated,
    Active,
    Archived,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct NumberCounter {
    /// `-`, `YYYY` or `YYYY-MM`.
    pub period: String,
    pub next_value: u64,
    pub last_number: Option<String>,
}
/// `id` and `revision` are `None` only for a built-in default not yet created.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct NumberingView {
    pub id: Option<NumberingId>,
    pub state: NumberingState,
    pub kind: DocumentKind,
    pub client: Option<ClientId>,
    pub prefix: String,
    pub suffix: String,
    pub min_digits: u8,
    pub reset: ResetPeriod,
    pub counters: Vec<NumberCounter>,
    pub example: String,
    pub revision: Option<i64>,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct BaseCurrencyView {
    pub currency: String,
    pub locked: bool,
    pub revision: i64,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct DraftGroup {
    pub client: ClientId,
    pub currency: String,
    pub jobs: Vec<JobId>,
    pub lines_total: Amount,
    pub totals: InvoiceTotalsView,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct InvoiceBatchPreview {
    pub groups: Vec<DraftGroup>,
    pub excluded: Vec<(JobId, ExclusionReason)>,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum BatchItemPlan {
    Planned(Box<CashPreview>),
    Excluded(ExclusionReason),
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PaymentBatchPreview {
    /// Each item with its position in the request.
    pub items: Vec<(u32, BatchItemPlan)>,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct BatchItemReport {
    pub position: u32,
    pub status: BatchItemStatus,
    pub results: Vec<RecordRef>,
    /// A stable code.
    pub reason: Option<String>,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct BatchReport {
    pub id: BatchId,
    pub code: String,
    pub kind: BatchKind,
    pub finished: bool,
    pub items: Vec<BatchItemReport>,
}

/// Invoices, credit notes, cash, settlements and their reports. `rev` is the
/// revision the caller last read. A definitive method takes no
/// [`Execution::Owner`].
pub trait FinanceBackend: Send + Sync {
    // Reads and pure computations.
    /// `OperationId::FinanceToday`
    fn finance_today(&self) -> Result<CivilDate>;
    /// `OperationId::InvoiceBillableJobs`
    fn billable_jobs(&self, q: &BillableQuery, p: &PageRequest) -> Result<Page<BillableJob>>;
    /// `OperationId::InvoiceList`
    fn list_invoices(&self, q: &InvoiceQuery, p: &PageRequest) -> Result<Page<InvoiceRow>>;
    /// `OperationId::InvoiceGet`
    fn invoice(&self, id: InvoiceId) -> Result<InvoiceDetail>;
    /// `OperationId::InvoiceGet`
    fn legacy_invoice(&self, id: LegacyInvoiceId) -> Result<LegacyInvoiceView>;
    /// `OperationId::InvoiceCalculate`
    fn calculate_invoice(&self, r: &CalculateInvoice) -> Result<InvoiceTotalsView>;
    /// `OperationId::CreditNoteList`
    fn list_credit_notes(
        &self,
        q: &CreditNoteQuery,
        p: &PageRequest,
    ) -> Result<Page<CreditNoteRow>>;
    /// `OperationId::CreditNoteGet`
    fn credit_note(&self, id: CreditNoteId) -> Result<CreditNoteView>;
    /// `OperationId::PaymentList`
    fn list_payments(&self, q: &CashQuery, p: &PageRequest) -> Result<Page<CashRow>>;
    /// `OperationId::PaymentGet`
    fn payment(&self, id: PaymentId) -> Result<CashView>;
    /// `OperationId::PaymentGet`
    fn legacy_payment(&self, id: LegacyPaymentId) -> Result<LegacyPaymentView>;
    /// `OperationId::RefundList`
    fn list_refunds(&self, q: &CashQuery, p: &PageRequest) -> Result<Page<CashRow>>;
    /// `OperationId::RefundGet`
    fn refund(&self, id: RefundId) -> Result<CashView>;
    /// `OperationId::SettlementGet`
    fn settlement(&self, id: SettlementId) -> Result<SettlementView>;
    /// `OperationId::SettlementSimulate`
    fn simulate_settlement(&self, r: &SettlementProposal) -> Result<SettlementPreview>;
    /// `OperationId::AccountGet`
    fn client_account(&self, q: &AccountQuery) -> Result<ClientAccountView>;
    /// `OperationId::AccountActivity`
    fn account_activity(&self, q: &AccountQuery, p: &PageRequest) -> Result<Page<AccountEntry>>;
    /// `OperationId::FinanceSummary`
    fn financial_summary(&self, q: &SummaryQuery) -> Result<FinancialSummaryView>;
    /// `OperationId::FinanceRealizedFx`
    fn realized_fx(&self, q: &SummaryQuery, p: &PageRequest) -> Result<Page<RealizedFxRow>>;
    /// `OperationId::FinanceValuation`
    fn valuation(&self, q: &ValuationQuery) -> Result<ValuationView>;
    /// `OperationId::FinanceExport`
    fn export_report(&self, r: &ExportRequest) -> Result<ExportDocument>;
    /// `OperationId::FxRateList`
    fn list_rates(&self, q: &RateQuery, p: &PageRequest) -> Result<Page<ExchangeRateView>>;
    /// `OperationId::FxRateSuggest`
    fn suggest_rate(&self, q: &RateKey) -> Result<Option<ExchangeRateView>>;
    /// `OperationId::NumberingList`
    fn list_numbering(&self) -> Result<Vec<NumberingView>>;
    /// `OperationId::BatchInvoicePreview`
    fn preview_invoice_batch(&self, r: &InvoiceBatchRequest) -> Result<InvoiceBatchPreview>;
    /// `OperationId::BatchPaymentPreview`
    fn preview_payment_batch(&self, r: &PaymentBatchRequest) -> Result<PaymentBatchPreview>;
    /// `OperationId::BatchGet`
    fn batch(&self, id: BatchId) -> Result<BatchReport>;

    // Drafts.
    /// `OperationId::InvoiceCreateDraft`
    fn create_invoice_draft(&self, r: &NewInvoiceDraft, key: Key<'_>) -> Result<InvoiceDetail>;
    /// `OperationId::InvoiceUpdateDraft`
    fn update_invoice_draft(
        &self,
        id: InvoiceId,
        rev: i64,
        p: &InvoiceDraftPatch,
    ) -> Result<InvoiceDetail>;
    /// `OperationId::InvoiceDiscardDraft`
    fn discard_invoice_draft(&self, id: InvoiceId, rev: i64) -> Result<DiscardedDraft>;
    /// `OperationId::InvoiceCorrect`
    fn correct_invoice(&self, id: InvoiceId, rev: i64, key: Key<'_>) -> Result<InvoiceDetail>;
    /// `OperationId::CreditNoteCreateDraft`
    fn create_credit_note_draft(
        &self,
        r: &NewCreditNoteDraft,
        key: Key<'_>,
    ) -> Result<CreditNoteView>;
    /// `OperationId::CreditNoteUpdateDraft`
    fn update_credit_note_draft(
        &self,
        id: CreditNoteId,
        rev: i64,
        p: &CreditNotePatch,
    ) -> Result<CreditNoteView>;
    /// `OperationId::CreditNoteDiscardDraft`
    fn discard_credit_note_draft(&self, id: CreditNoteId, rev: i64) -> Result<DiscardedDraft>;
    /// `OperationId::BatchInvoiceCommit`
    fn commit_invoice_batch(
        &self,
        r: &InvoiceBatchRequest,
        key: &IdempotencyKey,
        ex: Execution,
    ) -> Result<Outcome<BatchReport>>;

    // Definitive operations.
    /// `OperationId::InvoiceIssue`
    fn issue_invoice(
        &self,
        id: InvoiceId,
        rev: i64,
        r: &IssueInvoice,
        key: Key<'_>,
        ex: Execution,
        cancel: &CancelToken,
    ) -> Result<Outcome<InvoiceDetail>>;
    /// `OperationId::InvoiceVoid`
    fn void_invoice(
        &self,
        id: InvoiceId,
        rev: i64,
        r: &VoidDocument,
        ex: Execution,
    ) -> Result<Outcome<InvoiceDetail>>;
    /// `OperationId::CreditNoteIssue`
    fn issue_credit_note(
        &self,
        id: CreditNoteId,
        rev: i64,
        r: &IssueCreditNote,
        key: Key<'_>,
        ex: Execution,
        cancel: &CancelToken,
    ) -> Result<Outcome<CreditNoteView>>;
    /// `OperationId::CreditNoteVoid`
    fn void_credit_note(
        &self,
        id: CreditNoteId,
        rev: i64,
        r: &VoidDocument,
        ex: Execution,
    ) -> Result<Outcome<CreditNoteView>>;
    /// `OperationId::PaymentRecord`
    fn record_payment(
        &self,
        r: &NewCashMovement,
        key: Key<'_>,
        ex: Execution,
    ) -> Result<Outcome<CashView>>;
    /// `OperationId::RefundRecord`
    fn record_refund(
        &self,
        r: &NewCashMovement,
        key: Key<'_>,
        ex: Execution,
    ) -> Result<Outcome<CashView>>;
    /// `OperationId::PaymentAllocate`
    fn allocate_payment(
        &self,
        id: PaymentId,
        rev: i64,
        r: &[AllocationInput],
        key: Key<'_>,
        ex: Execution,
    ) -> Result<Outcome<Vec<SettlementView>>>;
    /// `OperationId::RefundAllocate`
    fn allocate_refund(
        &self,
        id: RefundId,
        rev: i64,
        r: &[AllocationInput],
        key: Key<'_>,
        ex: Execution,
    ) -> Result<Outcome<Vec<SettlementView>>>;
    /// `OperationId::AdjustmentRecord`
    fn record_adjustment(
        &self,
        r: &NewAdjustment,
        key: Key<'_>,
        ex: Execution,
    ) -> Result<Outcome<SettlementView>>;
    /// `OperationId::SettlementReverse`
    fn reverse_settlement(
        &self,
        id: SettlementId,
        target_rev: i64,
        r: &Reversal,
        ex: Execution,
    ) -> Result<Outcome<SettlementView>>;
    /// `OperationId::PaymentReverse`
    fn reverse_payment(
        &self,
        id: PaymentId,
        rev: i64,
        r: &Reversal,
        ex: Execution,
    ) -> Result<Outcome<CashView>>;
    /// `OperationId::RefundReverse`
    fn reverse_refund(
        &self,
        id: RefundId,
        rev: i64,
        r: &Reversal,
        ex: Execution,
    ) -> Result<Outcome<CashView>>;
    /// `OperationId::FxRateAdd`
    fn add_rate(
        &self,
        r: &NewExchangeRate,
        key: Key<'_>,
        ex: Execution,
    ) -> Result<Outcome<ExchangeRateView>>;
    /// `OperationId::FxRateSupersede`
    fn supersede_rate(
        &self,
        id: ExchangeRateId,
        rev: i64,
        r: &NewExchangeRate,
        ex: Execution,
    ) -> Result<Outcome<ExchangeRateView>>;
    /// `OperationId::BatchPaymentCommit`
    fn commit_payment_batch(
        &self,
        r: &PaymentBatchRequest,
        key: &IdempotencyKey,
        ex: Execution,
    ) -> Result<Outcome<BatchReport>>;
}

/// Owner only: never implemented for an external caller.
pub trait FinanceSettingsAdmin {
    /// `OperationId::NumberingDefine`
    fn define_numbering(&self, r: &NumberingInput) -> Result<NumberingView>;
    /// `OperationId::NumberingUpdate`
    fn update_numbering(
        &self,
        id: NumberingId,
        rev: i64,
        r: &NumberingInput,
    ) -> Result<NumberingView>;
    /// `OperationId::NumberingArchive`
    fn archive_numbering(&self, id: NumberingId, rev: i64) -> Result<NumberingView>;
    /// `OperationId::NumberingSetNext`
    fn set_next_number(
        &self,
        id: NumberingId,
        rev: i64,
        period: &str,
        next_value: u64,
    ) -> Result<NumberingView>;
    /// `OperationId::SettingsGetBaseCurrency`
    fn base_currency(&self) -> Result<BaseCurrencyView>;
    /// `OperationId::SettingsSetBaseCurrency`
    fn set_base_currency(&self, currency: &str, rev: i64) -> Result<BaseCurrencyView>;
    /// `OperationId::FinanceSaveExport`
    fn save_export(&self, r: &ExportRequest, destination: &Path) -> Result<ExportSaved>;
}
