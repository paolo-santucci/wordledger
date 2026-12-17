//! Action proposals (AD-25): a typed, inert request a CLI or MCP caller leaves
//! for the owner, who alone approves and executes it in the graphical interface.

use serde::{Deserialize, Serialize};
pub use wl_domain::proposal::{ProposalState, StaleReason};
use wl_domain::{ExternalInterface, RecordId, UtcTimestamp};

use crate::{
    AllocationInput, BackendError, CancelToken, ClientId, ConsequenceCode, CopyPrices,
    CreditNoteId, Exposure, FieldError, FieldId, FieldReason, IdempotencyKey, InvoiceBatchRequest,
    InvoiceId, IssueCreditNote, IssueInvoice, JobId, NewAdjustment, NewCashMovement, OperationId,
    Page, PageRequest, PaymentBatchRequest, PaymentId, Plan, PriceId, PricePatch, ProgressSink,
    ProjectId, RecordKind, RecordRef, RefundId, Result,
};

/// Longest note, in characters.
pub const MAX_NOTE_CHARS: usize = 2_000;

macro_rules! proposal_ids {
    ($($name:ident),+ $(,)?) => {
        $(
            #[derive(
                Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize,
            )]
            pub struct $name(pub RecordId);
        )+
    };
}

proposal_ids!(ProposalId, AuditEventId);

/// A stable error code (`REVISION_CONFLICT`, `NOT_FOUND`...) as stored and shown.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(transparent)]
pub struct ErrorCode(pub String);

impl ErrorCode {
    pub fn of(error: BackendError) -> Self {
        Self(error.code().to_owned())
    }
}

/// A record and the revision a proposal was prepared against.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct RecordRevision {
    pub kind: RecordKind,
    pub id: RecordId,
    pub revision: i64,
}

/// The record a one-step operation acts on, as the caller last read it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RecordTarget<Id> {
    pub id: Id,
    pub expected_revision: i64,
}

/// A request that acts on an existing record, as the caller last read it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Revised<Id, Request> {
    pub id: Id,
    pub expected_revision: i64,
    pub request: Request,
}

/// One variant per allowlisted target operation. No operation code, SQL, path
/// or policy change can be written here: the set is closed. The tag is the
/// operation code of [`ProposedAction::target`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", content = "payload", deny_unknown_fields)]
pub enum ProposedAction {
    #[serde(rename = "invoice.issue")]
    InvoiceIssue(Revised<InvoiceId, IssueInvoice>),
    #[serde(rename = "credit_note.issue")]
    CreditNoteIssue(Revised<CreditNoteId, IssueCreditNote>),
    #[serde(rename = "payment.record")]
    PaymentRecord(NewCashMovement),
    #[serde(rename = "refund.record")]
    RefundRecord(NewCashMovement),
    #[serde(rename = "payment.allocate")]
    PaymentAllocate(Revised<PaymentId, Vec<AllocationInput>>),
    #[serde(rename = "refund.allocate")]
    RefundAllocate(Revised<RefundId, Vec<AllocationInput>>),
    #[serde(rename = "adjustment.record")]
    AdjustmentRecord(NewAdjustment),
    #[serde(rename = "price.update")]
    PriceUpdate(Revised<PriceId, PricePatch>),
    #[serde(rename = "price.copy_to_client")]
    PriceCopyToClient(CopyPrices),
    #[serde(rename = "batch.invoice_commit")]
    BatchInvoiceCommit(InvoiceBatchRequest),
    #[serde(rename = "batch.payment_commit")]
    BatchPaymentCommit(PaymentBatchRequest),
    #[serde(rename = "client.archive")]
    ClientArchive(RecordTarget<ClientId>),
    #[serde(rename = "project.cancel")]
    ProjectCancel(RecordTarget<ProjectId>),
    #[serde(rename = "job.cancel")]
    JobCancel(RecordTarget<JobId>),
}

impl ProposedAction {
    /// The target of each variant, in declaration order.
    pub const TARGETS: [OperationId; 14] = [
        OperationId::InvoiceIssue,
        OperationId::CreditNoteIssue,
        OperationId::PaymentRecord,
        OperationId::RefundRecord,
        OperationId::PaymentAllocate,
        OperationId::RefundAllocate,
        OperationId::AdjustmentRecord,
        OperationId::PriceUpdate,
        OperationId::PriceCopyToClient,
        OperationId::BatchInvoiceCommit,
        OperationId::BatchPaymentCommit,
        OperationId::ClientArchive,
        OperationId::ProjectCancel,
        OperationId::JobCancel,
    ];

    /// The operation this action runs when the owner executes it.
    pub fn target(&self) -> OperationId {
        match self {
            Self::InvoiceIssue(_) => OperationId::InvoiceIssue,
            Self::CreditNoteIssue(_) => OperationId::CreditNoteIssue,
            Self::PaymentRecord(_) => OperationId::PaymentRecord,
            Self::RefundRecord(_) => OperationId::RefundRecord,
            Self::PaymentAllocate(_) => OperationId::PaymentAllocate,
            Self::RefundAllocate(_) => OperationId::RefundAllocate,
            Self::AdjustmentRecord(_) => OperationId::AdjustmentRecord,
            Self::PriceUpdate(_) => OperationId::PriceUpdate,
            Self::PriceCopyToClient(_) => OperationId::PriceCopyToClient,
            Self::BatchInvoiceCommit(_) => OperationId::BatchInvoiceCommit,
            Self::BatchPaymentCommit(_) => OperationId::BatchPaymentCommit,
            Self::ClientArchive(_) => OperationId::ClientArchive,
            Self::ProjectCancel(_) => OperationId::ProjectCancel,
            Self::JobCancel(_) => OperationId::JobCancel,
        }
    }

    /// The first target that the CLI does not confirm or that MCP is offered.
    /// A target that MCP can call would let a proposal bypass AD-24.
    pub fn exposure_violation(targets: &[OperationId]) -> Option<OperationId> {
        targets.iter().copied().find(|op| {
            let spec = op.spec();
            spec.cli != Exposure::Confirm || spec.mcp != Exposure::Hidden
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CreateProposal {
    pub action: ProposedAction,
    /// At most [`MAX_NOTE_CHARS`] characters.
    #[serde(default)]
    pub note: Option<String>,
    pub idempotency_key: IdempotencyKey,
}

impl CreateProposal {
    /// Shape checks only; the target's own dry run judges the payload.
    pub fn validate(&self) -> Result<()> {
        self.idempotency_key.validate()?;
        match &self.note {
            Some(note) if note.chars().count() > MAX_NOTE_CHARS => {
                Err(BackendError::Validation(FieldError {
                    field: FieldId::ProposalNote,
                    reason: FieldReason::TooLong,
                }))
            }
            _ => Ok(()),
        }
    }
}

/// A stored proposal. `state` is the effective state, never a stale stored one.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ProposalView {
    pub id: ProposalId,
    pub revision: i64,
    pub kind: OperationId,
    pub state: ProposalState,
    pub reason: Option<StaleReason>,
    pub source: ExternalInterface,
    pub created_at: UtcTimestamp,
    pub expires_at: UtcTimestamp,
    pub reviewed_at: Option<UtcTimestamp>,
    pub executed_at: Option<UtcTimestamp>,
    pub targets: Vec<RecordRevision>,
    /// The dry-run plan stored when the proposal was prepared.
    pub preview: Plan,
    pub last_failure: Option<ErrorCode>,
    pub result: Option<ProposalResult>,
}

/// What the owner sees before deciding: the stored plan beside a fresh one.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ProposalReview {
    pub proposal: ProposalView,
    pub current: std::result::Result<Plan, ErrorCode>,
    pub executable: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ProposalResult {
    pub operation: OperationId,
    pub records: Vec<RecordRef>,
    pub consequences: Vec<ConsequenceCode>,
    pub audit_event: AuditEventId,
}

/// Stale and expired are outcomes, not errors.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ProposalOutcome {
    Executed(ProposalResult),
    Stale(StaleReason),
    Expired,
    Failed(ErrorCode),
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProposalQuery {
    #[serde(default)]
    pub state: Option<ProposalState>,
    #[serde(default)]
    pub source: Option<ExternalInterface>,
    #[serde(default)]
    pub page: PageRequest,
}

/// Prepare and read proposals: offered to the CLI, MCP and the graphical interface.
pub trait ProposalBackend {
    /// `OperationId::ProposalSimulate`; persists nothing.
    fn simulate_proposal(&self, req: &CreateProposal) -> Result<Plan>;
    /// `OperationId::ProposalCreate`
    fn create_proposal(&self, req: &CreateProposal) -> Result<ProposalView>;
    /// `OperationId::ProposalList`
    fn list_proposals(&self, q: &ProposalQuery) -> Result<Page<ProposalView>>;
    /// `OperationId::ProposalGet`
    fn get_proposal(&self, id: ProposalId) -> Result<ProposalView>;
}

/// Review, decide and execute: the graphical interface only, never part of the
/// external contract. (Named `Admin` like the other GUI-only traits, because
/// [`ProposalReview`] is already the review data.)
pub trait ProposalAdmin {
    /// Not a registry operation: it reads and persists nothing.
    fn review_proposal(&self, id: ProposalId) -> Result<ProposalReview>;
    /// `OperationId::ProposalApprove`
    fn approve_proposal(&self, id: ProposalId, expected_revision: i64) -> Result<ProposalView>;
    /// `OperationId::ProposalReject`
    fn reject_proposal(&self, id: ProposalId, expected_revision: i64) -> Result<ProposalView>;
    /// `OperationId::ProposalExecute`
    fn execute_proposal(
        &self,
        id: ProposalId,
        expected_revision: i64,
        cancel: &CancelToken,
        progress: &dyn ProgressSink,
    ) -> Result<ProposalOutcome>;
}
