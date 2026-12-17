//! Action proposals: the closed target table, strict payloads and wire names
//! (SP-spec M6 5.1.2, AD-25).

use serde_json::{Value, json};
use wl_backend_api::*;
use wl_domain::proposal::{REASON_NAMES, STATE_NAMES};

fn id() -> RecordId {
    RecordId::from_bytes([7; 16])
}

fn day() -> CivilDate {
    CivilDate::new(2026, 12, 16).unwrap()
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

/// One value of each of the 14 variants.
fn every_action() -> Vec<ProposedAction> {
    use ProposedAction as A;
    vec![
        A::InvoiceIssue(revised(
            InvoiceId(id()),
            IssueInvoice {
                issue_on: day(),
                due_on: None,
                rate: None,
                document: IssueDocumentOptions::default(),
            },
        )),
        A::CreditNoteIssue(revised(
            CreditNoteId(id()),
            IssueCreditNote {
                issue_on: day(),
                document: IssueDocumentOptions::default(),
            },
        )),
        A::PaymentRecord(movement()),
        A::RefundRecord(movement()),
        A::PaymentAllocate(revised(PaymentId(id()), Vec::new())),
        A::RefundAllocate(revised(RefundId(id()), Vec::new())),
        A::AdjustmentRecord(NewAdjustment {
            invoice: InvoiceId(id()),
            kind: AdjustmentKind::WriteOff,
            amount: "1.00".into(),
            effective_on: day(),
            reason: "rounding".into(),
        }),
        A::PriceUpdate(revised(
            PriceId(id()),
            PricePatch {
                unit_price: Some("5.00".into()),
            },
        )),
        A::PriceCopyToClient(CopyPrices {
            client: ClientId(id()),
            sources: vec![PriceId(id())],
        }),
        A::BatchInvoiceCommit(InvoiceBatchRequest {
            selection: BatchSelection::default(),
            components: Vec::new(),
        }),
        A::BatchPaymentCommit(PaymentBatchRequest { items: Vec::new() }),
        A::ClientArchive(target(ClientId(id()))),
        A::ProjectCancel(target(ProjectId(id()))),
        A::JobCancel(target(JobId(id()))),
    ]
}

fn create(action: ProposedAction, note: Option<String>) -> CreateProposal {
    CreateProposal {
        action,
        note,
        idempotency_key: IdempotencyKey("key-1".into()),
    }
}

fn client_archive_json() -> Value {
    serde_json::to_value(create(
        ProposedAction::ClientArchive(target(ClientId(id()))),
        None,
    ))
    .unwrap()
}

#[test]
fn fr_prop_01_target_exposure() {
    let actions = every_action();
    assert_eq!(actions.len(), 14);
    let targets: Vec<OperationId> = actions.iter().map(ProposedAction::target).collect();
    assert_eq!(targets, ProposedAction::TARGETS);
    for op in targets {
        let spec = op.spec();
        assert_eq!(spec.cli, Exposure::Confirm, "{}", op.code());
        assert_eq!(spec.mcp, Exposure::Hidden, "{}", op.code());
    }
    assert_eq!(
        ProposedAction::exposure_violation(&ProposedAction::TARGETS),
        None
    );
}

#[test]
fn fr_prop_01_table_with_mcp_offered_target_names_it() {
    let mut table = ProposedAction::TARGETS.to_vec();
    table[3] = OperationId::ClientList;
    assert_eq!(
        ProposedAction::exposure_violation(&table),
        Some(OperationId::ClientList)
    );
}

#[test]
fn fr_prop_01_kind_is_the_operation_code() {
    for action in every_action() {
        let wire = serde_json::to_value(&action).unwrap();
        assert_eq!(wire["kind"], action.target().code());
    }
}

#[test]
fn fr_prop_01_payload_round_trips() {
    for action in every_action() {
        let request = create(action, Some("because".into()));
        let wire = serde_json::to_string(&request).unwrap();
        assert_eq!(
            serde_json::from_str::<CreateProposal>(&wire).unwrap(),
            request
        );
    }
}

#[test]
fn fr_prop_01_payload_strict() {
    let mut top = client_archive_json();
    top["surprise"] = json!(1);
    assert!(serde_json::from_value::<CreateProposal>(top).is_err());

    let mut inner = client_archive_json();
    inner["action"]["payload"]["surprise"] = json!(1);
    assert!(serde_json::from_value::<CreateProposal>(inner).is_err());

    // Neither an unknown code nor an operation outside the 14 is expressible.
    for code in ["vat.report", "client.list", "proposal.execute"] {
        let mut foreign = client_archive_json();
        foreign["action"]["kind"] = json!(code);
        assert!(
            serde_json::from_value::<CreateProposal>(foreign).is_err(),
            "{code}"
        );
    }
    assert!(serde_json::from_value::<CreateProposal>(client_archive_json()).is_ok());
}

#[test]
fn fr_prop_01_note_is_bounded_in_characters() {
    let action = || ProposedAction::ClientArchive(target(ClientId(id())));
    // 2000 two-byte characters are 4000 bytes and still allowed.
    assert_eq!(
        create(action(), Some("\u{e8}".repeat(2000))).validate(),
        Ok(())
    );
    assert_eq!(
        create(action(), Some("a".repeat(2001))).validate(),
        Err(BackendError::Validation(FieldError {
            field: FieldId::ProposalNote,
            reason: FieldReason::TooLong,
        }))
    );
    assert_eq!(create(action(), None).validate(), Ok(()));
}

#[test]
fn fr_prop_01_idempotency_key_is_validated() {
    let mut request = create(ProposedAction::ClientArchive(target(ClientId(id()))), None);
    request.idempotency_key = IdempotencyKey(String::new());
    assert_eq!(
        request.validate(),
        Err(BackendError::InvalidRequest(RequestProblem::IdempotencyKey))
    );
}

#[test]
fn fr_prop_02_state_and_reason_wire_names() {
    use ProposalState as S;
    use StaleReason as R;
    let states = [
        S::Prepared,
        S::Approved,
        S::Rejected,
        S::Executed,
        S::Stale,
        S::Expired,
    ];
    let reasons = [
        R::RevisionChanged,
        R::PlanChanged,
        R::SourceRevoked,
        R::PolicyChanged,
        R::DatasetReplaced,
    ];
    let wire = |v: &dyn erased::Wire| v.to_json();
    let state_names: Vec<Value> = states.iter().map(|s| wire(s)).collect();
    let reason_names: Vec<Value> = reasons.iter().map(|r| wire(r)).collect();
    assert_eq!(state_names, STATE_NAMES.map(Value::from).to_vec());
    assert_eq!(reason_names, REASON_NAMES.map(Value::from).to_vec());
}

mod erased {
    use serde::Serialize;
    use serde_json::Value;

    pub trait Wire {
        fn to_json(&self) -> Value;
    }

    impl<T: Serialize> Wire for T {
        fn to_json(&self) -> Value {
            serde_json::to_value(self).unwrap()
        }
    }
}

#[test]
fn fr_prop_03_proposal_outcome_and_query_shapes() {
    let query: ProposalQuery = serde_json::from_value(json!({
        "state": "stale",
        "source": "mcp",
        "page": { "limit": 25 }
    }))
    .unwrap();
    assert_eq!(query.state, Some(ProposalState::Stale));
    assert_eq!(query.source, Some(ExternalInterface::Mcp));
    assert!(serde_json::from_value::<ProposalQuery>(json!({ "nope": 1 })).is_err());
    assert_eq!(
        serde_json::to_value(ProposalOutcome::Stale(StaleReason::PlanChanged)).unwrap(),
        json!({ "stale": "plan_changed" })
    );
    assert_eq!(
        serde_json::to_value(ProposalOutcome::Expired).unwrap(),
        json!("expired")
    );
    assert_eq!(
        serde_json::to_value(ProposalOutcome::Failed(ErrorCode::of(
            BackendError::Conflict
        )))
        .unwrap(),
        json!({ "failed": "REVISION_CONFLICT" })
    );
}

#[test]
fn fr_prop_04_traits_are_object_safe_and_separate() {
    fn _backend(_: &dyn ProposalBackend) {}
    fn _admin(_: &dyn ProposalAdmin) {}
}
