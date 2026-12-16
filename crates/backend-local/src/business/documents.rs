//! The document contract over the local profile, and the two issue operations,
//! which render their original (AD-12). The adapters are resolved per request.

use std::fs::{File, OpenOptions};
use std::path::PathBuf;
use std::sync::Arc;

use wl_application::documents::issuance::{self, IssuancePorts};
use wl_application::documents::renditions::DocumentPorts;
use wl_application::documents::{StoredIssueJournal, ValidatorPort, bundle, preview, renditions};
use wl_application::files::{DesktopPort, ProfileSettings};
use wl_application::finance::{credits, invoices};
use wl_application::templates::catalogue::{TemplateLibrary, TemplatePorts};
use wl_application::{LockKind, ProfileCatalog, ProfileLock};
use wl_backend_api::{
    BackendError, CancelToken, CaptureFacts, CreditNoteId, CreditNoteView, DesktopAction,
    DesktopOutcome, DocumentBackend, DocumentQuery, DocumentSettingsAdmin, Execution, ExportedFile,
    FactsView, GenerateDocument, IdempotencyKey, IntegrityReport, InvoiceDetail, InvoiceId,
    IssueCreditNote, IssueInvoice, IssuerInput, IssuerView, Key, OperationId, Outcome, Page,
    PreviewPages, PreviewRequest, RecordKind, RecordRef, Regenerate, RenditionId, RenditionRow,
    RenditionView, Result, SaveWhat, UserChosenPath, ValidatorStatus,
};
use wl_platform::{Desktop, PlatformFilesystem};

use super::workspace::DraftDirectories;
use super::{Runner, internal_runner, runner};
use crate::blobs::DatasetBlobs;
use crate::document_ports::{JsonSnapshots, TypstAnalyzer, ZipPackager, builtins};
use crate::renderer::{WorkerRenderer, installed_worker};
use crate::validator::VeraPdfValidator;
use crate::working_copy::ClientFolderCopies;
use crate::{GuiBackend, LocalBackend};

/// Held shared while an issue is between its first and last step, so that
/// startup recovery never abandons a journal that is still being worked on.
const ISSUE_LOCK: &str = "issue.lock";
/// The dataset directory that holds the copies handed to viewers.
const OUTBOX: &str = "outbox";
/// The profile directory that drafts are checked out to.
const DRAFTS: &str = "drafts";

pub(crate) fn issue_lock(backend: &LocalBackend) -> Result<File> {
    OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(backend.root.join(ISSUE_LOCK))
        .map_err(|_| BackendError::Storage)
}

/// The adapters of one request, over the active dataset.
pub(crate) struct Adapters {
    pub(super) blobs: DatasetBlobs,
    renderer: WorkerRenderer,
    validator: VeraPdfValidator,
    pub(super) desktop: Arc<Desktop>,
    pub(super) files: PlatformFilesystem,
    drafts: DraftDirectories,
}

impl Adapters {
    /// `run` admits the caller and proves the dataset usable before anything
    /// is composed over it.
    pub(crate) fn open(backend: &LocalBackend, run: &Runner, op: OperationId) -> Result<Self> {
        run.read(op, |_, _| Ok(()))?;
        let active = backend.catalog().active()?;
        let directory: PathBuf = active
            .ok_or(BackendError::Storage)?
            .location
            .directory()
            .to_path_buf();
        let location = wl_application::DatasetLocation::new(&directory);
        let desktop = Arc::new(Desktop::new(directory.join(OUTBOX)));
        let worker = backend.worker.clone().unwrap_or_else(installed_worker);
        Ok(Self {
            blobs: DatasetBlobs::new(&location),
            renderer: WorkerRenderer::new(worker),
            validator: validator(backend)?,
            files: PlatformFilesystem::new(Arc::clone(&desktop) as Arc<dyn DesktopPort>),
            desktop,
            drafts: DraftDirectories::new(backend.root.join(DRAFTS)),
        })
    }

    pub(crate) fn library(&self) -> Result<TemplateLibrary<'_, JsonSnapshots, PlatformFilesystem>> {
        let ports = TemplatePorts {
            packager: &ZipPackager,
            blobs: &self.blobs,
            renderer: &self.renderer,
            analyzer: &TypstAnalyzer,
            workspace: &self.drafts,
            codec: &JsonSnapshots,
            filesystem: &self.files,
        };
        TemplateLibrary::new(ports, builtins())
    }

    fn documents<'a>(
        &'a self,
        library: &'a TemplateLibrary<'a, JsonSnapshots, PlatformFilesystem>,
    ) -> DocumentPorts<'a, JsonSnapshots, TemplateLibrary<'a, JsonSnapshots, PlatformFilesystem>>
    {
        DocumentPorts {
            renderer: &self.renderer,
            validator: &self.validator,
            blobs: &self.blobs,
            packager: &ZipPackager,
            codec: &JsonSnapshots,
            templates: library,
        }
    }

    pub(crate) fn copies<'a>(
        &'a self,
        backend: &'a LocalBackend,
    ) -> Result<ClientFolderCopies<'a>> {
        Ok(ClientFolderCopies {
            backend,
            folders: internal_runner(backend)?,
            files: &self.files,
            desktop: self.desktop.as_ref(),
            blobs: &self.blobs,
        })
    }

    pub(crate) fn issuance<'a>(
        &'a self,
        library: &'a TemplateLibrary<'a, JsonSnapshots, PlatformFilesystem>,
        copies: &'a ClientFolderCopies<'a>,
        cancel: &'a CancelToken,
    ) -> IssuancePorts<
        'a,
        JsonSnapshots,
        TemplateLibrary<'a, JsonSnapshots, PlatformFilesystem>,
        ClientFolderCopies<'a>,
    > {
        IssuancePorts {
            renderer: &self.renderer,
            validator: &self.validator,
            blobs: &self.blobs,
            packager: &ZipPackager,
            codec: &JsonSnapshots,
            templates: library,
            copies,
            cancel,
        }
    }
}

fn validator(backend: &LocalBackend) -> Result<VeraPdfValidator> {
    Ok(VeraPdfValidator::new(
        backend.catalog().validator_path()?,
        backend.root.join("validator-tmp"),
    ))
}

/// Takes the issue lock for a confirmed issue only; a dry run writes nothing.
fn issuing(backend: &LocalBackend, execution: &Execution) -> Result<Option<File>> {
    if !matches!(execution, Execution::Confirm(_) | Execution::Owner(_)) {
        return Ok(None);
    }
    let lock = issue_lock(backend)?;
    lock.lock_shared().map_err(|_| BackendError::Storage)?;
    Ok(Some(lock))
}

pub(super) fn issue_invoice(
    backend: &LocalBackend,
    id: InvoiceId,
    rev: i64,
    request: &IssueInvoice,
    key: Key<'_>,
    execution: Execution,
    cancel: &CancelToken,
) -> Result<Outcome<InvoiceDetail>> {
    let op = OperationId::InvoiceIssue;
    let run = runner(backend, op)?;
    let adapters = Adapters::open(backend, &run, op)?;
    let library = adapters.library()?;
    let copies = adapters.copies(backend)?;
    let ports = adapters.issuance(&library, &copies, cancel);
    let _issuing = issuing(backend, &execution)?;
    invoices::issue_documented(&run, &ports, id, rev, request, key, execution)
}

pub(super) fn issue_credit_note(
    backend: &LocalBackend,
    id: CreditNoteId,
    rev: i64,
    request: &IssueCreditNote,
    key: Key<'_>,
    execution: Execution,
    cancel: &CancelToken,
) -> Result<Outcome<CreditNoteView>> {
    let op = OperationId::CreditNoteIssue;
    let run = runner(backend, op)?;
    let adapters = Adapters::open(backend, &run, op)?;
    let library = adapters.library()?;
    let copies = adapters.copies(backend)?;
    let ports = adapters.issuance(&library, &copies, cancel);
    let _issuing = issuing(backend, &execution)?;
    credits::issue_documented(&run, &ports, id, rev, request, key, execution)
}

/// Writes the working copy a committed issue still owes.
pub(crate) fn publish(backend: &LocalBackend, row: &StoredIssueJournal) -> Result<()> {
    let op = match row.record.kind {
        RecordKind::CreditNote => OperationId::CreditNoteIssue,
        _ => OperationId::InvoiceIssue,
    };
    let run = runner(backend, op)?;
    let adapters = Adapters::open(backend, &run, op)?;
    let library = adapters.library()?;
    let copies = adapters.copies(backend)?;
    let cancel = CancelToken::default();
    let ports = adapters.issuance(&library, &copies, &cancel);
    issuance::publish_copy(&run, &ports, op, &row.key, row.record).map(drop)
}

/// Runs `work` over the composed adapters of a caller that may run `op`.
pub(super) fn composed<T>(
    backend: &LocalBackend,
    op: OperationId,
    work: impl FnOnce(&Runner, &Adapters) -> Result<T>,
) -> Result<T> {
    let run = runner(backend, op)?;
    let adapters = Adapters::open(backend, &run, op)?;
    work(&run, &adapters)
}

fn with_documents<T>(
    backend: &LocalBackend,
    op: OperationId,
    work: impl for<'a> FnOnce(
        &Runner,
        &Adapters,
        &DocumentPorts<'a, JsonSnapshots, TemplateLibrary<'a, JsonSnapshots, PlatformFilesystem>>,
    ) -> Result<T>,
) -> Result<T> {
    composed(backend, op, |run, adapters| {
        let library = adapters.library()?;
        work(run, adapters, &adapters.documents(&library))
    })
}

/// The external contract, identical for both backends.
macro_rules! compose_documents {
    ($backend:ty) => {
        impl DocumentBackend for $backend {
            fn document_list(&self, q: &DocumentQuery) -> Result<Page<RenditionRow>> {
                let run = runner(self.local(), OperationId::DocumentList)?;
                renditions::list(&run, q)
            }

            fn document_get(&self, id: RenditionId) -> Result<RenditionView> {
                composed(self.local(), OperationId::DocumentGet, |run, adapters| {
                    renditions::get(run, &adapters.blobs, id)
                })
            }

            fn document_preview(
                &self,
                r: &PreviewRequest,
                cancel: &CancelToken,
            ) -> Result<PreviewPages> {
                let op = OperationId::DocumentPreview;
                with_documents(self.local(), op, |run, _, ports| {
                    preview::preview(run, ports, r, cancel)
                })
            }

            fn document_regenerate(
                &self,
                id: RenditionId,
                r: &Regenerate,
                key: &IdempotencyKey,
                cancel: &CancelToken,
            ) -> Result<RenditionView> {
                let op = OperationId::DocumentRegenerate;
                with_documents(self.local(), op, |run, _, ports| {
                    renditions::regenerate(run, ports, id, r, key, cancel)
                })
            }

            fn document_export_pdf(&self, id: RenditionId) -> Result<ExportedFile> {
                let op = OperationId::DocumentExportPdf;
                composed(self.local(), op, |run, adapters| {
                    bundle::export_pdf(run, &adapters.blobs, id)
                })
            }

            fn document_export_bundle(&self, id: RenditionId) -> Result<ExportedFile> {
                let op = OperationId::DocumentExportBundle;
                with_documents(self.local(), op, |run, _, ports| {
                    bundle::export_bundle(run, ports, id)
                })
            }

            fn document_verify(&self, id: RenditionId) -> Result<IntegrityReport> {
                let op = OperationId::DocumentVerify;
                composed(self.local(), op, |run, adapters| {
                    renditions::verify(run, &adapters.blobs, id)
                })
            }

            fn issuer_get(&self) -> Result<IssuerView> {
                let run = runner(self.local(), OperationId::IssuerGet)?;
                renditions::issuer_get(&run)
            }
        }
    };
}

compose_documents!(LocalBackend);
compose_documents!(GuiBackend);

impl DocumentSettingsAdmin for GuiBackend {
    fn document_generate(
        &self,
        r: &GenerateDocument,
        key: &IdempotencyKey,
        cancel: &CancelToken,
    ) -> Result<RenditionView> {
        let op = OperationId::DocumentGenerate;
        with_documents(self.local(), op, |run, _, ports| {
            renditions::generate(run, ports, r, key, cancel)
        })
    }

    fn document_capture_facts(
        &self,
        record: RecordRef,
        expected_revision: i64,
        r: &CaptureFacts,
        exec: Execution,
    ) -> Result<Outcome<FactsView>> {
        let op = OperationId::DocumentCaptureFacts;
        composed(self.local(), op, |run, adapters| {
            renditions::capture_facts(
                run,
                &adapters.blobs,
                &JsonSnapshots,
                &adapters.files,
                record,
                expected_revision,
                r,
                exec,
            )
        })
    }

    fn document_open(&self, id: RenditionId, action: DesktopAction) -> Result<DesktopOutcome> {
        let op = match action {
            DesktopAction::Open => OperationId::DocumentOpen,
            DesktopAction::Print => OperationId::DocumentPrint,
        };
        composed(self.local(), op, |run, adapters| {
            bundle::open(run, &adapters.blobs, adapters.desktop.as_ref(), id, action)
        })
    }

    fn document_save_as(
        &self,
        id: RenditionId,
        what: SaveWhat,
        target: &UserChosenPath,
    ) -> Result<()> {
        let op = OperationId::DocumentSaveAs;
        with_documents(self.local(), op, |run, adapters, ports| {
            bundle::save_as(run, ports, &adapters.files, id, what, target)
        })
    }

    fn issuer_save(&self, expected_revision: Option<i64>, r: &IssuerInput) -> Result<IssuerView> {
        let op = OperationId::IssuerSave;
        composed(self.local(), op, |run, adapters| {
            renditions::issuer_save(run, &adapters.blobs, &adapters.files, expected_revision, r)
        })
    }

    fn validator_set(&self, executable: Option<UserChosenPath>) -> Result<ValidatorStatus> {
        let backend = self.local();
        {
            let _held = backend.locks()?.acquire(LockKind::MaintenanceExclusive)?;
            let path = executable.as_ref().map(UserChosenPath::path);
            backend.catalog().set_validator_path(path)?;
        }
        Ok(validator(backend)?.status())
    }

    fn validator_status(&self) -> Result<ValidatorStatus> {
        let run = runner(self.local(), OperationId::ValidatorStatus)?;
        renditions::validator_status(&run, &validator(self.local())?)
    }
}
