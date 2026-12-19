//! Knowledgebase and structured import/export: the typed contract and its
//! registry rows (FR-69..FR-77, NFR-M6-06).

use std::collections::BTreeSet;
use std::path::PathBuf;

use wl_backend_api::registry::mcp_class_ok;
use wl_backend_api::{
    AccessMode, ArticleBlock, ArticleId, ArticleView, BackendError, CapabilityClass as C,
    DateOrder, ErrorCode, ExportQuery, ExportRecords, Exposure as E, FieldError, FieldId,
    FieldMapping, FieldReason, Fields, ImportRequest, ImportRunId, ImportRunReport, ImportScenario,
    ImportSource, Inline, Keep, KnowledgeAdmin, KnowledgeBackend, MAX_ARTICLE_BODY_BYTES,
    MAX_IMPORT_BYTES, MappingProblem, NumberLocale, OperationId, RecordId, RequestProblem,
    RevisionRule, RowProblem, SaveArticle, TabularFormat, TransferBackend, UserChosenPath,
};

fn id(byte: u8) -> RecordId {
    RecordId::from_bytes([byte; 16])
}

fn operation(code: &str) -> OperationId {
    *OperationId::ALL
        .iter()
        .find(|operation| operation.code() == code)
        .unwrap_or_else(|| panic!("no operation {code}"))
}

fn spec_of(code: &str) -> (C, E, E, RevisionRule, bool) {
    let spec = operation(code).spec();
    (
        spec.capability,
        spec.cli,
        spec.mcp,
        spec.revision,
        spec.keyed,
    )
}

fn field_codes(code: &str) -> BTreeSet<&'static str> {
    operation(code)
        .spec()
        .cli_fields
        .iter()
        .map(|field| field.code())
        .collect()
}

const REQUEST: &str = r#"{
    "scenario": "clients",
    "format": "csv",
    "source": {"inline": [78, 97, 109, 101]},
    "mapping": [{"column": "Name", "target": "name"}],
    "numbers": {"decimal": ",", "group": "."},
    "dates": "dmy",
    "idempotency_key": "import-1"
}"#;

fn request() -> ImportRequest {
    serde_json::from_str(REQUEST).expect("an import request")
}

fn validation(field: FieldId, reason: FieldReason) -> Result<(), BackendError> {
    Err(BackendError::Validation(FieldError { field, reason }))
}

fn article(title: &str, body: &str) -> SaveArticle {
    SaveArticle {
        id: None,
        expected_revision: None,
        parent: None,
        title: title.to_owned(),
        body: body.to_owned(),
    }
}

#[test]
fn fr_other_04_contract() {
    // The request is bytes and a mapping; a path is not a field of it.
    assert_eq!(request().scenario, ImportScenario::Clients);
    let with_path = REQUEST.replacen('{', r#"{"path": "/etc/passwd","#, 1);
    assert!(serde_json::from_str::<ImportRequest>(&with_path).is_err());
    let nested = REQUEST.replace(
        r#""inline": [78, 97, 109, 101]"#,
        r#""path": "/etc/passwd""#,
    );
    assert!(serde_json::from_str::<ImportRequest>(&nested).is_err());

    // A chosen path cannot be read from JSON, whatever its shape.
    for text in [
        r#"{"chosen": "/tmp/file.csv"}"#,
        r#"{"chosen": {"path": "/tmp/file.csv"}}"#,
        r#"{"Chosen": "/tmp/file.csv"}"#,
    ] {
        assert!(
            serde_json::from_str::<ImportSource>(text).is_err(),
            "{text}"
        );
    }
    let chosen = ImportSource::Chosen(UserChosenPath::new(PathBuf::from("/tmp/secret.csv")));
    assert!(!format!("{chosen:?}").contains("secret"));
    assert!(matches!(request().source, ImportSource::Inline(bytes) if bytes == b"Name"));

    // export.records is an Export: the command line reads it, MCP never does.
    assert_eq!(
        spec_of("export.records"),
        (C::Export, E::Read, E::Hidden, RevisionRule::None, false)
    );
    for mode in [
        AccessMode::Disabled,
        AccessMode::ReadOnly,
        AccessMode::ReadWrite,
    ] {
        assert!(!operation("export.records").spec().mcp.permits(mode));
    }
    // A dry run and a read of a run are plain reads of the command line.
    for code in ["import.dry_run", "import.get"] {
        assert_eq!(
            spec_of(code),
            (C::Read, E::Read, E::Hidden, RevisionRule::None, false),
            "{code}"
        );
    }
    // A run is keyed, confirmed on the command line and never offered to MCP.
    assert_eq!(
        spec_of("import.run"),
        (
            C::Maintenance,
            E::Confirm,
            E::Hidden,
            RevisionRule::None,
            true
        )
    );
    assert_eq!(
        field_codes("import.run"),
        BTreeSet::from(["import.scenario", "import.mapping", "import.locale"])
    );
    assert!(mcp_class_ok(OperationId::TABLE));

    // The unsafe-entry code is a stable string, in an error and in a row report.
    assert_eq!(
        BackendError::ImportUnsafeEntry.code(),
        "IMPORT_UNSAFE_ENTRY"
    );
    let code =
        serde_json::to_string(&ErrorCode::of(BackendError::ImportUnsafeEntry)).expect("a code");
    assert_eq!(code, r#""IMPORT_UNSAFE_ENTRY""#);
}

#[test]
fn fr_other_04_error_codes() {
    assert_eq!(
        BackendError::ImportEncodingUnsupported.code(),
        "IMPORT_ENCODING_UNSUPPORTED"
    );
    let mapping = BackendError::ImportMappingInvalid(MappingProblem::DuplicateTarget);
    assert_eq!(mapping.code(), "IMPORT_MAPPING_INVALID");
    assert_eq!(mapping.reason_code(), Some("DUPLICATE_TARGET"));
    assert_eq!(
        BackendError::ImportMappingInvalid(MappingProblem::UnknownColumn).reason_code(),
        Some("UNKNOWN_COLUMN")
    );
    assert_eq!(
        BackendError::ImportMappingInvalid(MappingProblem::UnknownTarget).reason_code(),
        Some("UNKNOWN_TARGET")
    );
    // Ambiguity is a row code only: no BackendError carries it.
    let ambiguous = serde_json::to_string(&ErrorCode::import_ambiguous_value()).expect("a code");
    assert_eq!(ambiguous, r#""IMPORT_AMBIGUOUS_VALUE""#);
}

#[test]
fn fr_other_04_row_report_holds_no_cell_value() {
    let report = ImportRunReport {
        run: Some(ImportRunId(id(7))),
        rows: 3,
        valid: 1,
        rejected: vec![RowProblem {
            row: 2,
            column: "Amount".to_owned(),
            code: ErrorCode::import_ambiguous_value(),
        }],
        created: 0,
        skipped_done: 0,
    };
    let json = serde_json::to_value(&report).expect("a report");
    let row = &json["rejected"][0];
    let keys: BTreeSet<&str> = row
        .as_object()
        .expect("an object")
        .keys()
        .map(String::as_str)
        .collect();
    assert_eq!(keys, BTreeSet::from(["row", "column", "code"]));
    assert_eq!(json["run"], "07".repeat(16));
}

#[test]
fn fr_other_04_import_request_validation() {
    assert_eq!(request().validate(), Ok(()));
    assert_eq!(request().validate_run(), Ok(()));
    assert_eq!(
        request()
            .fields()
            .iter()
            .map(|f| f.code())
            .collect::<BTreeSet<_>>(),
        BTreeSet::from(["import.scenario", "import.mapping", "import.locale"])
    );

    // A run names its key; a dry run does not need one.
    let mut keyless = request();
    keyless.idempotency_key = None;
    assert_eq!(keyless.validate(), Ok(()));
    assert_eq!(
        keyless.validate_run(),
        Err(BackendError::InvalidRequest(RequestProblem::IdempotencyKey))
    );

    // The largest file is accepted, one byte more is IMPORT_TOO_LARGE.
    let mut big = request();
    big.source = ImportSource::Inline(vec![0; MAX_IMPORT_BYTES]);
    assert_eq!(big.validate(), Ok(()));
    big.source = ImportSource::Inline(vec![0; MAX_IMPORT_BYTES + 1]);
    assert_eq!(big.validate(), Err(BackendError::ImportTooLarge));

    // One target is written once.
    let mut twice = request();
    twice.mapping.push(FieldMapping {
        column: "Company".to_owned(),
        target: "name".to_owned(),
    });
    assert_eq!(
        twice.validate(),
        Err(BackendError::ImportMappingInvalid(
            MappingProblem::DuplicateTarget
        ))
    );
    let mut none = request();
    none.mapping.clear();
    assert_eq!(
        none.validate(),
        validation(FieldId::ImportMapping, FieldReason::Required)
    );

    // The separators are the ones the spec lists, and they differ.
    let locale = |decimal: char, group: Option<char>| NumberLocale { decimal, group };
    for good in [
        locale('.', None),
        locale(',', Some('.')),
        locale('.', Some(',')),
        locale(',', Some(' ')),
        locale(',', Some('\u{a0}')),
    ] {
        assert_eq!(good.validate(), Ok(()), "{good:?}");
    }
    for bad in [
        locale(';', None),
        locale('.', Some('.')),
        locale(',', Some('x')),
    ] {
        assert_eq!(
            bad.validate(),
            validation(FieldId::ImportLocale, FieldReason::Malformed),
            "{bad:?}"
        );
    }

    // The order of the date parts is chosen, never defaulted.
    let without_order = REQUEST.replace(r#""dates": "dmy","#, "");
    assert!(serde_json::from_str::<ImportRequest>(&without_order).is_err());
    let order: DateOrder = serde_json::from_str(r#""ymd""#).expect("an order");
    assert_eq!(order, DateOrder::Ymd);
    assert!(TabularFormat::Xlsx != TabularFormat::Csv);
}

#[test]
fn fr_other_04_export_request() {
    let parsed: ExportRecords = serde_json::from_str(
        r#"{"format":"xlsx","query":{"module":"jobs"},"columns":["code","deadline_at"]}"#,
    )
    .expect("an export request");
    assert_eq!(parsed.format, TabularFormat::Xlsx);
    assert_eq!(parsed.query.module_code(), "jobs");
    assert!(matches!(parsed.query, ExportQuery::Jobs(_)));
    assert_eq!(parsed.validate(), Ok(()));
    for bad in [
        r#"{"format":"csv","query":{"module":"jobs","sql":"1"},"columns":[]}"#,
        r#"{"format":"csv","query":{"module":"mail_accounts"},"columns":[]}"#,
        r#"{"format":"csv","query":{"module":"jobs"},"columns":[],"path":"/tmp/x"}"#,
        r#"{"format":"pdf","query":{"module":"jobs"},"columns":[]}"#,
    ] {
        assert!(serde_json::from_str::<ExportRecords>(bad).is_err(), "{bad}");
    }
    let twice: ExportRecords = serde_json::from_str(
        r#"{"format":"csv","query":{"module":"clients"},"columns":["code","code"]}"#,
    )
    .expect("an export request");
    assert_eq!(twice.validate(), Err(BackendError::InvalidValue));
}

#[test]
fn fr_other_03_kb_contract() {
    // Reads and a save are open to both interfaces.
    for code in ["kb.list", "kb.get"] {
        assert_eq!(
            spec_of(code),
            (C::Read, E::Read, E::Read, RevisionRule::None, false),
            "{code}"
        );
    }
    assert_eq!(
        spec_of("kb.save"),
        (C::Write, E::Write, E::Write, RevisionRule::Expected, false)
    );
    assert_eq!(
        field_codes("kb.save"),
        BTreeSet::from(["kb.parent", "kb.title", "kb.body"])
    );
    // A deletion is confirmed on the command line and never offered to MCP.
    assert_eq!(
        spec_of("kb.delete"),
        (
            C::Destructive,
            E::Confirm,
            E::Hidden,
            RevisionRule::Expected,
            false
        )
    );
    // Resolving a conflict and attaching a file are the app's alone.
    for code in ["kb.resolve_conflict", "kb.attach"] {
        assert_eq!(
            spec_of(code),
            (
                C::Write,
                E::Hidden,
                E::Hidden,
                RevisionRule::Expected,
                false
            ),
            "{code}"
        );
        assert!(field_codes(code).is_empty(), "{code}");
    }
}

#[test]
fn fr_other_03_save_article_limits() {
    assert_eq!(article("Rates", "").validate(), Ok(()));
    assert_eq!(article(&"x".repeat(200), "").validate(), Ok(()));
    assert_eq!(
        article(&"x".repeat(201), "").validate(),
        validation(FieldId::KbTitle, FieldReason::TooLong)
    );
    assert_eq!(
        article("   ", "").validate(),
        validation(FieldId::KbTitle, FieldReason::Required)
    );
    assert_eq!(
        article("Rates", &"x".repeat(MAX_ARTICLE_BODY_BYTES)).validate(),
        Ok(())
    );
    assert_eq!(
        article("Rates", &"x".repeat(MAX_ARTICLE_BODY_BYTES + 1)).validate(),
        validation(FieldId::KbBody, FieldReason::TooLong)
    );
    // An id and its revision go together.
    let mut half = article("Rates", "");
    half.id = Some(ArticleId(id(1)));
    assert_eq!(half.validate(), Err(BackendError::InvalidValue));
    half.expected_revision = Some(3);
    assert_eq!(half.validate(), Ok(()));
    let reported: BTreeSet<_> = half.fields().iter().map(|f| f.code()).collect();
    assert_eq!(reported, BTreeSet::from(["kb.title", "kb.body"]));

    let parsed: SaveArticle = serde_json::from_str(&format!(
        r#"{{"parent":"{}","title":"A","body":"b"}}"#,
        "04".repeat(16)
    ))
    .expect("an article");
    assert_eq!(parsed.parent, Some(ArticleId(id(4))));
    assert!(serde_json::from_str::<SaveArticle>(r#"{"title":"A","body":"b","path":"x"}"#).is_err());
}

#[test]
fn fr_other_03_article_view_wire_shape() {
    let view = ArticleView {
        id: ArticleId(id(2)),
        revision: 1,
        parent: None,
        title: "T".to_owned(),
        source: "# T".to_owned(),
        blocks: vec![
            ArticleBlock::Heading {
                level: 1,
                text: "T".to_owned(),
            },
            ArticleBlock::Paragraph(vec![Inline::Link {
                text: "x".to_owned(),
                target: "javascript:alert(1)".to_owned(),
            }]),
            ArticleBlock::Rule,
        ],
        attachments: Vec::new(),
        external_edit: false,
    };
    let json = serde_json::to_value(&view).expect("a view");
    assert_eq!(json["blocks"][0]["heading"]["level"], 1);
    assert_eq!(json["blocks"][2], "rule");
    assert_eq!(json["external_edit"], false);
}

#[test]
fn fr_other_03_traits_are_object_safe() {
    fn knowledge(_: &dyn KnowledgeBackend) {}
    fn transfer(_: &dyn TransferBackend) {}
    fn admin(_: &dyn KnowledgeAdmin) {}
    let _ = (knowledge, transfer, admin);
    assert_ne!(Keep::Disk, Keep::App);
}

#[test]
fn fr_other_03_error_codes() {
    assert_eq!(BackendError::KbExternalEdit.code(), "KB_EXTERNAL_EDIT");
    assert_eq!(BackendError::KbTitleTaken.code(), "KB_TITLE_TAKEN");
}
