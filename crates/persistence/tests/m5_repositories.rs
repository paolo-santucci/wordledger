//! The document, template, file and settings repositories of schema 6
//! (SP-spec M5 5.1.7, 5.2), through the application ports only.

use std::fs;
use std::path::PathBuf;

use wl_application::documents::{
    BlobRef, BlobTx, FactsTx, IssueJournalTx, IssuerTx, JournalStage, RecordKey, RenditionTx,
    StoredFacts, StoredIssueJournal, StoredIssuer, StoredRendition, StoredValidation,
    ValidationState,
};
use wl_application::files::{
    FileEntryTx, FolderOrigin, FolderTx, FsOperationTx, IncidentResolution, IncidentTx, Observed,
    StepAction, StepState, StoredFileEntry, StoredFileVersion, StoredFolderTemplate,
    StoredFsOperation, StoredFsStep, StoredIncident, StoredLocation, StoredRecordFolder,
    StoredSubject,
};
use wl_application::query::Keyset;
use wl_application::templates::{
    StoredDefault, StoredLegacySource, StoredTemplate, StoredTemplateFile, StoredTemplateVersion,
    TemplateFileRole, TemplateTx,
};
use wl_application::{
    Activation, AuditActor, BusinessStore, BusinessTx, CodeSeries, DatasetFiles, DatasetLocation,
    DatasetOrigin, NewDatasetInfo, ProfileCatalog,
};
use wl_backend_api::{
    ArchiveChoice, BackendError, ClientId, DefaultScope, DocumentQuery, DocumentType, FileEntryId,
    FileMode, FileQuery, FileState, FolderKind, FsOperationId, FsOperationKind, FsOperationState,
    IdempotencyKey, IncidentId, IncidentQuery, Language, LegacyKind, LegacySourceId, LocalizedText,
    PdfFormat, RecordKind, RenderDiagnostic, RenditionId, RenditionRole, Severity, TemplateId,
    TemplateOrigin, TemplateQuery, TemplateVersionId, VersionState, VirtualPath,
};
use wl_domain::files::RelPath;
use wl_domain::{RecordId, UtcTimestamp};
use wl_persistence::{SqliteBusinessStore, SqliteDatasetFiles, SqliteProfileCatalog};

fn id(n: u8) -> RecordId {
    RecordId::from_bytes([n; 16])
}

fn at(second: u8) -> UtcTimestamp {
    UtcTimestamp::parse_rfc3339(&format!("2027-03-01T10:00:{second:02}.000Z")).unwrap()
}

fn digest(n: u8) -> String {
    format!("{n:064x}")
}

/// A path that is absolute on every system, unlike a literal such as `/srv/work`.
fn absolute(name: &str) -> PathBuf {
    std::env::temp_dir().join(name)
}

fn path(text: &str) -> RelPath {
    RelPath::parse(text).unwrap()
}

fn blob(n: u8) -> BlobRef {
    BlobRef {
        sha256: digest(n),
        byte_len: u64::from(n),
    }
}

/// A registered dataset on a temporary profile.
struct Profile {
    root: tempfile::TempDir,
    store: SqliteBusinessStore,
}

impl Profile {
    fn new() -> Self {
        let root = tempfile::tempdir().unwrap();
        let catalog = SqliteProfileCatalog::new(root.path());
        catalog.prepare().unwrap();
        let location = DatasetLocation::new(root.path().join("datasets").join(id(1).to_string()));
        fs::create_dir_all(location.directory()).unwrap();
        let info = NewDatasetInfo {
            lineage_id: id(200),
            synthetic: true,
            created_at: at(0),
            created_by_version: "9.9.9".into(),
            actor: AuditActor::Gui,
        };
        SqliteDatasetFiles.create(&location, info).unwrap();
        catalog
            .register_and_activate(Activation {
                instance: id(1),
                location,
                lineage_id: id(200),
                synthetic: true,
                origin: DatasetOrigin::Created,
                epoch: 1,
                activated_at: at(0),
                replaced: None,
                staged_restore: None,
            })
            .unwrap();
        let store = SqliteBusinessStore::registered(SqliteProfileCatalog::new(root.path()));
        Self { root, store }
    }

    /// The store with blobs 1 to 9 and a built-in template with version 2.
    fn seeded() -> Self {
        let profile = Self::new();
        profile
            .store
            .write(|tx| {
                for n in 1..=9 {
                    tx.register_blob(&blob(n), at(0))?;
                }
                tx.insert_template(&template(1, "invoice-standard", TemplateOrigin::Builtin))?;
                tx.insert_version(
                    &version(2, 1, 1, VersionState::Published),
                    &[file("main.typ", 1)],
                )
            })
            .unwrap();
        profile
    }

    fn database(&self) -> rusqlite::Connection {
        let path = self
            .root
            .path()
            .join("datasets")
            .join(id(1).to_string())
            .join("business.sqlite");
        assert!(path.exists(), "{}", path.display());
        rusqlite::Connection::open(path).unwrap()
    }
}

fn template(n: u8, code: &str, origin: TemplateOrigin) -> StoredTemplate {
    StoredTemplate {
        id: TemplateId(id(n)),
        code: code.into(),
        doc_type: DocumentType::Invoice,
        origin,
        name: LocalizedText {
            it: "Fattura".into(),
            en: "Invoice".into(),
        },
        derived_from: None,
        created_at: at(0),
        revision: 0,
    }
}

fn version(n: u8, template: u8, number: u32, state: VersionState) -> StoredTemplateVersion {
    StoredTemplateVersion {
        id: TemplateVersionId(id(n)),
        template: TemplateId(id(template)),
        version_no: number,
        state,
        schema_major: 1,
        languages: vec![Language::It, Language::En],
        parent: None,
        published_at: (state == VersionState::Published).then(|| at(1)),
        created_at: at(0),
        revision: 0,
    }
}

fn file(name: &str, n: u8) -> StoredTemplateFile {
    StoredTemplateFile {
        path: VirtualPath(name.into()),
        role: TemplateFileRole::Source,
        sha256: digest(n),
        byte_len: u64::from(n),
    }
}

fn invoice(n: u8) -> RecordKey {
    RecordKey {
        kind: RecordKind::Invoice,
        id: id(n),
    }
}

fn job(n: u8) -> RecordKey {
    RecordKey {
        kind: RecordKind::Job,
        id: id(n),
    }
}

fn journal(n: u8, key: &str, attempt: u32) -> StoredIssueJournal {
    StoredIssueJournal {
        id: id(n),
        key: IdempotencyKey(key.into()),
        request_sha256: digest(1),
        operation: "invoice.issue".into(),
        record: invoice(50),
        stage: JournalStage::Prepared,
        attempt,
        provisional_number: "2027/0001".into(),
        facts_json: "{}".into(),
        pdf_sha256: None,
        bundle_sha256: None,
        report_sha256: None,
        validation: None,
        error_code: None,
        created_at: at(2),
        updated_at: at(2),
    }
}

fn rendition(n: u8, record: RecordKey, role: RenditionRole, second: u8) -> StoredRendition {
    StoredRendition {
        id: RenditionId(id(n)),
        record,
        doc_type: DocumentType::Invoice,
        role,
        facts: None,
        snapshot_sha256: digest(2),
        template_version: TemplateVersionId(id(2)),
        language: Language::It,
        format: PdfFormat::PdfA2u,
        choice: ArchiveChoice::PdfA2u,
        pdf_sha256: digest(3),
        bundle_sha256: digest(4),
        page_count: 2,
        compiler: "typst 0.14.2".into(),
        fonts_sha256: digest(5),
        validation: StoredValidation {
            state: ValidationState::Passed,
            tool: Some("veraPDF".into()),
            version: Some("1.0".into()),
            profile: Some("PDF/A-2U".into()),
            report_sha256: Some(digest(6)),
        },
        warnings: vec![RenderDiagnostic {
            severity: Severity::Warning,
            path: Some("main.typ".into()),
            line: Some(3),
            column: None,
            message: "font fallback".into(),
        }],
        journal: None,
        created_at: at(second),
    }
}

fn entry(n: u8, owner: RecordKey, name: &str, second: u8) -> StoredFileEntry {
    StoredFileEntry {
        id: FileEntryId(id(n)),
        owner,
        location: StoredLocation::Managed(path(name)),
        current_version: None,
        state: FileState::Present,
        include_content: false,
        protected: false,
        rendition: None,
        observed: Some(Observed {
            len: 9,
            mtime_ns: -5,
        }),
        created_at: at(second),
        revision: 0,
    }
}

fn file_version(n: u8, sha: u8, second: u8) -> StoredFileVersion {
    StoredFileVersion {
        id: id(n),
        blob: blob(sha),
        media_type: "application/pdf".into(),
        original_name: "a.pdf".into(),
        captured_at: at(second),
    }
}

fn after(second: u8, n: u8) -> Keyset {
    Keyset {
        key: at(second).to_rfc3339(),
        id: id(n),
    }
}

#[test]
fn fr_tpl_15_one_live_journal_row_per_key() {
    let profile = Profile::new();
    let store = &profile.store;
    store
        .write(|tx| tx.insert_journal(&journal(10, "key-1", 1)))
        .unwrap();
    assert!(
        store
            .write(|tx| tx.insert_journal(&journal(11, "key-1", 2)))
            .is_err()
    );

    let mut failed = journal(10, "key-1", 1);
    failed.stage = JournalStage::Failed;
    failed.error_code = Some("RENDER_FAILED".into());
    store.write(|tx| tx.update_journal(&failed)).unwrap();
    store
        .write(|tx| tx.insert_journal(&journal(11, "key-1", 2)))
        .unwrap();

    let key = IdempotencyKey("key-1".into());
    let (newest, unfinished) = store
        .read(|tx| Ok((tx.journal_by_key(&key)?, tx.unfinished_journals()?)))
        .unwrap();
    assert_eq!(newest, Some(journal(11, "key-1", 2)));
    assert_eq!(unfinished, vec![journal(11, "key-1", 2)]);
}

#[test]
fn a_journal_row_moves_forward_only() {
    let profile = Profile::new();
    let store = &profile.store;
    let mut row = journal(10, "key-1", 1);
    store.write(|tx| tx.insert_journal(&row)).unwrap();
    row.stage = JournalStage::Rendered;
    row.pdf_sha256 = Some(digest(3));
    row.validation = Some(ValidationState::NotRequested);
    row.updated_at = at(3);
    store.write(|tx| tx.update_journal(&row)).unwrap();
    let key = IdempotencyKey("key-1".into());
    assert_eq!(
        store.read(|tx| tx.journal_by_key(&key)).unwrap(),
        Some(row.clone())
    );

    row.stage = JournalStage::Prepared;
    assert!(store.write(|tx| tx.update_journal(&row)).is_err());
    row.attempt = 2;
    store.write(|tx| tx.update_journal(&row)).unwrap();
    assert_eq!(
        store.write(|tx| tx.update_journal(&journal(99, "key-9", 1))),
        Err(BackendError::NotFound)
    );
}

#[test]
fn fr_tpl_13_published_version_update_is_refused() {
    let profile = Profile::seeded();
    let store = &profile.store;
    let builtin = TemplateVersionId(id(2));
    let changed = version(2, 1, 1, VersionState::Published);
    let refused = BackendError::TemplateBuiltin;
    assert_eq!(store.write(|tx| tx.update_version(&changed)), Err(refused));
    assert_eq!(store.write(|tx| tx.delete_draft(builtin)), Err(refused));
    assert_eq!(
        store.write(|tx| tx.put_version_file(builtin, &file("x.typ", 2))),
        Err(refused)
    );
    assert_eq!(
        store.write(|tx| tx.remove_version_file(builtin, &VirtualPath("main.typ".into()))),
        Err(refused)
    );
    assert_eq!(
        store.write(|tx| tx.insert_version(&changed, &[file("x.typ", 2)])),
        Err(refused)
    );
    assert_eq!(
        store.write(|tx| tx.insert_version(&version(3, 1, 2, VersionState::Draft), &[])),
        Err(refused)
    );

    // A draft of a derived template is writable until it is published.
    let mut draft = version(12, 11, 1, VersionState::Draft);
    store
        .write(|tx| {
            tx.insert_template(&template(11, "invoice-mine", TemplateOrigin::Derived))?;
            tx.insert_version(&draft, &[file("main.typ", 1)])?;
            tx.put_version_file(draft.id, &file("main.typ", 2))?;
            tx.put_version_file(draft.id, &file("a.png", 3))?;
            tx.put_version_file(draft.id, &file("b.png", 3))?;
            tx.remove_version_file(draft.id, &VirtualPath("b.png".into()))
        })
        .unwrap();
    assert_eq!(
        store.read(|tx| tx.version_files(draft.id)).unwrap(),
        vec![file("a.png", 3), file("main.typ", 2)]
    );
    draft.state = VersionState::Published;
    draft.published_at = Some(at(5));
    draft.revision = 1;
    store.write(|tx| tx.update_version(&draft)).unwrap();
    assert_eq!(
        store.read(|tx| tx.version(draft.id)).unwrap(),
        Some(draft.clone())
    );
    assert_eq!(
        store.write(|tx| tx.update_version(&draft)),
        Err(BackendError::TemplateImmutable)
    );
    assert_eq!(
        store.write(|tx| tx.delete_draft(draft.id)),
        Err(BackendError::TemplateImmutable)
    );

    let second = version(13, 11, 2, VersionState::Draft);
    store
        .write(|tx| {
            tx.insert_version(&second, &[file("main.typ", 1)])?;
            tx.delete_draft(second.id)
        })
        .unwrap();
    assert_eq!(
        store.read(|tx| tx.versions_of(TemplateId(id(11)))).unwrap(),
        vec![draft]
    );
}

#[test]
fn templates_defaults_and_legacy_sources_round_trip() {
    let profile = Profile::seeded();
    let code = profile
        .store
        .write(|tx| tx.allocate_code(CodeSeries::Client, at(1), AuditActor::Gui))
        .unwrap();
    profile
        .database()
        .execute(
            "INSERT INTO client(id, code, display_name, default_currency, created_at)
                VALUES (?1, ?2, 'Cliente', 'EUR', '2027-03-01T10:00:00.000Z')",
            [id(40).to_string(), code.as_str().to_owned()],
        )
        .unwrap();
    let store = &profile.store;
    let mut default = StoredDefault {
        id: id(20),
        scope: DefaultScope::Client(ClientId(id(40))),
        doc_type: DocumentType::Invoice,
        template: TemplateId(id(1)),
        version: None,
        created_at: at(3),
        revision: 0,
    };
    store.write(|tx| tx.save_default(&default)).unwrap();
    default.version = Some(TemplateVersionId(id(2)));
    default.revision = 1;
    store.write(|tx| tx.save_default(&default)).unwrap();
    let read = |scope| {
        store
            .read(|tx| tx.default_for(scope, DocumentType::Invoice))
            .unwrap()
    };
    assert_eq!(read(default.scope), Some(default.clone()));
    assert_eq!(read(DefaultScope::Global), None);
    store
        .write(|tx| tx.delete_default(default.scope, DocumentType::Invoice))
        .unwrap();
    assert_eq!(read(default.scope), None);

    let mut legacy = StoredLegacySource {
        id: LegacySourceId(id(21)),
        kind: LegacyKind::Document,
        original_name: "old.rtf".into(),
        sha256: digest(7),
        mapped_template: None,
        created_at: at(3),
    };
    store.write(|tx| tx.insert_legacy_source(&legacy)).unwrap();
    store
        .write(|tx| tx.set_legacy_mapping(legacy.id, TemplateId(id(1))))
        .unwrap();
    legacy.mapped_template = Some(TemplateId(id(1)));
    assert_eq!(
        store.read(|tx| tx.legacy_source(legacy.id)).unwrap(),
        Some(legacy)
    );

    let mut renamed = template(1, "invoice-standard", TemplateOrigin::Builtin);
    renamed.name.en = "Standard invoice".into();
    renamed.revision = 1;
    store.write(|tx| tx.update_template(&renamed)).unwrap();
    store
        .read(|tx| {
            assert_eq!(tx.template(renamed.id)?, Some(renamed.clone()));
            assert_eq!(
                tx.template_by_code("invoice-standard")?,
                Some(renamed.clone())
            );
            assert_eq!(tx.template_by_code("none")?, None);
            Ok(())
        })
        .unwrap();
}

#[test]
fn fr_tpl_12_blob_row_and_first_reference_commit_atomically() {
    let profile = Profile::new();
    let store = &profile.store;
    let facts = StoredFacts {
        id: id(30),
        record: invoice(50),
        schema_type: DocumentType::Invoice,
        schema_major: 1,
        language: Language::En,
        facts_sha256: digest(8),
        issuer_revision: 2,
        captured_after_issue: true,
        created_at: at(4),
    };
    // A fault after both writes leaves neither.
    let outcome: Result<(), _> = store.write(|tx| {
        tx.register_blob(&blob(8), at(4))?;
        tx.insert_facts(&facts)?;
        Err(BackendError::DiskFull)
    });
    assert_eq!(outcome, Err(BackendError::DiskFull));
    let read = || {
        store
            .read(|tx| {
                Ok((
                    tx.blob(&digest(8))?,
                    tx.facts(facts.id)?,
                    tx.facts_of(invoice(50))?,
                ))
            })
            .unwrap()
    };
    assert_eq!(read(), (None, None, None));

    store
        .write(|tx| {
            tx.register_blob(&blob(8), at(4))?;
            tx.register_blob(&blob(8), at(5))?;
            tx.insert_facts(&facts)
        })
        .unwrap();
    assert_eq!(
        read(),
        (Some(blob(8)), Some(facts.clone()), Some(facts.clone()))
    );
    let other = BlobRef {
        byte_len: 1,
        ..blob(8)
    };
    assert_eq!(
        store.write(|tx| tx.register_blob(&other, at(5))),
        Err(BackendError::DatasetDamaged)
    );
}

#[test]
fn the_issuer_is_a_single_row() {
    let profile = Profile::seeded();
    let store = &profile.store;
    assert_eq!(store.read(|tx| tx.issuer()).unwrap(), None);
    let mut issuer = StoredIssuer {
        legal_name: "Studio".into(),
        address: "Via Roma 1".into(),
        country: Some("IT".into()),
        vat_id: None,
        tax_code: Some("X".into()),
        email: None,
        phone: None,
        payment_details: Some("IBAN".into()),
        logo_sha256: Some(digest(9)),
        revision: 0,
    };
    store.write(|tx| tx.save_issuer(&issuer)).unwrap();
    issuer.logo_sha256 = None;
    issuer.revision = 1;
    store.write(|tx| tx.save_issuer(&issuer)).unwrap();
    assert_eq!(store.read(|tx| tx.issuer()).unwrap(), Some(issuer));
}

#[test]
fn fr_tpl_12_a_second_original_is_original_exists() {
    let profile = Profile::seeded();
    let store = &profile.store;
    let original = rendition(60, invoice(50), RenditionRole::Original, 1);
    store.write(|tx| tx.insert_rendition(&original)).unwrap();
    assert_eq!(
        store.write(|tx| tx.insert_rendition(&rendition(
            61,
            invoice(50),
            RenditionRole::Original,
            2
        ))),
        Err(BackendError::OriginalExists)
    );
    store
        .read(|tx| {
            assert_eq!(tx.rendition(original.id)?, Some(original.clone()));
            assert_eq!(tx.original_of(invoice(50))?, Some(original.clone()));
            assert_eq!(tx.original_of(invoice(51))?, None);
            assert!(tx.version_is_used(TemplateVersionId(id(2)))?);
            assert!(!tx.version_is_used(TemplateVersionId(id(99)))?);
            Ok(())
        })
        .unwrap();
}

#[test]
fn m5_paging_returns_a_stable_order() {
    let profile = Profile::seeded();
    let store = &profile.store;
    store
        .write(|tx| {
            // Two rows share a time, so the id breaks the tie.
            for (n, second) in [(60, 1), (62, 2), (61, 2), (63, 3)] {
                tx.insert_rendition(&rendition(n, invoice(n), RenditionRole::Generated, second))?;
                tx.insert_file_entry(&entry(n, job(5), &format!("j/{n}.txt"), second))?;
                tx.insert_incident(&StoredIncident {
                    id: IncidentId(id(n)),
                    subject: StoredSubject::Blob,
                    expected_sha256: digest(n - 59),
                    observed_sha256: None,
                    detected_at: at(second),
                    resolved: None,
                })?;
            }
            for (n, code) in [(33, "b"), (31, "c"), (32, "a")] {
                tx.insert_template(&template(n, code, TemplateOrigin::Imported))?;
            }
            Ok(())
        })
        .unwrap();

    store
        .read(|tx| {
            let documents = DocumentQuery::default();
            let first = tx.list_renditions(&documents, None, 2)?;
            let rest = tx.list_renditions(&documents, Some(&after(2, 62)), 10)?;
            let ids: Vec<_> = first.iter().chain(&rest).map(|row| row.id.0).collect();
            assert_eq!(ids, [id(63), id(62), id(61), id(60)]);

            let files = FileQuery::default();
            let first = tx.list_file_entries(&files, None, 2)?;
            let rest = tx.list_file_entries(&files, Some(&after(2, 61)), 10)?;
            let ids: Vec<_> = first.iter().chain(&rest).map(|row| row.id.0).collect();
            assert_eq!(ids, [id(60), id(61), id(62), id(63)]);

            let incidents = IncidentQuery::default();
            let first = tx.list_incidents(&incidents, None, 2)?;
            let rest = tx.list_incidents(&incidents, Some(&after(2, 62)), 10)?;
            let ids: Vec<_> = first.iter().chain(&rest).map(|row| row.id.0).collect();
            assert_eq!(ids, [id(63), id(62), id(61), id(60)]);

            let templates = TemplateQuery::default();
            let all = tx.list_templates(&templates, None, 10)?;
            let codes: Vec<_> = all.iter().map(|row| row.code.as_str()).collect();
            assert_eq!(codes, ["a", "b", "c", "invoice-standard"]);
            let next = Keyset {
                key: "a".into(),
                id: id(32),
            };
            assert_eq!(tx.list_templates(&templates, Some(&next), 1)?[0].code, "b");
            let quotations = TemplateQuery {
                doc_type: Some(DocumentType::Quotation),
                ..TemplateQuery::default()
            };
            assert!(tx.list_templates(&quotations, None, 10)?.is_empty());
            Ok(())
        })
        .unwrap();
}

#[test]
fn folders_round_trip() {
    let profile = Profile::new();
    let store = &profile.store;
    let mut layout = StoredFolderTemplate {
        kind: FolderKind::Client,
        name_pattern: "{code} {name}".into(),
        subfolders: vec![path("Fatture"), path("Lavori/Note")],
        created_at: at(1),
        revision: 0,
    };
    let owner = RecordKey {
        kind: RecordKind::Client,
        id: id(70),
    };
    let managed = StoredRecordFolder {
        owner,
        location: StoredLocation::Managed(path("Clienti/Rossi")),
        origin: FolderOrigin::Created,
        created_at: at(1),
        revision: 0,
    };
    let linked = StoredRecordFolder {
        owner: job(71),
        location: StoredLocation::Linked(absolute("work")),
        origin: FolderOrigin::Adopted,
        created_at: at(1),
        revision: 0,
    };
    store
        .write(|tx| {
            tx.save_folder_template(&layout)?;
            layout.revision = 1;
            tx.save_folder_template(&layout)?;
            tx.save_record_folder(&managed)?;
            tx.save_record_folder(&linked)
        })
        .unwrap();
    store
        .read(|tx| {
            assert_eq!(
                tx.folder_template(FolderKind::Client)?,
                Some(layout.clone())
            );
            assert_eq!(tx.folder_template(FolderKind::Root)?, None);
            assert_eq!(tx.record_folder(owner)?, Some(managed.clone()));
            assert_eq!(
                tx.folder_by_fold_key(&path("clienti/ROSSI").fold_key())?,
                Some(managed.clone())
            );
            assert_eq!(tx.record_folders()?, vec![managed.clone(), linked.clone()]);
            Ok(())
        })
        .unwrap();
}

#[test]
fn file_entries_keep_every_version() {
    let profile = Profile::seeded();
    let store = &profile.store;
    let mut row = entry(80, job(5), "j/a.pdf", 1);
    store
        .write(|tx| {
            tx.insert_file_entry(&row)?;
            tx.insert_file_version(&row, &file_version(81, 1, 1))?;
            tx.insert_file_version(&row, &file_version(82, 2, 2))?;
            row.current_version = Some(id(82));
            row.state = FileState::Modified;
            row.revision = 1;
            tx.update_file_entry(&row)
        })
        .unwrap();
    let linked = StoredFileEntry {
        location: StoredLocation::Linked(absolute("b.pdf")),
        include_content: true,
        observed: None,
        ..entry(83, invoice(50), "unused", 2)
    };
    store.write(|tx| tx.insert_file_entry(&linked)).unwrap();

    let only = |query: FileQuery| {
        store
            .read(|tx| tx.list_file_entries(&query, None, 10))
            .unwrap()
    };
    let by_mode = FileQuery {
        mode: Some(FileMode::Linked),
        ..FileQuery::default()
    };
    assert_eq!(only(by_mode), vec![linked.clone()]);
    store
        .read(|tx| {
            assert_eq!(tx.file_entry(row.id)?, Some(row.clone()));
            assert_eq!(
                tx.file_versions(row.id)?,
                vec![file_version(81, 1, 1), file_version(82, 2, 2)]
            );
            assert_eq!(tx.entry_by_fold_key("j/a.pdf")?, Some(row.clone()));
            assert_eq!(tx.live_file_entries(Some(job(5)))?, vec![row.clone()]);
            assert_eq!(tx.live_file_entries(None)?.len(), 2);
            Ok(())
        })
        .unwrap();

    row.state = FileState::Removed;
    store.write(|tx| tx.update_file_entry(&row)).unwrap();
    assert_eq!(only(FileQuery::default()), vec![linked.clone()]);
    let removed = FileQuery {
        state: Some(FileState::Removed),
        ..FileQuery::default()
    };
    assert_eq!(only(removed), vec![row]);
    assert_eq!(
        store.read(|tx| tx.entry_by_fold_key("j/a.pdf")).unwrap(),
        None
    );
    // A version never names content that was not registered as given.
    assert_eq!(
        store.write(|tx| {
            let mut wrong = file_version(84, 3, 3);
            wrong.blob.byte_len = 99;
            tx.insert_file_version(&linked, &wrong)
        }),
        Err(BackendError::DatasetDamaged)
    );
}

#[test]
fn fr_file_10_a_protected_entry_is_file_protected() {
    let profile = Profile::seeded();
    let store = &profile.store;
    let original = rendition(60, invoice(50), RenditionRole::Original, 1);
    let copy = StoredFileEntry {
        current_version: Some(id(91)),
        protected: true,
        rendition: Some(original.id),
        ..entry(90, invoice(50), "c/Fatture/1.pdf", 1)
    };
    // The entry names its version before the version row exists.
    store
        .write(|tx| {
            tx.insert_rendition(&original)?;
            tx.insert_file_entry(&copy)?;
            tx.insert_file_version(&copy, &file_version(91, 3, 1))
        })
        .unwrap();
    let changed = [
        StoredFileEntry {
            state: FileState::Removed,
            ..copy.clone()
        },
        StoredFileEntry {
            location: StoredLocation::Managed(path("elsewhere.pdf")),
            ..copy.clone()
        },
        StoredFileEntry {
            protected: false,
            ..copy.clone()
        },
        StoredFileEntry {
            current_version: None,
            ..copy.clone()
        },
        StoredFileEntry {
            rendition: None,
            ..copy.clone()
        },
        StoredFileEntry {
            owner: job(5),
            ..copy.clone()
        },
    ];
    for entry in &changed {
        assert_eq!(
            store.write(|tx| tx.update_file_entry(entry)),
            Err(BackendError::FileProtected)
        );
    }
    let taken = entry(92, job(5), "C/fatture/1.PDF", 2);
    assert_eq!(
        store.write(|tx| tx.insert_file_entry(&taken)),
        Err(BackendError::FileProtected)
    );
    let missing = StoredFileEntry {
        state: FileState::Incident,
        revision: 1,
        ..copy.clone()
    };
    store.write(|tx| tx.update_file_entry(&missing)).unwrap();
    assert_eq!(
        store.read(|tx| tx.file_entry(copy.id)).unwrap(),
        Some(missing)
    );
    // A version that is named and never recorded does not commit.
    let dangling = StoredFileEntry {
        current_version: Some(id(99)),
        ..entry(93, job(5), "j/dangling", 3)
    };
    assert!(store.write(|tx| tx.insert_file_entry(&dangling)).is_err());
    assert_eq!(store.read(|tx| tx.file_entry(dangling.id)).unwrap(), None);
}

#[test]
fn a_finished_operation_keeps_no_parameters() {
    let profile = Profile::new();
    let store = &profile.store;
    let mut operation = StoredFsOperation {
        id: FsOperationId(id(100)),
        kind: FsOperationKind::Relocate,
        state: FsOperationState::Planned,
        params: Some("{}".into()),
        key: IdempotencyKey("move-1".into()),
        created_at: at(1),
        updated_at: at(1),
    };
    let mut steps = vec![
        StoredFsStep {
            seq: 0,
            action: StepAction::Copy,
            from: path("a"),
            to: path("b"),
            sha256: Some(digest(1)),
            state: StepState::Pending,
            updated_at: at(1),
        },
        StoredFsStep {
            seq: 1,
            action: StepAction::Rename,
            from: path("c"),
            to: path("d"),
            sha256: None,
            state: StepState::Pending,
            updated_at: at(1),
        },
    ];
    store
        .write(|tx| tx.insert_fs_operation(&operation, &steps))
        .unwrap();
    steps[0].state = StepState::Intent;
    store
        .write(|tx| tx.update_fs_step(operation.id, &steps[0]))
        .unwrap();
    store
        .read(|tx| {
            assert_eq!(tx.fs_operation(operation.id)?, Some(operation.clone()));
            assert_eq!(tx.fs_steps(operation.id)?, steps);
            assert_eq!(tx.pending_fs_operations()?, vec![operation.clone()]);
            Ok(())
        })
        .unwrap();

    operation.state = FsOperationState::RolledBack;
    operation.updated_at = at(2);
    store
        .write(|tx| tx.update_fs_operation(&operation))
        .unwrap();
    operation.params = None;
    store
        .read(|tx| {
            assert_eq!(
                tx.fs_operation_by_key(&operation.key)?,
                Some(operation.clone())
            );
            assert!(tx.pending_fs_operations()?.is_empty());
            Ok(())
        })
        .unwrap();
}

#[test]
fn an_incident_is_open_until_resolved() {
    let profile = Profile::seeded();
    let store = &profile.store;
    let mut incident = StoredIncident {
        id: IncidentId(id(110)),
        subject: StoredSubject::FileEntry(FileEntryId(id(90))),
        expected_sha256: digest(1),
        observed_sha256: Some(digest(33)),
        detected_at: at(1),
        resolved: None,
    };
    store.write(|tx| tx.insert_incident(&incident)).unwrap();
    let open = || {
        store
            .read(|tx| tx.open_incident(&incident.subject, &digest(1)))
            .unwrap()
    };
    assert_eq!(open(), Some(incident.clone()));
    store
        .write(|tx| tx.resolve_incident(incident.id, at(2), IncidentResolution::Restored))
        .unwrap();
    assert_eq!(open(), None);
    assert_eq!(
        store.write(|tx| tx.resolve_incident(incident.id, at(3), IncidentResolution::Restored)),
        Err(BackendError::NotFound)
    );
    let open_only = IncidentQuery {
        open_only: true,
        ..IncidentQuery::default()
    };
    incident.resolved = Some((at(2), IncidentResolution::Restored));
    store
        .read(|tx| {
            assert!(tx.list_incidents(&open_only, None, 10)?.is_empty());
            assert_eq!(
                tx.list_incidents(&IncidentQuery::default(), None, 10)?,
                vec![incident.clone()]
            );
            Ok(())
        })
        .unwrap();
}
