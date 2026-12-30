//! The TO3000 import load of schema 7 through the application ports and the
//! persistence load entry point (FR-91, FR-93, FR-94, FR-95; NFR-M6-09): the
//! provenance tables, byte-exact opaque payloads, the idempotent run and the
//! legacy numbers that internal allocation must never reproduce.

use std::collections::BTreeMap;
use std::fs;

use wl_application::{
    Activation, AuditActor, BusinessStore, BusinessTx, CodeSeries, DatasetFiles, DatasetLocation,
    DatasetOrigin, IdMapping, MigrationIdMap, MigrationPayloads, MigrationRunState,
    MigrationSignoffs, MigrationSkipLog, MigrationStaging, NewDatasetInfo, NewMigrationRun,
    NumberingTx, OpaquePayload, ProfileCatalog, StoredSignoff,
};
use wl_backend_api::{
    BackendError, MigrationRunId, MigrationSkipReason, RuleViolation, Signoff, SkipLine,
    SourceEncoding, SourceFileInfo,
};
use wl_domain::finance::codes::DocumentKind;
use wl_domain::{ImportedRecords, RecordId, UtcTimestamp};
use wl_persistence::import_load::{
    ContentSink, ImportBatch, ImportOutcome, ImportPayload, LegacyNumber, import_load,
};
use wl_persistence::{
    SqliteBusinessStore, SqliteDatasetFiles, SqliteProfileCatalog, referenced_blobs, sha256_hex,
};

fn id(n: u8) -> RecordId {
    RecordId::from_bytes([n; 16])
}

fn at() -> UtcTimestamp {
    UtcTimestamp::parse_rfc3339("2027-03-01T10:00:00.000Z").unwrap()
}

const OPAQUE: [u8; 3] = [0x00, 0xFF, 0x10];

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
            synthetic: false,
            created_at: at(),
            created_by_version: "9.9.9".into(),
            actor: AuditActor::Gui,
        };
        SqliteDatasetFiles.create(&location, info).unwrap();
        catalog
            .register_and_activate(Activation {
                instance: id(1),
                location,
                lineage_id: id(200),
                synthetic: false,
                // The profile registry's CHECK list has no `imported` yet (observation).
                origin: DatasetOrigin::Created,
                epoch: 1,
                activated_at: at(),
                replaced: None,
                staged_restore: None,
            })
            .unwrap();
        let store = SqliteBusinessStore::registered(SqliteProfileCatalog::new(root.path()));
        Self { root, store }
    }

    fn location(&self) -> DatasetLocation {
        DatasetLocation::new(self.root.path().join("datasets").join(id(1).to_string()))
    }

    fn database(&self) -> rusqlite::Connection {
        rusqlite::Connection::open(self.location().database()).unwrap()
    }

    fn count(&self, table: &str) -> i64 {
        self.database()
            .query_row(&format!("SELECT COUNT(*) FROM {table}"), [], |row| {
                row.get(0)
            })
            .unwrap()
    }
}

/// A content store in memory, keyed by digest.
#[derive(Default)]
struct Content {
    blobs: BTreeMap<String, Vec<u8>>,
    puts: usize,
}

impl ContentSink for Content {
    fn put(&mut self, sha256: &str, bytes: &[u8]) -> wl_backend_api::Result<()> {
        self.puts += 1;
        self.blobs.insert(sha256.to_owned(), bytes.to_vec());
        Ok(())
    }
}

fn source_set() -> String {
    "ab".repeat(32)
}

fn file(name: &str, byte: u8) -> SourceFileInfo {
    SourceFileInfo {
        name: name.into(),
        sha256: format!("{byte:02x}").repeat(32),
        len: 120,
        encoding: SourceEncoding::Utf16Le,
        rows: 2,
    }
}

fn mapping(table: &str, key: &str, kind: &str, n: u8) -> IdMapping {
    IdMapping {
        source_table: table.into(),
        source_key: key.into(),
        target_kind: kind.into(),
        target_id: id(n),
    }
}

fn payload() -> ImportPayload {
    ImportPayload {
        payload: OpaquePayload {
            source_table: "saved_filters".into(),
            source_key: "F-1".into(),
            column: "definition".into(),
            blob_sha256: sha256_hex(&OPAQUE),
        },
        bytes: OPAQUE.to_vec(),
    }
}

fn batch() -> ImportBatch {
    ImportBatch {
        run: NewMigrationRun {
            id: MigrationRunId(id(10)),
            source_set_sha256: source_set(),
            mapping_version: "1".into(),
            mapping_sha256: "cd".repeat(32),
            tool_version: "0.6.0".into(),
            created_at: at(),
        },
        files: vec![file("clients.csv", 1), file("invoices.csv", 2)],
        ids: vec![
            mapping("clients", "C-0042", "client", 21),
            mapping("invoices", "A-17", "invoice", 22),
        ],
        payloads: vec![payload()],
        skipped: vec![SkipLine {
            table: "mail_accounts".into(),
            reason: MigrationSkipReason::MailCredential,
            count: 3,
        }],
        numbers: vec![LegacyNumber {
            id: id(41),
            kind: DocumentKind::Invoice,
            number: "A-17".into(),
            scope: None,
        }],
        records: ImportedRecords::default(),
    }
}

fn load(profile: &Profile, batch: &ImportBatch, content: &mut Content) -> ImportOutcome {
    import_load(&profile.store, batch, content, AuditActor::Cli, at()).unwrap()
}

#[test]
fn fr_mig_03_payload_roundtrip() {
    let profile = Profile::new();
    let mut content = Content::default();
    load(&profile, &batch(), &mut content);

    // The bytes went to the content store under their own digest.
    let digest = sha256_hex(&OPAQUE);
    assert_eq!(content.blobs.get(&digest), Some(&OPAQUE.to_vec()));

    // A snapshot is what a backup carries: the row and the blob it refers to.
    let target = profile.root.path().join("snapshot.sqlite");
    SqliteDatasetFiles
        .snapshot(&profile.location(), &target)
        .unwrap();
    let restored = rusqlite::Connection::open(&target).unwrap();
    let recorded: String = restored
        .query_row(
            "SELECT blob_sha256 FROM mig_payload
                WHERE source_table='saved_filters' AND source_key='F-1' AND column_name='definition'",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(recorded, digest);
    let blobs = referenced_blobs(&target).unwrap();
    let blob = blobs.iter().find(|blob| blob.sha256 == digest).unwrap();
    assert_eq!(blob.byte_len, 3);
    assert_eq!(sha256_hex(&content.blobs[&recorded]), recorded);
}

#[test]
fn fr_mig_03_a_payload_that_is_not_its_digest_is_refused_and_nothing_is_kept() {
    let profile = Profile::new();
    let mut bad = batch();
    bad.payloads[0].bytes = vec![0x00, 0xFF, 0x11];
    let mut content = Content::default();
    let refused = import_load(&profile.store, &bad, &mut content, AuditActor::Cli, at());
    assert_eq!(refused.unwrap_err(), BackendError::InvalidValue);
    for table in [
        "mig_run",
        "mig_id_map",
        "mig_payload",
        "mig_skipped",
        "blob",
        "fin_document_number",
    ] {
        assert_eq!(profile.count(table), 0, "{table}");
    }
}

#[test]
fn fr_mig_05_id_map() {
    let profile = Profile::new();
    let mut content = Content::default();
    let outcome = load(&profile, &batch(), &mut content);
    let ImportOutcome::Loaded(run) = outcome else {
        panic!("a first load stages the run");
    };
    assert_eq!(run.state, MigrationRunState::Staged);
    assert_eq!(run.run.source_set_sha256, source_set());

    // One map row per staged row.
    assert_eq!(profile.count("mig_id_map"), 2);
    profile
        .store
        .write(|tx| {
            let found = tx.target_of("invoices", "A-17")?.unwrap();
            assert_eq!(found, mapping("invoices", "A-17", "invoice", 22));
            assert_eq!(
                tx.target_of("clients", "C-0042")?.unwrap().target_id,
                id(21)
            );
            assert_eq!(tx.target_of("clients", "C-9999")?, None);
            assert_eq!(tx.source_files(MigrationRunId(id(10)))?.len(), 2);
            assert_eq!(tx.skipped(MigrationRunId(id(10)))?.len(), 1);
            assert_eq!(tx.payloads(MigrationRunId(id(10)))?.len(), 1);
            Ok(())
        })
        .unwrap();

    // The same source set again finds the run and writes nothing.
    let audit_before = profile.count("audit_event");
    let puts = content.puts;
    let mut again = batch();
    again.run.id = MigrationRunId(id(11));
    again.ids.push(mapping("clients", "C-0099", "client", 23));
    let ImportOutcome::AlreadyStaged(existing) = load(&profile, &again, &mut content) else {
        panic!("the source set was staged");
    };
    assert_eq!(existing.run.id, MigrationRunId(id(10)));
    assert_eq!(profile.count("mig_run"), 1);
    assert_eq!(profile.count("mig_id_map"), 2);
    assert_eq!(profile.count("audit_event"), audit_before);
    assert_eq!(content.puts, puts);
}

#[test]
fn fr_mig_05_a_source_row_keeps_its_first_target() {
    let profile = Profile::new();
    let mut content = Content::default();
    load(&profile, &batch(), &mut content);
    let run = MigrationRunId(id(10));
    let err = profile
        .store
        .write(|tx| tx.put_id(run, &mapping("clients", "C-0042", "client", 99)))
        .unwrap_err();
    assert_eq!(err, BackendError::IdempotencyMismatch);
    profile
        .store
        .write(|tx| tx.put_id(run, &mapping("clients", "C-0042", "client", 21)))
        .unwrap();
    assert_eq!(profile.count("mig_id_map"), 2);
}

#[test]
fn fr_mig_05_mig_run_is_unique_on_the_source_set_hash() {
    let profile = Profile::new();
    let mut content = Content::default();
    load(&profile, &batch(), &mut content);
    let second = NewMigrationRun {
        id: MigrationRunId(id(12)),
        ..batch().run
    };
    let refused = profile
        .store
        .write(|tx| tx.insert_run(&second, &[]))
        .unwrap_err();
    assert_eq!(refused, BackendError::Conflict);
    let direct = profile.database().execute(
        "INSERT INTO mig_run(id, source_set_sha256, mapping_version, mapping_sha256, tool_version,
            state, created_at, updated_at)
         VALUES (?1, ?2, '1', ?3, '0', 'staged', 'x', 'x')",
        rusqlite::params![id(13).to_string(), source_set(), "cd".repeat(32)],
    );
    assert!(direct.is_err());
    assert_eq!(profile.count("mig_run"), 1);
}

#[test]
fn fr_mig_05_legacy_number_is_preserved_and_internal_allocation_never_equals_it() {
    let profile = Profile::new();
    let mut content = Content::default();
    let mut staged = batch();
    staged.numbers.push(LegacyNumber {
        id: id(42),
        kind: DocumentKind::Invoice,
        number: "IV-0020".into(),
        scope: None,
    });
    load(&profile, &staged, &mut content);

    let (number, origin, sequence): (String, String, Option<String>) = profile
        .database()
        .query_row(
            "SELECT number, origin, sequence_id FROM fin_document_number WHERE number='A-17'",
            [],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        )
        .unwrap();
    assert_eq!(
        (number.as_str(), origin.as_str(), sequence),
        ("A-17", "legacy", None)
    );
    assert_eq!(profile.count("fin_document_number"), 2);

    profile
        .store
        .write(|tx| {
            // The numbering rule asks this before it issues a number.
            assert!(tx.number_taken(DocumentKind::Invoice, "A-17")?);
            assert!(!tx.number_taken(DocumentKind::CreditNote, "A-17")?);
            // An internal code never reproduces a preserved number.
            for _ in 0..25 {
                let code = tx.allocate_code(CodeSeries::Invoice, at(), AuditActor::Cli)?;
                // Series digits are padded: compare the number, not the text.
                let (_, digits) = code.as_str().split_once('-').unwrap();
                assert!(digits.parse::<u64>().unwrap() > 20, "{}", code.as_str());
                assert_ne!(code.as_str(), "IV-0020");
            }
            Ok(())
        })
        .unwrap();
}

#[test]
fn fr_mig_05_a_repeated_legacy_number_is_refused() {
    let profile = Profile::new();
    let mut content = Content::default();
    let mut twice = batch();
    twice.numbers.push(twice.numbers[0].clone());
    let refused = import_load(&profile.store, &twice, &mut content, AuditActor::Cli, at());
    assert_eq!(refused.unwrap_err(), BackendError::Conflict);
    assert_eq!(profile.count("mig_run"), 0);
    assert_eq!(profile.count("fin_document_number"), 0);

    // The same number of another client is another number.
    twice.numbers[1].id = id(201);
    twice.numbers[1].scope = Some(id(202));
    load(&profile, &twice, &mut content);
    assert_eq!(profile.count("fin_document_number"), 2);
}

#[test]
fn fr_mig_02_runs_move_forward_only_and_a_run_is_signed_once() {
    let profile = Profile::new();
    let mut content = Content::default();
    load(&profile, &batch(), &mut content);
    let run = MigrationRunId(id(10));
    let report = "ef".repeat(32);
    let later = UtcTimestamp::parse_rfc3339("2027-03-01T11:00:00.000Z").unwrap();

    profile
        .store
        .write(|tx| {
            // Not in the state asked for.
            let wrong = tx
                .move_run(
                    run,
                    MigrationRunState::Reconciled,
                    MigrationRunState::SignedOff,
                    None,
                    later,
                )
                .unwrap_err();
            assert_eq!(wrong, BackendError::Rule(RuleViolation::InvalidTransition));
            let missing = tx
                .move_run(
                    MigrationRunId(id(99)),
                    MigrationRunState::Staged,
                    MigrationRunState::Reconciled,
                    None,
                    later,
                )
                .unwrap_err();
            assert_eq!(missing.code(), BackendError::NotFound.code());
            tx.move_run(
                run,
                MigrationRunState::Staged,
                MigrationRunState::Reconciled,
                Some(&report),
                later,
            )?;
            let stored = tx.run(run)?.unwrap();
            assert_eq!(stored.state, MigrationRunState::Reconciled);
            assert_eq!(stored.report_sha256.as_deref(), Some(report.as_str()));
            assert_eq!(stored.updated_at, later);
            assert_eq!(tx.run_for_source_set(&source_set())?.unwrap().run.id, run);
            Ok(())
        })
        .unwrap();

    let signoff = StoredSignoff {
        run,
        report_sha256: report,
        decision: Signoff::Accept,
        signed_at: later,
    };
    profile
        .store
        .write(|tx| tx.record_signoff(&signoff))
        .unwrap();
    let again = profile
        .store
        .write(|tx| tx.record_signoff(&signoff))
        .unwrap_err();
    assert_eq!(again, BackendError::Rule(RuleViolation::InvalidTransition));
    let read = profile.store.write(|tx| tx.signoff(run)).unwrap();
    assert_eq!(read, Some(signoff));

    // A finished run does not move again.
    profile
        .store
        .write(|tx| {
            tx.move_run(
                run,
                MigrationRunState::Reconciled,
                MigrationRunState::Abandoned,
                None,
                later,
            )?;
            let stuck = tx
                .move_run(
                    run,
                    MigrationRunState::Abandoned,
                    MigrationRunState::Staged,
                    None,
                    later,
                )
                .unwrap_err();
            assert_eq!(stuck, BackendError::Rule(RuleViolation::InvalidTransition));
            Ok(())
        })
        .unwrap();
}
