//! The proposal ports and the execution dispatch table (FR-08, FR-11, FR-13).

use std::sync::Mutex;

use wl_backend_api::*;
use wl_domain::proposal::ExpectedRevision;
use wl_domain::{AccessMode, ExternalInterface, RecordId, UtcTimestamp};

use super::execute::{self, Module};
use super::ports::*;
use crate::{AuditAction, AuditActor, AuditEntry, BusinessTx};

fn id() -> RecordId {
    RecordId::from_bytes([7; 16])
}

fn day() -> CivilDate {
    CivilDate::new(2026, 12, 16).unwrap()
}

fn now() -> UtcTimestamp {
    UtcTimestamp::parse_rfc3339("2026-12-16T10:00:00.000Z").unwrap()
}

fn movement() -> NewCashMovement {
    NewCashMovement {
        client: ClientId(id()),
        currency: "EUR".into(),
        date: day(),
        amounts: CashAmounts::Gross("10.00".into()),
        rate: None,
        fee: None,
        method: None,
        reference: None,
        notes: None,
        allocations: Vec::new(),
    }
}

fn revised<I, B>(id: I, request: B) -> Revised<I, B> {
    Revised {
        id,
        expected_revision: 3,
        request,
    }
}

fn target<I>(id: I) -> RecordTarget<I> {
    RecordTarget {
        id,
        expected_revision: 3,
    }
}

/// One value of each of the 14 variants, with the module that must handle it.
fn table() -> Vec<(ProposedAction, Module)> {
    use Module::{Finance, Other};
    use ProposedAction as A;
    vec![
        (
            A::InvoiceIssue(revised(
                InvoiceId(id()),
                IssueInvoice {
                    issue_on: day(),
                    due_on: None,
                    rate: None,
                    document: IssueDocumentOptions::default(),
                },
            )),
            Finance,
        ),
        (
            A::CreditNoteIssue(revised(
                CreditNoteId(id()),
                IssueCreditNote {
                    issue_on: day(),
                    document: IssueDocumentOptions::default(),
                },
            )),
            Finance,
        ),
        (A::PaymentRecord(movement()), Finance),
        (A::RefundRecord(movement()), Finance),
        (
            A::PaymentAllocate(revised(PaymentId(id()), Vec::new())),
            Finance,
        ),
        (
            A::RefundAllocate(revised(RefundId(id()), Vec::new())),
            Finance,
        ),
        (
            A::AdjustmentRecord(NewAdjustment {
                invoice: InvoiceId(id()),
                kind: AdjustmentKind::WriteOff,
                amount: "1.00".into(),
                effective_on: day(),
                reason: "rounding".into(),
            }),
            Finance,
        ),
        (
            A::PriceUpdate(revised(
                PriceId(id()),
                PricePatch {
                    unit_price: Some("5.00".into()),
                },
            )),
            Other,
        ),
        (
            A::PriceCopyToClient(CopyPrices {
                client: ClientId(id()),
                sources: vec![PriceId(id())],
            }),
            Other,
        ),
        (
            A::BatchInvoiceCommit(InvoiceBatchRequest {
                selection: BatchSelection::default(),
                components: Vec::new(),
            }),
            Finance,
        ),
        (
            A::BatchPaymentCommit(PaymentBatchRequest { items: Vec::new() }),
            Finance,
        ),
        (A::ClientArchive(target(ClientId(id()))), Other),
        (A::ProjectCancel(target(ProjectId(id()))), Other),
        (A::JobCancel(target(JobId(id()))), Other),
    ]
}

fn plan() -> Plan {
    Plan {
        operation: OperationId::ClientArchive,
        affected: Vec::new(),
        consequences: Vec::new(),
        financial: None,
        provisional: Vec::new(),
        token: PlanToken("0".repeat(64)),
    }
}

fn new_proposal() -> NewProposal {
    NewProposal {
        id: ProposalId(id()),
        idempotency_key: IdempotencyKey("key-1".into()),
        kind: OperationId::ClientArchive,
        payload: "{}".into(),
        payload_sha256: "a".repeat(64),
        plan: "{}".into(),
        plan_sha256: "b".repeat(64),
        source: ExternalInterface::Cli,
        source_policy_revision: 4,
        origin_instance: "instance-a".into(),
        note: None,
        created_at: now(),
        expires_at: now(),
        targets: Vec::new(),
    }
}

fn audit() -> AuditEntry {
    AuditEntry::succeeded(
        now(),
        AuditActor::Cli,
        AuditAction::Business(OperationId::ProposalCreate),
    )
}

/// An in-memory implementation of every port; each call is logged by name.
#[derive(Default)]
struct Fake {
    calls: Mutex<Vec<&'static str>>,
}

impl Fake {
    fn note(&self, call: &'static str) {
        self.calls.lock().unwrap().push(call);
    }

    fn record(&self) -> ProposalRecord {
        ProposalRecord {
            prepared: new_proposal(),
            state: wl_domain::proposal::ProposalState::Prepared,
            reason: None,
            last_failure: None,
            reviewed_at: None,
            executed_at: None,
            result: None,
            audit_event: None,
            revision: 0,
        }
    }
}

impl ProposalStore for Fake {
    fn insert(&self, _: &NewProposal, _: AuditEntry) -> Result<ProposalRecord> {
        self.note("insert");
        Ok(self.record())
    }
    fn get(&self, _: ProposalId) -> Result<ProposalRecord> {
        self.note("get");
        Ok(self.record())
    }
    fn find_by_key(&self, _: &IdempotencyKey) -> Result<Option<ProposalRecord>> {
        self.note("find_by_key");
        Ok(None)
    }
    fn list(&self, _: &ProposalQuery) -> Result<Page<ProposalRecord>> {
        self.note("list");
        Ok(Page {
            rows: vec![self.record()],
            next: None,
            total: None,
        })
    }
    fn transition(
        &self,
        _: ProposalId,
        _: i64,
        _: &StateChange,
        _: Option<AuditEntry>,
    ) -> Result<ProposalRecord> {
        self.note("transition");
        Ok(self.record())
    }
    fn record_failure(&self, _: ProposalId, _: i64, _: &ErrorCode) -> Result<ProposalRecord> {
        self.note("record_failure");
        Ok(self.record())
    }
    fn mark_executed_in_tx(
        &self,
        _: ProposalId,
        _: i64,
        _: UtcTimestamp,
        _: &mut dyn FnMut(&mut dyn BusinessTx) -> Result<ProposalResult>,
    ) -> Result<ProposalRecord> {
        self.note("mark_executed_in_tx");
        Ok(self.record())
    }
}

impl PolicySource for Fake {
    fn policy(&self, interface: ExternalInterface) -> Result<PolicyRecord> {
        self.note("policy");
        Ok(PolicyRecord {
            interface,
            mode: AccessMode::ReadWrite,
            revision: 4,
        })
    }
}

impl RevisionLookup for Fake {
    fn dataset_instance(&self) -> Result<String> {
        self.note("dataset_instance");
        Ok("instance-a".into())
    }
    fn revisions(&self, records: &[RecordRevision]) -> Result<Vec<ExpectedRevision>> {
        self.note("revisions");
        Ok(records
            .iter()
            .map(|r| ExpectedRevision {
                record: r.id,
                revision: r.revision,
            })
            .collect())
    }
}

impl DryRunner for Fake {
    fn dry_run(&self, _: &ProposedAction) -> Result<DryRun> {
        self.note("dry_run");
        Ok(DryRun {
            plan: plan(),
            plan_sha256: "b".repeat(64),
        })
    }
}

impl Executor for Fake {
    fn execute(&self, _: &ExecutionOrder, _: &mut dyn BusinessTx) -> Result<ProposalResult> {
        self.note("execute");
        Err(BackendError::Unsupported)
    }
}

#[test]
fn fr_prop_01_ports_object_safe() {
    let fake = Fake::default();
    let store: &dyn ProposalStore = &fake;
    let policy: &dyn PolicySource = &fake;
    let revisions: &dyn RevisionLookup = &fake;
    let dry: &dyn DryRunner = &fake;
    let executor: &dyn Executor = &fake;
    let proposal = ProposalId(id());
    let order = ExecutionOrder {
        action: table().remove(11).0,
        plan: PlanToken("0".repeat(64)),
        idempotency_key: IdempotencyKey("proposal-1".into()),
    };
    let change = StateChange {
        to: wl_domain::proposal::ProposalState::Approved,
        reason: None,
        at: now(),
    };

    store.insert(&new_proposal(), audit()).unwrap();
    store.get(proposal).unwrap();
    store.find_by_key(&order.idempotency_key).unwrap();
    store.list(&ProposalQuery::default()).unwrap();
    store.transition(proposal, 0, &change, None).unwrap();
    store
        .record_failure(proposal, 1, &ErrorCode("NOT_FOUND".into()))
        .unwrap();
    store
        .mark_executed_in_tx(proposal, 1, now(), &mut |_| Err(BackendError::Unsupported))
        .unwrap();
    policy.policy(ExternalInterface::Mcp).unwrap();
    revisions.dataset_instance().unwrap();
    revisions.revisions(&[]).unwrap();
    dry.dry_run(&order.action).unwrap();
    assert!(matches!(
        executor.execute(&order, &mut NoTx),
        Err(BackendError::Unsupported)
    ));

    let expected = [
        "insert",
        "get",
        "find_by_key",
        "list",
        "transition",
        "record_failure",
        "mark_executed_in_tx",
        "policy",
        "dataset_instance",
        "revisions",
        "dry_run",
        "execute",
    ];
    assert_eq!(*fake.calls.lock().unwrap(), expected);
}

/// A transaction the fake executor never touches.
struct NoTx;

impl BusinessTx for NoTx {
    fn epoch(&mut self) -> Result<u32> {
        Err(BackendError::Unsupported)
    }
    fn demo(&mut self) -> Result<crate::StoredDemo> {
        Err(BackendError::Unsupported)
    }
    fn store_demo(&mut self, _: crate::StoredDemo) -> Result<()> {
        Err(BackendError::Unsupported)
    }
    fn append_audit(&mut self, _: AuditEntry) -> Result<crate::AuditSeq> {
        Err(BackendError::Unsupported)
    }
}

#[test]
fn fr_prop_02_dispatch_table() {
    let rows = table();
    assert_eq!(rows.len(), ProposedAction::TARGETS.len());
    let targets: Vec<OperationId> = rows.iter().map(|(action, _)| action.target()).collect();
    assert_eq!(targets, ProposedAction::TARGETS);

    for (action, module) in &rows {
        let routed = execute::dispatch(action);
        assert_eq!(routed.module, *module, "{:?}", action.target());
        assert!(matches!(routed.result, Err(BackendError::Unsupported)));
    }
}
