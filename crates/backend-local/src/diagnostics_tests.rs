//! Seeding and checking synthetic datasets over real files in a temporary
//! profile. Mutations are made by loading a changed batch against the original
//! manifest, or by changing the content files.

use super::diagnostics::DiagnosticsBackend;
use super::*;
use crate::artifacts::ProfileArtifacts;
use std::{
    collections::BTreeMap,
    fs,
    sync::atomic::{AtomicUsize, Ordering},
};
use wl_application::{DatasetLocation, FixtureArtifacts, FixtureLoad};
use wl_backend_api::{BenchmarkOperation, BuildInfo, FixtureAdmin, FixtureReport};
use wl_domain::{FileSummary, FixtureSize, RecordCounts};
use wl_fixtures::{Fixture, generate};

const SEED: u64 = 20_261_212;
const SMALL: FixtureSize = FixtureSize::Small;

fn build() -> BuildInfo {
    BuildInfo {
        git_sha: "abc123".into(),
        toolchain: "stable".into(),
        profile: "debug".into(),
    }
}

fn diagnostics(root: &Path) -> DiagnosticsBackend {
    DiagnosticsBackend::at(root.to_path_buf(), build(), Arc::new(SystemClock))
}

fn seeded(root: &Path) -> DiagnosticsBackend {
    let backend = diagnostics(root);
    backend.seed(SMALL, SEED).unwrap();
    backend
}

fn oracles(backend: &DiagnosticsBackend) -> Vec<String> {
    let report = backend.check().unwrap();
    report.failures.into_iter().map(|f| f.oracle).collect()
}

fn dataset(root: &Path) -> PathBuf {
    let mut found = fs::read_dir(root.join("datasets")).unwrap();
    let directory = found.next().unwrap().unwrap().path();
    assert!(found.next().is_none());
    directory
}

fn content_files(root: &Path) -> Vec<PathBuf> {
    let Ok(shards) = fs::read_dir(dataset(root).join("files")) else {
        return Vec::new();
    };
    let mut files: Vec<PathBuf> = shards
        .flat_map(|shard| fs::read_dir(shard.unwrap().path()).unwrap())
        .map(|file| file.unwrap().path())
        .collect();
    files.sort();
    files
}

/// Every file of the profile that holds data, with its bytes.
fn data_files(root: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    let mut found = BTreeMap::new();
    let mut pending = vec![root.to_path_buf()];
    while let Some(directory) = pending.pop() {
        for entry in fs::read_dir(directory).unwrap() {
            let path = entry.unwrap().path();
            let name = path.file_name().unwrap().to_str().unwrap();
            if name.ends_with(".lock") || name.ends_with("-shm") || name.ends_with("-wal") {
                continue;
            }
            if path.is_dir() {
                pending.push(path);
            } else {
                found.insert(path.clone(), fs::read(&path).unwrap());
            }
        }
    }
    found
}

fn business_rows(counts: RecordCounts) -> u64 {
    counts.client
        + counts.job
        + counts.invoice
        + counts.invoice_line
        + counts.payment
        + counts.allocation
        + counts.file
        + counts.fin_bank_fee
        + counts.fin_batch_item
        + counts.fin_batch_run
        + counts.fin_cash_reversal
        + counts.fin_component
        + counts.fin_credit_note
        + counts.fin_credit_note_line
        + counts.fin_document_number
        + counts.fin_exchange_rate
        + counts.fin_invoice
        + counts.fin_invoice_line
        + counts.fin_job_billing
        + counts.fin_numbering_counter
        + counts.fin_numbering_sequence
        + counts.fin_payment
        + counts.fin_rate_snapshot
        + counts.fin_refund
        + counts.fin_reversal
        + counts.fin_settlement
        + counts.fin_settlement_leg
        + counts.fin_share_adjustment
        + counts.doc_facts
        + counts.doc_issue_journal
        + counts.doc_issuer
        + counts.doc_rendition
        + counts.fs_entry
        + counts.fs_entry_version
        + counts.fs_folder_template
        + counts.fs_incident
        + counts.fs_operation
        + counts.fs_operation_step
        + counts.fs_record_folder
        + counts.tpl_default
        + counts.tpl_legacy_source
        + counts.tpl_template
        + counts.tpl_version
        + counts.tpl_version_file
}

fn assert_matches_fixture(report: &FixtureReport, fixture: &Fixture) {
    let expected = &fixture.manifest;
    assert_eq!(report.lineage_id, expected.lineage_id);
    assert_eq!(report.unknown_values, expected.unknown_values);
    assert_eq!(report.counts.job, expected.counts.job);
    assert_eq!(report.counts.file, expected.counts.file);
}

fn seed_then_check(size: FixtureSize) {
    let root = tempfile::tempdir().unwrap();
    let backend = diagnostics(root.path());
    let fixture = generate(size, SEED).unwrap();

    let report = backend.seed(size, SEED).unwrap();

    assert_matches_fixture(&report, &fixture);
    assert_eq!(report.schema_version, wl_persistence::SUPPORTED_SCHEMA);
    assert_eq!(
        fixture.manifest.schema_version,
        wl_persistence::SUPPORTED_SCHEMA
    );
    let manifest = fs::read(dataset(root.path()).join("fixture-manifest.json")).unwrap();
    assert_eq!(manifest, fixture.manifest.to_bytes().unwrap());
    assert_eq!(
        report.manifest_sha256,
        wl_persistence::sha256_hex(&manifest)
    );
    assert_eq!(content_files(root.path()).len(), fixture.batch.files.len());
    let check = backend.check().unwrap();
    assert_eq!(check.failures, []);
    assert_eq!((check.size, check.seed), (size, SEED));
    let info = backend.info().unwrap();
    assert!(info.synthetic);
    assert_eq!(info.counts, report.counts);
}

#[test]
fn a_seeded_small_dataset_passes_every_oracle() {
    seed_then_check(SMALL);
}

#[test]
#[ignore = "medium fixture: run explicitly"]
fn a_seeded_medium_dataset_passes_every_oracle() {
    seed_then_check(FixtureSize::Medium);
}

#[test]
fn each_database_mutation_names_its_oracle() {
    type Mutation = fn(&mut Fixture);
    let cases: [(Mutation, &[&str]); 4] = [
        (|f| f.batch.jobs[1].amount_minor += 1, &["totals"]),
        (
            |f| drop(f.batch.business.finance.bank_fees.pop()),
            &["count.fin_bank_fee", "totals"],
        ),
        (
            |f| f.batch.jobs[1].status = "LEGACY_OTHER".into(),
            &["unknown_values"],
        ),
        (
            |f| f.batch.jobs[0].title.push('!'),
            &["known_value.JB-000001.title"],
        ),
    ];
    for (mutate, expected) in cases {
        let root = tempfile::tempdir().unwrap();
        let backend = diagnostics(root.path());
        let mut fixture = generate(SMALL, SEED).unwrap();
        mutate(&mut fixture);

        backend.load(&fixture).unwrap();

        assert_eq!(oracles(&backend), expected);
    }
}

#[test]
fn a_changed_or_missing_content_file_names_its_oracle() {
    let root = tempfile::tempdir().unwrap();
    let backend = seeded(root.path());
    let file = content_files(root.path()).remove(0);
    let mut bytes = fs::read(&file).unwrap();
    bytes[0] ^= 1;
    fs::write(&file, bytes).unwrap();

    assert_eq!(oracles(&backend), ["content.digest"]);

    fs::remove_file(&file).unwrap();
    assert_eq!(
        oracles(&backend),
        ["content.count", "content.bytes", "content.digest"]
    );
}

#[test]
fn a_missing_manifest_is_a_failure_and_not_a_pass() {
    let root = tempfile::tempdir().unwrap();
    let backend = seeded(root.path());
    fs::remove_file(dataset(root.path()).join("fixture-manifest.json")).unwrap();

    assert_eq!(backend.check(), Err(BackendError::InvalidValue));
}

#[test]
fn a_second_seed_is_refused_and_changes_nothing() {
    let root = tempfile::tempdir().unwrap();
    let backend = seeded(root.path());
    let before = data_files(root.path());

    assert_eq!(backend.seed(SMALL, 1), Err(BackendError::DatasetNotEmpty));

    assert_eq!(data_files(root.path()), before);
}

fn assert_every_method_requires_synthetic(root: &Path) {
    let backend = diagnostics(root);
    let before = data_files(root);
    let refused = BackendError::SyntheticRequired;

    assert_eq!(backend.seed(SMALL, SEED), Err(refused));
    assert_eq!(backend.check(), Err(refused));
    assert_eq!(backend.info(), Err(refused));
    for operation in [
        BenchmarkOperation::Seed,
        BenchmarkOperation::Check,
        BenchmarkOperation::Backup,
        BenchmarkOperation::Restore,
    ] {
        assert_eq!(backend.benchmark(operation, SMALL, SEED), Err(refused));
    }
    assert_eq!(data_files(root), before);
}

#[test]
fn a_dataset_of_the_owner_is_never_touched() {
    let root = tempfile::tempdir().unwrap();
    let gui = GuiBackend::initialize(root.path(), Arc::new(SystemClock)).unwrap();
    gui.create_dataset(UserConfirmed::by_owner()).unwrap();

    assert_every_method_requires_synthetic(root.path());
}

#[test]
fn an_unregistered_store_is_never_touched() {
    let root = tempfile::tempdir().unwrap();
    fs::write(root.path().join("business.sqlite"), M1_STORE).unwrap();

    assert_every_method_requires_synthetic(root.path());
}

#[test]
fn reading_a_missing_profile_creates_nothing() {
    let directory = tempfile::tempdir().unwrap();
    let root = directory.path().join("absent");
    let backend = diagnostics(&root);
    let missing = BackendError::DatasetNotInitialized;

    assert_eq!(backend.check(), Err(missing));
    assert_eq!(backend.info(), Err(missing));
    assert_eq!(
        backend.benchmark(BenchmarkOperation::Check, SMALL, SEED),
        Err(missing)
    );
    assert!(!root.exists());
}

/// Real artifacts that run out of space after `writes` successful writes.
struct FullDisk {
    writes: AtomicUsize,
}

impl FullDisk {
    fn take(&self) -> Result<()> {
        // One thread writes, so the load and the store cannot interleave.
        let left = self.writes.load(Ordering::SeqCst);
        let left = left.checked_sub(1).ok_or(BackendError::DiskFull)?;
        self.writes.store(left, Ordering::SeqCst);
        Ok(())
    }
}

impl FixtureArtifacts for FullDisk {
    fn clear(&self, location: &DatasetLocation) -> Result<()> {
        ProfileArtifacts.clear(location)
    }
    fn write_content(&self, location: &DatasetLocation, sha256: &str, bytes: &[u8]) -> Result<()> {
        self.take()?;
        ProfileArtifacts.write_content(location, sha256, bytes)
    }
    fn content_summary(&self, location: &DatasetLocation) -> Result<FileSummary> {
        ProfileArtifacts.content_summary(location)
    }
    fn write_manifest(&self, location: &DatasetLocation, bytes: &[u8]) -> Result<String> {
        self.take()?;
        ProfileArtifacts.write_manifest(location, bytes)
    }
    fn read_manifest(&self, location: &DatasetLocation) -> Result<Option<Vec<u8>>> {
        ProfileArtifacts.read_manifest(location)
    }
}

fn holds(path: &Path, text: &str) -> bool {
    let bytes = fs::read(path).unwrap();
    bytes
        .windows(text.len())
        .any(|part| part == text.as_bytes())
}

#[test]
fn a_full_disk_leaves_no_rows_and_no_manifest() {
    let fixture = generate(SMALL, SEED).unwrap();
    let files = fixture.batch.files.len();
    // During the first file, the last file and the manifest.
    for writes in [0, files - 1, files] {
        let root = tempfile::tempdir().unwrap();
        let backend = diagnostics(root.path());
        let full = FullDisk {
            writes: AtomicUsize::new(writes),
        };

        let failed = backend.service(full).unwrap().load(&FixtureLoad {
            batch: &fixture.batch,
            contents: &fixture.file_contents,
            manifest: &fixture.manifest.to_bytes().unwrap(),
        });

        assert_eq!(failed.unwrap_err(), BackendError::DiskFull);
        assert_eq!(business_rows(backend.info().unwrap().counts), 0);
        assert!(!dataset(root.path()).join("fixture-manifest.json").exists());
        assert_eq!(content_files(root.path()), Vec::<PathBuf>::new());

        // The empty synthetic dataset is reused, and the registry follows it.
        let report = backend.seed(SMALL, 7).unwrap();
        assert_eq!(oracles(&backend), Vec::<String>::new());
        let lineage = report.lineage_id.to_string();
        assert!(holds(&root.path().join("profile.sqlite"), &lineage));
    }
}

#[test]
fn a_benchmark_records_what_ran_and_where() {
    let root = tempfile::tempdir().unwrap();
    let backend = diagnostics(root.path());

    let seeding = backend
        .benchmark(BenchmarkOperation::Seed, SMALL, SEED)
        .unwrap();
    let checking = backend
        .benchmark(BenchmarkOperation::Check, SMALL, SEED)
        .unwrap();

    let rows = business_rows(backend.info().unwrap().counts);
    for (report, operation) in [
        (seeding, BenchmarkOperation::Seed),
        (checking, BenchmarkOperation::Check),
    ] {
        assert_eq!(report.operation, operation);
        assert_eq!((report.rows, report.seed, report.size), (rows, SEED, SMALL));
        assert_eq!(report.git_sha, "abc123");
        assert_eq!(report.toolchain, "stable");
        assert_eq!(report.profile, "debug");
        assert_eq!(report.os, std::env::consts::OS);
        assert_eq!(report.arch, std::env::consts::ARCH);
        assert!(report.cpus >= 1);
    }
    // A check of another fixture than the loaded one measures nothing.
    assert_eq!(
        backend.benchmark(BenchmarkOperation::Check, SMALL, 1),
        Err(BackendError::InvalidValue)
    );
}

#[test]
fn a_backup_or_restore_benchmark_leaves_the_profile_as_it_was() {
    let directory = tempfile::tempdir().unwrap();
    let root = directory.path().join("profile");
    let backend = seeded(&root);
    let rows = business_rows(backend.info().unwrap().counts);
    let before = data_files(&root);

    for operation in [BenchmarkOperation::Backup, BenchmarkOperation::Restore] {
        let report = backend.benchmark(operation, SMALL, SEED).unwrap();

        assert_eq!(report.operation, operation);
        assert_eq!((report.rows, report.seed, report.size), (rows, SEED, SMALL));
    }

    assert_eq!(data_files(&root), before);
    // Only the profile: the throwaway one beside it is removed.
    assert_eq!(fs::read_dir(directory.path()).unwrap().count(), 1);
}
