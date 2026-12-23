//! The proposal commands: prepare and read only. The owner approves, rejects
//! and executes in the graphical interface (FR-09, FR-10).

use super::*;
use crate::args::Command;
use serde_json::{Value, json};
use wl_backend_api::{
    BackendError, CreateProposal, Page, Plan, ProposalBackend, ProposalId, ProposalQuery,
    ProposalView,
};

const ARCHIVE_CLIENT: &str = r#"{
    "action": {"kind": "client.archive", "payload": {"id": "000000000000000000000000000000aa", "expected_revision": 1}},
    "note": "synthetic note"
}"#;

fn json_of(mock: &MockBackend, arguments: &[&str]) -> Value {
    let answer = parse_and_run(mock, arguments).unwrap();
    serde_json::from_str(&text(&answer, Format::Json).unwrap()).unwrap()
}

fn proposals_stored(mock: &MockBackend) -> usize {
    json_of(mock, &["proposal", "list"])["rows"]
        .as_array()
        .unwrap()
        .len()
}

#[test]
fn fr_prop_01_cli_simulate_prints_the_plan_and_stores_nothing() {
    let mock = MockBackend::new();
    let file = input_file(ARCHIVE_CLIENT);
    let path = file.path().to_str().unwrap();

    let plan = json_of(&mock, &["proposal", "simulate", "--input", path]);

    assert_eq!(plan["operation"], "client.archive");
    assert_eq!(proposals_stored(&mock), 0);
}

#[test]
fn fr_prop_01_cli_create_prints_a_prepared_proposal_that_get_and_list_show() {
    let mock = MockBackend::new();
    let file = input_file(ARCHIVE_CLIENT);
    let path = file.path().to_str().unwrap();

    let created = json_of(&mock, &["proposal", "create", "--input", path]);
    let id = created["id"].as_str().unwrap();
    let shown = json_of(&mock, &["proposal", "get", id]);

    assert_eq!(created["state"], "prepared");
    assert_eq!(shown, created);
    assert_eq!(proposals_stored(&mock), 1);
}

#[test]
fn fr_prop_01_cli_a_repeated_create_returns_the_first_proposal() {
    let mock = MockBackend::new();
    let file = input_file(ARCHIVE_CLIENT);
    let path = file.path().to_str().unwrap();
    let create = ["proposal", "create", "--input", path];

    let first = json_of(
        &mock,
        &[&create[..], &["--idempotency-key", "k-1"]].concat(),
    );
    let again = json_of(
        &mock,
        &[&create[..], &["--idempotency-key", "k-1"]].concat(),
    );
    let derived = json_of(&mock, &create);
    let derived_again = json_of(&mock, &create);

    assert_eq!(first, again);
    assert_eq!(derived, derived_again);
    assert_eq!(proposals_stored(&mock), 2);
}

#[test]
fn fr_prop_01_cli_a_key_that_is_not_one_exits_2() {
    let file = input_file(ARCHIVE_CLIENT);
    let path = file.path().to_str().unwrap();
    let arguments = [
        "proposal",
        "create",
        "--input",
        path,
        "--idempotency-key",
        "a b",
    ];

    let failure = parse_and_run(&MockBackend::new(), &arguments).unwrap_err();

    assert_eq!(failure.status(), 2);
}

#[test]
fn fr_prop_01_cli_the_list_filters_by_state_and_source() {
    let mock = MockBackend::new();
    let file = input_file(ARCHIVE_CLIENT);
    let path = file.path().to_str().unwrap();
    json_of(&mock, &["proposal", "create", "--input", path]);

    let count = |filter: &[&str]| {
        let page = json_of(&mock, &[&["proposal", "list"][..], filter].concat());
        page["rows"].as_array().unwrap().len()
    };

    assert_eq!(count(&["--state", "prepared"]), 1);
    assert_eq!(count(&["--state", "executed"]), 0);
    assert_eq!(count(&["--source", "cli"]), 1);
    assert_eq!(count(&["--source", "mcp"]), 0);
}

#[test]
fn fr_prop_01_cli_there_is_no_approve_reject_or_execute() {
    for verb in ["approve", "reject", "execute", "review"] {
        let failure = parse_and_run(&MockBackend::new(), &["proposal", verb, ID]).unwrap_err();
        assert_eq!(failure.status(), 2, "{verb}");
    }
}

#[test]
fn fr_prop_01_cli_an_unknown_operation_or_field_in_the_input_exits_2_and_echoes_nothing() {
    let cases = [
        r#"{"action":{"kind":"demo.increment","payload":{}}}"#,
        r#"{"action":{"kind":"client.archive","payload":{"id":"000000000000000000000000000000aa","expected_revision":1}},"synthetic_marker":"synthetic value"}"#,
        r#"{"note":"no action"}"#,
    ];
    for case in cases {
        let file = input_file(case);
        let path = file.path().to_str().unwrap();
        for verb in ["simulate", "create"] {
            let mock = MockBackend::new();

            let failure = parse_and_run(&mock, &["proposal", verb, "--input", path]).unwrap_err();

            assert_eq!(failure.status(), 2);
            let line = failure.line();
            assert!(
                !line.contains("synthetic") && !line.contains(path),
                "{line}"
            );
            assert_eq!(proposals_stored(&mock), 0);
        }
    }
}

#[test]
fn fr_prop_01_cli_a_note_over_the_limit_is_refused_and_stores_nothing() {
    let note = "x".repeat(2_001);
    let request = json!({
        "action": {"kind": "client.archive", "payload": {"id": ID, "expected_revision": 1}},
        "note": note,
    });
    let file = input_file(&request.to_string());
    let path = file.path().to_str().unwrap();
    let mock = MockBackend::new();

    let failure = parse_and_run(&mock, &["proposal", "create", "--input", path]).unwrap_err();

    assert_eq!(failure.status(), 5);
    assert_eq!(proposals_stored(&mock), 0);
}

#[test]
fn fr_prop_01_cli_an_unknown_proposal_exits_4() {
    let failure = parse_and_run(&MockBackend::new(), &["proposal", "get", ID]).unwrap_err();

    assert_eq!(failure.status(), 4);
}

/// A backend whose interface may not write.
struct ReadOnly;

impl ProposalBackend for ReadOnly {
    fn simulate_proposal(&self, _: &CreateProposal) -> wl_backend_api::Result<Plan> {
        Err(BackendError::AccessDenied)
    }

    fn create_proposal(&self, _: &CreateProposal) -> wl_backend_api::Result<ProposalView> {
        Err(BackendError::AccessDenied)
    }

    fn list_proposals(&self, _: &ProposalQuery) -> wl_backend_api::Result<Page<ProposalView>> {
        Err(BackendError::AccessDenied)
    }

    fn get_proposal(&self, _: ProposalId) -> wl_backend_api::Result<ProposalView> {
        Err(BackendError::AccessDenied)
    }
}

#[test]
fn fr_prop_01_cli_a_refused_access_exits_3_for_create() {
    let file = input_file(ARCHIVE_CLIENT);
    let path = file.path().to_str().unwrap();
    let args = Args::try_parse_from(["wordledger-cli", "proposal", "create", "--input", path]);
    let Ok(Args {
        command: Command::Proposal { action },
        ..
    }) = args
    else {
        panic!("not a proposal command");
    };

    let failure = proposal::run(&ReadOnly, action).unwrap_err();

    assert_eq!(failure.status(), 3);
}
