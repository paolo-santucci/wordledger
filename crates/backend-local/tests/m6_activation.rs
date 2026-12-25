//! The owner's signoff of a staged migration through the composed GUI backend
//! (FR-92): the report hash binds it, a refusal leaves the live dataset as it
//! was, and neither the command line nor MCP has a path to it (OQ-28b).
//! The synthetic staged dataset is written with the persistence load, the way a
//! staging run leaves it, in `imports/<run id>` of the profile.

#[path = "support/m5.rs"]
mod m5;

use std::fs;

use m5::{created, isolated, profile_name, root_of};
use wl_application::{
    AuditActor, BusinessStore, DatasetFiles, DatasetLocation, IdMapping, MigrationRunState,
    MigrationSignoffs, MigrationStaging, NewDatasetInfo, NewMigrationRun, OpaquePayload,
    ProfileCatalog,
};
use wl_backend_api::{
    BackendError, CancelToken, Execution, Exposure, IdempotencyKey, MigrationAdmin,
    MigrationBackend, MigrationRunId, MigrationSource, OperationId, OperationStage, ProgressSink,
    ReconciliationReport, Signoff, SourceEncoding, SourceFile, SourceFileInfo, UserConfirmed,
};
use wl_domain::{ImportedRecords, RecordId, UtcTimestamp};
use wl_persistence::import_load::{ContentSink, ImportBatch, ImportPayload, import_load};
use wl_persistence::{SqliteBusinessStore, SqliteDatasetFiles, SqliteProfileCatalog, sha256_hex};

const OPAQUE: [u8; 3] = [0x00, 0xFF, 0x10];

struct Quiet;

impl ProgressSink for Quiet {
    fn stage(&self, _: OperationStage) {}
}

struct Content(DatasetLocation);

impl ContentSink for Content {
    fn put(&mut self, sha256: &str, bytes: &[u8]) -> wl_backend_api::Result<()> {
        // The content store of a dataset: `files/<first two digits>/<digest>`.
        let directory = self.0.directory().join("files").join(&sha256[..2]);
        fs::create_dir_all(&directory).unwrap();
        fs::write(directory.join(sha256), bytes).unwrap();
        Ok(())
    }
}

fn run() -> MigrationRunId {
    MigrationRunId(RecordId::from_bytes([7; 16]))
}

fn latest() -> String {
    "ab".repeat(32)
}

fn at() -> UtcTimestamp {
    UtcTimestamp::parse_rfc3339("2027-01-20T12:00:00.000Z").unwrap()
}

/// A reconciled run staged beside the live dataset of `profile`.
fn stage(profile: &str) -> DatasetLocation {
    let location = DatasetLocation::new(root_of(profile).join("imports").join(run().0.to_string()));
    fs::create_dir_all(location.directory()).unwrap();
    let info = NewDatasetInfo {
        lineage_id: RecordId::from_bytes([9; 16]),
        synthetic: false,
        created_at: at(),
        created_by_version: "9.9.9".into(),
        actor: AuditActor::Gui,
    };
    SqliteDatasetFiles.create(&location, info).unwrap();
    let batch = ImportBatch {
        run: NewMigrationRun {
            id: run(),
            source_set_sha256: "cd".repeat(32),
            mapping_version: "to3000.v1".into(),
            mapping_sha256: "ef".repeat(32),
            tool_version: "9.9.9".into(),
            created_at: at(),
        },
        files: vec![SourceFileInfo {
            name: "CINVOICE.csv".into(),
            sha256: "12".repeat(32),
            len: 10,
            encoding: SourceEncoding::Cp1252,
            rows: 1,
        }],
        ids: vec![IdMapping {
            source_table: "CINVOICE".into(),
            source_key: "INV-0007".into(),
            target_kind: "invoice".into(),
            target_id: RecordId::from_bytes([3; 16]),
        }],
        payloads: vec![ImportPayload {
            payload: OpaquePayload {
                source_table: "CSAVEDFILTER".into(),
                source_key: "F-1".into(),
                column: "definition".into(),
                blob_sha256: sha256_hex(&OPAQUE),
            },
            bytes: OPAQUE.to_vec(),
        }],
        skipped: Vec::new(),
        numbers: Vec::new(),
        records: ImportedRecords::default(),
    };
    let store = SqliteBusinessStore::staged(location.clone());
    import_load(
        &store,
        &batch,
        &mut Content(location.clone()),
        AuditActor::Gui,
        at(),
    )
    .unwrap();
    store
        .write(|tx| {
            tx.move_run(
                run(),
                MigrationRunState::Staged,
                MigrationRunState::Reconciled,
                Some(&latest()),
                at(),
            )
        })
        .unwrap();
    location
}

fn live(profile: &str) -> RecordId {
    SqliteProfileCatalog::new(root_of(profile))
        .active()
        .unwrap()
        .unwrap()
        .instance
}

fn signoff(
    gui: &wl_backend_local::GuiBackend,
    hash: String,
    decision: Signoff,
) -> wl_backend_api::Result<wl_backend_api::ActivationReport> {
    gui.migration_signoff(
        run(),
        hash,
        decision,
        UserConfirmed::by_owner(),
        &CancelToken::default(),
        &Quiet,
    )
}

#[test]
fn fr_mig_02_a_run_that_was_never_staged_is_not_found() {
    isolated("fr_mig_02_a_run_that_was_never_staged_is_not_found", |_| {
        let gui = created(&profile_name("none"));

        let signed = signoff(&gui, latest(), Signoff::Accept);
        let abandoned = gui.migration_abandon(run());

        assert_eq!(signed.unwrap_err(), BackendError::NotFound);
        assert_eq!(abandoned.unwrap_err(), BackendError::NotFound);
    });
}

#[test]
fn fr_mig_02_signoff_with_an_old_report_hash_is_stale() {
    isolated("fr_mig_02_signoff_with_an_old_report_hash_is_stale", |_| {
        let name = profile_name("stale");
        let gui = created(&name);
        let location = stage(&name);
        let before = live(&name);

        let refused = signoff(&gui, "cd".repeat(32), Signoff::Accept);

        assert_eq!(refused.unwrap_err(), BackendError::MigrationReportStale);
        assert_eq!(live(&name), before);
        let kept = SqliteBusinessStore::staged(location)
            .read(|tx| tx.run(run()))
            .unwrap();
        assert_eq!(kept.unwrap().state, MigrationRunState::Reconciled);
    });
}

#[test]
fn fr_mig_02_reject_through_the_gui_backend_leaves_the_live_dataset() {
    isolated(
        "fr_mig_02_reject_through_the_gui_backend_leaves_the_live_dataset",
        |_| {
            let name = profile_name("reject");
            let gui = created(&name);
            let location = stage(&name);
            let before = live(&name);

            let report = signoff(&gui, latest(), Signoff::Reject).unwrap();

            assert!(report.retained_previous.is_none());
            assert_eq!(live(&name), before);
            let store = SqliteBusinessStore::staged(location);
            let state = store.read(|tx| tx.run(run())).unwrap().unwrap().state;
            assert_eq!(state, MigrationRunState::Rejected);
            let stored = store.read(|tx| tx.signoff(run())).unwrap().unwrap();
            assert_eq!(stored.decision, Signoff::Reject);
        },
    );
}

#[test]
fn fr_mig_02_abandon_through_the_gui_backend_removes_the_staging() {
    isolated(
        "fr_mig_02_abandon_through_the_gui_backend_removes_the_staging",
        |_| {
            let name = profile_name("abandon");
            let gui = created(&name);
            let location = stage(&name);
            let before = live(&name);

            gui.migration_abandon(run()).unwrap();

            assert_eq!(live(&name), before);
            assert!(!location.directory().exists());
        },
    );
}

/// A one-table sheet and its source, so that the staging composition itself
/// leaves the run, its report lines and the digest the signoff is bound to.
const SHEET: &str = r#"{"version":1,"tables":[{"source":"CCLIENT","target":"client","key":["ID"],
"columns":[{"source":"ID","target":"id","type":"text"},
{"source":"NAME","target":"name","type":"text"}]}]}"#;

fn staged_by_the_backend(
    gui: &wl_backend_local::GuiBackend,
    profile: &str,
) -> ReconciliationReport {
    let sheet = root_of(profile).join("migration/to3000.v1.json");
    fs::create_dir_all(sheet.parent().unwrap()).unwrap();
    fs::write(sheet, SHEET).unwrap();
    let source = MigrationSource::Inline(vec![SourceFile {
        name: "CCLIENT.csv".into(),
        bytes: b"ID;NAME\nC-1;Alfa\nC-2;Beta\n".to_vec(),
    }]);
    gui.migration_stage(
        &source,
        IdempotencyKey("accept-0001".into()),
        Execution::Owner(UserConfirmed::by_owner()),
        &CancelToken::default(),
        &Quiet,
    )
    .unwrap()
}

/// The accepted path: the run is staged by the backend (its report lines and
/// digest are the staging load's), the signoff reads that latest report through
/// `imports::report`, and the activation replaces the live dataset and keeps
/// the prior one.
#[test]
fn fr_mig_02_accept_through_the_gui_backend_activates_and_retains_the_prior_dataset() {
    isolated(
        "fr_mig_02_accept_through_the_gui_backend_activates_and_retains_the_prior_dataset",
        |_| {
            let name = profile_name("accept");
            let gui = created(&name);
            let report = staged_by_the_backend(&gui, &name);
            assert!(!report.has_discrepancies(), "{:?}", report.discrepancies);
            let before = live(&name);

            let stale = gui.migration_signoff(
                report.run,
                latest(),
                Signoff::Accept,
                UserConfirmed::by_owner(),
                &CancelToken::default(),
                &Quiet,
            );
            assert_eq!(stale.unwrap_err(), BackendError::MigrationReportStale);
            assert_eq!(live(&name), before);

            let activated = gui
                .migration_signoff(
                    report.run,
                    report.report_sha256.clone(),
                    Signoff::Accept,
                    UserConfirmed::by_owner(),
                    &CancelToken::default(),
                    &Quiet,
                )
                .unwrap();

            assert_ne!(live(&name), before);
            assert!(activated.retained_previous.is_some() && activated.pre_operation.is_some());
        },
    );
}

#[test]
fn fr_mig_02_the_command_line_and_mcp_have_no_path_to_signoff_or_activation() {
    for op in [OperationId::MigrationSignoff, OperationId::MigrationAbandon] {
        let spec = op.spec();
        assert_eq!(
            (spec.cli, spec.mcp),
            (Exposure::Hidden, Exposure::Hidden),
            "{op:?}"
        );
    }
    let offered_to_adapters: Vec<_> = OperationId::ALL
        .iter()
        .filter(|op| op.code().starts_with("migration."))
        .filter(|op| {
            let spec = op.spec();
            spec.cli != Exposure::Hidden || spec.mcp != Exposure::Hidden
        })
        .map(|op| op.code())
        .collect();
    assert!(
        offered_to_adapters
            .iter()
            .all(|code| !code.ends_with("signoff") && !code.ends_with("abandon")),
        "{offered_to_adapters:?}"
    );
}
