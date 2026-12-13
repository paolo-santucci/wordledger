//! Work and quote requests: the fields they report to the gate, the unknown
//! fields they refuse and the traits they are passed to.

use std::collections::HashSet;

use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};
use wl_backend_api::{
    BusinessBackend, BusinessSettingsAdmin, Coded, ConversionKind, ConversionTarget, FieldId,
    Fields, JobPatch, JobView, Membership, NewJob, NewProject, NewQuote, NewSpecialStatus,
    OpenQuoteStatus, OperationId, ProjectPatch, ProjectView, QuoteBackend, QuoteDecision,
    QuotePatch, QuoteView, SpecialStatusPatch, WorkBackend, WorkflowView,
};

const ID: &str = "0123456789abcdef0123456789abcdef";

fn pricing() -> Value {
    json!({
        "mode": "per_unit",
        "unit": ID,
        "quantity": "100",
        "conversion": {"ratio": ID, "source_quantity": "25000"},
        "rate": {"manual": "0.085"},
    })
}

fn quote_items() -> Value {
    json!([{
        "id": ID,
        "name": "Item",
        "service_group": ID,
        "service": ID,
        "pricing": pricing(),
        "notes": "note",
    }])
}

fn project_fields() -> Value {
    json!({
        "name": "Project",
        "description": "text",
        "start_at": "2026-12-12T09:00",
        "deadline_at": "2026-12-20T18:00",
        "special_statuses": [ID],
    })
}

fn job_fields() -> Value {
    json!({
        "contact": ID,
        "name": "Job",
        "client_reference": "REF",
        "po_number": "PO",
        "service_group": ID,
        "service": ID,
        "pricing": pricing(),
        "assigned_at": "2026-12-12T09:00",
        "deadline_at": "2026-12-20T18:00",
        "work_notes": "note",
        "instructions": "text",
        "special_statuses": [ID],
    })
}

fn quote_fields() -> Value {
    json!({
        "contact": ID,
        "title": "Quote",
        "requested_on": "2026-12-12",
        "answered_on": "2026-12-13",
        "notes": "note",
        "items": quote_items(),
    })
}

fn with(mut object: Value, more: Value) -> Value {
    let fields = more.as_object().expect("object").clone();
    object.as_object_mut().expect("object").extend(fields);
    object
}

/// Parses `request` and checks that it writes back unchanged and that a field
/// no request has, such as a caller identity, is refused.
fn parse<T: DeserializeOwned + Serialize>(request: &Value) -> T {
    let parsed: T = serde_json::from_value(request.clone()).expect("a valid request");
    assert_eq!(&serde_json::to_value(&parsed).expect("json"), request);
    for unknown in ["actor", "caller", "interface", "unknown"] {
        let extended = with(request.clone(), json!({ unknown: "cli" }));
        assert!(serde_json::from_value::<T>(extended).is_err(), "{unknown}");
    }
    parsed
}

fn parse_as<T: DeserializeOwned>(request: Value) -> T {
    serde_json::from_value(request).expect("a valid request")
}

fn assert_reports(fields: &[FieldId], expected: &[FieldId], operation: OperationId) {
    let reported: HashSet<_> = fields.iter().copied().collect();
    let code = operation.code();
    assert_eq!(reported.len(), fields.len(), "{code}: repeated");
    let expected: HashSet<_> = expected.iter().copied().collect();
    assert_eq!(reported, expected, "{code}");
}

fn reports_all<T>(operation: OperationId, request: Value)
where
    T: DeserializeOwned + Serialize + Fields,
{
    let fields = parse::<T>(&request).fields();
    assert_reports(&fields, operation.spec().cli_fields, operation);
}

#[test]
fn a_full_work_or_quote_request_reports_every_writable_field() {
    use OperationId as Op;
    let project = with(project_fields(), json!({"client": ID}));
    reports_all::<NewProject>(Op::ProjectCreate, project);
    reports_all::<ProjectPatch>(Op::ProjectUpdate, project_fields());
    let job = with(
        job_fields(),
        json!({"client": ID, "project": ID, "currency": "EUR"}),
    );
    reports_all::<NewJob>(Op::JobCreate, job);
    reports_all::<JobPatch>(Op::JobUpdate, job_fields());
    let quote = with(quote_fields(), json!({"client": ID, "currency": "EUR"}));
    reports_all::<NewQuote>(Op::QuoteCreate, quote);
    let patch = with(quote_fields(), json!({"status": "corrected"}));
    reports_all::<QuotePatch>(Op::QuoteUpdate, patch);
}

/// The registry lists no external field for an operation only the GUI has.
#[test]
fn a_special_status_request_reports_its_fields() {
    use FieldId::{SpecialStatusAppliesTo, SpecialStatusColour, SpecialStatusName};
    let all = [
        SpecialStatusName,
        SpecialStatusColour,
        SpecialStatusAppliesTo,
    ];
    let status = json!({"name": "On hold", "colour": "amber", "applies_to": "both"});
    assert_eq!(parse::<NewSpecialStatus>(&status).fields(), all);
    assert_eq!(parse::<SpecialStatusPatch>(&status).fields(), all);
}

#[test]
fn nested_pricing_and_items_are_one_field_each() {
    let job: JobPatch = parse_as(json!({"pricing": pricing()}));
    assert_eq!(job.fields(), [FieldId::JobPricing]);
    let quote: QuotePatch = parse_as(json!({"items": quote_items()}));
    assert_eq!(quote.fields(), [FieldId::QuoteItems]);
}

#[test]
fn a_job_patch_cannot_move_the_job_or_change_its_currency() {
    for (fixed, value) in [("client", ID), ("project", ID), ("currency", "EUR")] {
        let patch = json!({ fixed: value });
        assert!(
            serde_json::from_value::<JobPatch>(patch).is_err(),
            "{fixed}"
        );
    }
}

#[test]
fn a_nested_unknown_field_is_refused() {
    let mut items = quote_items();
    items[0]["actor"] = json!("cli");
    let patch = json!({ "items": items });
    assert!(serde_json::from_value::<QuotePatch>(patch).is_err());
    let target = json!({"project": {"name": null, "actor": "cli"}});
    assert!(serde_json::from_value::<ConversionTarget>(target).is_err());
}

#[test]
fn a_kept_field_is_not_reported() {
    assert!(parse_as::<ProjectPatch>(json!({})).fields().is_empty());
    assert!(parse_as::<JobPatch>(json!({})).fields().is_empty());
    assert!(parse_as::<QuotePatch>(json!({})).fields().is_empty());
    assert!(
        parse_as::<SpecialStatusPatch>(json!({}))
            .fields()
            .is_empty()
    );
}

#[test]
fn a_cleared_field_is_reported() {
    use FieldId::*;
    let cleared = json!({"description": null, "start_at": null, "deadline_at": null});
    let project: ProjectPatch = parse(&cleared);
    let expected = [ProjectDescription, ProjectStartAt, ProjectDeadlineAt];
    assert_eq!(project.fields(), expected);

    let cleared = json!({
        "contact": null, "client_reference": null, "po_number": null,
        "service_group": null, "service": null, "assigned_at": null,
        "deadline_at": null, "work_notes": null, "instructions": null,
    });
    let expected = [
        JobContact,
        JobClientReference,
        JobPoNumber,
        JobServiceGroup,
        JobService,
        JobAssignedAt,
        JobDeadlineAt,
        JobWorkNotes,
        JobInstructions,
    ];
    let job: JobPatch = parse(&cleared);
    assert_reports(&job.fields(), &expected, OperationId::JobUpdate);

    let cleared = json!({
        "contact": null, "requested_on": null, "answered_on": null, "notes": null,
    });
    let quote: QuotePatch = parse(&cleared);
    let expected = [QuoteContact, QuoteRequestedOn, QuoteAnsweredOn, QuoteNotes];
    assert_eq!(quote.fields(), expected);
}

#[test]
fn an_empty_create_list_is_not_a_written_field() {
    use FieldId::*;
    let project: NewProject = parse_as(json!({"client": ID, "name": "P"}));
    assert_eq!(project.fields(), [ProjectClient, ProjectName]);
    let job = json!({"client": ID, "name": "J", "pricing": {"mode": "free"}});
    let job: NewJob = parse_as(job);
    assert_eq!(job.fields(), [JobClient, JobName, JobPricing]);
    let quote: NewQuote = parse_as(json!({"client": ID, "title": "Q"}));
    assert_eq!(quote.fields(), [QuoteClient, QuoteTitle]);
}

#[test]
fn an_edit_can_set_only_an_undecided_status() {
    for status in [
        OpenQuoteStatus::Unknown,
        OpenQuoteStatus::Received,
        OpenQuoteStatus::Corrected,
    ] {
        let code = serde_json::to_value(status).expect("json");
        let patch: QuotePatch = parse_as(json!({ "status": code }));
        assert_eq!(patch.status, Some(status));
    }
    for decided in ["accepted", "rejected"] {
        let patch = json!({ "status": decided });
        assert!(serde_json::from_value::<QuotePatch>(patch).is_err());
    }
}

#[test]
fn operation_arguments_have_stable_shapes() {
    let target = |json| parse_as::<ConversionTarget>(json);
    assert_eq!(target(json!("independent")), ConversionTarget::Independent);
    assert_eq!(
        target(json!({"project": {"name": "P"}})),
        ConversionTarget::Project {
            name: Some("P".to_owned())
        }
    );
    let independent: Membership = parse_as(json!("independent"));
    assert_eq!(independent, Membership::Independent);
    assert!(matches!(
        parse_as::<Membership>(json!({ "project": ID })),
        Membership::Project(_)
    ));
    assert_eq!(
        parse_as::<QuoteDecision>(json!("accept")),
        QuoteDecision::Accept
    );
    assert_eq!(
        parse_as::<QuoteDecision>(json!("reject")),
        QuoteDecision::Reject
    );
    let kind = Coded {
        value: Some(ConversionKind::Project),
        code: "project".to_owned(),
        needs_review: false,
    };
    assert_eq!(
        serde_json::to_value(kind).expect("json")["value"],
        "project"
    );
}

/// The traits are usable behind a pointer, and views are serializable.
#[test]
fn the_traits_are_object_safe() {
    fn serializable<T: Serialize>() {}
    fn object(
        _: Option<&dyn WorkBackend>,
        _: Option<&dyn QuoteBackend>,
        _: Option<&dyn BusinessBackend>,
        _: Option<&dyn BusinessSettingsAdmin>,
    ) {
    }
    object(None, None, None, None);
    serializable::<WorkflowView>();
    serializable::<ProjectView>();
    serializable::<JobView>();
    serializable::<QuoteView>();
}

/// Each trait method names its operation; together they name every work and
/// quote row of the registry exactly once.
#[test]
fn every_work_and_quote_operation_has_one_method() {
    let position = |wanted| {
        let found = OperationId::ALL.iter().position(|op| *op == wanted);
        found.expect("registered")
    };
    let first = position(OperationId::WorkflowGet);
    let last = position(OperationId::QuoteConvert);
    let sources = [
        include_str!("../src/work.rs"),
        include_str!("../src/quotes.rs"),
    ]
    .concat();
    let mut named: Vec<String> = sources
        .lines()
        .filter_map(|line| line.trim().strip_prefix("/// `OperationId::"))
        .filter_map(|rest| rest.split_once('`').map(|(name, _)| name.to_owned()))
        .collect();
    let mut expected: Vec<String> = OperationId::ALL[first..=last]
        .iter()
        .map(|op| format!("{op:?}"))
        .collect();
    expected.sort();
    named.sort();
    assert_eq!(named, expected);
}
