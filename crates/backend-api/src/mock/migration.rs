//! The migration operations of the mock. The mock reads no source file, stages
//! no dataset and checks no figure: a method judges the request as every
//! backend does (the shape of the source, the idempotency key, a known run) and
//! answers the report a test queued, unchanged, else `UNSUPPORTED`.

use super::*;

impl MigrationBackend for MockBackend {
    fn migration_inventory(&self, src: &MigrationSource) -> Result<Inventory> {
        src.validate()?;
        self.scripted("migration_inventory", &(src,))
    }

    fn migration_dry_run(
        &self,
        src: &MigrationSource,
        cancel: &CancelToken,
    ) -> Result<MappingReport> {
        src.validate()?;
        self.scripted("migration_dry_run", &(src, cancel))
    }

    fn migration_stage(
        &self,
        src: &MigrationSource,
        key: IdempotencyKey,
        execution: Execution,
        cancel: &CancelToken,
        _progress: &dyn ProgressSink,
    ) -> Result<ReconciliationReport> {
        src.validate()?;
        key.validate()?;
        self.scripted("migration_stage", &(src, &key, execution, cancel))
    }

    by_id! {
        fn migration_report(run: MigrationRunId) -> ReconciliationReport;
    }
}

impl MigrationAdmin for MockBackend {
    fn migration_signoff(
        &self,
        run: MigrationRunId,
        report_sha256: String,
        decision: Signoff,
        confirmed: UserConfirmed,
        cancel: &CancelToken,
        _progress: &dyn ProgressSink,
    ) -> Result<ActivationReport> {
        self.known_revision(run.0)?;
        self.scripted(
            "migration_signoff",
            &(run, report_sha256, decision, confirmed, cancel),
        )
    }

    by_id! {
        fn migration_abandon(run: MigrationRunId) -> ();
    }
}
