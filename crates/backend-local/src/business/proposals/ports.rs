//! The adapters that give the proposal use cases the facts they compare a
//! proposal with: the access policy, the dataset instance, the current record
//! revisions and the target operations' own dry runs.

use std::path::PathBuf;

use wl_application::proposals::{DryRun, DryRunner, PolicySource, RevisionLookup};
use wl_application::{
    BusinessStore, CrmTx, Fingerprinter, PricingTx, ProfileCatalog, WorkTx,
    finance::{CashTx, CreditTx, InvoiceTx, LedgerTx, RateTx},
};
use wl_backend_api::{
    BackendError, CancelToken, ClientId, ContactId, CreditNoteId, CrmBackend, ExchangeRateId,
    Execution, ExternalInterface, FinanceBackend, IdempotencyKey, InvoiceId, JobId, Outcome,
    PaymentId, Plan, PolicyRecord, PriceId, PricingBackend, ProjectId, ProposedAction, RecordKind,
    RecordRevision, RefundId, Result, WorkBackend,
};
use wl_domain::proposal::ExpectedRevision;
use wl_persistence::{Sha256Fingerprinter, SqliteBusinessStore, SqliteProfileCatalog};

use crate::LocalBackend;

/// The policy store of the profile, read on every call and never cached.
pub(super) struct ProfilePolicy {
    pub(super) path: PathBuf,
}

impl PolicySource for ProfilePolicy {
    fn policy(&self, interface: ExternalInterface) -> Result<PolicyRecord> {
        wl_authorization::read_policy(&self.path, interface)
    }
}

/// The dataset a proposal belongs to and the records it names, as they are now.
pub(super) struct ProfileRevisions {
    pub(super) store: SqliteBusinessStore,
    pub(super) catalog: SqliteProfileCatalog,
}

impl RevisionLookup for ProfileRevisions {
    /// The instance of the active dataset: a restored or imported dataset is
    /// another instance, so the proposals it carries are inert.
    fn dataset_instance(&self) -> Result<String> {
        let active = self.catalog.active()?;
        Ok(active
            .ok_or(BackendError::DatasetNotInitialized)?
            .instance
            .to_string())
    }

    fn revisions(&self, records: &[RecordRevision]) -> Result<Vec<ExpectedRevision>> {
        self.store.read(|tx| {
            let mut found = Vec::with_capacity(records.len());
            for record in records {
                if let Some(revision) = revision_of(tx, record.kind, record.id)? {
                    found.push(ExpectedRevision {
                        record: record.id,
                        revision,
                    });
                }
            }
            Ok(found)
        })
    }
}

/// The stored revision of one record. A kind that no proposal target can name
/// has none, so a proposal that listed one would never match.
fn revision_of<Tx>(tx: &mut Tx, kind: RecordKind, id: wl_domain::RecordId) -> Result<Option<i64>>
where
    Tx: CrmTx + PricingTx + WorkTx + InvoiceTx + CreditTx + CashTx + LedgerTx + RateTx,
{
    Ok(match kind {
        RecordKind::Client => tx.client(ClientId(id))?.map(|row| row.revision),
        RecordKind::Contact => tx.contact(ContactId(id))?.map(|row| row.revision),
        RecordKind::Price => tx.price(PriceId(id))?.map(|row| row.revision),
        RecordKind::Project => tx.project(ProjectId(id))?.map(|row| row.revision),
        RecordKind::Job => tx.job(JobId(id))?.map(|row| row.revision),
        RecordKind::Invoice => tx.invoice(InvoiceId(id))?.map(|row| row.revision),
        RecordKind::CreditNote => tx.credit_note(CreditNoteId(id))?.map(|row| row.revision),
        RecordKind::Payment => tx.payment(PaymentId(id))?.map(|row| row.revision),
        RecordKind::Refund => tx.refund(RefundId(id))?.map(|row| row.revision),
        RecordKind::ExchangeRate => tx.rate(ExchangeRateId(id))?.map(|row| row.revision),
        _ => None,
    })
}

/// Runs the target operation's own dry run with the owner's authority: the
/// caller of a proposal may not run the target, but the plan it would have is
/// what the proposal is about. A dry run writes nothing.
pub(super) struct OwnerDryRun {
    pub(super) owner: LocalBackend,
}

impl DryRunner for OwnerDryRun {
    fn dry_run(&self, action: &ProposedAction) -> Result<DryRun> {
        let plan = self.plan(action)?;
        let plan_sha256 = Sha256Fingerprinter.of(&plan)?;
        Ok(DryRun { plan, plan_sha256 })
    }
}

/// The plan of a dry run; an operation that applied one anyway is a defect.
fn planned<T>(outcome: Result<Outcome<T>>) -> Result<Plan> {
    match outcome? {
        Outcome::Planned(plan) => Ok(plan),
        Outcome::Applied(_) => Err(BackendError::Storage),
    }
}

impl OwnerDryRun {
    fn plan(&self, action: &ProposedAction) -> Result<Plan> {
        use ProposedAction as A;
        let owner = &self.owner;
        let dry = || Execution::DryRun;
        let cancel = CancelToken::default();
        // Used by the batch commits, whose contract wants a key even to plan.
        let key = IdempotencyKey("proposal-plan".to_owned());
        match action {
            A::InvoiceIssue(r) => planned(owner.issue_invoice(
                r.id,
                r.expected_revision,
                &r.request,
                None,
                dry(),
                &cancel,
            )),
            A::CreditNoteIssue(r) => planned(owner.issue_credit_note(
                r.id,
                r.expected_revision,
                &r.request,
                None,
                dry(),
                &cancel,
            )),
            A::PaymentRecord(r) => planned(owner.record_payment(r, None, dry())),
            A::RefundRecord(r) => planned(owner.record_refund(r, None, dry())),
            A::PaymentAllocate(r) => {
                planned(owner.allocate_payment(r.id, r.expected_revision, &r.request, None, dry()))
            }
            A::RefundAllocate(r) => {
                planned(owner.allocate_refund(r.id, r.expected_revision, &r.request, None, dry()))
            }
            A::AdjustmentRecord(r) => planned(owner.record_adjustment(r, None, dry())),
            A::BatchInvoiceCommit(r) => planned(owner.commit_invoice_batch(r, &key, dry())),
            A::BatchPaymentCommit(r) => planned(owner.commit_payment_batch(r, &key, dry())),
            A::PriceUpdate(r) => {
                planned(owner.update_price(r.id, r.expected_revision, &r.request, dry()))
            }
            A::PriceCopyToClient(r) => planned(owner.copy_prices_to_client(r, None, dry())),
            A::ClientArchive(r) => planned(owner.archive_client(r.id, r.expected_revision, dry())),
            A::ProjectCancel(r) => planned(owner.cancel_project(r.id, r.expected_revision, dry())),
            A::JobCancel(r) => planned(owner.cancel_job(r.id, r.expected_revision, dry())),
        }
    }
}
