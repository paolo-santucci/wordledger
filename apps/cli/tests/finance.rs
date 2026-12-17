//! The finance commands of the real binary on synthetic profiles: exit status,
//! JSON shape, confirmation, stale plans and access modes (FR-46, FR-47,
//! FR-49), and the legacy records of a restored schema-4 archive (FR-50).

#[path = "support/bad_dataset.rs"]
#[allow(dead_code)]
mod bad_dataset;
mod finance_profile;

use std::path::Path;

use bad_dataset::data_files;
use finance_profile::{Profile, failure, movement, refusal, revision, rows, run, text, to_invoice};
use serde_json::{Value, json};
use wl_backend_api::{
    AccessMode, CancelToken, OperationStage, ProgressSink, RestoreAdmin, StageRestore,
    UserConfirmed,
};

const UNKNOWN_ID: &str = "000000000000000000000000000000aa";
const ISSUE_ON: &str = "2026-01-10";
const PAID_ON: &str = "2026-02-01";

fn usage() -> (i32, String, Option<String>) {
    refusal(2, "INVALID_REQUEST", None)
}

fn denied() -> (i32, String, Option<String>) {
    refusal(3, "ACCESS_DENIED", None)
}

/// A EUR client with an issued invoice of 100.00.
fn billed() -> (Profile, String, Value) {
    let profile = Profile::new();
    let client = profile.client(None);
    let invoice = profile.invoice(&client, "EUR", "100.00", ISSUE_ON, None);
    (profile, client, invoice)
}

/// The arguments that record the payment in `input`.
fn record(input: &str) -> [&str; 4] {
    ["payments", "record", "--input", input]
}

fn payment_of(profile: &Profile, client: &str, invoice: &str, amount: &str) -> String {
    let allocations = json!([to_invoice(invoice, amount)]);
    let request = movement(client, "EUR", PAID_ON, amount, None, allocations);
    profile.input(&format!("payment-{amount}"), &request)
}

/// Everything the CLI shows about money, to tell that nothing was written.
fn books(profile: &Profile, client: &str, invoice: &str) -> [String; 4] {
    [
        profile.printed(&["payments", "list"]),
        profile.printed(&["invoices", "show", invoice]),
        profile.printed(&["account", "show", client, "--as-of", "2026-03-31"]),
        profile.printed(&["account", "activity", client]),
    ]
}

#[test]
fn a_disabled_cli_exits_3_and_creates_no_file() {
    let (name, path) = Profile::untouched();
    let absent = path.join("absent.json");
    let absent = absent.to_str().unwrap();
    let commands: [&[&str]; 8] = [
        &["invoices", "list"],
        &["payments", "record", "--input", absent, "--dry-run"],
        &["settlements", "simulate", "--input", absent],
        &["finance", "today"],
        &["finance", "export", "account", UNKNOWN_ID],
        &["rates", "list"],
        &["numbering", "list"],
        &["batch", "payments", "preview", "--input", absent],
    ];

    for command in commands {
        assert_eq!(failure(command, run(&name, command)), denied());
    }

    let created = std::fs::read_dir(&path).unwrap().count();
    let _ = std::fs::remove_dir_all(&path);
    assert_eq!(created, 0);
}

#[test]
fn a_cli_that_was_disabled_again_reads_and_writes_nothing() {
    let (profile, client, invoice) = billed();
    let payment = payment_of(&profile, &client, &text(&invoice["id"]), "10.00");
    let token = profile.token(&record(&payment));
    profile.access(AccessMode::Disabled);
    let before = data_files(&profile.path);

    let confirm = [&record(&payment)[..], &["--confirm", &token]].concat();
    assert_eq!(profile.failure(&confirm), denied());
    assert_eq!(profile.failure(&["payments", "list"]), denied());

    assert_eq!(data_files(&profile.path), before);
}

#[test]
fn a_read_only_cli_simulates_but_neither_plans_nor_posts() {
    let (profile, client, invoice) = billed();
    let id = text(&invoice["id"]);
    let payment = payment_of(&profile, &client, &id, "40.00");
    let token = profile.token(&record(&payment));
    profile.access(AccessMode::ReadOnly);
    let before = data_files(&profile.path);

    let dry_run = [&record(&payment)[..], &["--dry-run"]].concat();
    let confirm = [&record(&payment)[..], &["--confirm", &token]].concat();
    assert_eq!(profile.failure(&dry_run), denied());
    assert_eq!(profile.failure(&confirm), denied());
    assert_eq!(rows(&profile.answer(&["payments", "list"])).len(), 0);

    assert_eq!(data_files(&profile.path), before);
}

#[test]
fn a_read_only_simulation_equals_the_later_posting() {
    let profile = Profile::new();
    let client = profile.client(Some("USD"));
    let invoice = profile.invoice(&client, "USD", "1000.00", ISSUE_ON, Some("0.92"));
    let allocations = json!([to_invoice(&text(&invoice["id"]), "800.00")]);
    let request = movement(&client, "USD", PAID_ON, "800.00", Some("0.95"), allocations);
    // The allocations of a proposal are added to those of its movement, so
    // the movement carries none.
    let unallocated = movement(&client, "USD", PAID_ON, "800.00", Some("0.95"), json!([]));
    let proposal = json!({"allocate": {
        "cash": {"proposed_payment": unallocated},
        "allocations": request["allocations"],
    }});
    let proposal = profile.input("proposal", &proposal);
    let payment = profile.input("payment", &request);
    profile.access(AccessMode::ReadOnly);
    let simulated = profile.answer(&["settlements", "simulate", "--input", &proposal]);
    profile.access(AccessMode::ReadWrite);

    let posted = profile.confirmed(&record(&payment));

    let figures = |settlement: &Value| {
        let legs: Vec<Value> = settlement["legs"]
            .as_array()
            .unwrap()
            .iter()
            .map(|leg| json!([leg["role"], leg["amount"], leg["posted_share"]]))
            .collect();
        json!([
            legs,
            settlement["posted_difference"],
            settlement["effective_on"]
        ])
    };
    assert_eq!(
        figures(&posted["settlements"][0]),
        figures(&simulated["settlements"][0])
    );
    assert_eq!(
        simulated["settlements"][0]["posted_difference"]["value"]["amount"],
        "24.00"
    );
    let after = profile.answer(&["invoices", "show", &text(&invoice["id"])]);
    let planned = &simulated["balances"][0]["after"];
    for figure in ["outstanding", "paid", "historical_base_remaining"] {
        assert_eq!(after["balance"][figure], planned[figure], "{figure}");
    }
}

#[test]
fn an_issue_is_planned_then_confirmed_and_takes_the_first_number() {
    let profile = Profile::new();
    let client = profile.client(None);
    let job = profile.completed_job(&client, "EUR", "100.00");
    let draft = profile.draft(&client, "EUR", &[&job], json!([]));
    let (id, at) = (text(&draft["id"]), revision(&draft));
    let issue = [
        "invoices",
        "issue",
        &id,
        "--expected-revision",
        &at,
        "--issue-on",
        "2027-01-10",
        "--ordinary-pdf",
        "--language",
        "en",
    ];
    assert_eq!(
        profile.failure(&issue),
        refusal(9, "CONFIRMATION_REQUIRED", None)
    );

    let plan = profile.answer(&[&issue[..], &["--dry-run"]].concat());

    let planned = &plan["planned"];
    assert_eq!(planned["operation"], "invoice.issue", "{plan}");
    assert_eq!(planned["provisional"][0]["number"], "2027-0001", "{plan}");
    assert_eq!(
        planned["financial"]["invoice_issue"]["base_total"]["amount"],
        "100.00"
    );
    assert_eq!(planned["affected"][0]["id"], id.as_str(), "{plan}");
    let unissued = profile.answer(&["invoices", "show", &id]);
    assert_eq!(unissued["status"], "draft");

    let token = text(&planned["token"]);
    let issued = profile.answer(&[&issue[..], &["--confirm", &token]].concat());

    assert_eq!(issued["applied"]["number"], "2027-0001", "{issued}");
    assert_eq!(issued["applied"]["status"], "issued");
}

#[test]
fn another_allocation_between_plan_and_confirmation_exits_6_and_writes_nothing() {
    let (profile, client, invoice) = billed();
    let id = text(&invoice["id"]);
    let first = payment_of(&profile, &client, &id, "60.00");
    let second = payment_of(&profile, &client, &id, "30.00");
    let token = profile.token(&record(&first));
    profile.confirmed(&record(&second));
    let before = books(&profile, &client, &id);

    let (exit, code, _) = profile.failure(&[&record(&first)[..], &["--confirm", &token]].concat());

    assert_eq!(exit, 6, "{code}");
    assert!(
        ["PLAN_STALE", "REVISION_CONFLICT"].contains(&code.as_str()),
        "{code}"
    );
    assert_eq!(books(&profile, &client, &id), before);
}

#[test]
fn a_rate_typed_with_a_trailing_zero_is_accepted() {
    let profile = Profile::new();
    let client = profile.client(Some("USD"));

    let invoice = profile.invoice(&client, "USD", "100.00", ISSUE_ON, Some("1.20"));

    assert_eq!(invoice["base_total"]["amount"], "120.00", "{invoice}");
}

#[test]
fn refused_requests_name_their_exit_status() {
    let (profile, client, invoice) = billed();
    let over = payment_of(&profile, &client, &text(&invoice["id"]), "100.01");
    let unknown_field = profile.input("unknown", &json!({"synthetic": true}));

    let over_allocated = profile.failure(&[&record(&over)[..], &["--dry-run"]].concat());

    assert_eq!(
        (over_allocated.0, over_allocated.1.as_str()),
        (5, "RULE_VIOLATION")
    );
    assert_eq!(
        profile.failure(&["invoices", "show", UNKNOWN_ID]),
        refusal(4, "NOT_FOUND", None)
    );
    assert_eq!(profile.failure(&record(&unknown_field)), usage());
    assert_eq!(
        profile.failure(&["payments", "list", "--limit", "501"]),
        usage()
    );
    let commit = ["batch", "payments", "commit", "--input", &over, "--dry-run"];
    assert_eq!(profile.failure(&commit), usage());
}

#[test]
fn an_empty_list_is_an_object_with_no_rows() {
    let profile = Profile::new();

    // `total` is printed only where the backend counts the whole query.
    let expected = [
        ("invoices", "{\"rows\":[],\"next\":null,\"total\":0}\n"),
        ("credit-notes", "{\"rows\":[],\"next\":null}\n"),
        ("payments", "{\"rows\":[],\"next\":null}\n"),
        ("refunds", "{\"rows\":[],\"next\":null}\n"),
    ];
    for (noun, printed) in expected {
        assert_eq!(profile.printed(&[noun, "list"]), printed, "{noun}");
    }
}

#[test]
fn a_counted_list_prints_the_total_of_the_whole_query() {
    let (profile, _client, _invoice) = billed();

    let page: Value = serde_json::from_str(&profile.printed(&["invoices", "list"])).unwrap();

    assert_eq!(page["rows"].as_array().map(Vec::len), Some(1), "{page}");
    assert_eq!(page["total"], 1, "{page}");
}

#[test]
fn a_payment_batch_prints_each_item_and_replays_its_key() {
    let (profile, client, invoice) = billed();
    let item = |amount: &str| {
        let allocations = json!([to_invoice(&text(&invoice["id"]), amount)]);
        let movement = movement(&client, "EUR", PAID_ON, amount, None, allocations);
        json!({"new": {"movement": movement}})
    };
    let request = json!({"items": [item("70.00"), item("70.00")]});
    let input = profile.input("batch", &request);
    let commit = [
        "batch",
        "payments",
        "commit",
        "--input",
        &input,
        "--idempotency-key",
        "batch-1",
    ];
    let token = profile.token(&commit);
    let confirm = [&commit[..], &["--confirm", &token]].concat();

    let printed = profile.printed(&confirm);

    assert_eq!(printed.lines().count(), 1, "{printed}");
    let report: Value = serde_json::from_str(&printed).unwrap();
    let items = &report["applied"]["items"];
    assert_eq!(
        [&items[0]["status"], &items[1]["status"]],
        ["applied", "failed"],
        "{report}"
    );
    assert!(items[1]["reason"].is_string(), "{report}");
    assert_eq!(profile.printed(&confirm), printed);
    assert_eq!(rows(&profile.answer(&["payments", "list"])).len(), 1);
}

#[test]
fn a_report_is_exported_to_stdout_as_csv_or_json() {
    let (profile, _, _) = billed();
    let export = [
        "finance",
        "export",
        "summary",
        "--from",
        "2026-01-01",
        "--to",
        "2026-03-31",
    ];

    let json_text = profile.printed(&[&export[..], &["--format", "json"]].concat());
    let csv = profile.printed(&[&export[..], &["--format", "csv"]].concat());

    let document: Value = serde_json::from_str(&json_text).unwrap();
    assert!(document.is_object(), "{json_text}");
    assert!(json_text.contains("100.00"), "{json_text}");
    assert!(csv.contains(",") && csv.contains("100.00"), "{csv}");
    assert_eq!(
        profile.failure(&[&export[..], &["--format", "table"]].concat()),
        usage()
    );
}

struct Quiet;

impl ProgressSink for Quiet {
    fn stage(&self, _: OperationStage) {}
}

/// The restored schema-4 archive of the compatibility tests, readable and
/// writable by the CLI.
fn restored_m3_archive() -> Profile {
    let archive =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/archives/v4-plain.zip");
    let profile = Profile::opened();
    let request = StageRestore {
        archive,
        identity: None,
    };
    let staged = profile
        .gui
        .stage_restore(request, &Quiet, &CancelToken::default())
        .unwrap();
    profile
        .gui
        .activate_restore(staged.id, UserConfirmed::by_owner(), &Quiet)
        .unwrap();
    profile.access(AccessMode::ReadWrite);
    profile
}

/// The listed row of a schema-3 record, by its code.
fn listed(profile: &Profile, noun: &str, code: &str) -> Value {
    let page = profile.answer(&[noun, "list"]);
    let found = rows(&page).iter().find(|row| row["id"]["code"] == code);
    found.unwrap_or_else(|| panic!("no {code}: {page}")).clone()
}

#[test]
fn a_legacy_invoice_is_listed_and_cannot_be_voided() {
    let profile = restored_m3_archive();
    let row = listed(&profile, "invoices", "IV-000001");
    let id = text(&row["id"]["id"]);
    let at = revision(&row);
    let before = profile.printed(&["invoices", "list"]);

    let void = [
        "invoices",
        "void",
        &id,
        "--expected-revision",
        &at,
        "--voided-on",
        "2026-12-01",
        "--reason",
        "Synthetic",
        "--dry-run",
    ];

    assert_eq!(
        profile.failure(&void),
        refusal(5, "RULE_VIOLATION", Some("LEGACY_READ_ONLY"))
    );
    assert_eq!(profile.printed(&["invoices", "list"]), before);
}

#[test]
fn a_listed_legacy_invoice_can_be_shown() {
    let profile = restored_m3_archive();
    let id = text(&listed(&profile, "invoices", "IV-000001")["id"]["id"]);

    let shown = profile.answer(&["invoices", "show", &id]);

    assert_eq!(shown["code"], "IV-000001", "{shown}");
}

#[test]
fn legacy_payments_are_listed_read_only_with_nothing_to_allocate() {
    let profile = restored_m3_archive();

    let first = listed(&profile, "payments", "PM-000001");
    let unknown_currency = listed(&profile, "payments", "PM-000003");

    assert_eq!(first["id"]["kind"], "legacy_payment", "{first}");
    assert_eq!(first["gross"]["value"]["amount"], "120.00", "{first}");
    assert_eq!(first["unallocated"]["amount"], "0.00", "{first}");
    assert_eq!(first["net"]["state"], "unavailable", "{first}");
    assert_eq!(
        unknown_currency["gross"]["state"], "unavailable",
        "{unknown_currency}"
    );
}

#[test]
fn a_legacy_payment_can_be_shown() {
    let profile = restored_m3_archive();
    // PM-000001 of tests/fixtures/schema/v4-rows.sql.
    let id = "f0000000000000000000000000000001";

    let shown = profile.answer(&["payments", "show", id]);

    assert_eq!(shown["code"], "PM-000001", "{shown}");
}
