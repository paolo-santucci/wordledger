//! The export service: one module's rows through the tabular writer. Cells
//! keep their value type and currency; neutralising a formula is the writer's.

use wl_backend_api::{
    BackendError, CancelToken, ExportRecords, ExportedFile, OperationId, Result, TabularFormat,
};

use super::{
    ContentHasher, ExportSource, ExportTable, TabularCodec, TransferEvent, TransferGate,
    TransferLog,
};

pub struct ExportService<'a> {
    pub gate: &'a dyn TransferGate,
    pub source: &'a dyn ExportSource,
    pub codec: &'a dyn TabularCodec,
    pub hasher: &'a dyn ContentHasher,
    pub log: &'a dyn TransferLog,
}

const fn extension_and_media_type(format: TabularFormat) -> (&'static str, &'static str) {
    match format {
        TabularFormat::Csv => ("csv", "text/csv"),
        TabularFormat::Json => ("json", "application/json"),
        TabularFormat::Xlsx => (
            "xlsx",
            "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
        ),
    }
}

/// A source that answers a row with the wrong number of cells is a defect,
/// not something to write out.
fn checked(table: &ExportTable) -> Result<()> {
    let width = table.columns.len();
    if table.rows.iter().all(|row| row.len() == width) {
        Ok(())
    } else {
        Err(BackendError::InvalidValue)
    }
}

impl ExportService<'_> {
    pub fn export(&self, req: &ExportRecords, cancel: &CancelToken) -> Result<ExportedFile> {
        self.gate.allow(OperationId::ExportRecords)?;
        req.validate()?;
        if cancel.is_cancelled() {
            return Err(BackendError::Cancelled);
        }
        let table = self.source.table(&req.query, &req.columns, cancel)?;
        checked(&table)?;
        let bytes = self.codec.write(req.format, &table)?;
        let module = req.query.module_code();
        let (extension, media_type) = extension_and_media_type(req.format);
        self.log.event(&TransferEvent::Exported {
            module,
            rows: table.rows.len() as u64,
        });
        Ok(ExportedFile {
            file_name: format!("{module}.{extension}"),
            media_type: media_type.to_owned(),
            sha256: self.hasher.sha256_hex(&bytes),
            bytes,
            complete: true,
            omitted: Vec::new(),
        })
    }
}
