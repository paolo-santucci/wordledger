//! The TO3000 migration contract: typed requests, registry rows and error codes
//! (FR-90..FR-96, NFR-M6-14).

use std::collections::BTreeSet;
use std::path::PathBuf;

use wl_backend_api::registry::mcp_class_ok;
use wl_backend_api::{
    AccessMode, BackendError, CapabilityClass as C, ConsequenceCode, CountLine, Discrepancy,
    Exposure as E, Inventory, MAX_MIGRATION_BYTES, MAX_SOURCE_NAME_BYTES, MappingReport,
    MigrationRunId, MigrationSkipReason, MigrationSource, OperationId, ReconciliationReport,
    RecordId, RecordKind, ReviewLine, ReviewReason, RevisionRule, Signoff, SkipLine,
    SourceEncoding, SourceFile, SourceFileInfo, TableDisposition, TableMapping, TotalLine,
    UserChosenPath,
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

fn file(name: &str, bytes: &[u8]) -> SourceFile {
    SourceFile {
        name: name.to_owned(),
        bytes: bytes.to_vec(),
    }
}

#[test]
fn fr_mig_02_registry_rows() {
    // Reads of the command line, never offered to MCP.
    for code in [
        "migration.inventory",
        "migration.dry_run",
        "migration.report",
    ] {
        let spec = operation(code).spec();
        assert_eq!(
            (
                spec.capability,
                spec.cli,
                spec.mcp,
                spec.revision,
                spec.keyed
            ),
            (C::Read, E::Read, E::Hidden, RevisionRule::None, false),
            "{code}"
        );
        assert!(!spec.audited, "{code}");
    }
    // Staging is keyed, confirmed on the command line and writes an audit row.
    let stage = operation("migration.stage").spec();
    assert_eq!(
        (
            stage.capability,
            stage.cli,
            stage.mcp,
            stage.revision,
            stage.keyed
        ),
        (
            C::Maintenance,
            E::Confirm,
            E::Hidden,
            RevisionRule::None,
            true
        )
    );
    assert!(stage.audited);
    // OQ-28b: no command line path to signoff or activation.
    for code in ["migration.signoff", "migration.abandon"] {
        let spec = operation(code).spec();
        assert_eq!(
            (
                spec.capability,
                spec.cli,
                spec.mcp,
                spec.revision,
                spec.keyed
            ),
            (
                C::Maintenance,
                E::Hidden,
                E::Hidden,
                RevisionRule::Expected,
                false
            ),
            "{code}"
        );
        assert!(spec.audited, "{code}");
    }
    // MCP sees no migration operation in any mode.
    let migration: Vec<OperationId> = OperationId::ALL
        .iter()
        .copied()
        .filter(|op| op.code().starts_with("migration."))
        .collect();
    assert_eq!(migration.len(), 6);
    for op in migration {
        for mode in [
            AccessMode::Disabled,
            AccessMode::ReadOnly,
            AccessMode::ReadWrite,
        ] {
            assert!(!op.spec().mcp.permits(mode), "{} {mode:?}", op.code());
        }
        assert!(op.spec().mcp_fields.is_empty(), "{}", op.code());
    }
    assert!(mcp_class_ok(OperationId::TABLE));
}

#[test]
fn fr_mig_02_no_path_input() {
    // The bytes of the files are the whole input of the command line.
    let inline: MigrationSource =
        serde_json::from_str(r#"{"inline": [{"name": "clients.txt", "bytes": [78, 97]}]}"#)
            .expect("an inline source");
    assert_eq!(
        inline,
        MigrationSource::Inline(vec![file("clients.txt", b"Na")])
    );

    for text in [
        r#"{"chosen": ["/tmp/a.txt"]}"#,
        r#"{"chosen": [{"path": "/tmp/a.txt"}]}"#,
        r#"{"Chosen": ["/tmp/a.txt"]}"#,
        r#"{"path": "/tmp/a.txt"}"#,
        r#"{"inline": [{"name": "a.txt", "bytes": [], "path": "/etc/passwd"}]}"#,
        r#"{"inline": [{"name": "a.txt", "path": "/etc/passwd"}]}"#,
        r#"{"inline": [], "path": "/etc/passwd"}"#,
    ] {
        assert!(
            serde_json::from_str::<MigrationSource>(text).is_err(),
            "{text}"
        );
    }

    let chosen =
        MigrationSource::Chosen(vec![UserChosenPath::new(PathBuf::from("/tmp/secret.txt"))]);
    assert!(!format!("{chosen:?}").contains("secret"));
    assert!(!format!("{chosen:?}").contains("/tmp"));
    let inline = MigrationSource::Inline(vec![file("clients.txt", b"top secret cell")]);
    assert!(!format!("{inline:?}").contains("secret"));
}

#[test]
fn fr_mig_02_source_validation() {
    let ok = MigrationSource::Inline(vec![file("clients.txt", b"x"), file("jobs-2.dat", b"")]);
    assert_eq!(ok.validate(), Ok(()));
    assert_eq!(
        MigrationSource::Chosen(vec![UserChosenPath::new(PathBuf::from("/tmp/a"))]).validate(),
        Ok(())
    );

    let refused = |source: MigrationSource| source.validate();
    let invalid = Err(BackendError::InvalidValue);
    // No file, a file with no usable name, or the same name twice.
    assert_eq!(refused(MigrationSource::Inline(vec![])), invalid);
    assert_eq!(refused(MigrationSource::Chosen(vec![])), invalid);
    for name in [
        "",
        ".hidden",
        "..",
        "a/b.txt",
        "a\\b.txt",
        "a b.txt",
        "caf\u{e9}.txt",
        "a\0b",
    ] {
        assert_eq!(
            refused(MigrationSource::Inline(vec![file(name, b"x")])),
            invalid,
            "{name:?}"
        );
    }
    let long = "a".repeat(MAX_SOURCE_NAME_BYTES + 1);
    assert_eq!(
        refused(MigrationSource::Inline(vec![file(&long, b"x")])),
        invalid
    );
    let edge = "a".repeat(MAX_SOURCE_NAME_BYTES);
    assert_eq!(
        refused(MigrationSource::Inline(vec![file(&edge, b"x")])),
        Ok(())
    );
    assert_eq!(
        refused(MigrationSource::Inline(vec![
            file("a.txt", b"x"),
            file("a.txt", b"y")
        ])),
        invalid
    );
    // The total, not each file, is bounded by 256 MiB.
    assert_eq!(MAX_MIGRATION_BYTES, 256 << 20);
    let half = vec![0_u8; MAX_MIGRATION_BYTES / 2 + 1];
    assert_eq!(
        refused(MigrationSource::Inline(vec![
            file("a.txt", &half),
            file("b.txt", &half)
        ])),
        Err(BackendError::ImportTooLarge)
    );
}

#[test]
fn fr_mig_02_error_codes() {
    for (error, code) in [
        (
            BackendError::MigrationSourceChanged,
            "MIGRATION_SOURCE_CHANGED",
        ),
        (BackendError::MigrationReportStale, "MIGRATION_REPORT_STALE"),
        (
            BackendError::MigrationSignoffRequired,
            "MIGRATION_SIGNOFF_REQUIRED",
        ),
    ] {
        assert_eq!(error.code(), code);
        assert_eq!(error.reason_code(), None);
        assert_eq!(error.field_code(), None);
    }
}

#[test]
fn fr_mig_02_vocabulary() {
    assert_eq!(RecordKind::MigrationRun.code(), "migration_run");
    assert_eq!(
        serde_json::to_value(ConsequenceCode::DatasetStaged).expect("a code"),
        "dataset_staged"
    );
    assert_eq!(
        serde_json::to_value(Signoff::Accept).expect("a decision"),
        "accept"
    );
    assert_eq!(
        serde_json::from_str::<Signoff>(r#""reject""#).expect("a decision"),
        Signoff::Reject
    );
    assert_eq!(
        serde_json::to_value(SourceEncoding::Utf16Le).expect("an encoding"),
        "utf16le"
    );
    assert_eq!(
        serde_json::to_value(SourceEncoding::Cp1252).expect("an encoding"),
        "cp1252"
    );
    assert_eq!(
        serde_json::to_value(MigrationSkipReason::MailCredential).expect("a reason"),
        "mail_credential"
    );
}

#[test]
fn fr_mig_02_reports_hold_codes_counts_and_names_only() {
    let inventory = Inventory {
        files: vec![SourceFileInfo {
            name: "clients.txt".to_owned(),
            sha256: "ab".repeat(32),
            len: 10,
            encoding: SourceEncoding::Cp1252,
            rows: 2,
        }],
        unknown_files: vec!["notes.txt".to_owned()],
    };
    let json = serde_json::to_value(&inventory).expect("an inventory");
    let keys = |value: &serde_json::Value| -> BTreeSet<String> {
        value
            .as_object()
            .expect("an object")
            .keys()
            .cloned()
            .collect()
    };
    assert_eq!(
        keys(&json["files"][0]),
        BTreeSet::from(["name", "sha256", "len", "encoding", "rows"].map(str::to_owned))
    );

    let mapping = MappingReport {
        tables: vec![
            TableMapping {
                source: "clients".to_owned(),
                disposition: TableDisposition::Mapped,
                rows: 2,
            },
            TableMapping {
                source: "mail_accounts".to_owned(),
                disposition: TableDisposition::Excluded(MigrationSkipReason::MailCredential),
                rows: 1,
            },
        ],
        problems: vec![],
        needs_review: 0,
    };
    let json = serde_json::to_value(&mapping).expect("a mapping report");
    assert_eq!(
        json["tables"][1]["disposition"]["excluded"],
        "mail_credential"
    );
    assert_eq!(json["tables"][0]["disposition"], "mapped");

    let report = ReconciliationReport {
        run: MigrationRunId(id(9)),
        report_sha256: "cd".repeat(32),
        counts: vec![CountLine {
            table: "clients".to_owned(),
            source: 2,
            staged: 1,
        }],
        totals: vec![TotalLine {
            currency: "EUR".to_owned(),
            source_minor: 1000,
            staged_minor: 999,
        }],
        discrepancies: vec![
            Discrepancy::Count {
                table: "clients".to_owned(),
                source: 2,
                staged: 1,
            },
            Discrepancy::Total {
                currency: "EUR".to_owned(),
                source_minor: 1000,
                staged_minor: 999,
            },
        ],
        skipped: vec![SkipLine {
            table: "mail_accounts".to_owned(),
            reason: MigrationSkipReason::MailCredential,
            count: 1,
        }],
        review: vec![ReviewLine {
            table: "invoices".to_owned(),
            reason: ReviewReason::MissingRate,
            count: 3,
        }],
    };
    assert!(report.has_discrepancies());
    let json = serde_json::to_value(&report).expect("a report");
    assert_eq!(json["run"], "09".repeat(16));
    assert_eq!(json["discrepancies"][1]["kind"], "total");
    assert_eq!(json["skipped"][0]["reason"], "mail_credential");
    assert_eq!(json["review"][0]["reason"], "missing_rate");
    let clean = ReconciliationReport {
        discrepancies: vec![],
        ..report
    };
    assert!(!clean.has_discrepancies());
}
