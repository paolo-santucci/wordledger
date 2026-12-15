//! What leaves the content store: the stored PDF and source bundle of a
//! rendition, as bytes, to the OS viewer or to a file the owner chose. Stored
//! bytes are verified and never changed (FR-35, FR-36).

use std::sync::Arc;

use wl_backend_api::{
    BackendError, DesktopAction, DesktopOutcome, DocumentType, ExportedFile, OperationId,
    PdfFormat, RecordRef, RenditionId, Result, SaveWhat, UserChosenPath,
};
use wl_domain::files::RelPath;

use super::facts::SnapshotCodec;
use super::issuance::IssueTemplates;
use super::renditions::{self, DocumentPorts, verified};
use super::{BlobStore, StoredRendition};
use crate::files::{DesktopPort, Filesystem, ManagedFs, Placement};
use crate::runner::UseCase;
use crate::templates::BundleInput;
use crate::{AccessGate, BusinessStore, Fingerprinter, ProfileLock};

fn stored<S: BusinessStore>(
    run: &UseCase<S, impl ProfileLock, impl AccessGate, impl Fingerprinter>,
    op: OperationId,
    id: RenditionId,
) -> Result<(StoredRendition, RecordRef)> {
    run.read(op, |tx, _| {
        let row = renditions::rendition(tx, id)?;
        let record = renditions::record_ref(tx, row.record)?;
        Ok((row, record))
    })
}

/// An ASCII name that is safe as a file name.
fn file_name(doc_type: DocumentType, record: &RecordRef, extension: &str) -> String {
    let known = record.number.as_deref().or(record.code.as_deref());
    let label: String = known
        .map_or_else(|| record.id.to_string(), str::to_owned)
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .collect();
    format!("{}-{label}.{extension}", doc_type.code())
}

fn exported(file_name: String, media_type: &str, sha256: String, bytes: Vec<u8>) -> ExportedFile {
    ExportedFile {
        file_name,
        media_type: media_type.to_owned(),
        sha256,
        bytes,
        complete: true,
        omitted: Vec::new(),
    }
}

fn pdf_of<S: BusinessStore>(
    run: &UseCase<S, impl ProfileLock, impl AccessGate, impl Fingerprinter>,
    blobs: &dyn BlobStore,
    op: OperationId,
    id: RenditionId,
) -> Result<ExportedFile> {
    let (row, record) = stored(run, op, id)?;
    let bytes = verified(run, blobs, op, &row.pdf_sha256)?;
    let name = file_name(row.doc_type, &record, "pdf");
    Ok(exported(name, "application/pdf", row.pdf_sha256, bytes))
}

/// The stored bundle. What it had to leave out is asked of the packager again,
/// from the same template files.
fn bundle_of<S: BusinessStore>(
    run: &UseCase<S, impl ProfileLock, impl AccessGate, impl Fingerprinter>,
    ports: &DocumentPorts<'_, impl SnapshotCodec, impl IssueTemplates>,
    op: OperationId,
    id: RenditionId,
) -> Result<ExportedFile> {
    let (row, record) = stored(run, op, id)?;
    let bytes = verified(run, ports.blobs, op, &row.bundle_sha256)?;
    let (sheet, template) = run.read(op, |tx, _| {
        let sheet = renditions::stored_sheet(tx, ports.blobs, ports.codec, &row)?;
        let client = renditions::client_of(tx, row.record)?;
        let version = Some(row.template_version);
        let template =
            renditions::resolve(tx, ports.templates, &sheet, row.language, client, version)?;
        Ok((sheet, template))
    })?;
    let (files, _) = renditions::template_files(ports.blobs, &sheet, &template)?;
    let omitted = ports
        .packager
        .bundle(&BundleInput {
            files: renditions::package(files),
            main: template.main,
            data_json: Arc::from(ports.blobs.get(&row.snapshot_sha256)?),
            original_pdf: None,
            compiler: row.compiler,
            fonts_sha256: row.fonts_sha256,
            pdf_a: row.format == PdfFormat::PdfA2u,
            timestamp: row.created_at,
        })?
        .omitted;
    let name = file_name(row.doc_type, &record, "zip");
    Ok(ExportedFile {
        complete: omitted.is_empty(),
        omitted,
        ..exported(name, "application/zip", row.bundle_sha256, bytes)
    })
}

pub fn export_pdf<S: BusinessStore>(
    run: &UseCase<S, impl ProfileLock, impl AccessGate, impl Fingerprinter>,
    blobs: &dyn BlobStore,
    id: RenditionId,
) -> Result<ExportedFile> {
    pdf_of(run, blobs, OperationId::DocumentExportPdf, id)
}

pub fn export_bundle<S: BusinessStore>(
    run: &UseCase<S, impl ProfileLock, impl AccessGate, impl Fingerprinter>,
    ports: &DocumentPorts<'_, impl SnapshotCodec, impl IssueTemplates>,
    id: RenditionId,
) -> Result<ExportedFile> {
    bundle_of(run, ports, OperationId::DocumentExportBundle, id)
}

/// Hands a read-only copy of the verified PDF to the OS. An absent handler is
/// an outcome, not an error.
pub fn open<S: BusinessStore>(
    run: &UseCase<S, impl ProfileLock, impl AccessGate, impl Fingerprinter>,
    blobs: &dyn BlobStore,
    desktop: &dyn DesktopPort,
    id: RenditionId,
    action: DesktopAction,
) -> Result<DesktopOutcome> {
    let op = match action {
        DesktopAction::Open => OperationId::DocumentOpen,
        DesktopAction::Print => OperationId::DocumentPrint,
    };
    let pdf = pdf_of(run, blobs, op, id)?;
    let path = desktop.viewer_copy(&pdf.file_name, &pdf.bytes)?;
    match action {
        DesktopAction::Open => desktop.open(&path),
        DesktopAction::Print => desktop.print(&path),
    }
}

/// Writes a new file where the owner chose; an existing one is a `Conflict` and
/// stays as it is.
pub fn save_as<S: BusinessStore>(
    run: &UseCase<S, impl ProfileLock, impl AccessGate, impl Fingerprinter>,
    ports: &DocumentPorts<'_, impl SnapshotCodec, impl IssueTemplates>,
    files: &impl Filesystem,
    id: RenditionId,
    what: SaveWhat,
    target: &UserChosenPath,
) -> Result<()> {
    let op = OperationId::DocumentSaveAs;
    let exported = match what {
        SaveWhat::Pdf => pdf_of(run, ports.blobs, op, id)?,
        SaveWhat::Bundle => bundle_of(run, ports, op, id)?,
    };
    let path = target.path();
    let (Some(folder), Some(name)) = (
        path.parent(),
        path.file_name().and_then(|name| name.to_str()),
    ) else {
        return Err(BackendError::InvalidValue);
    };
    let name = RelPath::parse(name).map_err(|_| BackendError::InvalidValue)?;
    match files
        .open_root(folder)?
        .place(&exported.bytes, &name, None)?
    {
        Placement::Placed(_) => Ok(()),
        Placement::Conflict | Placement::Skipped => Err(BackendError::Conflict),
    }
}
