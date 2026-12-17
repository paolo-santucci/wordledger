//! The finance side of the typed contract: requests, the values that can be
//! unavailable, confirmation previews and the two finance traits.

use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};
use wl_backend_api::{
    AllocationInput, Amount, Availability, BatchItemPlan, CalculateInvoice, CreditNotePatch,
    CreditScope, ExclusionReason, FieldId, Fields, FinanceBackend, FinanceSettingsAdmin,
    FinancialPreview, InvoiceBatchRequest, InvoiceDraftPatch, IssueCreditNote, IssueInvoice,
    NewAdjustment, NewCashMovement, NewCreditNoteDraft, NewExchangeRate, NewInvoiceDraft,
    NumberingInput, OperationId, PaymentBatchPreview, PaymentBatchRequest, ProvisionalNumber,
    RecordId, RecordKind, RecordRef, Reversal, SettlementProposal, UnavailableReason,
    ValuationQuery, VoidDocument, VoidPreview,
};

fn id() -> String {
    "0".repeat(32)
}

/// A request with every field, which reads back as written and refuses one more.
fn strict<T: DeserializeOwned + Serialize>(full: Value) -> T {
    let request: T =
        serde_json::from_value(full.clone()).unwrap_or_else(|error| panic!("{full}: {error}"));
    let mut unknown = full.clone();
    let object = unknown.as_object_mut().expect("an object request");
    object.insert("surprise".into(), json!(1));
    assert!(serde_json::from_value::<T>(unknown).is_err(), "{full}");
    request
}

/// The fields of a full request are exactly the writable list of its operation.
fn writes(request: &(impl Fields + ?Sized), operation: OperationId) {
    let mut found: Vec<&str> = request.fields().iter().map(|f| f.code()).collect();
    let mut listed: Vec<&str> = operation
        .spec()
        .cli_fields
        .iter()
        .map(|f| f.code())
        .collect();
    found.sort_unstable();
    listed.sort_unstable();
    assert_eq!(found, listed, "{}", operation.code());
}

fn options() -> Value {
    json!({"template": id(), "language": "it", "format": "ordinary_confirmed"})
}

fn component() -> Value {
    json!({"kind": "discount", "label": "Synthetic", "value": {"percent": "10"}, "taxable": false})
}

fn rate() -> Value {
    json!({"rate": "0.92", "rate_on": "2027-01-10", "catalogue_rate": null})
}

fn allocation() -> Value {
    json!({"document": {"invoice": id()}, "document_amount": "10.00",
        "cash_amount": "11.00", "effective_on": "2027-01-10"})
}

fn movement() -> Value {
    json!({"client": id(), "currency": "EUR", "date": "2027-01-10",
        "amounts": {"gross": "10.00"}, "rate": rate(),
        "fee": {"currency": "EUR", "amount": "1.00", "rate": null, "fee_on": "2027-01-10"},
        "method": "Synthetic", "reference": "Synthetic", "notes": "Synthetic",
        "allocations": [allocation()]})
}

#[test]
fn issue_invoice_refuses_an_unknown_field() {
    let request: IssueInvoice = strict(
        json!({"issue_on": "2027-01-10", "due_on": "2027-02-09", "rate": rate(),
            "document": options()}),
    );
    writes(&request, OperationId::InvoiceIssue);
}

#[test]
fn draft_requests_are_strict_and_write_their_listed_fields() {
    let new: NewInvoiceDraft = strict(json!({"client": id(), "currency": "EUR", "jobs": [id()],
        "components": [component()], "notes": "Synthetic", "due_on": "2027-02-09"}));
    writes(&new, OperationId::InvoiceCreateDraft);
    let patch: InvoiceDraftPatch = strict(json!({"add_jobs": [id()], "remove_jobs": [],
        "components": [], "notes": null, "due_on": "2027-02-09"}));
    writes(&patch, OperationId::InvoiceUpdateDraft);
    assert!(InvoiceDraftPatch::default().fields().is_empty());
    assert_eq!(
        serde_json::to_value(InvoiceDraftPatch::default()).unwrap(),
        json!({"add_jobs": [], "remove_jobs": []})
    );

    let credit: NewCreditNoteDraft = strict(json!({"invoice": id(),
        "scope": {"lines": [{"invoice_line": id(), "amount": "1.00"}]}, "notes": "Synthetic"}));
    writes(&credit, OperationId::CreditNoteCreateDraft);
    let patch: CreditNotePatch = strict(json!({
        "scope": {"lines": [{"invoice_line": id(), "amount": "1.00"}]}, "notes": null}));
    writes(&patch, OperationId::CreditNoteUpdateDraft);
    let remainder: CreditNotePatch = strict(json!({"scope": "remainder"}));
    assert_eq!(remainder.scope, Some(CreditScope::Remainder));
}

#[test]
fn definitive_requests_are_strict_and_write_their_listed_fields() {
    let void: VoidDocument = strict(json!({"voided_on": "2027-01-10", "reason": "Synthetic"}));
    writes(&void, OperationId::InvoiceVoid);
    writes(&void, OperationId::CreditNoteVoid);
    let issue: IssueCreditNote = strict(json!({"issue_on": "2027-01-10", "document": options()}));
    writes(&issue, OperationId::CreditNoteIssue);

    let cash: NewCashMovement = strict(movement());
    writes(&cash, OperationId::PaymentRecord);
    writes(&cash, OperationId::RefundRecord);
    let allocations: Vec<AllocationInput> =
        vec![serde_json::from_value(allocation()).expect("an allocation")];
    writes(allocations.as_slice(), OperationId::PaymentAllocate);
    writes(allocations.as_slice(), OperationId::RefundAllocate);

    let adjustment: NewAdjustment = strict(json!({"invoice": id(), "kind": "write_off",
        "amount": "1.00", "effective_on": "2027-01-10", "reason": "Synthetic"}));
    writes(&adjustment, OperationId::AdjustmentRecord);
    let reversal: Reversal = strict(json!({"effective_on": "2027-01-10", "reason": "Synthetic"}));
    writes(&reversal, OperationId::PaymentReverse);
    writes(&reversal, OperationId::SettlementReverse);
    let rate: NewExchangeRate = strict(json!({"currency": "USD", "rate": "0.92",
        "rate_on": "2027-01-10", "note": "Synthetic"}));
    writes(&rate, OperationId::FxRateAdd);
    writes(&rate, OperationId::FxRateSupersede);

    let invoices: InvoiceBatchRequest = strict(json!({
        "selection": {"clients": [id()], "projects": [], "jobs": []},
        "components": [component()]}));
    writes(&invoices, OperationId::BatchInvoiceCommit);
    let payments: PaymentBatchRequest = strict(json!({"items": [
        {"new": {"movement": {"client": id(), "currency": "EUR", "date": "2027-01-10",
            "amounts": null, "rate": null, "fee": null, "method": null, "reference": null,
            "allocations": []}}},
        {"existing": {"payment": id(), "allocations": [allocation()]}}]}));
    writes(&payments, OperationId::BatchPaymentCommit);
}

/// Requests that are not writes are just as strict, inside and out.
#[test]
fn computations_and_nested_payloads_refuse_unknown_fields() {
    let _: CalculateInvoice = serde_json::from_value(json!({"draft": id()})).expect("a draft");
    let proposed = json!({"proposed": {"client": id(), "currency": "EUR", "jobs": [id()],
        "components": [], "surprise": 1}});
    assert!(serde_json::from_value::<CalculateInvoice>(proposed).is_err());
    let proposal = json!({"reverse": {"settlement": id(), "effective_on": "2027-01-10",
        "surprise": 1}});
    assert!(serde_json::from_value::<SettlementProposal>(proposal).is_err());
    let _: ValuationQuery = strict(json!({"as_of": "2027-01-10", "client": null,
        "overrides": [{"currency": "USD", "rate": "0.98"}]}));
    let _: NumberingInput = strict(json!({"kind": "credit_note", "client": null,
        "prefix": "NC-{YYYY}-", "suffix": "", "min_digits": 4, "reset": "yearly"}));
    let mut nested = movement();
    nested["fee"]["surprise"] = json!(1);
    assert!(serde_json::from_value::<NewCashMovement>(nested).is_err());
}

#[test]
fn an_unavailable_value_is_a_state_with_a_reason_and_never_zero() {
    let unavailable: Availability<Amount> =
        Availability::Unavailable(UnavailableReason::NetOnlyMovement);
    let json = serde_json::to_value(&unavailable).unwrap();
    assert_eq!(
        json,
        json!({"state": "unavailable", "value": "net_only_movement"})
    );
    let available = Availability::Available(Amount {
        currency: "EUR".into(),
        amount: "0.00".into(),
    });
    assert_eq!(
        serde_json::to_value(&available).unwrap(),
        json!({"state": "available", "value": {"currency": "EUR", "amount": "0.00"}})
    );
}

#[test]
fn excluded_items_carry_stable_reason_codes() {
    use ExclusionReason as X;
    for (reason, code) in [
        (X::NotCompleted, "JOB_NOT_COMPLETED"),
        (X::Cancelled, "RECORD_CANCELLED"),
        (X::AlreadyBilled, "JOB_ALREADY_BILLED"),
        (X::LegacyBilled, "JOB_LEGACY_BILLED"),
        (X::UnknownCurrency, "UNKNOWN_CURRENCY"),
        (X::NoAmount, "JOB_HAS_NO_AMOUNT"),
        (X::ClientMismatch, "CLIENT_MISMATCH"),
        (X::CurrencyMismatch, "CURRENCY_MISMATCH"),
        (X::AmountRequired, "AMOUNT_REQUIRED"),
    ] {
        assert_eq!(reason.code(), code);
    }
    let preview = PaymentBatchPreview {
        items: vec![(1, BatchItemPlan::Excluded(X::AmountRequired))],
    };
    assert_eq!(
        serde_json::to_value(preview).unwrap(),
        json!({"items": [[1, {"excluded": "amount_required"}]]})
    );
}

#[test]
fn a_financial_preview_and_a_provisional_number_serialize() {
    let preview = FinancialPreview::InvoiceVoid(VoidPreview {
        released_jobs: Vec::new(),
        turnover_removed: Amount {
            currency: "EUR".into(),
            amount: "1.00".into(),
        },
        base_removed: Amount {
            currency: "EUR".into(),
            amount: "1.00".into(),
        },
    });
    let json = serde_json::to_value(preview).unwrap();
    assert_eq!(json["invoice_void"]["base_removed"]["amount"], "1.00");
    let number = ProvisionalNumber {
        document: RecordRef {
            kind: RecordKind::Job,
            id: RecordId::from_bytes([0; 16]),
            code: None,
            number: None,
        },
        number: "2027-0001".into(),
    };
    let json = serde_json::to_value(number).unwrap();
    assert_eq!(json["number"], "2027-0001");
    assert_eq!(json["document"]["id"], id());
}

#[test]
fn the_finance_fields_are_named_after_their_requests() {
    assert_eq!(FieldId::RateValue.code(), "rate.rate");
    assert_eq!(FieldId::DocumentVoidReason.code(), "document.void_reason");
}

/// Each trait method names its operation; together they name every finance row
/// of the registry. A legacy record is read under the operation of its kind.
#[test]
fn every_finance_operation_has_a_method() {
    let position = |wanted| {
        let found = OperationId::ALL.iter().position(|op| *op == wanted);
        found.expect("registered")
    };
    let first = position(OperationId::FinanceToday);
    // The finance rows are the registry block that starts at `finance.today`
    // and ends where the next operation family (proposals) begins.
    let mut expected: Vec<String> = OperationId::ALL[first..]
        .iter()
        .take_while(|op| !op.code().starts_with("proposal."))
        .map(|op| format!("{op:?}"))
        .collect();
    let mut named: Vec<String> = include_str!("../src/finance.rs")
        .lines()
        .filter_map(|line| line.trim().strip_prefix("/// `OperationId::"))
        .filter_map(|rest| rest.split_once('`').map(|(name, _)| name.to_owned()))
        .collect();
    expected.sort();
    named.sort();
    named.dedup();
    assert_eq!(named, expected);
}

#[test]
fn the_finance_traits_are_object_safe() {
    fn object(_: Option<&dyn FinanceBackend>, _: Option<&dyn FinanceSettingsAdmin>) {}
    object(None, None);
}
