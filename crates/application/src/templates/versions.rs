//! Drafts, customization, checkout, reload and promotion. Only a draft is ever
//! written; a published or built-in version is derived from.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use wl_backend_api::{
    BackendError, CancelToken, CheckReport, Checkout, DraftFile, DraftFileConflict, DraftSide,
    FileChoice, LocalizedText, OperationId, ParamValues, ReloadReport, Result, TemplateId,
    TemplateOrigin, TemplateVersionId, TemplateVersionView, UnsafePathReason, VersionState,
    VirtualPath,
};
use wl_domain::{CivilDate, UtcTimestamp};

use super::catalogue::{
    Done, LIMITS, Loaded, PARAMS_PATH, SAMPLE_PATH, TemplateLibrary, refuse_font, shown,
};
use super::defaults::render_kind;
use super::{
    PackageFile, StoredTemplate, StoredTemplateFile, StoredTemplateVersion, TemplateManifest,
    TemplateTx, WorkspaceContent,
};
use crate::documents::facts::SnapshotCodec;
use crate::documents::{
    BlobTx, RenderFailure, RenderFile, RenderFileKind, RenderJob, RenderOperation, RenderOutcome,
    RenderOutput, RenditionTx, WorkerLimits,
};
use crate::files::Filesystem;
use crate::runner::{Ctx, UseCase};
use crate::{AccessGate, BusinessStore, BusinessTx, Fingerprinter, ProfileLock};

const DATA_PATH: &str = "data.json";
const VERSION: &str = "template_version";
const MAX_CODE_STEM: usize = 55;
const MAX_PATH_BYTES: usize = 255;
const MAX_PATH_DEPTH: usize = 8;
const EXTENSIONS: [&str; 12] = [
    "typ", "json", "csv", "txt", "png", "jpg", "jpeg", "gif", "svg", "otf", "ttf", "ttc",
];

/// The new draft of a template.
pub(super) struct NewDraft<'a> {
    pub(super) template: &'a StoredTemplate,
    pub(super) manifest: &'a TemplateManifest,
    pub(super) parent: Option<TemplateVersionId>,
}

/// A file whose disk content differs from the application and from the base.
struct Change {
    path: VirtualPath,
    base: Option<String>,
    app: Option<String>,
    disk: Option<String>,
}

impl Change {
    /// Both sides moved away from the base.
    fn conflicts(&self) -> bool {
        self.app != self.base
    }
}

/// What the workspace of a draft holds against the draft.
struct Comparison {
    changes: Vec<Change>,
    app: Vec<PackageFile>,
    disk: Vec<PackageFile>,
}

impl<C: SnapshotCodec, F: Filesystem> TemplateLibrary<'_, C, F> {
    /// A new template whose first draft holds the files of a published version.
    pub fn derive<S: BusinessStore>(
        &self,
        run: &UseCase<S, impl ProfileLock, impl AccessGate, impl Fingerprinter>,
        from: TemplateVersionId,
        name: LocalizedText,
    ) -> Result<TemplateVersionView> {
        if name.it.trim().is_empty() || name.en.trim().is_empty() {
            return Err(BackendError::InvalidValue);
        }
        let done = run.write(OperationId::TemplateDerive, &[], |tx, ctx| {
            let source = self.published_source(tx, from, ctx.now)?;
            let manifest = self.manifest(&source)?;
            let template = self.derived_template(tx, ctx, &source, name)?;
            let files = tx.version_files(from)?;
            let draft = NewDraft {
                template: &template,
                manifest: &manifest,
                parent: Some(from),
            };
            self.add_draft(tx, ctx, draft, &files)
        })?;
        Ok(done.value)
    }

    /// A draft that differs from a published version only in `params.json`.
    /// A built-in gets a derived template for it.
    pub fn customize<S: BusinessStore>(
        &self,
        run: &UseCase<S, impl ProfileLock, impl AccessGate, impl Fingerprinter>,
        from: TemplateVersionId,
        params: &ParamValues,
    ) -> Result<TemplateVersionView> {
        let done = run.write(OperationId::TemplateCustomize, &[], |tx, ctx| {
            let mut source = self.published_source(tx, from, ctx.now)?;
            let manifest = self.manifest(&source)?;
            let json = self.params_json(&manifest.parameters, params)?;
            let path = VirtualPath(PARAMS_PATH.to_owned());
            source.files.retain(|file| file.path != path);
            source.files.push(PackageFile {
                path: path.clone(),
                bytes: Arc::from(json.as_slice()),
            });
            self.validate(&source.files)?;
            let template = if source.template.origin == TemplateOrigin::Builtin {
                self.derived_template(tx, ctx, &source, source.template.name.clone())?
            } else {
                source.template.clone()
            };
            let mut files = tx.version_files(from)?;
            files.retain(|file| file.path != path);
            files.push(self.store(tx, &path, &json, ctx.now)?);
            let draft = NewDraft {
                template: &template,
                manifest: &manifest,
                parent: Some(from),
            };
            self.add_draft(tx, ctx, draft, &files)
        })?;
        Ok(done.value)
    }

    pub fn draft_file_get<S: BusinessStore>(
        &self,
        run: &UseCase<S, impl ProfileLock, impl AccessGate, impl Fingerprinter>,
        draft: TemplateVersionId,
        path: &VirtualPath,
    ) -> Result<DraftFile> {
        run.read(OperationId::TemplateDraftFileGet, |tx, _| {
            let Some(version) = tx.version(draft)? else {
                return Err(self.not_stored(draft));
            };
            let file = tx
                .version_files(draft)?
                .into_iter()
                .find(|file| file.path == *path)
                .ok_or(BackendError::NotFound)?;
            let bytes = self.ports.blobs.get(&file.sha256)?;
            Ok(DraftFile {
                path: file.path,
                text: String::from_utf8(bytes).map_err(|_| BackendError::InvalidValue)?,
                sha256: file.sha256,
                revision: shown(tx, version.revision)?,
            })
        })
    }

    pub fn draft_file_put<S: BusinessStore>(
        &self,
        run: &UseCase<S, impl ProfileLock, impl AccessGate, impl Fingerprinter>,
        draft: TemplateVersionId,
        expected_revision: i64,
        path: &VirtualPath,
        text: &str,
    ) -> Result<TemplateVersionView> {
        let done = run.write(OperationId::TemplateDraftFilePut, &[], |tx, ctx| {
            check_path(path)?;
            check_size(text.len())?;
            let (_, version) = self.current_draft(tx, draft, expected_revision)?;
            let collides = tx
                .version_files(draft)?
                .iter()
                .any(|file| file.path != *path && file.path.0.eq_ignore_ascii_case(&path.0));
            if collides {
                return Err(BackendError::PathCaseCollision);
            }
            let file = self.store(tx, path, text.as_bytes(), ctx.now)?;
            tx.put_version_file(draft, &file)?;
            self.touched(tx, version)
        })?;
        Ok(done.value)
    }

    /// Compiles a version with its sample data, holding nothing meanwhile.
    pub fn check<S: BusinessStore>(
        &self,
        run: &UseCase<S, impl ProfileLock, impl AccessGate, impl Fingerprinter>,
        version: TemplateVersionId,
        cancel: &CancelToken,
    ) -> Result<CheckReport> {
        let job = run.read(OperationId::TemplateCheck, |tx, ctx| {
            let loaded = self.load(tx, version)?;
            let manifest = self.manifest(&loaded)?;
            self.check_job(&manifest, &loaded.files, ctx.today)
        })?;
        report(self.ports.renderer.render(&job, cancel)?)
    }

    /// Writes a draft to its workspace for external editing.
    pub fn checkout<S: BusinessStore>(
        &self,
        run: &UseCase<S, impl ProfileLock, impl AccessGate, impl Fingerprinter>,
        draft: TemplateVersionId,
        expected_revision: i64,
    ) -> Result<Checkout> {
        let done = run.write(OperationId::TemplateCheckout, &[], |tx, _| {
            self.current_draft(tx, draft, expected_revision)?;
            let files = self.load(tx, draft)?.files;
            let checkout = Checkout {
                directory_display: self.ports.workspace.write(draft, &files)?,
                files: files.into_iter().map(|file| file.path).collect(),
            };
            Ok(Done::new(checkout, VERSION, draft.0))
        })?;
        Ok(done.value)
    }

    /// Brings external edits into the draft. With no choice, conflicts are
    /// reported and nothing is applied; choices that leave one out are
    /// `DraftConflict`.
    pub fn reload<S: BusinessStore>(
        &self,
        run: &UseCase<S, impl ProfileLock, impl AccessGate, impl Fingerprinter>,
        draft: TemplateVersionId,
        expected_revision: i64,
        choices: &[FileChoice],
    ) -> Result<ReloadReport> {
        let found = run.read(OperationId::TemplateReload, |tx, _| {
            self.current_draft(tx, draft, expected_revision)?;
            let content = self.ports.workspace.read(draft)?;
            self.compare(tx, draft, content.ok_or(BackendError::NotFound)?)
        })?;
        let conflicts = conflicts_of(&found.changes);
        let chosen = |path: &VirtualPath| {
            let choice = choices.iter().find(|choice| choice.path == *path);
            choice.map(|choice| choice.keep)
        };
        if conflicts
            .iter()
            .any(|conflict| chosen(&conflict.path).is_none())
        {
            if !choices.is_empty() {
                return Err(BackendError::DraftConflict);
            }
            return Ok(ReloadReport {
                applied: Vec::new(),
                conflicts,
            });
        }
        let applied: Vec<&VirtualPath> = found
            .changes
            .iter()
            .filter(|change| !change.conflicts() || chosen(&change.path) == Some(DraftSide::Disk))
            .map(|change| &change.path)
            .collect();
        let mut merged: BTreeMap<VirtualPath, PackageFile> = found
            .app
            .into_iter()
            .map(|file| (file.path.clone(), file))
            .collect();
        run.write(OperationId::TemplateReload, &[], |tx, ctx| {
            let (_, version) = self.current_draft(tx, draft, expected_revision)?;
            for &path in &applied {
                match found.disk.iter().find(|file| file.path == *path) {
                    Some(file) => {
                        let row = self.store(tx, path, &file.bytes, ctx.now)?;
                        tx.put_version_file(draft, &row)?;
                        merged.insert(path.clone(), file.clone());
                    }
                    None => {
                        tx.remove_version_file(draft, path)?;
                        merged.remove(path);
                    }
                }
            }
            self.touched(tx, version)
        })?;
        let merged: Vec<_> = merged.into_values().collect();
        self.ports.workspace.write(draft, &merged)?;
        Ok(ReloadReport {
            applied: applied.into_iter().map(|path| path.0.clone()).collect(),
            conflicts,
        })
    }

    /// Publishes a draft that passes the manifest, parameter and compile checks.
    pub fn promote<S: BusinessStore>(
        &self,
        run: &UseCase<S, impl ProfileLock, impl AccessGate, impl Fingerprinter>,
        draft: TemplateVersionId,
        expected_revision: i64,
        cancel: &CancelToken,
    ) -> Result<TemplateVersionView> {
        let done = run.staged(
            OperationId::TemplatePromote,
            &[],
            None,
            &(),
            |tx, ctx| self.promotable(tx, ctx, draft, expected_revision),
            |(manifest, job)| {
                compiled(self.ports.renderer.render(job, cancel)?.outcome)?;
                Ok((manifest.schema_major, manifest.languages.clone()))
            },
            |tx, ctx, _, (schema_major, languages)| {
                let (_, mut version) = self.current_draft(tx, draft, expected_revision)?;
                version.state = VersionState::Published;
                version.published_at = Some(ctx.now);
                version.schema_major = schema_major;
                version.languages = languages;
                self.touched(tx, version)
            },
            |_, _| Err(BackendError::Storage),
        )?;
        // The version is published; a workspace left behind is harmless.
        let _ = self.ports.workspace.discard(draft);
        Ok(done.value)
    }

    /// The manifest and compilation of a draft that may be published.
    fn promotable(
        &self,
        tx: &mut (impl TemplateTx + BusinessTx),
        ctx: &Ctx,
        draft: TemplateVersionId,
        expected_revision: i64,
    ) -> Result<(TemplateManifest, RenderJob)> {
        let (template, _) = self.current_draft(tx, draft, expected_revision)?;
        if let Some(content) = self.ports.workspace.read(draft)? {
            let found = self.compare(tx, draft, content)?;
            if !conflicts_of(&found.changes).is_empty() {
                return Err(BackendError::DraftConflict);
            }
        }
        let files = self.load(tx, draft)?.files;
        let manifest = self.validate(&files)?;
        if manifest.doc_type != template.doc_type {
            return Err(BackendError::TemplateInvalid);
        }
        let job = self.check_job(&manifest, &files, ctx.today)?;
        Ok((manifest, job))
    }

    pub fn discard_draft<S: BusinessStore>(
        &self,
        run: &UseCase<S, impl ProfileLock, impl AccessGate, impl Fingerprinter>,
        draft: TemplateVersionId,
        expected_revision: i64,
    ) -> Result<()> {
        run.write(OperationId::TemplateDiscardDraft, &[], |tx, _| {
            self.current_draft(tx, draft, expected_revision)?;
            tx.delete_draft(draft)?;
            Ok(Done::new((), VERSION, draft.0))
        })?;
        // The draft is gone; a workspace left behind is harmless.
        let _ = self.ports.workspace.discard(draft);
        Ok(())
    }

    /// The draft `id` as the caller last saw it.
    fn current_draft(
        &self,
        tx: &mut (impl TemplateTx + BusinessTx),
        id: TemplateVersionId,
        expected_revision: i64,
    ) -> Result<(StoredTemplate, StoredTemplateVersion)> {
        let Some(version) = tx.version(id)? else {
            return Err(self.not_stored(id));
        };
        let template = tx
            .template(version.template)?
            .ok_or(BackendError::DatasetDamaged)?;
        if version.state != VersionState::Draft {
            return Err(if template.origin == TemplateOrigin::Builtin {
                BackendError::TemplateBuiltin
            } else {
                BackendError::TemplateImmutable
            });
        }
        if shown(tx, version.revision)? != expected_revision {
            return Err(BackendError::Conflict);
        }
        Ok((template, version))
    }

    /// Why a version with no row cannot be used as a draft.
    fn not_stored(&self, id: TemplateVersionId) -> BackendError {
        match self.builtin_version(id) {
            Some(_) => BackendError::TemplateBuiltin,
            None => BackendError::NotFound,
        }
    }

    /// Stores a changed draft under its next revision.
    fn touched(
        &self,
        tx: &mut (impl TemplateTx + RenditionTx + BusinessTx),
        mut version: StoredTemplateVersion,
    ) -> Result<Done<TemplateVersionView>> {
        version.revision += 1;
        tx.update_version(&version)?;
        let view = self.version_view(tx, &version)?;
        Ok(Done::new(view, VERSION, version.id.0))
    }

    /// A published version to start from; a built-in is registered.
    fn published_source(
        &self,
        tx: &mut (impl TemplateTx + BlobTx),
        from: TemplateVersionId,
        now: UtcTimestamp,
    ) -> Result<Loaded> {
        if let Some(builtin) = self.builtin_version(from) {
            self.register(tx, builtin, now)?;
        }
        let source = self.load(tx, from)?;
        if source.version.state != VersionState::Published {
            return Err(BackendError::InvalidValue);
        }
        Ok(source)
    }

    fn derived_template(
        &self,
        tx: &mut impl TemplateTx,
        ctx: &Ctx,
        source: &Loaded,
        name: LocalizedText,
    ) -> Result<StoredTemplate> {
        let id = ctx.ids.next_id();
        let template = StoredTemplate {
            id: TemplateId(id),
            code: suffixed(&source.template.code, &id.to_string()),
            doc_type: source.template.doc_type,
            origin: TemplateOrigin::Derived,
            name,
            derived_from: Some(source.version.id),
            created_at: ctx.now,
            revision: 0,
        };
        tx.insert_template(&template)?;
        Ok(template)
    }

    pub(super) fn add_draft(
        &self,
        tx: &mut (impl TemplateTx + RenditionTx + BusinessTx),
        ctx: &Ctx,
        draft: NewDraft<'_>,
        files: &[StoredTemplateFile],
    ) -> Result<Done<TemplateVersionView>> {
        let versions = tx.versions_of(draft.template.id)?;
        let version = StoredTemplateVersion {
            id: TemplateVersionId(ctx.ids.next_id()),
            template: draft.template.id,
            version_no: versions.last().map_or(1, |last| last.version_no + 1),
            state: VersionState::Draft,
            schema_major: draft.manifest.schema_major,
            languages: draft.manifest.languages.clone(),
            parent: draft.parent,
            published_at: None,
            created_at: ctx.now,
            revision: 0,
        };
        tx.insert_version(&version, files)?;
        let view = self.version_view(tx, &version)?;
        Ok(Done::new(view, VERSION, version.id.0))
    }

    /// The compilation of `files` with the sample as data.
    pub(super) fn check_job(
        &self,
        manifest: &TemplateManifest,
        files: &[PackageFile],
        today: CivilDate,
    ) -> Result<RenderJob> {
        for file in files {
            refuse_font(&file.path.0, &file.bytes)?;
        }
        let mut inputs: Vec<RenderFile> = files
            .iter()
            .filter(|file| file.path.0 != DATA_PATH)
            .map(|file| {
                let sample = file.path.0 == SAMPLE_PATH;
                let path = if sample { DATA_PATH } else { &file.path.0 };
                RenderFile {
                    path: VirtualPath(path.to_owned()),
                    kind: render_kind(path),
                    bytes: file.bytes.clone(),
                }
            })
            .collect();
        if !files.iter().any(|file| file.path.0 == PARAMS_PATH) {
            let json = self.params_json(&manifest.parameters, &ParamValues::new())?;
            inputs.push(RenderFile {
                path: VirtualPath(PARAMS_PATH.to_owned()),
                kind: RenderFileKind::Data,
                bytes: Arc::from(json),
            });
        }
        Ok(RenderJob {
            operation: RenderOperation::Check,
            main: manifest.main.clone(),
            files: inputs,
            today,
            limits: WorkerLimits::default(),
        })
    }

    /// The files of a draft against its workspace.
    fn compare(
        &self,
        tx: &mut impl TemplateTx,
        draft: TemplateVersionId,
        content: WorkspaceContent,
    ) -> Result<Comparison> {
        for file in &content.files {
            check_path(&file.path)?;
            check_size(file.bytes.len())?;
        }
        let app = self.load(tx, draft)?.files;
        let hashes = |files: &[PackageFile]| {
            files
                .iter()
                .map(|file| Ok((file.path.clone(), self.ports.blobs.put(&file.bytes)?.sha256)))
                .collect::<Result<BTreeMap<_, _>>>()
        };
        let (app_hashes, disk_hashes) = (hashes(&app)?, hashes(&content.files)?);
        let base_hashes: BTreeMap<_, _> = content.base.into_iter().collect();
        let paths: BTreeSet<&VirtualPath> = app_hashes
            .keys()
            .chain(disk_hashes.keys())
            .chain(base_hashes.keys())
            .collect();
        let changes = paths
            .into_iter()
            .map(|path| Change {
                path: path.clone(),
                base: base_hashes.get(path).cloned(),
                app: app_hashes.get(path).cloned(),
                disk: disk_hashes.get(path).cloned(),
            })
            .filter(|change| change.disk != change.app && change.disk != change.base)
            .collect();
        Ok(Comparison {
            changes,
            app,
            disk: content.files,
        })
    }
}

fn conflicts_of(changes: &[Change]) -> Vec<DraftFileConflict> {
    changes
        .iter()
        .filter(|change| change.conflicts())
        .map(|change| DraftFileConflict {
            path: change.path.clone(),
            base_sha256: change.base.clone(),
            app_sha256: change.app.clone(),
            disk_sha256: change.disk.clone(),
        })
        .collect()
}

/// `code` made distinct by the end of an id, within the manifest bounds.
pub(super) fn suffixed(code: &str, id: &str) -> String {
    let stem = &code[..code.len().min(MAX_CODE_STEM)];
    format!("{stem}-{}", &id[id.len().saturating_sub(8)..])
}

fn check_size(length: usize) -> Result<()> {
    if length as u64 > LIMITS.max_file_bytes {
        return Err(BackendError::ImportTooLarge);
    }
    Ok(())
}

/// A relative path of plain ASCII components with a listed extension, as the
/// render worker accepts it.
fn check_path(path: &VirtualPath) -> Result<()> {
    use UnsafePathReason as Unsafe;
    let text = path.0.as_str();
    let refuse = |reason| Err(BackendError::PathUnsafe(reason));
    if text.len() > MAX_PATH_BYTES || text.split('/').count() > MAX_PATH_DEPTH {
        return refuse(Unsafe::Length);
    }
    if text.split('/').any(|part| matches!(part, "" | "." | "..")) {
        return refuse(Unsafe::Traversal);
    }
    let plain = |byte: u8| byte.is_ascii_alphanumeric() || b"._-/".contains(&byte);
    if !text.bytes().all(plain) {
        return refuse(Unsafe::Character);
    }
    let name = text.rsplit('/').next().unwrap_or(text);
    let listed = name
        .rsplit_once('.')
        .is_some_and(|(stem, extension)| !stem.is_empty() && EXTENSIONS.contains(&extension));
    if !listed || name.eq_ignore_ascii_case(DATA_PATH) {
        return refuse(Unsafe::Reserved);
    }
    Ok(())
}

/// The page count of a compilation that succeeded; a source that does not
/// compile is `TemplateInvalid`.
pub(super) fn compiled(outcome: RenderOutcome) -> Result<u32> {
    match outcome {
        RenderOutcome::Checked { page_count } => Ok(page_count),
        RenderOutcome::Failed { failure, .. } => Err(match failure.into() {
            BackendError::RenderFailed => BackendError::TemplateInvalid,
            refused => refused,
        }),
        RenderOutcome::Pdf { .. } | RenderOutcome::Raster { .. } => Err(BackendError::RenderFailed),
    }
}

/// A compile error or a denial is a report; an exceeded limit is an error.
fn report(output: RenderOutput) -> Result<CheckReport> {
    let mut diagnostics = output.warnings;
    let page_count = match output.outcome {
        RenderOutcome::Failed {
            failure,
            diagnostics: errors,
        } if !matches!(failure, RenderFailure::Limit(_)) => {
            diagnostics.extend(errors);
            None
        }
        outcome => Some(compiled(outcome)?),
    };
    Ok(CheckReport {
        ok: page_count.is_some(),
        page_count,
        diagnostics,
    })
}
