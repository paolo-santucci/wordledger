//! Structured export and import over the local profile (FR-72..FR-78).
//!
//! Each operation composes the services of [wl_application::transfer] over the
//! local stores. The adapters live in the files below, one owner each:
//! [codec] reads and writes the tabular formats, [source] lists the rows of an
//! export through the module's own list operation and [sink] creates the
//! records of an import through the existing create use cases.
//!
//! Admission is the first step of every service: an export needs the Export
//! capability and an import its own operation, so a caller whose mode or policy
//! refuses it is turned away before a file is read or a row is listed.

mod codec;
mod sink;
mod source;
#[cfg(test)]
mod tests;

use std::fs::File;
use std::io::{ErrorKind, Read};

use wl_application::AccessGate;
use wl_application::transfer::{
    ContentHasher, ExportService, ImportService, NoTransferLog, SourceFiles, TransferGate,
    TransferLog,
};
use wl_backend_api::{
    BackendError, CancelToken, ExportRecords, ExportedFile, ImportRequest, ImportRunId,
    ImportRunReport, OperationId, Result, UserChosenPath,
};
use wl_persistence::SqliteBusinessStore;

use self::codec::FileCodec;
use self::sink::LocalSink;
use self::source::ListSource;
use crate::LocalBackend;

pub(super) fn export_records(
    backend: &LocalBackend,
    req: &ExportRecords,
    cancel: &CancelToken,
) -> Result<ExportedFile> {
    let adapters = Adapters::new(backend, FileCodec::writer());
    adapters.exporter(&NoTransferLog).export(req, cancel)
}

pub(super) fn import_dry_run(
    backend: &LocalBackend,
    req: &ImportRequest,
    cancel: &CancelToken,
) -> Result<ImportRunReport> {
    let adapters = Adapters::new(backend, FileCodec::reader(req.numbers, req.dates));
    adapters.importer(&NoTransferLog).dry_run(req, cancel)
}

pub(super) fn import_run(
    backend: &LocalBackend,
    req: &ImportRequest,
    cancel: &CancelToken,
) -> Result<ImportRunReport> {
    run_logged(backend, req, cancel, &NoTransferLog)
}

/// A run that reports to `log`. Nothing but codes, row numbers and counts
/// reaches it.
fn run_logged(
    backend: &LocalBackend,
    req: &ImportRequest,
    cancel: &CancelToken,
    log: &dyn TransferLog,
) -> Result<ImportRunReport> {
    let adapters = Adapters::new(backend, FileCodec::reader(req.numbers, req.dates));
    let begun_at = backend.clock.now();
    adapters.importer(log).run(req, cancel, begun_at)
}

pub(super) fn import_get(backend: &LocalBackend, id: ImportRunId) -> Result<ImportRunReport> {
    let adapters = Adapters::new(backend, FileCodec::writer());
    adapters.importer(&NoTransferLog).get(id)
}

/// The concrete ports of one request.
struct Adapters<'a> {
    gate: Admission<'a>,
    files: ChosenFiles,
    codec: FileCodec,
    hasher: Sha256Hasher,
    runs: SqliteBusinessStore,
    sink: LocalSink<'a>,
    source: ListSource<'a>,
}

impl<'a> Adapters<'a> {
    fn new(backend: &'a LocalBackend, codec: FileCodec) -> Self {
        Self {
            gate: Admission(backend),
            files: ChosenFiles,
            codec,
            hasher: Sha256Hasher,
            runs: backend.store(),
            sink: LocalSink::new(backend),
            source: ListSource::new(backend),
        }
    }

    fn exporter<'s>(&'s self, log: &'s dyn TransferLog) -> ExportService<'s> {
        ExportService {
            gate: &self.gate,
            source: &self.source,
            codec: &self.codec,
            hasher: &self.hasher,
            log,
        }
    }

    fn importer<'s>(&'s self, log: &'s dyn TransferLog) -> ImportService<'s> {
        ImportService {
            gate: &self.gate,
            files: &self.files,
            codec: &self.codec,
            hasher: &self.hasher,
            runs: &self.runs,
            sink: &self.sink,
            log,
        }
    }
}

/// The caller's access to a transfer operation: the policy as it stands, read
/// under its lock. An external caller whose mode does not offer the operation
/// (the MCP server never does) is refused with `ACCESS_DENIED`.
struct Admission<'a>(&'a LocalBackend);

impl TransferGate for Admission<'_> {
    fn allow(&self, op: OperationId) -> Result<()> {
        self.0.precheck(op)?;
        self.0.gate().guarded(op, &[], |_| Ok(()))
    }
}

struct Sha256Hasher;

impl ContentHasher for Sha256Hasher {
    fn sha256_hex(&self, bytes: &[u8]) -> String {
        wl_persistence::sha256_hex(bytes)
    }
}

/// Reads the file the owner chose in the graphical interface; no request that
/// came through JSON can name one.
struct ChosenFiles;

impl SourceFiles for ChosenFiles {
    fn read(&self, path: &UserChosenPath, max_bytes: usize) -> Result<Vec<u8>> {
        let file = File::open(path.path()).map_err(unreadable)?;
        let metadata = file.metadata().map_err(unreadable)?;
        if !metadata.is_file() {
            return Err(BackendError::FileMissing);
        }
        if metadata.len() > max_bytes as u64 {
            return Err(BackendError::ImportTooLarge);
        }
        // The file may have grown since it was measured: read one byte more
        // than allowed and refuse that.
        let mut bytes = Vec::new();
        file.take(max_bytes as u64 + 1)
            .read_to_end(&mut bytes)
            .map_err(unreadable)?;
        if bytes.len() > max_bytes {
            return Err(BackendError::ImportTooLarge);
        }
        Ok(bytes)
    }
}

fn unreadable(error: std::io::Error) -> BackendError {
    match error.kind() {
        ErrorKind::NotFound => BackendError::FileMissing,
        ErrorKind::PermissionDenied => BackendError::PermissionDenied,
        _ => BackendError::Storage,
    }
}
