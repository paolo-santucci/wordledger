//! Cataloguing and mapping of legacy RTF sources. The raw source is kept byte
//! for byte; a mapping only ever makes a draft.

use std::sync::Arc;

use wl_backend_api::{
    BackendError, DocumentType, LegacyKind, LegacyMappingReport, LegacySourceId, LegacySourceView,
    LocalizedText, OperationId, Result, TemplateId, TemplateOrigin, UserChosenPath, VirtualPath,
};

use super::catalogue::{Done, LIMITS, MANIFEST_PATH, TemplateLibrary};
use super::versions::{NewDraft, suffixed};
use super::{
    LegacyDraft, PackageFile, StoredLegacySource, StoredTemplate, TemplateManifest, TemplateTx,
};
use crate::documents::BlobTx;
use crate::documents::facts::SnapshotCodec;
use crate::files::Filesystem;
use crate::runner::UseCase;
use crate::{AccessGate, BusinessStore, Fingerprinter, ProfileLock};

const RTF_MAGIC: &[u8] = br"{\rtf";
const MAIN_PATH: &str = "main.typ";
const MAX_NAME_CHARS: usize = 100;
/// A legacy source does not say what it printed.
const MAPPED_TYPE: DocumentType = DocumentType::Invoice;

impl<C: SnapshotCodec, F: Filesystem> TemplateLibrary<'_, C, F> {
    /// Keeps an RTF source byte for byte.
    pub fn catalogue_legacy<S: BusinessStore>(
        &self,
        run: &UseCase<S, impl ProfileLock, impl AccessGate, impl Fingerprinter>,
        rtf: &UserChosenPath,
        kind: LegacyKind,
    ) -> Result<LegacySourceView> {
        let done = run.staged(
            OperationId::LegacyCatalogue,
            &[],
            None,
            &(),
            |_, _| Ok(()),
            |()| {
                let bytes = self.read_chosen(rtf, LIMITS.max_file_bytes)?;
                if !bytes.starts_with(RTF_MAGIC) {
                    return Err(BackendError::InvalidValue);
                }
                Ok(bytes)
            },
            |tx, ctx, (), bytes| {
                let original_name = rtf
                    .path()
                    .file_name()
                    .ok_or(BackendError::InvalidValue)?
                    .to_string_lossy()
                    .into_owned();
                let blob = self.ports.blobs.put(&bytes)?;
                tx.register_blob(&blob, ctx.now)?;
                let id = ctx.ids.next_id();
                let source = StoredLegacySource {
                    id: LegacySourceId(id),
                    kind,
                    original_name,
                    sha256: blob.sha256,
                    mapped_template: None,
                    created_at: ctx.now,
                };
                tx.insert_legacy_source(&source)?;
                let view = LegacySourceView {
                    id: source.id,
                    kind,
                    original_name: source.original_name,
                    sha256: source.sha256,
                    byte_len: blob.byte_len,
                    mapped_template: None,
                    created_at: source.created_at,
                };
                Ok(Done::new(view, "legacy_source", id))
            },
            |_, _| Err(BackendError::Storage),
        )?;
        Ok(done.value)
    }

    /// A draft of a new template with what the source maps to.
    pub fn map_legacy<S: BusinessStore>(
        &self,
        run: &UseCase<S, impl ProfileLock, impl AccessGate, impl Fingerprinter>,
        source: LegacySourceId,
    ) -> Result<LegacyMappingReport> {
        let done = run.staged(
            OperationId::LegacyMap,
            &[],
            None,
            &(),
            |tx, _| {
                let row = tx.legacy_source(source)?.ok_or(BackendError::NotFound)?;
                let bytes = self.ports.blobs.get(&row.sha256)?;
                Ok((row, bytes))
            },
            |(row, bytes)| {
                let mapped = self.ports.analyzer.map_rtf(bytes, row.kind)?;
                Ok((display_name(&row.original_name), mapped))
            },
            |tx, ctx, _, (name, mapped): (LocalizedText, LegacyDraft)| {
                let id = ctx.ids.next_id();
                let code = suffixed("legacy", &id.to_string());
                let (manifest, files) = self.mapped_package(&code, &name, &mapped.source)?;
                let template = StoredTemplate {
                    id: TemplateId(id),
                    code,
                    doc_type: MAPPED_TYPE,
                    origin: TemplateOrigin::Legacy,
                    name,
                    derived_from: None,
                    created_at: ctx.now,
                    revision: 0,
                };
                tx.insert_template(&template)?;
                let files = files
                    .iter()
                    .map(|file| self.store(tx, &file.path, &file.bytes, ctx.now))
                    .collect::<Result<Vec<_>>>()?;
                let draft = NewDraft {
                    template: &template,
                    manifest: &manifest,
                    parent: None,
                };
                let added = self.add_draft(tx, ctx, draft, &files)?;
                tx.set_legacy_mapping(source, template.id)?;
                let report = LegacyMappingReport {
                    source,
                    draft: added.value.reference,
                    mapped: mapped.mapped,
                    unmapped: mapped.unmapped,
                };
                Ok(Done::new(report, "legacy_source", source.0))
            },
            |_, _| Err(BackendError::Storage),
        )?;
        Ok(done.value)
    }

    /// The mapped source with the manifest that makes it a template.
    fn mapped_package(
        &self,
        code: &str,
        name: &LocalizedText,
        source: &str,
    ) -> Result<(TemplateManifest, Vec<PackageFile>)> {
        let doc_type = MAPPED_TYPE.code();
        // Neither the code nor the names hold a character JSON would escape.
        let manifest_json = format!(
            r#"{{"format":1,"code":"{code}","doc_type":"{doc_type}","schema":{{"type":"{doc_type}","major":1}},"languages":["it","en"],"name":{{"it":"{}","en":"{}"}},"main":"{MAIN_PATH}","paper":"a4","parameters":[],"licence":"private"}}"#,
            name.it, name.en,
        );
        let file = |path: &str, text: &str| PackageFile {
            path: VirtualPath(path.to_owned()),
            bytes: Arc::from(text.as_bytes()),
        };
        let files = vec![file(MAIN_PATH, source), file(MANIFEST_PATH, &manifest_json)];
        Ok((self.validate(&files)?, files))
    }
}

/// The file stem of the source, reduced to what a manifest name can hold.
fn display_name(original: &str) -> LocalizedText {
    let stem = original.rsplit_once('.').map_or(original, |(stem, _)| stem);
    let kept: String = stem
        .chars()
        .filter(|c| c.is_alphanumeric() || " -_".contains(*c))
        .take(MAX_NAME_CHARS)
        .collect();
    let text = match kept.trim() {
        "" => "Legacy",
        trimmed => trimmed,
    };
    LocalizedText {
        it: text.to_owned(),
        en: text.to_owned(),
    }
}
