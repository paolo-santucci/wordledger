//! The M5 additions to the contract: registry rows, snapshot schemas, request
//! strictness and error codes (SP-spec M5 5.1.1-5.1.5).

use std::collections::{BTreeSet, HashSet};
use std::fmt::Debug;
use std::path::PathBuf;

use serde::de::DeserializeOwned;
use serde_json::{Value, json};
use wl_backend_api::snapshot::{self, SCHEMA_MAJOR};
use wl_backend_api::*;

use CapabilityClass as C;
use Exposure as E;
use RevisionRule as R;

/// Codes, class, CLI exposure, revision rule, keyed.
#[rustfmt::skip]
const M5: &[(&str, C, E, R, bool)] = &[
    ("document.list document.get document.verify template.list template.variables",
      C::Read, E::Read, R::None, false),
    ("document.preview issuer.get template.get template.resolve", C::Read, E::Hidden, R::None, false),
    ("document.export_pdf document.export_bundle", C::Export, E::Read, R::None, false),
    ("document.regenerate", C::Write, E::Write, R::None, true),
    ("document.generate", C::Write, E::Hidden, R::None, true),
    ("document.capture_facts", C::Financial, E::Hidden, R::Expected, true),
    ("document.open document.print file.open validator.status template.highlight template.check \
      template.draft_file_get files.list file.get folders.get folder_template.list \
      file_incident.list", C::Read, E::Hidden, R::None, false),
    ("document.save_as template.export", C::Export, E::Hidden, R::None, false),
    ("template.derive template.customize template.import legacy.catalogue legacy.map",
      C::Write, E::Hidden, R::None, false),
    ("template.draft_file_put template.checkout template.reload template.promote \
      template.discard_draft", C::Write, E::Hidden, R::Expected, false),
    ("template.set_default issuer.save folder_template.save", C::Admin, E::Hidden, R::Expected, false),
    ("validator.set business_root.set", C::Admin, E::Hidden, R::None, false),
    ("folders.ensure folder.adopt files.associate files.rescan files.reconcile",
      C::Write, E::Hidden, R::None, false),
    ("file.remove_reference file.set_backup_inclusion file.restore_working_copy",
      C::Write, E::Hidden, R::Expected, false),
    ("file.delete relocation.cleanup", C::Destructive, E::Hidden, R::Expected, false),
    ("relocation.run folders.bulk_rename", C::Maintenance, E::Hidden, R::None, true),
    ("files.recover files.sweep_orphans", C::Maintenance, E::Hidden, R::None, false),
];

#[test]
fn nfr03_every_new_operation_is_classified() {
    let mut listed = BTreeSet::new();
    for &(group, class, cli, revision, keyed) in M5 {
        for code in group.split_whitespace() {
            let operation = OperationId::ALL.iter().find(|op| op.code() == code);
            let spec = operation
                .unwrap_or_else(|| panic!("no operation {code}"))
                .spec();
            assert_eq!(
                (
                    spec.capability,
                    spec.cli,
                    spec.mcp,
                    spec.revision,
                    spec.keyed
                ),
                (class, cli, E::Hidden, revision, keyed),
                "{code}"
            );
            assert!(spec.mcp_fields.is_empty(), "{code}");
            assert!(listed.insert(code), "{code} is listed twice");
        }
    }
    let sources = [
        include_str!("../src/documents.rs"),
        include_str!("../src/templates.rs"),
        include_str!("../src/files.rs"),
    ]
    .concat();
    let named: BTreeSet<&str> = sources
        .lines()
        .filter_map(|line| line.trim().strip_prefix("/// `OperationId::"))
        .filter_map(|rest| rest.split_once('`').map(|(name, _)| name))
        .collect();
    let classified: BTreeSet<String> = OperationId::ALL
        .iter()
        .filter(|op| listed.contains(op.code()))
        .map(|op| format!("{op:?}"))
        .collect();
    assert_eq!(classified.len(), listed.len());
    assert_eq!(
        named
            .iter()
            .map(|n| (*n).to_owned())
            .collect::<BTreeSet<_>>(),
        classified
    );
}

#[test]
fn nfr03_issue_and_regeneration_fields_are_declared() {
    let fields = |code: &str| -> BTreeSet<&str> {
        let operation = OperationId::ALL
            .iter()
            .find(|op| op.code() == code)
            .unwrap();
        operation
            .spec()
            .cli_fields
            .iter()
            .map(|f| f.code())
            .collect()
    };
    for code in ["invoice.issue", "credit_note.issue"] {
        let found = fields(code);
        for field in ["document.template", "document.language", "document.format"] {
            assert!(found.contains(field), "{code} {field}");
        }
    }
    assert_eq!(
        fields("document.regenerate"),
        BTreeSet::from([
            "regenerate.template",
            "regenerate.language",
            "regenerate.format"
        ])
    );
}

fn schema_directory() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../templates/schema")
}

/// Compares a committed file with the generated text. `WL_BLESS_SCHEMA=1`
/// rewrites it instead.
fn assert_committed(name: &str, generated: &str) {
    let path = schema_directory().join(name);
    if std::env::var_os("WL_BLESS_SCHEMA").is_some() {
        std::fs::create_dir_all(schema_directory()).unwrap();
        std::fs::write(&path, generated).unwrap();
    }
    let committed = std::fs::read_to_string(&path).unwrap_or_default();
    assert!(
        committed == generated,
        "{name} is stale: regenerate with WL_BLESS_SCHEMA=1"
    );
}

fn money(amount: Value) -> Value {
    json!({ "amount": amount, "currency": "EUR", "display": "100,00 €" })
}

fn invoice(amount: Value, major: u32) -> Value {
    json!({
        "schema": { "type": "invoice", "major": major }, "formatter": 1,
        "document": { "language": "it", "draft": false, "number": "2026/0001",
            "issue_on": "2026-12-14", "due_on": null,
            "display": { "issue_on": "14 dicembre 2026" } },
        "issuer": { "legal_name": "Example", "address": "Via Roma 1" },
        "client": { "name": "Client" },
        "lines": [ { "position": 1, "description": "Words", "quantity": "1250", "unit": "parole",
            "rate": "0.08", "amount": money(amount) } ],
        "components": [],
        "totals": { "net": money(json!("100.00")), "tax_total": money(json!("0.00")),
            "total": money(json!("100.00")), "base_total": null },
        "fx": null, "payment_terms_days": 30
    })
}

fn refusal(value: Value) -> String {
    snapshot::validate(DocumentType::Invoice, value)
        .expect_err("refused")
        .path
}

#[test]
fn fr_tpl_04_schemas_match_dtos() {
    for doc_type in DocumentType::ALL {
        let name = format!("{}.v{SCHEMA_MAJOR}.json", doc_type.code());
        let generated = snapshot::json_schema(doc_type);
        serde_json::from_str::<Value>(&generated).expect("JSON");
        assert_committed(&name, &generated);
    }
    assert_committed("variables.md", &snapshot::variable_reference_markdown());
    assert_eq!(DocumentType::ALL.len(), 9);

    let good = invoice(json!("100.00"), 1);
    snapshot::validate(DocumentType::Invoice, good.clone()).expect("valid");
    serde_json::from_value::<snapshot::InvoiceSnapshot>(good.clone()).expect("typed");

    assert_eq!(refusal(invoice(json!(100), 1)), "lines[0].amount.amount");
    assert_eq!(refusal(invoice(json!(100.5), 1)), "lines[0].amount.amount");
    assert_eq!(refusal(invoice(json!("1e3"), 1)), "lines[0].amount.amount");
    assert_eq!(refusal(invoice(json!("100.00"), 2)), "schema.major");
    let mut missing = good.clone();
    missing["issuer"]
        .as_object_mut()
        .unwrap()
        .remove("legal_name");
    assert_eq!(refusal(missing), "issuer.legal_name");
    let mut extra = good;
    extra["totals"]["extra"] = json!(1);
    assert_eq!(refusal(extra), "totals.extra");
}

#[test]
fn fr_tpl_04_variable_reference_names_every_schema_path() {
    let reference = snapshot::variable_reference(DocumentType::Invoice);
    let paths: HashSet<&str> = reference
        .variables
        .iter()
        .map(|v| v.path.as_str())
        .collect();
    assert!(paths.contains("lines[].amount.display"));
    assert!(paths.contains("schema.major"));
}

fn refuses_unknown<T: DeserializeOwned + Debug>(valid: Value) {
    serde_json::from_value::<T>(valid.clone()).expect("the request is accepted");
    let mut extended = valid;
    extended["unknown"] = json!(true);
    serde_json::from_value::<T>(extended).expect_err("an unknown field is refused");
}

#[test]
fn fr_tpl_04_new_dtos_refuse_unknown_fields() {
    let id = "000000000000000000000000000000aa";
    let record = json!({ "kind": "invoice", "id": id });
    refuses_unknown::<IssueDocumentOptions>(json!({}));
    refuses_unknown::<DocumentQuery>(json!({}));
    refuses_unknown::<GenerateDocument>(json!({
        "record": record, "doc_type": "price_list", "language": "it", "format": "pdf"
    }));
    refuses_unknown::<Regenerate>(json!({}));
    refuses_unknown::<IssuerInput>(json!({ "legal_name": "A", "address": "B" }));
    refuses_unknown::<CaptureFacts>(json!({
        "issuer": { "legal_name": "A", "address": "B" }, "language": "en"
    }));
    refuses_unknown::<PreviewRequest>(json!({
        "source": { "sample": "invoice" }, "language": "it",
        "first_page": 0, "last_page": 0, "pixels_per_pt": "1"
    }));
    refuses_unknown::<TemplateQuery>(json!({}));
    refuses_unknown::<FileChoice>(json!({ "path": "main.typ", "keep": "disk" }));
    refuses_unknown::<DefaultChoice>(json!({ "template": id }));
    refuses_unknown::<FileQuery>(json!({}));
    refuses_unknown::<IncidentQuery>(json!({}));
    refuses_unknown::<FolderTemplateInput>(json!({ "name_pattern": "{code}", "subfolders": [] }));
    refuses_unknown::<BulkRename>(json!({ "kind": "job", "name_pattern": "{code}" }));
    // A host path never arrives as JSON.
    serde_json::from_value::<IssuerInput>(
        json!({ "legal_name": "A", "address": "B", "logo": "/etc/logo.png" }),
    )
    .expect_err("refused");
}

#[test]
fn fr_tpl_04_default_issue_options_leave_the_request_as_it_was() {
    let request: IssueCreditNote =
        serde_json::from_value(json!({ "issue_on": "2027-01-10" })).unwrap();
    assert_eq!(request.document, IssueDocumentOptions::default());
    assert_eq!(request.document.format, ArchiveChoice::PdfA2u);
    assert_eq!(
        serde_json::to_value(&request).unwrap(),
        json!({ "issue_on": "2027-01-10" })
    );
    assert_eq!(request.fields(), vec![FieldId::CreditNoteIssueOn]);
}

#[test]
fn nfr03_every_new_error_code_serialises_without_a_host_path() {
    use BackendError as B;
    let errors = [
        (
            B::IssuerIncomplete(IssuerGaps {
                legal_name: true,
                address: true,
            }),
            "ISSUER_INCOMPLETE",
        ),
        (B::DocumentLanguageRequired, "DOCUMENT_LANGUAGE_REQUIRED"),
        (B::TemplateDefaultMissing, "TEMPLATE_DEFAULT_MISSING"),
        (
            B::TemplateIncompatible(Incompatibility::Language),
            "TEMPLATE_INCOMPATIBLE",
        ),
        (B::TemplateImmutable, "TEMPLATE_IMMUTABLE"),
        (B::TemplateBuiltin, "TEMPLATE_BUILTIN"),
        (B::TemplateInvalid, "TEMPLATE_INVALID"),
        (B::DraftConflict, "DRAFT_CONFLICT"),
        (B::ImportTooLarge, "IMPORT_TOO_LARGE"),
        (B::ImportUnsafeEntry, "IMPORT_UNSAFE_ENTRY"),
        (B::RenderFailed, "RENDER_FAILED"),
        (B::RenderDenied(RenderDenial::Plugin), "RENDER_DENIED"),
        (B::RenderLimit(RenderLimitKind::Pages), "RENDER_LIMIT"),
        (B::PdfValidationFailed, "VALIDATION_FAILED"),
        (
            B::ValidationUnavailable(ValidatorProblem::NotConfigured),
            "VALIDATION_UNAVAILABLE",
        ),
        (B::FactsMissing, "FACTS_MISSING"),
        (B::NumberRace, "NUMBER_RACE"),
        (B::OriginalExists, "ORIGINAL_EXISTS"),
        (B::PathUnsafe(UnsafePathReason::Traversal), "PATH_UNSAFE"),
        (B::PathLinkEscape, "PATH_LINK_ESCAPE"),
        (B::PathCaseCollision, "PATH_CASE_COLLISION"),
        (B::PathTooLong, "PATH_TOO_LONG"),
        (B::PathOutsideRoot, "PATH_OUTSIDE_ROOT"),
        (B::BusinessRootNotSet, "BUSINESS_ROOT_NOT_SET"),
        (B::BusinessRootUnavailable, "BUSINESS_ROOT_UNAVAILABLE"),
        (B::FileProtected, "FILE_PROTECTED"),
        (B::FileMissing, "FILE_MISSING"),
        (
            B::PermanentDeleteNotConfirmed,
            "PERMANENT_DELETE_NOT_CONFIRMED",
        ),
        (B::FsOperationPending, "FS_OPERATION_PENDING"),
        (B::StdoutIsTerminal, "STDOUT_IS_TERMINAL"),
    ];
    for (error, code) in errors {
        assert_eq!(error.code(), code);
        assert_eq!(error.to_string(), code);
        let reason = error.reason_code().unwrap_or_default();
        assert!(
            reason
                .bytes()
                .all(|b| b.is_ascii_uppercase() || b == b'_' || b.is_ascii_digit())
        );
    }
    // A chosen path does not show through the debug form either.
    let chosen = UserChosenPath::new(PathBuf::from("/home/someone/secret"));
    assert!(!format!("{chosen:?}").contains("secret"));
}

#[test]
fn the_m5_traits_are_object_safe() {
    fn object(
        _: Option<&dyn DocumentBackend>,
        _: Option<&dyn DocumentSettingsAdmin>,
        _: Option<&dyn TemplateBackend>,
        _: Option<&dyn TemplateAdmin>,
        _: Option<&dyn FileBackend>,
        _: Option<&dyn FileAdmin>,
    ) {
    }
    object(None, None, None, None, None, None);
    assert_eq!(CONTRACT_VERSION, 3);
}
