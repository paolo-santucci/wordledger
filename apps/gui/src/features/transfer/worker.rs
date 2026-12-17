//! The transfer requests, run on the worker thread: the export of records to a
//! folder, the dry run and the run of an import, and the account statement. The
//! library is there for the documents this module generates and opens.

use std::fs::OpenOptions;
use std::io::{ErrorKind, Write};
use std::path::{Path, PathBuf};

use wl_backend_api::{
    BackendError, CancelToken, ClientId, CrmBackend, Cursor, DesktopAction, DesktopOutcome,
    ExportRecords, ExportedFile, GenerateDocument, IdempotencyKey, ImportRequest, ImportRunReport,
    OperationStage, Page, PathRejection, ProgressSink, RenditionId, TransferBackend,
};

use crate::features::catalog::worker::Clients;
use crate::messages::Failure;
use crate::worker::Library;

/// What the views ask for.
#[derive(Debug)]
pub enum Request {
    /// The clients that match a text, to choose the one of a statement.
    Clients {
        search: String,
        cursor: Option<Cursor>,
    },
    /// Writes the export into a folder under the name the backend gives it.
    Export {
        request: ExportRecords,
        folder: PathBuf,
    },
    /// Reads the file and writes nothing.
    DryRun(Box<ImportRequest>),
    /// The token is the owner's: cancelling it stops the run before its next
    /// chunk, and a retry with the same key skips what is done.
    Run {
        request: Box<ImportRequest>,
        cancel: CancelToken,
    },
    Statement {
        generate: Box<GenerateDocument>,
        key: IdempotencyKey,
    },
}

/// The file an export wrote.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Saved {
    pub file_name: String,
    pub bytes: u64,
}

/// A statement the backend generated, and what the desktop did with it. A
/// handler that does not open it is not a failure of the document.
#[derive(Debug)]
pub struct Generated {
    #[allow(
        dead_code,
        reason = "the reply says which rendition was opened; the window shows no more than that it was"
    )]
    pub rendition: RenditionId,
    pub opened: Result<DesktopOutcome, Failure>,
}

/// What the backend answered.
#[derive(Debug)]
pub enum Reply {
    Clients(Page<(ClientId, String, String)>),
    Exported(Saved),
    DryRun(Box<ImportRunReport>),
    Imported(Box<ImportRunReport>),
    Statement(Box<Generated>),
}

/// Whether the request only reads, which sends it to the read lane. A new
/// request that is not named here takes the write lane.
pub fn is_read(request: &Request) -> bool {
    matches!(request, Request::Clients { .. } | Request::DryRun(..))
}

/// An import reports no stage: the window shows that it works, not how far.
struct NoStages;

impl ProgressSink for NoStages {
    fn stage(&self, _: OperationStage) {}
}

/// Writes the bytes under the backend's name, never over a file that exists.
fn save(folder: &Path, file: &ExportedFile) -> Result<Saved, BackendError> {
    use PathRejection as P;
    let rejected = |reason| BackendError::DestinationRejected(reason);
    if !folder.is_absolute() {
        return Err(rejected(P::NotAbsolute));
    }
    let name = Path::new(&file.file_name);
    if name.file_name() != Some(name.as_os_str()) {
        return Err(BackendError::InvalidValue);
    }
    let target = folder.join(name);
    let mut out = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&target)
        .map_err(|error| {
            rejected(match error.kind() {
                ErrorKind::AlreadyExists => P::AlreadyExists,
                ErrorKind::NotFound => P::Missing,
                ErrorKind::NotADirectory => P::NotADirectory,
                _ => P::NotWritable,
            })
        })?;
    let written = out.write_all(&file.bytes).and_then(|()| out.sync_all());
    if written.is_err() {
        drop(out);
        // Half a file is not kept: it was this call that made it.
        let _ = std::fs::remove_file(&target);
        return Err(rejected(P::NotWritable));
    }
    Ok(Saved {
        file_name: file.file_name.clone(),
        bytes: file.bytes.len() as u64,
    })
}

fn statement(
    library: &impl Library,
    generate: &GenerateDocument,
    key: &IdempotencyKey,
) -> Result<Generated, Failure> {
    let view = library.document_generate(generate, key, &CancelToken::default())?;
    let opened = library
        .document_open(view.id, DesktopAction::Open)
        .map_err(Failure::from);
    Ok(Generated {
        rendition: view.id,
        opened,
    })
}

pub fn handle(
    backend: &(impl TransferBackend + CrmBackend),
    library: &impl Library,
    request: Request,
) -> Result<Reply, Failure> {
    Ok(match request {
        Request::Clients { search, cursor } => {
            Reply::Clients(Clients::search(backend, &search, cursor)?)
        }
        Request::Export { request, folder } => {
            let file = backend.export_records(&request, &CancelToken::default())?;
            Reply::Exported(save(&folder, &file)?)
        }
        Request::DryRun(request) => Reply::DryRun(Box::new(
            backend.import_dry_run(&request, &CancelToken::default())?,
        )),
        Request::Run { request, cancel } => {
            Reply::Imported(Box::new(backend.import_run(&request, &cancel, &NoStages)?))
        }
        Request::Statement { generate, key } => {
            Reply::Statement(Box::new(statement(library, &generate, &key)?))
        }
    })
}
