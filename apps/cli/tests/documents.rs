//! The document and template commands of the real binary on synthetic
//! profiles: exact bytes on stdout, stale plans, the missing validator,
//! regeneration and the access modes (FR-28, FR-30, FR-32, FR-35, NFR-M5-06).

mod finance_profile;

use finance_profile::{Profile, failure, refusal, revision, rows, run, text};
use serde_json::{Value, json};
use wl_backend_api::{AccessMode, DocumentBackend, RecordId, RenditionId};

const UNKNOWN_ID: &str = "000000000000000000000000000000aa";

/// An issued invoice and the id of its original.
fn issued() -> (Profile, String, String) {
    let profile = Profile::new();
    let client = profile.client(None);
    let invoice = profile.invoice(&client, "EUR", "100.00", "2026-01-10", None);
    let invoice = text(&invoice["id"]);
    let record = format!("invoice:{invoice}");
    let page = profile.answer(&["document", "list", "--record", &record]);
    let original = text(&rows(&page)[0]["id"]);
    (profile, invoice, original)
}

fn rendition(id: &str) -> RenditionId {
    RenditionId(RecordId::parse(id).unwrap())
}

/// The stdout of an export that succeeds.
fn exported(profile: &Profile, command: &str, id: &str) -> Vec<u8> {
    let output = profile.run(&["document", command, id]);
    assert!(output.status.success(), "{command} {output:?}");
    assert!(output.stderr.is_empty(), "{command} {output:?}");
    output.stdout
}

/// A draft invoice and the arguments that issue it, without the document
/// options.
fn issuable(profile: &Profile) -> (String, [String; 7]) {
    let client = profile.client(None);
    let job = profile.completed_job(&client, "EUR", "100.00");
    let draft = profile.draft(&client, "EUR", &[&job], json!([]));
    let id = text(&draft["id"]);
    let issue = [
        "invoices",
        "issue",
        &id,
        "--expected-revision",
        &revision(&draft),
        "--issue-on",
        "2027-01-10",
    ]
    .map(str::to_owned);
    (id, issue)
}

fn with<'a>(command: &'a [impl AsRef<str>], options: &[&'a str]) -> Vec<&'a str> {
    command
        .iter()
        .map(AsRef::as_ref)
        .chain(options.iter().copied())
        .collect()
}

#[test]
fn fr_tpl_17_export_to_pipe_gives_exact_bytes() {
    let (profile, _, original) = issued();

    let pdf = exported(&profile, "export-pdf", &original);
    let bundle = exported(&profile, "export-bundle", &original);

    let stored = profile.gui.document_export_pdf(rendition(&original));
    assert_eq!(pdf, stored.unwrap().bytes);
    assert!(pdf.starts_with(b"%PDF-"));
    let packed = profile.gui.document_export_bundle(rendition(&original));
    assert_eq!(bundle, packed.unwrap().bytes);
    assert!(bundle.starts_with(b"PK"));
}

#[test]
fn fr_tpl_15_confirm_with_other_options_is_a_stale_plan() {
    let profile = Profile::new();
    let (id, issue) = issuable(&profile);
    let planned = with(&issue, &["--ordinary-pdf", "--language", "en"]);
    let token = profile.token(&planned);

    let other = with(
        &issue,
        &["--ordinary-pdf", "--language", "it", "--confirm", &token],
    );

    assert_eq!(profile.failure(&other), refusal(6, "PLAN_STALE", None));
    assert_eq!(
        profile.answer(&["invoices", "show", &id])["status"],
        "draft"
    );
}

#[test]
fn fr_tpl_11_an_archival_issue_without_a_validator_is_refused() {
    let profile = Profile::new();
    let (id, issue) = issuable(&profile);
    let archival = with(&issue, &["--language", "en"]);
    let token = profile.token(&archival);

    let confirm = with(&archival, &["--confirm", &token]);
    let (exit, code, _) = profile.failure(&confirm);

    assert_eq!((exit, code.as_str()), (5, "VALIDATION_UNAVAILABLE"));
    assert_eq!(
        profile.answer(&["invoices", "show", &id])["status"],
        "draft"
    );
}

#[test]
fn fr_tpl_12_regeneration_adds_a_rendition_and_keeps_the_original() {
    let (profile, _, original) = issued();
    let before = exported(&profile, "export-pdf", &original);
    let regenerate = [
        "document",
        "regenerate",
        &original,
        "--language",
        "it",
        "--format",
        "pdf",
        "--key",
        "again-1",
    ];

    let made = profile.answer(&regenerate);
    let replayed = profile.answer(&regenerate);

    assert_eq!(made["role"], "regeneration", "{made}");
    assert_eq!(made["language"], "It", "{made}");
    assert_eq!(made["format"], "pdf", "{made}");
    assert_eq!(replayed["id"], made["id"]);
    assert_eq!(rows(&profile.answer(&["document", "list"])).len(), 2);
    assert_eq!(exported(&profile, "export-pdf", &original), before);
    let shown = profile.answer(&["document", "get", &original]);
    assert_eq!(shown["role"], "original", "{shown}");
    let report = profile.answer(&["document", "verify", &original]);
    assert_eq!(report["state"], "intact", "{report}");
}

#[test]
fn templates_are_listed_and_their_variables_shown() {
    let profile = Profile::new();

    let page = profile.answer(&["template", "list"]);
    let variables = profile.answer(&["template", "variables", "invoice"]);

    let invoice = |row: &Value| row["doc_type"] == "invoice";
    assert!(rows(&page).iter().any(invoice), "{page}");
    assert_eq!(variables["doc_type"], "invoice", "{variables}");
    assert!(!variables["variables"].as_array().unwrap().is_empty());
}

#[test]
fn nfr_m5_06_a_read_only_cli_reads_and_exports_and_cannot_regenerate() {
    let (profile, _, original) = issued();
    profile.access(AccessMode::ReadOnly);

    let pdf = exported(&profile, "export-pdf", &original);
    let refused = profile.failure(&["document", "regenerate", &original, "--key", "denied-1"]);

    assert!(pdf.starts_with(b"%PDF-"));
    assert_eq!(refused, refusal(3, "ACCESS_DENIED", None));
    assert_eq!(rows(&profile.answer(&["document", "list"])).len(), 1);
}

#[test]
fn nfr_m5_06_a_disabled_cli_reads_no_document_or_template() {
    let (name, path) = Profile::untouched();
    let commands: [&[&str]; 8] = [
        &["document", "list"],
        &["document", "get", UNKNOWN_ID],
        &["document", "verify", UNKNOWN_ID],
        &["document", "regenerate", UNKNOWN_ID, "--key", "k"],
        &["document", "export-pdf", UNKNOWN_ID],
        &["document", "export-bundle", UNKNOWN_ID],
        &["template", "list"],
        &["template", "variables", "invoice"],
    ];

    for command in commands {
        assert_eq!(
            failure(command, run(&name, command)),
            refusal(3, "ACCESS_DENIED", None)
        );
    }

    let created = std::fs::read_dir(&path).unwrap().count();
    let _ = std::fs::remove_dir_all(&path);
    assert_eq!(created, 0);
}
