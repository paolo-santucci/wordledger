//! Import and export of template packages. A package is validated whole before
//! anything of it is stored, and an export never replaces a file.

use wl_backend_api::{
    BackendError, CancelToken, ImportReport, OperationId, PathRejection, Result, TemplateId,
    TemplateOrigin, TemplateVersionId, UserChosenPath,
};
use wl_domain::files::RelPath;

use super::catalogue::{Done, LIMITS, TemplateLibrary};
use super::versions::{NewDraft, compiled, suffixed};
use super::{StoredTemplate, TemplateTx, UnpackedPackage};
use crate::documents::facts::SnapshotCodec;
use crate::files::{Filesystem, ManagedFs, Placement};
use crate::runner::UseCase;
use crate::{AccessGate, BusinessStore, Fingerprinter, ProfileLock};

impl<C: SnapshotCodec, F: Filesystem> TemplateLibrary<'_, C, F> {
    /// The package becomes the first draft of a new template.
    pub fn import<S: BusinessStore>(
        &self,
        run: &UseCase<S, impl ProfileLock, impl AccessGate, impl Fingerprinter>,
        zip: &UserChosenPath,
        cancel: &CancelToken,
    ) -> Result<ImportReport> {
        let done = run.staged(
            OperationId::TemplateImport,
            &[],
            None,
            &(),
            |_, ctx| Ok(ctx.today),
            |today| {
                let bytes = self.read_chosen(zip, LIMITS.max_archive_bytes)?;
                let package = self.ports.packager.unpack(&bytes, LIMITS)?;
                let job = self.check_job(&package.manifest, &package.files, *today)?;
                let output = self.ports.renderer.render(&job, cancel)?;
                compiled(output.outcome)?;
                if cancel.is_cancelled() {
                    return Err(BackendError::Cancelled);
                }
                Ok((package, output.warnings))
            },
            |tx, ctx, _, (package, warnings): (UnpackedPackage, _)| {
                let files = package
                    .files
                    .iter()
                    .map(|file| self.store(tx, &file.path, &file.bytes, ctx.now))
                    .collect::<Result<Vec<_>>>()?;
                let manifest = &package.manifest;
                let id = ctx.ids.next_id();
                let code = if self.code_taken(tx, &manifest.code)? {
                    suffixed(&manifest.code, &id.to_string())
                } else {
                    manifest.code.clone()
                };
                let template = StoredTemplate {
                    id: TemplateId(id),
                    code,
                    doc_type: manifest.doc_type,
                    origin: TemplateOrigin::Imported,
                    name: manifest.name.clone(),
                    derived_from: None,
                    created_at: ctx.now,
                    revision: 0,
                };
                tx.insert_template(&template)?;
                let draft = NewDraft {
                    template: &template,
                    manifest,
                    parent: None,
                };
                let added = self.add_draft(tx, ctx, draft, &files)?;
                let report = ImportReport {
                    draft: added.value.reference,
                    files: u32::try_from(files.len()).map_err(|_| BackendError::InvalidValue)?,
                    warnings,
                };
                Ok(Done::new(report, "template", id))
            },
            |_, _| Err(BackendError::Storage),
        )?;
        Ok(done.value)
    }

    /// Writes the package of a version to a new file.
    pub fn export<S: BusinessStore>(
        &self,
        run: &UseCase<S, impl ProfileLock, impl AccessGate, impl Fingerprinter>,
        version: TemplateVersionId,
        target: &UserChosenPath,
    ) -> Result<()> {
        let files = run.read(OperationId::TemplateExport, |tx, _| {
            Ok(self.load(tx, version)?.files)
        })?;
        let zip = self.ports.packager.pack(&files)?;
        let (directory, name) = target
            .path()
            .parent()
            .zip(target.path().file_name().and_then(|name| name.to_str()))
            .ok_or(BackendError::InvalidValue)?;
        let name = RelPath::parse(name).map_err(|_| BackendError::InvalidValue)?;
        let root = self.ports.filesystem.open_root(directory)?;
        match root.place(&zip, &name, None)? {
            Placement::Placed(_) => Ok(()),
            Placement::Conflict | Placement::Skipped => Err(BackendError::DestinationRejected(
                PathRejection::AlreadyExists,
            )),
        }
    }

    /// The bytes of a chosen file of at most `limit` bytes.
    pub(super) fn read_chosen(&self, chosen: &UserChosenPath, limit: u64) -> Result<Vec<u8>> {
        let stat = self
            .ports
            .filesystem
            .stat_external(chosen.path())?
            .ok_or(BackendError::FileMissing)?;
        if stat.len > limit {
            return Err(BackendError::ImportTooLarge);
        }
        let bytes = self.ports.filesystem.read_external(chosen.path())?;
        // It may have grown since.
        if bytes.len() as u64 > limit {
            return Err(BackendError::ImportTooLarge);
        }
        Ok(bytes)
    }
}
