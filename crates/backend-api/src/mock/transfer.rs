//! The export and import operations of the mock. The mock reads and writes no
//! record: a method judges the request as every backend does (its shape, the
//! idempotency key of a run, a known run) and answers what a test queued, else
//! `UNSUPPORTED`.

use super::*;

impl TransferBackend for MockBackend {
    fn export_records(&self, req: &ExportRecords, cancel: &CancelToken) -> Result<ExportedFile> {
        req.validate()?;
        self.scripted("export_records", &(req, cancel))
    }

    fn import_dry_run(&self, req: &ImportRequest, cancel: &CancelToken) -> Result<ImportRunReport> {
        req.validate()?;
        self.scripted("import_dry_run", &(req, cancel))
    }

    fn import_run(
        &self,
        req: &ImportRequest,
        cancel: &CancelToken,
        _progress: &dyn ProgressSink,
    ) -> Result<ImportRunReport> {
        req.validate_run()?;
        self.scripted("import_run", &(req, cancel))
    }

    by_id! {
        fn import_get(id: ImportRunId) -> ImportRunReport;
    }
}
