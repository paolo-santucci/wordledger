//! The composition of the diagnostics tool: fixtures over a named development
//! profile, only ever on a synthetic dataset. It never creates a profile except
//! to seed it.

use std::{path::PathBuf, sync::Arc, thread, time::Instant};

use wl_application::{
    AuditActor, DatasetEnvironment, DatasetService, Expected, FixtureArtifacts, FixtureLoad,
    ReconcileService,
};
use wl_backend_api::{
    BackendError, BenchmarkOperation, BenchmarkReport, BuildInfo, DatasetInfo, FixtureAdmin,
    FixtureReport, OracleReport, Result,
};
use wl_domain::{Clock, FixtureSize, RecordCounts};
use wl_fixtures::{Fixture, FixtureManifest, GENERATOR_VERSION, generate};
use wl_persistence::{
    SUPPORTED_SCHEMA, SqliteBusinessStore, SqliteDatasetFiles, SqliteProfileCatalog,
};
use wl_platform::{FileProfileLock, ProfileLayout, RandomIdSource, SystemClock};

use crate::{SharedClock, artifacts::ProfileArtifacts};

mod archive;

pub use archive::{ArchiveProtection, DiagnosticsBackup, DiagnosticsRestore};

type Reconcile<A> = ReconcileService<
    SqliteBusinessStore,
    SqliteDatasetFiles,
    SqliteProfileCatalog,
    FileProfileLock,
    A,
>;

pub struct DiagnosticsBackend {
    root: PathBuf,
    build: BuildInfo,
    clock: Arc<dyn Clock>,
}

impl DiagnosticsBackend {
    /// The development profile named `profile`; a name that could leave the
    /// application directory is `InvalidValue`. Nothing is created here.
    pub fn open(profile: &str, build: BuildInfo) -> Result<Self> {
        Ok(Self::at(
            wl_platform::development_profile_dir(profile)?,
            build,
            Arc::new(SystemClock),
        ))
    }

    pub(crate) fn at(root: PathBuf, build: BuildInfo, clock: Arc<dyn Clock>) -> Self {
        Self { root, build, clock }
    }

    /// Creates the profile directory if needed.
    pub(crate) fn service<A: FixtureArtifacts>(&self, artifacts: A) -> Result<Reconcile<A>> {
        let layout = ProfileLayout::open(&self.root, Arc::clone(&self.clock))?;
        let locks = layout.locks();
        let catalog = SqliteProfileCatalog::new(&self.root);
        let datasets = DatasetService::new(
            SqliteDatasetFiles,
            catalog.clone(),
            locks,
            DatasetEnvironment {
                layout: Box::new(layout),
                clock: Box::new(SharedClock(Arc::clone(&self.clock))),
                ids: Box::new(RandomIdSource),
                actor: AuditActor::Diagnostics,
                app_version: env!("CARGO_PKG_VERSION").to_owned(),
                supported_schema: SUPPORTED_SCHEMA,
            },
        );
        let store = SqliteBusinessStore::registered(catalog);
        Ok(ReconcileService::new(datasets, store, artifacts))
    }

    /// For the operations that only read: a missing profile stays missing.
    fn existing(&self) -> Result<Reconcile<ProfileArtifacts>> {
        if !self.root.is_dir() {
            return Err(BackendError::DatasetNotInitialized);
        }
        self.service(ProfileArtifacts)
    }

    pub(crate) fn load(&self, fixture: &Fixture) -> Result<FixtureReport> {
        let manifest = &fixture.manifest;
        let bytes = manifest.to_bytes().map_err(|_| BackendError::Storage)?;
        let loaded = self.service(ProfileArtifacts)?.load(&FixtureLoad {
            batch: &fixture.batch,
            contents: &fixture.file_contents,
            manifest: &bytes,
        })?;
        Ok(FixtureReport {
            size: manifest.size,
            seed: manifest.seed,
            schema_version: loaded.schema_version,
            lineage_id: fixture.batch.lineage_id,
            counts: loaded.summary.counts,
            unknown_values: loaded.summary.unknown_values,
            manifest_sha256: loaded.manifest_sha256,
        })
    }

    /// Times one operation.
    fn measure(
        &self,
        operation: BenchmarkOperation,
        size: FixtureSize,
        seed: u64,
    ) -> Result<(u128, u64)> {
        let started = Instant::now();
        match operation {
            BenchmarkOperation::Seed => {
                let report = self.seed(size, seed)?;
                Ok((started.elapsed().as_millis(), rows(&report.counts)))
            }
            BenchmarkOperation::Check => {
                let report = self.check()?;
                let elapsed = started.elapsed().as_millis();
                if (report.size, report.seed) != (size, seed) {
                    return Err(BackendError::InvalidValue);
                }
                // A failing check is not a measurement.
                if !report.passed() {
                    return Err(BackendError::DatasetDamaged);
                }
                Ok((elapsed, rows(&self.info()?.counts)))
            }
            BenchmarkOperation::Backup | BenchmarkOperation::Restore => {
                // The synthetic guard comes before any other answer.
                self.info()?;
                self.measure_archive(operation, size, seed)
            }
        }
    }
}

impl FixtureAdmin for DiagnosticsBackend {
    fn seed(&self, size: FixtureSize, seed: u64) -> Result<FixtureReport> {
        self.load(&generate(size, seed)?)
    }

    fn check(&self) -> Result<OracleReport> {
        let ((size, seed), failures) = self.existing()?.check(expected)?;
        Ok(OracleReport {
            size,
            seed,
            failures,
        })
    }

    fn info(&self) -> Result<DatasetInfo> {
        self.existing()?.info()
    }

    fn benchmark(
        &self,
        operation: BenchmarkOperation,
        size: FixtureSize,
        seed: u64,
    ) -> Result<BenchmarkReport> {
        let (elapsed, rows) = self.measure(operation, size, seed)?;
        let cpus = thread::available_parallelism().map_or(1, |count| count.get());
        Ok(BenchmarkReport {
            operation,
            elapsed_ms: u64::try_from(elapsed).unwrap_or(u64::MAX),
            rows,
            seed,
            size,
            git_sha: self.build.git_sha.clone(),
            toolchain: self.build.toolchain.clone(),
            profile: self.build.profile.clone(),
            os: std::env::consts::OS.to_owned(),
            arch: std::env::consts::ARCH.to_owned(),
            cpus: u32::try_from(cpus).unwrap_or(u32::MAX),
        })
    }
}

/// The oracles of a manifest this build understands.
fn expected(bytes: &[u8]) -> Result<((FixtureSize, u64), Expected)> {
    let manifest = FixtureManifest::parse(bytes).map_err(|_| BackendError::InvalidValue)?;
    if manifest.generator_version != GENERATOR_VERSION {
        return Err(BackendError::InvalidValue);
    }
    let expected = Expected {
        schema_version: manifest.schema_version,
        lineage_id: manifest.lineage_id,
        counts: manifest.counts.into(),
        totals: manifest.totals,
        files: manifest.files,
        unknown_values: manifest.unknown_values,
        known_values: (manifest.known_values.into_iter())
            .map(|known| (known.probe, known.value))
            .collect(),
    };
    Ok(((manifest.size, manifest.seed), expected))
}

/// Generated rows: everything but the audit trail.
fn rows(counts: &RecordCounts) -> u64 {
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
