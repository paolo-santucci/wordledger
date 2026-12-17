//! The document and template commands of the real binary on synthetic
//! profiles: exact bytes on stdout, stale plans, the missing validator,
//! regeneration and the access modes (FR-28, FR-30, FR-32, FR-35, NFR-M5-06).

mod finance_profile;

use finance_profile::{Profile, failure, refusal, revision, rows, run, text};
use serde_json::{Value, json};
use wl_backend_api::{
    AccessMode, ClientId, DocumentBackend, DocumentType, Language, RecordId, RenditionId,
    TemplateBackend, TemplateId,
};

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
    let commands: [&[&str]; 12] = [
        &["document", "list"],
        &["document", "get", UNKNOWN_ID],
        &["document", "verify", UNKNOWN_ID],
        &["document", "regenerate", UNKNOWN_ID, "--key", "k"],
        &["document", "export-pdf", UNKNOWN_ID],
        &["document", "export-bundle", UNKNOWN_ID],
        &["template", "list"],
        &["template", "variables", "invoice"],
        &["document", "preview", UNKNOWN_ID],
        &["issuer", "get"],
        &["template", "get", UNKNOWN_ID],
        &["template", "resolve", "--type", "invoice"],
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

/// The images of a PAM stream: width, height and the RGBA bytes of each.
fn images(stream: &[u8]) -> Vec<(u32, u32, Vec<u8>)> {
    let mut images = Vec::new();
    let mut rest = stream;
    while !rest.is_empty() {
        let end = rest
            .windows(7)
            .position(|part| part == b"ENDHDR\n")
            .unwrap()
            + 7;
        let header = std::str::from_utf8(&rest[..end]).unwrap();
        assert!(header.starts_with("P7\n"), "{header}");
        assert!(header.contains("TUPLTYPE RGB_ALPHA\n"), "{header}");
        let field = |name: &str| -> u32 {
            let line = header.lines().find_map(|line| line.strip_prefix(name));
            line.unwrap().trim().parse().unwrap()
        };
        let (width, height) = (field("WIDTH "), field("HEIGHT "));
        assert_eq!((field("DEPTH "), field("MAXVAL ")), (4, 255));
        let size = (width * height * 4) as usize;
        images.push((width, height, rest[end..end + size].to_vec()));
        rest = &rest[end + size..];
    }
    images
}

#[test]
fn fr_cli_01_preview_writes_the_pages_of_a_stored_document_to_a_pipe() {
    let (profile, _, original) = issued();

    let output = profile.run(&["document", "preview", &original]);
    let shown = profile.answer(&["document", "get", &original]);
    let metadata = profile.answer(&["document", "preview", &original, "--format", "json"]);

    assert!(output.status.success(), "{output:?}");
    assert!(output.stderr.is_empty(), "{output:?}");
    let pages = images(&output.stdout);
    assert_eq!(pages.len() as u64, shown["page_count"].as_u64().unwrap());
    assert_eq!(metadata["page_count"], shown["page_count"], "{metadata}");
    assert_eq!(metadata["pages"].as_array().unwrap().len(), pages.len());
    for ((width, height, rgba), described) in
        pages.iter().zip(metadata["pages"].as_array().unwrap())
    {
        assert_eq!(
            (described["width"].clone(), described["height"].clone()),
            ((*width).into(), (*height).into())
        );
        assert!(rgba.iter().any(|byte| *byte != 0));
        assert_eq!(text(&described["sha256"]).len(), 64);
    }
    assert!(!metadata.to_string().contains("rgba"));
}

#[test]
fn fr_cli_01_preview_refuses_a_path_option_and_a_page_past_the_end() {
    let (profile, _, original) = issued();

    for flag in ["--output", "--out", "--path", "--file"] {
        let refused = profile.failure(&["document", "preview", &original, flag, "x"]);
        assert_eq!(refused, refusal(2, "INVALID_REQUEST", None), "{flag}");
    }
    let past = profile.failure(&["document", "preview", &original, "--page", "99"]);

    assert_eq!(past.0, 5);
    assert!(!profile.path.join("x").exists());
}

#[test]
fn fr_cli_01_issuer_and_template_reads_equal_the_backend() {
    let profile = Profile::new();
    let client = profile.client(None);
    let client_id = ClientId(RecordId::parse(&client).unwrap());

    let issuer = profile.answer(&["issuer", "get"]);
    let page = profile.answer(&["template", "list"]);
    let row = rows(&page)
        .iter()
        .find(|row| row["doc_type"] == "invoice")
        .unwrap();
    let template = text(&row["id"]);
    let shown = profile.answer(&["template", "get", &template]);
    let resolved = profile.answer(&[
        "template", "resolve", "--type", "invoice", "--client", &client,
    ]);
    let default = profile.answer(&["template", "resolve", "--type", "invoice"]);

    let expected_issuer = backend_json(&profile.gui.issuer_get().unwrap());
    let id = TemplateId(RecordId::parse(&template).unwrap());
    let expected_template = backend_json(&profile.gui.template_get(id).unwrap());
    let language = Language::default();
    let by_client = profile
        .gui
        .template_resolve(DocumentType::Invoice, Some(client_id), language)
        .unwrap();
    let general = profile
        .gui
        .template_resolve(DocumentType::Invoice, None, language);
    assert_eq!(issuer, expected_issuer);
    assert_eq!(shown, expected_template);
    assert_eq!(resolved, backend_json(&by_client));
    assert_eq!(default, backend_json(&general.unwrap()));
}

fn backend_json(value: &impl wl_backend_api::Serialize) -> Value {
    serde_json::to_value(value).unwrap()
}
