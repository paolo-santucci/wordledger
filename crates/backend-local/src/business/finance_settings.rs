//! Numbering, base currency and saved exports, for the graphical interface
//! only.

use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::path::Path;

use wl_application::PathPolicy;
use wl_application::finance::{export, numbering};
use wl_backend_api::{
    BackendError, BaseCurrencyView, ExportRequest, ExportSaved, FinanceSettingsAdmin, NumberingId,
    NumberingInput, NumberingView, OperationId, Result,
};
use wl_domain::IdSource;
use wl_persistence::{JsonFinanceCodec, Rfc4180Renderer};
use wl_platform::{FilesystemPathPolicy, RandomIdSource};

use super::runner;
use crate::GuiBackend;
use crate::backups::failure;

impl FinanceSettingsAdmin for GuiBackend {
    fn define_numbering(&self, r: &NumberingInput) -> Result<NumberingView> {
        numbering::define(&runner(self.local(), OperationId::NumberingDefine)?, r)
    }

    fn update_numbering(
        &self,
        id: NumberingId,
        rev: i64,
        r: &NumberingInput,
    ) -> Result<NumberingView> {
        let run = runner(self.local(), OperationId::NumberingUpdate)?;
        numbering::update(&run, id, rev, r)
    }

    fn archive_numbering(&self, id: NumberingId, rev: i64) -> Result<NumberingView> {
        let run = runner(self.local(), OperationId::NumberingArchive)?;
        numbering::archive(&run, id, rev)
    }

    fn set_next_number(
        &self,
        id: NumberingId,
        rev: i64,
        period: &str,
        next_value: u64,
    ) -> Result<NumberingView> {
        let run = runner(self.local(), OperationId::NumberingSetNext)?;
        numbering::set_next(&run, id, rev, period, next_value)
    }

    fn base_currency(&self) -> Result<BaseCurrencyView> {
        numbering::base_currency(&runner(self.local(), OperationId::SettingsGetBaseCurrency)?)
    }

    fn set_base_currency(&self, currency: &str, rev: i64) -> Result<BaseCurrencyView> {
        let run = runner(self.local(), OperationId::SettingsSetBaseCurrency)?;
        numbering::set_base_currency(&run, currency, rev)
    }

    /// Writes a report to a new file outside the profile. An existing file is
    /// never replaced.
    fn save_export(&self, r: &ExportRequest, destination: &Path) -> Result<ExportSaved> {
        let op = OperationId::FinanceSaveExport;
        let run = runner(self.local(), op)?;
        let destination = FilesystemPathPolicy::new(&self.local().root)?
            .check_identity_location(destination, &[])
            .map_err(BackendError::DestinationRejected)?;
        let document = export::export(&run, op, &JsonFinanceCodec, &Rfc4180Renderer, r)?;
        publish(&destination, document.content.as_bytes()).map_err(failure)?;
        let name = destination.file_name().ok_or(BackendError::Storage)?;
        Ok(ExportSaved {
            file_name: name.to_string_lossy().into_owned(),
            bytes: document.content.len() as u64,
        })
    }
}

/// Gives `destination` the whole content or nothing: it is written beside it
/// under a temporary name, flushed and then renamed.
fn publish(destination: &Path, content: &[u8]) -> io::Result<()> {
    let folder = destination.parent().ok_or(io::ErrorKind::NotFound)?;
    let partial = folder.join(format!(
        ".wordlegger-export-{}.tmp",
        RandomIdSource.next_id()
    ));
    let written = write_new(&partial, content).and_then(|()| fs::rename(&partial, destination));
    if written.is_err() {
        // Best effort: the failure to report is the one above.
        let _ = fs::remove_file(&partial);
    }
    written?;
    // Other systems have no directory handle to flush.
    if cfg!(unix) {
        File::open(folder)?.sync_all()?;
    }
    Ok(())
}

/// A file only its owner can read: a report holds financial data.
fn write_new(path: &Path, content: &[u8]) -> io::Result<()> {
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    let mut file = options.open(path)?;
    file.write_all(content)?;
    file.sync_all()
}
