//! Process-level MCP protocol tests.
//!
//! These launch the real `wordledger-mcp` executable, speak newline-delimited
//! JSON-RPC over its stdin/stdout, and use a dedicated development profile so
//! the tests never read or write the interactive development dataset.
//!
//! Policy is seeded through the same GUI composition root used in production
//! (`GuiBackend::open_profile` + `PolicyAdmin`); the adapter itself only ever
//! sees the `Backend` view.

use std::time::Duration;

use serde_json::{Value, json};
use wl_backend_api::{
    AccessMode, CivilDateTime, CrmBackend, FinanceBackend, InvoiceDetail, ItemPricing, NewClient,
    NewInvoiceDraft, NewJob, OperationId, PartyKind, PricingMode, RateChoice, WorkBackend,
};
use wl_backend_local::GuiBackend;

#[path = "../../cli/tests/support/bad_dataset.rs"]
mod bad_dataset;
#[allow(dead_code)]
#[path = "support/session.rs"]
mod session;

use bad_dataset::{BadDataset, data_files};
use session::{
    Profile, Session, assert_success, assert_tool_error, expect_startup_rejection, new_client,
    payload, registry_tools,
};

/// The code of a call that did not fit its tool: a structured tool error.
fn protocol_error(response: &Value) -> &Value {
    assert_eq!(response["result"]["isError"], json!(true), "{response}");
    &response["result"]["structuredContent"]["code"]
}

#[test]
fn disabled_policy_is_rejected_at_startup() {
    expect_startup_rejection(Profile::new(AccessMode::Disabled));
}

#[test]
fn unreadable_policy_is_rejected_at_startup() {
    let profile = Profile::new(AccessMode::ReadOnly);
    std::fs::write(profile.path.join("access.sqlite"), b"not a SQLite database").unwrap();
    expect_startup_rejection(profile);
}

#[test]
fn read_only_serves_reads_and_denies_writes() {
    let mut session = Session::spawn(AccessMode::ReadOnly);

    assert_eq!(
        assert_success(&session.call("client_list", json!({}))),
        json!({ "rows": [], "next": null })
    );
    assert_tool_error(
        &session.call("client_create", new_client("read-only")),
        "ACCESS_DENIED",
    );

    session.shutdown();
}

#[test]
fn read_rejects_unexpected_arguments_and_identity() {
    let mut session = Session::spawn(AccessMode::ReadOnly);

    let response = session.request(
        "tools/call",
        json!({
            "name": "client_list",
            "arguments": { "interface": "mcp" }
        }),
    );
    assert_eq!(protocol_error(&response), &json!("UNKNOWN_ARGUMENT"));

    session.shutdown();
}

#[test]
fn runtime_mode_changes_apply_per_call_and_stale_discovery_is_denied() {
    let mut session = Session::spawn(AccessMode::ReadOnly);
    assert_success(&session.call("client_list", json!({})));

    // Re-enabling takes effect without restarting the session.
    session.set_mode(AccessMode::ReadWrite);
    let first = session.call("client_create", new_client("mode-change"));
    assert_eq!(assert_success(&first)["revision"], json!(0));

    // This catalogue is now known to the client under Read & write.
    assert_eq!(session.tools(), registry_tools(AccessMode::ReadWrite));

    // Downgrade: the discovered write tool no longer has a right.
    session.set_mode(AccessMode::ReadOnly);
    assert_tool_error(
        &session.call("client_create", new_client("mode-change-denied")),
        "ACCESS_DENIED",
    );
    assert_success(&session.call("client_list", json!({})));
    assert_eq!(session.tools(), registry_tools(AccessMode::ReadOnly));

    session.shutdown();
}

#[test]
fn runtime_disable_terminates_the_session() {
    let mut session = Session::spawn(AccessMode::ReadOnly);
    assert_success(&session.call("client_list", json!({})));

    session.set_mode(AccessMode::Disabled);
    session.expect_terminated();
}

#[test]
fn write_is_revision_checked_and_input_is_narrow() {
    let mut session = Session::spawn(AccessMode::ReadWrite);

    let created = assert_success(&session.call("client_create", new_client("revision")));
    let id = created["id"].clone();
    let revision = created["revision"].clone();

    let renamed = session.call(
        "client_update",
        json!({ "id": id, "expected_revision": revision, "name": "Renamed" }),
    );
    assert_eq!(assert_success(&renamed)["name"], json!("Renamed"));
    assert_tool_error(
        &session.call(
            "client_update",
            json!({ "id": id, "expected_revision": revision, "name": "Stale" }),
        ),
        "REVISION_CONFLICT",
    );

    let missing = session.request(
        "tools/call",
        json!({ "name": "client_update", "arguments": { "id": id, "name": "No revision" } }),
    );
    assert_eq!(protocol_error(&missing), &json!("MISSING_ARGUMENT"));

    let unknown = session.request(
        "tools/call",
        json!({
            "name": "client_update",
            "arguments": { "id": id, "expected_revision": 1, "interface": "mcp" }
        }),
    );
    assert_eq!(protocol_error(&unknown), &json!("UNKNOWN_ARGUMENT"));

    // A revision beyond 2^53 cannot be one a JSON client read.
    let beyond = session.request(
        "tools/call",
        json!({
            "name": "client_update",
            "arguments": { "id": id, "expected_revision": 9_007_199_254_740_993_u64 }
        }),
    );
    assert_eq!(protocol_error(&beyond), &json!("INVALID_ARGUMENT"));

    // The session continues after every refusal.
    let unknown_tool = session.request("tools/call", json!({ "name": "run_sql", "arguments": {} }));
    assert_eq!(protocol_error(&unknown_tool), &json!("UNKNOWN_TOOL"));
    assert_success(&session.call("client_list", json!({})));

    session.shutdown();
}

#[test]
fn transport_close_shuts_down_cleanly() {
    let session = Session::spawn(AccessMode::ReadOnly);
    session.shutdown();
}

#[test]
fn an_absent_or_empty_store_is_never_created_or_changed() {
    for (content, code) in [
        (None, "DATASET_NOT_INITIALIZED"),
        (Some(b""), "DATASET_DAMAGED"),
    ] {
        let profile = Profile::without_dataset(AccessMode::ReadWrite);
        let root = profile.path.clone();
        let store = root.join("business.sqlite");
        if let Some(content) = content {
            std::fs::write(&store, content).unwrap();
        }
        let mut session = Session::start(profile);

        assert_tool_error(&session.call("client_list", json!({})), code);
        assert_tool_error(&session.call("client_create", new_client("absent")), code);

        assert_eq!(
            std::fs::read(&store).ok(),
            content.map(|bytes| bytes.to_vec())
        );
        for name in ["business.sqlite-wal", "profile.sqlite", "datasets"] {
            assert!(!root.join(name).exists(), "{name}");
        }
        session.shutdown();
    }
}

#[test]
fn every_bad_dataset_is_refused_per_call_and_left_unchanged() {
    for case in BadDataset::ALL {
        let profile = Profile::without_dataset(AccessMode::ReadWrite);
        let root = profile.path.clone();
        let gui = GuiBackend::open_profile(&profile.name).unwrap();
        case.arrange(&gui, &root);
        let before = data_files(&root);
        let mut session = Session::start(profile);

        for result in [
            session.call("client_list", json!({})),
            session.call("client_create", new_client("bad-dataset")),
        ] {
            assert_eq!(result["isError"], json!(true), "{case:?}: {result}");
            assert_eq!(payload(&result), json!({ "code": case.code() }), "{case:?}");
        }

        assert_eq!(data_files(&root), before, "{case:?}");
        session.shutdown();
    }
}

/// Takes a profile lock as a maintenance operation in another process would.
fn hold(root: &std::path::Path, lock: &str) -> std::fs::File {
    let file = std::fs::File::options()
        .create(true)
        .truncate(false)
        .read(true)
        .write(true)
        .open(root.join(lock))
        .unwrap();
    file.try_lock().unwrap();
    file
}

#[test]
fn a_busy_or_damaged_dataset_keeps_the_session_until_it_is_disabled() {
    let mut session = Session::spawn(AccessMode::ReadWrite);
    let root = session.profile.path.clone();
    let held = [hold(&root, "maintenance.lock"), hold(&root, "dataset.lock")];
    // Longer than the policy monitor's poll.
    std::thread::sleep(Duration::from_millis(1200));

    assert_tool_error(&session.call("client_list", json!({})), "MAINTENANCE_BUSY");
    drop(held);
    assert_success(&session.call("client_list", json!({})));

    let dataset = std::fs::read_dir(root.join("datasets"))
        .unwrap()
        .next()
        .unwrap()
        .unwrap();
    std::fs::write(dataset.path().join("business.sqlite"), b"not a database").unwrap();
    std::thread::sleep(Duration::from_millis(1200));
    assert_tool_error(&session.call("client_list", json!({})), "DATASET_DAMAGED");

    session.set_mode(AccessMode::Disabled);
    session.expect_terminated();
}

/// A draft invoice for one completed job, made by the owner: the record a
/// definitive finance call would act on.
fn draft_invoice(profile: &Profile) -> InvoiceDetail {
    let gui = GuiBackend::open_profile(&profile.name).unwrap();
    let client = NewClient {
        kind: PartyKind::Client,
        name: "Synthetic".into(),
        company: None,
        salutation: None,
        address: None,
        country: None,
        website: None,
        application_info: None,
        vat_id: None,
        tax_code: None,
        categories: Vec::new(),
        notes: None,
        locale: None,
        emails: Vec::new(),
        phones: Vec::new(),
        currency: None,
        minimum_fee: None,
        invoice_threshold: None,
        invoice_period: None,
        payment_terms_days: None,
    };
    let client = gui.create_client(&client, None).unwrap().id;
    let job = NewJob {
        client,
        project: None,
        contact: None,
        name: "Synthetic job".into(),
        client_reference: None,
        po_number: None,
        service_group: None,
        service: None,
        currency: None,
        pricing: ItemPricing {
            mode: PricingMode::Flat,
            unit: None,
            quantity: None,
            conversion: None,
            rate: RateChoice::Manual("12.50".into()),
        },
        assigned_at: None,
        deadline_at: None,
        work_notes: None,
        instructions: None,
        special_statuses: Vec::new(),
    };
    let job = gui.create_job(&job, None).unwrap();
    let completed = CivilDateTime::parse("2001-02-03T04:05").unwrap();
    gui.complete_job(job.id, job.revision, completed).unwrap();
    let draft = NewInvoiceDraft {
        client,
        currency: "EUR".into(),
        jobs: vec![job.id],
        components: Vec::new(),
        notes: None,
        due_on: None,
    };
    gui.create_invoice_draft(&draft, None).unwrap()
}

/// FR-49, NFR-06, EC-43: Read & write gives MCP no way to a finance operation.
#[test]
fn no_finance_tool_is_listed_and_a_definitive_call_changes_nothing() {
    let profile = Profile::new(AccessMode::ReadWrite);
    let draft = draft_invoice(&profile);
    let root = profile.path.clone();
    let before = data_files(&root);
    let mut session = Session::start(profile);

    let listed = session.tools();
    assert_eq!(listed, registry_tools(AccessMode::ReadWrite));
    for forbidden in [
        "invoice_issue",
        "invoice_void",
        "payment_record",
        "refund_record",
    ] {
        assert!(!listed.iter().any(|name| name == forbidden), "{forbidden}");
    }
    let target = json!({ "id": draft.id, "expected_revision": draft.revision });
    for name in [
        "issue_invoice",
        "invoice.issue",
        "invoice_issue",
        "invoice_void",
        "payment_record",
        "payment_allocate",
        "adjustment_record",
        "proposal_approve",
        "proposal_reject",
        "proposal_execute",
        "demo_read",
        "read_demo",
    ] {
        let response = session.request(
            "tools/call",
            json!({ "name": name, "arguments": target.clone() }),
        );
        assert_eq!(protocol_error(&response), &json!("UNKNOWN_TOOL"), "{name}");
    }
    let generic = session.request(
        "tools/call",
        json!({
            "name": "client_list",
            "arguments": { "operation": "invoice.issue" }
        }),
    );
    assert_eq!(protocol_error(&generic), &json!("UNKNOWN_ARGUMENT"));
    // Read before the session, which owns the profile, removes it.
    assert_eq!(data_files(&root), before);
    session.shutdown();
}

/// FR-01: the advertised tools are the registry's offer, for each mode as it is now.
#[test]
fn fr_mcp_01_list_over_the_wire_equals_offered() {
    let mut session = Session::spawn(AccessMode::ReadOnly);
    assert_eq!(session.tools(), registry_tools(AccessMode::ReadOnly));

    session.set_mode(AccessMode::ReadWrite);
    let response = session.request("tools/list", json!({}));
    let tools = response["result"]["tools"].as_array().expect("tools");
    let names: Vec<&str> = tools
        .iter()
        .filter_map(|tool| tool["name"].as_str())
        .collect();
    assert_eq!(names, registry_tools(AccessMode::ReadWrite));
    for tool in tools {
        let schema = &tool["inputSchema"];
        assert_eq!(schema["type"], json!("object"), "{tool}");
        assert_eq!(schema["additionalProperties"], json!(false), "{tool}");
        assert!(
            tool["description"]
                .as_str()
                .is_some_and(|text| !text.is_empty()),
            "{tool}"
        );
    }

    // The demo record is a smoke path of the CLI, not an MCP tool.
    for name in ["read_demo", "increment_demo", "demo_read", "demo_increment"] {
        assert!(!names.contains(&name), "{name}");
    }
    session.shutdown();
}

/// FR-01 and FR-06: a tool that is not offered in this mode is absent and refused by name.
#[test]
fn fr_mcp_01_read_only_refuses_proposal_create_by_name() {
    let mut session = Session::spawn(AccessMode::ReadOnly);
    let listed = session.tools();
    assert!(listed.iter().any(|name| name == "proposal_get"));
    assert!(!listed.iter().any(|name| name == "proposal_create"));

    let action = json!({
        "kind": "client.archive",
        "payload": { "id": "0".repeat(32), "expected_revision": 0 },
        "idempotency_key": "read-only-proposal"
    });
    assert_tool_error(&session.call("proposal_create", action), "ACCESS_DENIED");
    session.shutdown();
}

/// FR-01, FR-06: every operation is either routed to a typed call or an unknown tool.
#[test]
fn fr_mcp_01_every_operation_is_routed_or_unknown() {
    let mut session = Session::spawn(AccessMode::ReadWrite);
    for op in OperationId::ALL {
        let name = op.code().replace('.', "_");
        let response = session.request("tools/call", json!({ "name": name, "arguments": {} }));
        let unknown = response["result"]["structuredContent"]["code"] == json!("UNKNOWN_TOOL");
        let hidden = op.spec().mcp == wl_backend_api::Exposure::Hidden;
        assert_eq!(unknown, hidden, "{}: {response}", op.code());
    }
    // None of those calls ended the session.
    assert_success(&session.call("client_list", json!({})));
    session.shutdown();
}

/// FR-02: a keyed create needs its key, and repeating it creates one record.
#[test]
fn fr_mcp_02_keyed_create_replays_and_requires_the_key() {
    let mut session = Session::spawn(AccessMode::ReadWrite);

    let without = session.request(
        "tools/call",
        json!({ "name": "client_create", "arguments": { "kind": "client", "name": "No key" } }),
    );
    assert_eq!(protocol_error(&without), &json!("MISSING_ARGUMENT"));

    let first = assert_success(&session.call("client_create", new_client("replay")));
    let second = assert_success(&session.call("client_create", new_client("replay")));
    assert_eq!(first["id"], second["id"]);
    let rows = assert_success(&session.call("client_list", json!({})));
    assert_eq!(rows["rows"].as_array().map(Vec::len), Some(1));

    let reused = json!({ "kind": "client", "name": "Other", "idempotency_key": "replay" });
    assert_tool_error(
        &session.call("client_create", reused),
        "IDEMPOTENCY_KEY_REUSED",
    );
    session.shutdown();
}

/// FR-02, FR-03: lists are bounded pages and the page size has a ceiling.
#[test]
fn fr_mcp_03_list_pages_are_bounded() {
    let mut session = Session::spawn(AccessMode::ReadWrite);
    for index in 0..3 {
        assert_success(&session.call("client_create", new_client(&format!("page-{index}"))));
    }

    let page = assert_success(&session.call("client_list", json!({ "limit": 2 })));
    assert_eq!(page["rows"].as_array().map(Vec::len), Some(2));
    let cursor = page["next"].clone();
    assert!(cursor.is_string(), "{page}");
    let rest =
        assert_success(&session.call("client_list", json!({ "limit": 2, "cursor": cursor })));
    assert_eq!(rest["rows"].as_array().map(Vec::len), Some(1));

    for limit in [101, 0] {
        let refused = session.call("client_list", json!({ "limit": limit }));
        assert_eq!(refused["isError"], json!(true), "{limit}: {refused}");
        assert_eq!(payload(&refused)["reason"], json!("PAGE_SIZE"), "{limit}");
    }
    session.shutdown();
}

/// FR-02: the schema names of the registry fields are the names the typed requests read.
#[test]
fn fr_mcp_02_typed_writes_round_trip() {
    let mut session = Session::spawn(AccessMode::ReadWrite);
    let client = assert_success(&session.call("client_create", new_client("flow-client")));

    let contact = assert_success(&session.call(
        "contact_create",
        json!({ "client": client["id"], "name": "Ada", "idempotency_key": "flow-contact" }),
    ));
    let renamed = session.call(
        "contact_update",
        json!({ "id": contact["id"], "expected_revision": contact["revision"], "role": "Buyer" }),
    );
    assert_eq!(assert_success(&renamed)["role"], json!("Buyer"));

    assert_success(&session.call(
        "history_create",
        json!({
            "client": client["id"], "kind": "note", "occurred_on": "2001-02-03",
            "text": "Met", "idempotency_key": "flow-history"
        }),
    ));

    let project = assert_success(&session.call(
        "project_create",
        json!({ "client": client["id"], "name": "Synthetic project", "idempotency_key": "flow-project" }),
    ));
    let job = assert_success(&session.call(
        "job_create",
        json!({
            "client": client["id"], "project": project["id"], "name": "Synthetic job",
            "pricing": { "mode": "flat", "rate": { "manual": "12.50" } },
            "idempotency_key": "flow-job"
        }),
    ));
    let reassigned = session.call(
        "job_reassign",
        json!({ "id": job["id"], "expected_revision": job["revision"], "membership": "independent" }),
    );
    let job = assert_success(&reassigned);
    let completed = session.call(
        "job_complete",
        json!({ "id": job["id"], "expected_revision": job["revision"], "completed_at": "2001-02-03T04:05" }),
    );
    let job = assert_success(&completed);

    let draft = assert_success(&session.call(
        "invoice_create_draft",
        json!({
            "client": client["id"], "currency": "EUR", "jobs": [job["id"]],
            "idempotency_key": "flow-invoice"
        }),
    ));
    let detail = assert_success(&session.call("invoice_get", json!({ "id": draft["id"] })));
    assert_eq!(detail["id"], draft["id"]);
    let updated = session.call(
        "invoice_update_draft",
        json!({
            "id": draft["id"], "expected_revision": draft["revision"],
            "remove_jobs": [job["id"]], "notes": "Synthetic"
        }),
    );
    assert_ne!(updated["isError"], json!(true), "{updated}");

    let quote = assert_success(&session.call(
        "quote_create",
        json!({ "client": client["id"], "title": "Synthetic quote", "idempotency_key": "flow-quote" }),
    ));
    assert_success(&session.call(
        "quote_clone",
        json!({ "id": quote["id"], "idempotency_key": "flow-quote-clone" }),
    ));
    session.shutdown();
}
