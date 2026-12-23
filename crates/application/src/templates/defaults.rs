//! Defaults and template resolution: explicit choice, then the client default,
//! then the global one. An incompatible candidate is reported, never skipped.

use wl_backend_api::snapshot::SCHEMA_MAJOR;
use wl_backend_api::{
    BackendError, ClientId, DefaultChoice, DefaultScope, DefaultView, DocumentType,
    Incompatibility, Language, OperationId, Resolution, ResolutionStep, Result, TemplateVersionId,
    VersionState,
};
use wl_domain::{IdSource, UtcTimestamp};

use super::catalogue::{
    Done, MANIFEST_PATH, PARAMS_PATH, SAMPLE_PATH, TemplateLibrary, reference, refuse_font, shown,
};
use super::{StoredDefault, StoredTemplate, StoredTemplateVersion, TemplateTx};
use crate::documents::facts::SnapshotCodec;
use crate::documents::issuance::{IssueTemplates, ResolvedTemplate, TemplateRequest};
use crate::documents::{BlobTx, RenderFile, RenderFileKind};
use crate::files::Filesystem;
use crate::runner::{Ctx, UseCase};
use crate::{AccessGate, BusinessStore, CrmTx, Fingerprinter, ProfileLock};

/// What a resolution is for.
struct Wanted {
    doc_type: DocumentType,
    schema_major: u32,
    language: Language,
    client: Option<ClientId>,
    explicit: Option<TemplateVersionId>,
}

impl<C: SnapshotCodec, F: Filesystem> TemplateLibrary<'_, C, F> {
    /// The default a document of this type, client and language would use.
    pub fn resolve_default<S: BusinessStore>(
        &self,
        run: &UseCase<S, impl ProfileLock, impl AccessGate, impl Fingerprinter>,
        doc_type: DocumentType,
        client: Option<ClientId>,
        language: Language,
    ) -> Result<Resolution> {
        let wanted = Wanted {
            doc_type,
            schema_major: SCHEMA_MAJOR,
            language,
            client,
            explicit: None,
        };
        run.read(OperationId::TemplateResolve, |tx, _| {
            resolution(tx, &wanted)
        })
    }

    /// Sets or, with no choice, removes the default of a scope and type.
    pub fn set_default<S: BusinessStore>(
        &self,
        run: &UseCase<S, impl ProfileLock, impl AccessGate, impl Fingerprinter>,
        scope: DefaultScope,
        doc_type: DocumentType,
        choice: Option<DefaultChoice>,
        expected_revision: Option<i64>,
    ) -> Result<DefaultView> {
        let done = run.write(OperationId::TemplateSetDefault, &[], |tx, ctx| {
            let current = tx.default_for(scope, doc_type)?;
            let seen = current
                .as_ref()
                .map(|row| shown(tx, row.revision))
                .transpose()?;
            if seen != expected_revision {
                return Err(BackendError::Conflict);
            }
            if let DefaultScope::Client(client) = scope {
                tx.client(client)?.ok_or(BackendError::NotFound)?;
            }
            let Some(choice) = &choice else {
                tx.delete_default(scope, doc_type)?;
                let id = current.map_or_else(|| ctx.ids.next_id(), |row| row.id);
                let view = DefaultView {
                    scope,
                    doc_type,
                    choice: None,
                    revision: None,
                };
                return Ok(Done::new(view, "template_default", id));
            };
            self.require_usable(tx, ctx, doc_type, choice)?;
            let row = next_default(ctx, current, scope, doc_type, choice);
            tx.save_default(&row)?;
            let view = DefaultView {
                scope,
                doc_type,
                choice: Some(choice.clone()),
                revision: Some(shown(tx, row.revision)?),
            };
            Ok(Done::new(view, "template_default", row.id))
        })?;
        Ok(done.value)
    }

    /// Refuses a default that could not render a document of `doc_type`,
    /// registering a built-in first.
    fn require_usable(
        &self,
        tx: &mut (impl TemplateTx + BlobTx),
        ctx: &Ctx,
        doc_type: DocumentType,
        choice: &DefaultChoice,
    ) -> Result<()> {
        if let Some(builtin) = self.builtin_of(choice.template) {
            self.register(tx, builtin, ctx.now)?;
        }
        let template = tx
            .template(choice.template)?
            .ok_or(BackendError::NotFound)?;
        let version = match choice.version {
            Some(id) => tx
                .version(id)?
                .filter(|version| version.template == template.id)
                .ok_or(BackendError::NotFound)?,
            None => latest_published(tx, &template)?.ok_or(BackendError::TemplateInvalid)?,
        };
        if version.state != VersionState::Published {
            return Err(BackendError::TemplateInvalid);
        }
        let why = if template.doc_type != doc_type {
            Incompatibility::DocumentType
        } else if version.schema_major != SCHEMA_MAJOR {
            Incompatibility::SchemaMajor
        } else {
            return Ok(());
        };
        Err(BackendError::TemplateIncompatible(why))
    }
}

impl<C: SnapshotCodec, F: Filesystem> IssueTemplates for TemplateLibrary<'_, C, F> {
    /// An explicit built-in must have been registered; this may run in a read.
    fn resolve<Tx: TemplateTx + BlobTx>(
        &self,
        tx: &mut Tx,
        request: &TemplateRequest,
    ) -> Result<ResolvedTemplate> {
        let version = self.issue_version(tx, request)?;
        let loaded = self.load(tx, version)?;
        let manifest = self.manifest(&loaded)?;
        let parameters = self.current_parameters(&loaded, manifest.parameters)?;
        let files = loaded
            .files
            .into_iter()
            .filter(|file| ![SAMPLE_PATH, PARAMS_PATH, "data.json"].contains(&file.path.0.as_str()))
            .map(|file| {
                refuse_font(&file.path.0, &file.bytes)?;
                Ok(RenderFile {
                    kind: render_kind(&file.path.0),
                    path: file.path,
                    bytes: file.bytes,
                })
            })
            .collect::<Result<_>>()?;
        Ok(ResolvedTemplate {
            version,
            main: manifest.main,
            files,
            parameters,
        })
    }

    fn sample<Tx: TemplateTx + BlobTx>(
        &self,
        tx: &mut Tx,
        version: TemplateVersionId,
    ) -> Result<Vec<u8>> {
        let loaded = self.load(tx, version)?;
        let sample = loaded
            .file(SAMPLE_PATH)
            .ok_or(BackendError::TemplateInvalid)?;
        Ok(sample.bytes.to_vec())
    }

    /// A bundled version is stored when a document first names it, and becomes
    /// the global default of its type if there is none.
    fn register<Tx: TemplateTx + BlobTx>(
        &self,
        tx: &mut Tx,
        version: TemplateVersionId,
        ids: &dyn IdSource,
        at: UtcTimestamp,
    ) -> Result<()> {
        let Some(builtin) = self.builtin_version(version) else {
            return Ok(());
        };
        if tx.version(version)?.is_some() {
            return Ok(());
        }
        TemplateLibrary::register(self, tx, builtin, at)?;
        let doc_type = builtin.doc_type();
        if tx.default_for(DefaultScope::Global, doc_type)?.is_none() {
            tx.save_default(&StoredDefault {
                id: ids.next_id(),
                scope: DefaultScope::Global,
                doc_type,
                template: builtin.template,
                version: None,
                created_at: at,
                revision: 0,
            })?;
        }
        Ok(())
    }
}

impl<C: SnapshotCodec, F: Filesystem> TemplateLibrary<'_, C, F> {
    /// The version an issue or a new document uses. While no default is chosen,
    /// the bundled template of the type is the global one; an incompatible
    /// choice is reported and never replaced by it.
    fn issue_version(
        &self,
        tx: &mut impl TemplateTx,
        request: &TemplateRequest,
    ) -> Result<TemplateVersionId> {
        // A bundled version chosen by name before anything stored it.
        let unstored = match request.explicit {
            Some(id) if tx.version(id)?.is_none() => self.builtin_version(id),
            _ => None,
        };
        let found = match unstored {
            Some(_) => None,
            None => Some(resolution(
                tx,
                &Wanted {
                    doc_type: request.doc_type,
                    schema_major: request.schema_major,
                    language: request.language,
                    client: Some(request.client),
                    explicit: request.explicit,
                },
            )?),
        };
        if let Some(found) = found {
            if let Some(resolved) = found.resolved {
                return Ok(resolved.version);
            }
            if let Some((_, _, why)) = found.rejected.first() {
                return Err(BackendError::TemplateIncompatible(*why));
            }
        }
        let builtin = unstored
            .or_else(|| self.builtin_for(request.doc_type))
            .ok_or(BackendError::TemplateDefaultMissing)?;
        builtin.require_fit(request)?;
        Ok(builtin.version)
    }
}

pub(super) fn render_kind(path: &str) -> RenderFileKind {
    match path {
        MANIFEST_PATH => RenderFileKind::Data,
        source if source.ends_with(".typ") => RenderFileKind::Source,
        data if data.ends_with(".json") => RenderFileKind::Data,
        _ => RenderFileKind::Asset,
    }
}

fn next_default(
    ctx: &Ctx,
    current: Option<StoredDefault>,
    scope: DefaultScope,
    doc_type: DocumentType,
    choice: &DefaultChoice,
) -> StoredDefault {
    let (id, created_at, revision) = current.map_or_else(
        || (ctx.ids.next_id(), ctx.now, 0),
        |row| (row.id, row.created_at, row.revision + 1),
    );
    StoredDefault {
        id,
        scope,
        doc_type,
        template: choice.template,
        version: choice.version,
        created_at,
        revision,
    }
}

fn latest_published(
    tx: &mut impl TemplateTx,
    template: &StoredTemplate,
) -> Result<Option<StoredTemplateVersion>> {
    let versions = tx.versions_of(template.id)?;
    Ok(versions
        .into_iter()
        .rev()
        .find(|version| version.state == VersionState::Published))
}

type Candidate = (ResolutionStep, StoredTemplate, StoredTemplateVersion);

/// The first candidate of the resolution order, compatible or not.
fn candidate(tx: &mut impl TemplateTx, wanted: &Wanted) -> Result<Option<Candidate>> {
    if let Some(id) = wanted.explicit {
        let version = tx.version(id)?.ok_or(BackendError::NotFound)?;
        if version.state != VersionState::Published {
            return Err(BackendError::TemplateInvalid);
        }
        let template = tx
            .template(version.template)?
            .ok_or(BackendError::DatasetDamaged)?;
        return Ok(Some((ResolutionStep::Explicit, template, version)));
    }
    let client = wanted
        .client
        .map(|client| (ResolutionStep::Client, DefaultScope::Client(client)));
    let global = (ResolutionStep::Global, DefaultScope::Global);
    for (step, scope) in client.into_iter().chain([global]) {
        let Some(default) = tx.default_for(scope, wanted.doc_type)? else {
            continue;
        };
        let template = tx
            .template(default.template)?
            .ok_or(BackendError::DatasetDamaged)?;
        let version = match default.version {
            Some(id) => tx.version(id)?,
            None => latest_published(tx, &template)?,
        };
        let version = version.ok_or(BackendError::DatasetDamaged)?;
        return Ok(Some((step, template, version)));
    }
    Ok(None)
}

fn resolution(tx: &mut impl TemplateTx, wanted: &Wanted) -> Result<Resolution> {
    let mut found = Resolution {
        resolved: None,
        source: None,
        rejected: Vec::new(),
    };
    let Some((step, template, version)) = candidate(tx, wanted)? else {
        return Ok(found);
    };
    let why = if template.doc_type != wanted.doc_type {
        Some(Incompatibility::DocumentType)
    } else if version.schema_major != wanted.schema_major {
        Some(Incompatibility::SchemaMajor)
    } else if !version.languages.contains(&wanted.language) {
        Some(Incompatibility::Language)
    } else {
        None
    };
    match why {
        Some(why) => found.rejected.push((step, reference(&version), why)),
        None => {
            found.resolved = Some(reference(&version));
            found.source = Some(step);
        }
    }
    Ok(found)
}
