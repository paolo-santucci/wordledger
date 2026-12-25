//! The migration family of the mock (SP-spec M6 FR-18, FR-19): the contract
//! helpers apply, and the mock holds no reconciliation logic: it returns the
//! report a test stored and nothing it computed.

use wl_backend_api::mock::MockBackend;
use wl_backend_api::*;

fn id(byte: u8) -> RecordId {
    RecordId::from_bytes([byte; 16])
}

struct NoProgress;

impl ProgressSink for NoProgress {
    fn stage(&self, _: OperationStage) {}
}

fn source() -> MigrationSource {
    MigrationSource::Inline(vec![SourceFile {
        name: "CCLIENT.csv".to_owned(),
        bytes: Vec::new(),
    }])
}

fn key(text: &str) -> IdempotencyKey {
    IdempotencyKey(text.to_owned())
}

/// A report that no engine could have made: the digest hashes nothing and the
/// lines contradict each other.
fn stored_report(run: MigrationRunId) -> ReconciliationReport {
    ReconciliationReport {
        run,
        report_sha256: "not-a-digest".to_owned(),
        counts: Vec::new(),
        totals: Vec::new(),
        discrepancies: Vec::new(),
        skipped: Vec::new(),
        review: Vec::new(),
    }
}

#[test]
fn fr_arch_06_migration_unknown_run_is_not_found() {
    let mock = MockBackend::new();
    let run = MigrationRunId(id(9));
    let cancel = CancelToken::default();
    let not_found = Err(BackendError::NotFound);
    assert_eq!(mock.migration_report(run).map(drop), not_found);
    assert_eq!(mock.migration_abandon(run), not_found);
    let signoff = mock.migration_signoff(
        run,
        String::new(),
        Signoff::Reject,
        UserConfirmed::by_owner(),
        &cancel,
        &NoProgress,
    );
    assert_eq!(signoff.map(drop), not_found);
}

#[test]
fn fr_arch_06_migration_mock_returns_the_stored_report_unchanged() {
    let mock = MockBackend::new();
    let run = MigrationRunId(id(7));
    mock.know(run.0, 1);
    let stored = stored_report(run);
    mock.queue("migration_report", Ok(stored.clone()));
    // No digest is recomputed and nothing is reconciled.
    assert_eq!(mock.migration_report(run), Ok(stored));
    // The queue is empty: the mock invents no report.
    assert_eq!(mock.migration_report(run), Err(BackendError::Unsupported));
}

#[test]
fn fr_arch_06_migration_requests_are_judged_before_the_script() {
    let mock = MockBackend::new();
    let cancel = CancelToken::default();
    let none = MigrationSource::Inline(Vec::new());
    let unsafe_name = MigrationSource::Inline(vec![SourceFile {
        name: "../CCLIENT.csv".to_owned(),
        bytes: Vec::new(),
    }]);
    for bad in [none, unsafe_name] {
        assert_eq!(
            mock.migration_inventory(&bad).map(drop),
            Err(BackendError::InvalidValue)
        );
        assert_eq!(
            mock.migration_dry_run(&bad, &cancel).map(drop),
            Err(BackendError::InvalidValue)
        );
        let stage = mock.migration_stage(&bad, key("k-1"), Execution::DryRun, &cancel, &NoProgress);
        assert_eq!(stage.map(drop), Err(BackendError::InvalidValue));
    }
    let keyless = mock.migration_stage(&source(), key(""), Execution::DryRun, &cancel, &NoProgress);
    assert_eq!(
        keyless.map(drop),
        Err(BackendError::InvalidRequest(RequestProblem::IdempotencyKey))
    );
    // A well-formed request reaches the script, which holds nothing.
    assert_eq!(
        mock.migration_inventory(&source()).map(drop),
        Err(BackendError::Unsupported)
    );
}

#[test]
fn fr_arch_06_migration_mock_source_holds_no_reconciliation_logic() {
    let source = include_str!("../src/mock/migration.rs");
    for token in ["Sha256", "sha2::", "reconcile(", "wl_migration", "std::fs"] {
        assert!(!source.contains(token), "the mock names {token}");
    }
}
