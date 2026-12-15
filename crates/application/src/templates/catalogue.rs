//! The template catalogue and the lazy registration of built-ins.
//!
//! A built-in is listed, read and exported from the bytes the composition
//! passes in. Its ids are derived from its code and content, so they are the
//! same before and after the first write that registers it, and a changed
//! built-in becomes a further published version.

use std::collections::BTreeMap;
use std::sync::Arc;

use wl_backend_api::snapshot::variable_reference;
use wl_backend_api::{
    BackendError, DocumentType, HighlightSpan, Incompatibility, OperationId, Page, ParamValue,
    ParamValues, ParameterView, Result, TemplateId, TemplateOrigin, TemplateQuery, TemplateRow,
    TemplateVersionId, TemplateVersionRef, TemplateVersionView, TemplateView, VariableReference,
    VersionState, VirtualPath,
};
use wl_domain::{RecordId, UtcTimestamp};

use super::{
    DraftWorkspace, ImportLimits, PackageFile, SourceAnalyzer, StoredTemplate, StoredTemplateFile,
    StoredTemplateVersion, TemplateFileRole, TemplateManifest, TemplatePackager, TemplateTx,
};
use crate::documents::facts::SnapshotCodec;
use crate::documents::issuance::TemplateRequest;
use crate::documents::{BlobStore, BlobTx, RenderPort, RenditionTx};
use crate::files::Filesystem;
use crate::query::{Keyset, decode_cursor, encode_cursor};
use crate::revision::expose;
use crate::runner::{Audited, UseCase};
use crate::{AccessGate, AuditSubject, BusinessStore, BusinessTx, Fingerprinter, ProfileLock};

pub(super) const MANIFEST_PATH: &str = "template.json";
pub(super) const PARAMS_PATH: &str = "params.json";
pub(super) const SAMPLE_PATH: &str = "sample.json";
const MIB: u64 = 1 << 20;
/// The bounds of a template package (NFR-M5-04).
pub(super) const LIMITS: ImportLimits = ImportLimits {
    max_archive_bytes: 50 * MIB,
    max_entries: 500,
    max_file_bytes: 20 * MIB,
    max_total_bytes: 50 * MIB,
};
const MAX_HIGHLIGHT_BYTES: usize = 1 << 20;

/// What the template use cases need beyond the business store.
pub struct TemplatePorts<'a, C, F> {
    pub packager: &'a dyn TemplatePackager,
    pub blobs: &'a dyn BlobStore,
    pub renderer: &'a dyn RenderPort,
    pub analyzer: &'a dyn SourceAnalyzer,
    pub workspace: &'a dyn DraftWorkspace,
    pub codec: &'a C,
    pub filesystem: &'a F,
}

/// The template library: the stored templates and the bundled ones.
pub struct TemplateLibrary<'a, C, F> {
    pub(super) ports: TemplatePorts<'a, C, F>,
    builtins: Vec<Builtin>,
}

pub(super) struct Builtin {
    pub(super) template: TemplateId,
    pub(super) version: TemplateVersionId,
    manifest: TemplateManifest,
    /// By path.
    files: Vec<PackageFile>,
}

/// A version with its bytes, stored or bundled.
pub(super) struct Loaded {
    pub(super) template: StoredTemplate,
    pub(super) version: StoredTemplateVersion,
    /// By path.
    pub(super) files: Vec<PackageFile>,
}

impl Loaded {
    pub(super) fn file(&self, path: &str) -> Option<&PackageFile> {
        self.files.iter().find(|file| file.path.0 == path)
    }
}

/// The result of a write, with the record its audit row names.
pub(super) struct Done<T> {
    pub(super) value: T,
    subject: AuditSubject,
}

impl<T> Done<T> {
    pub(super) fn new(value: T, kind: &'static str, id: RecordId) -> Self {
        Self {
            value,
            subject: AuditSubject { kind, id },
        }
    }
}

impl<T> Audited for Done<T> {
    fn subject(&self) -> AuditSubject {
        self.subject
    }
    fn result_ids(&self) -> Vec<RecordId> {
        vec![self.subject.id]
    }
}

/// The revision a client sees for a stored counter.
pub(super) fn shown(tx: &mut impl BusinessTx, stored: i64) -> Result<i64> {
    expose(tx.epoch()?, stored)
}

impl<'a, C: SnapshotCodec, F: Filesystem> TemplateLibrary<'a, C, F> {
    /// `builtins` holds the files of each bundled template.
    pub fn new(ports: TemplatePorts<'a, C, F>, builtins: Vec<Vec<PackageFile>>) -> Result<Self> {
        let builtins = builtins
            .into_iter()
            .map(|files| Builtin::read(ports.packager, files))
            .collect::<Result<_>>()?;
        Ok(Self { ports, builtins })
    }

    /// Stored and bundled templates, by code. Writes nothing.
    pub fn list<S: BusinessStore>(
        &self,
        run: &UseCase<S, impl ProfileLock, impl AccessGate, impl Fingerprinter>,
        query: &TemplateQuery,
    ) -> Result<Page<TemplateRow>> {
        let limit = query.page.limit()?;
        let cursor = query.page.cursor.as_ref();
        let after = cursor
            .map(|cursor| decode_cursor(OperationId::TemplateList, cursor))
            .transpose()?;
        run.read(OperationId::TemplateList, |tx, ctx| {
            let extra = limit.saturating_add(1);
            let mut found = BTreeMap::new();
            for template in tx.list_templates(query, after.as_ref(), extra)? {
                found.insert(template.code.clone(), (template, true));
            }
            for builtin in &self.builtins {
                let code = &builtin.manifest.code;
                let wanted = query
                    .doc_type
                    .is_none_or(|kind| kind == builtin.manifest.doc_type)
                    && after.as_ref().is_none_or(|after| *code > after.key);
                if wanted && tx.template_by_code(code)?.is_none() {
                    found.insert(code.clone(), (builtin.row(ctx.now), false));
                }
            }
            let more = found.len() > usize::from(limit);
            let rows = found
                .into_values()
                .take(limit.into())
                .map(|(template, registered)| self.row(tx, &template, registered))
                .collect::<Result<Vec<_>>>()?;
            let next = match rows.last() {
                Some(last) if more => Some(encode_cursor(
                    OperationId::TemplateList,
                    &Keyset {
                        key: last.code.clone(),
                        id: last.id.0,
                    },
                )?),
                _ => None,
            };
            Ok(Page { rows, next })
        })
    }

    pub fn get<S: BusinessStore>(
        &self,
        run: &UseCase<S, impl ProfileLock, impl AccessGate, impl Fingerprinter>,
        id: TemplateId,
    ) -> Result<TemplateView> {
        run.read(OperationId::TemplateGet, |tx, ctx| {
            let (template, registered) = match tx.template(id)? {
                Some(template) => (template, true),
                None => {
                    let builtin = self.builtin_of(id).ok_or(BackendError::NotFound)?;
                    (builtin.row(ctx.now), false)
                }
            };
            let row = self.row(tx, &template, registered)?;
            let versions = if registered {
                tx.versions_of(id)?
                    .iter()
                    .map(|version| self.version_view(tx, version))
                    .collect::<Result<Vec<_>>>()?
            } else {
                let builtin = self.builtin_of(id);
                builtin
                    .map(|item| item.view(tx))
                    .transpose()?
                    .into_iter()
                    .collect()
            };
            let current = row
                .latest_published
                .map(|latest| latest.version)
                .or_else(|| versions.last().map(|version| version.reference.version));
            let (description, parameters) = match current {
                Some(version) => {
                    let loaded = self.load(tx, version)?;
                    let manifest = self.manifest(&loaded)?;
                    let parameters = self.current_parameters(&loaded, manifest.parameters)?;
                    (manifest.description, parameters)
                }
                None => (None, Vec::new()),
            };
            Ok(TemplateView {
                row,
                description,
                versions,
                parameters,
            })
        })
    }

    pub fn variables<S: BusinessStore>(
        &self,
        run: &UseCase<S, impl ProfileLock, impl AccessGate, impl Fingerprinter>,
        doc_type: DocumentType,
    ) -> Result<VariableReference> {
        run.read(OperationId::TemplateVariables, |_, _| {
            Ok(variable_reference(doc_type))
        })
    }

    /// Text over 1 MiB is `InvalidValue`.
    pub fn highlight<S: BusinessStore>(
        &self,
        run: &UseCase<S, impl ProfileLock, impl AccessGate, impl Fingerprinter>,
        text: &str,
    ) -> Result<Vec<HighlightSpan>> {
        run.read(OperationId::TemplateHighlight, |_, _| {
            if text.len() > MAX_HIGHLIGHT_BYTES {
                return Err(BackendError::InvalidValue);
            }
            self.ports.analyzer.highlight(text)
        })
    }

    pub(super) fn builtin_of(&self, template: TemplateId) -> Option<&Builtin> {
        self.builtins.iter().find(|item| item.template == template)
    }

    pub(super) fn builtin_version(&self, version: TemplateVersionId) -> Option<&Builtin> {
        self.builtins.iter().find(|item| item.version == version)
    }

    pub(super) fn builtin_for(&self, doc_type: DocumentType) -> Option<&Builtin> {
        self.builtins
            .iter()
            .find(|item| item.doc_type() == doc_type)
    }

    /// Whether a new template may not take `code`.
    pub(super) fn code_taken(&self, tx: &mut impl TemplateTx, code: &str) -> Result<bool> {
        let bundled = self.builtins.iter().any(|item| item.manifest.code == code);
        Ok(bundled || tx.template_by_code(code)?.is_some())
    }

    fn row(
        &self,
        tx: &mut (impl TemplateTx + BusinessTx),
        template: &StoredTemplate,
        registered: bool,
    ) -> Result<TemplateRow> {
        let versions = tx.versions_of(template.id)?;
        let latest_published = match self.builtin_of(template.id) {
            Some(builtin) => Some(builtin.reference(&versions)),
            None => versions
                .iter()
                .rev()
                .find(|version| version.state == VersionState::Published)
                .map(reference),
        };
        Ok(TemplateRow {
            id: template.id,
            code: template.code.clone(),
            doc_type: template.doc_type,
            origin: template.origin,
            name: template.name.clone(),
            latest_published,
            registered,
            revision: registered
                .then(|| shown(tx, template.revision))
                .transpose()?,
        })
    }

    pub(super) fn version_view(
        &self,
        tx: &mut (impl TemplateTx + RenditionTx + BusinessTx),
        version: &StoredTemplateVersion,
    ) -> Result<TemplateVersionView> {
        let files = tx.version_files(version.id)?;
        Ok(TemplateVersionView {
            reference: reference(version),
            state: version.state,
            schema_major: version.schema_major,
            languages: version.languages.clone(),
            used: tx.version_is_used(version.id)?,
            files: files.into_iter().map(|file| file.path).collect(),
            revision: shown(tx, version.revision)?,
        })
    }

    /// The version `id` with its verified bytes.
    pub(super) fn load(&self, tx: &mut impl TemplateTx, id: TemplateVersionId) -> Result<Loaded> {
        if let Some(version) = tx.version(id)? {
            let template = tx
                .template(version.template)?
                .ok_or(BackendError::DatasetDamaged)?;
            let files = tx
                .version_files(id)?
                .into_iter()
                .map(|file| {
                    let bytes = self.ports.blobs.get(&file.sha256)?;
                    Ok(PackageFile {
                        path: file.path,
                        bytes: Arc::from(bytes),
                    })
                })
                .collect::<Result<_>>()?;
            return Ok(Loaded {
                template,
                version,
                files,
            });
        }
        let builtin = self.builtin_version(id).ok_or(BackendError::NotFound)?;
        let versions = tx.versions_of(builtin.template)?;
        let at = epoch_start()?;
        Ok(Loaded {
            template: builtin.row(at),
            version: builtin.published(builtin.reference(&versions).version_no, at),
            files: builtin.files.clone(),
        })
    }

    pub(super) fn manifest(&self, loaded: &Loaded) -> Result<TemplateManifest> {
        let file = loaded
            .file(MANIFEST_PATH)
            .ok_or(BackendError::TemplateInvalid)?;
        self.ports.packager.manifest(&file.bytes)
    }

    /// The manifest parameters with the values of `params.json` as defaults.
    pub(super) fn current_parameters(
        &self,
        loaded: &Loaded,
        mut parameters: Vec<ParameterView>,
    ) -> Result<Vec<ParameterView>> {
        if let Some(file) = loaded.file(PARAMS_PATH) {
            let mut values: ParamValues = self.ports.codec.decode(&file.bytes)?;
            for parameter in &mut parameters {
                if let Some(value) = values.remove(&parameter.key) {
                    parameter.default = value;
                }
            }
        }
        Ok(parameters)
    }

    /// `params.json` for the manifest defaults replaced by `overrides`.
    pub(super) fn params_json(
        &self,
        parameters: &[ParameterView],
        overrides: &ParamValues,
    ) -> Result<Vec<u8>> {
        let mut values: BTreeMap<&str, &ParamValue> = parameters
            .iter()
            .map(|parameter| (parameter.key.as_str(), &parameter.default))
            .collect();
        values.extend(overrides.iter().map(|(key, value)| (key.as_str(), value)));
        self.ports.codec.encode(&values)
    }

    /// Manifest, parameters, paths and sizes, as an import checks them.
    pub(super) fn validate(&self, files: &[PackageFile]) -> Result<TemplateManifest> {
        let zip = self.ports.packager.pack(files)?;
        Ok(self.ports.packager.unpack(&zip, LIMITS)?.manifest)
    }

    /// Stores `bytes` as one file of a version.
    pub(super) fn store(
        &self,
        tx: &mut impl BlobTx,
        path: &VirtualPath,
        bytes: &[u8],
        at: UtcTimestamp,
    ) -> Result<StoredTemplateFile> {
        refuse_font(&path.0, bytes)?;
        let blob = self.ports.blobs.put(bytes)?;
        tx.register_blob(&blob, at)?;
        Ok(StoredTemplateFile {
            path: path.clone(),
            role: role_of(&path.0),
            sha256: blob.sha256,
            byte_len: blob.byte_len,
        })
    }

    /// Writes the rows of a built-in that the dataset does not hold yet.
    pub(super) fn register(
        &self,
        tx: &mut (impl TemplateTx + BlobTx),
        builtin: &Builtin,
        at: UtcTimestamp,
    ) -> Result<()> {
        if tx.template(builtin.template)?.is_none() {
            tx.insert_template(&builtin.row(at))?;
        }
        if tx.version(builtin.version)?.is_some() {
            return Ok(());
        }
        let versions = tx.versions_of(builtin.template)?;
        let files = builtin
            .files
            .iter()
            .map(|file| self.store(tx, &file.path, &file.bytes, at))
            .collect::<Result<Vec<_>>>()?;
        let version_no = builtin.reference(&versions).version_no;
        tx.insert_version(&builtin.published(version_no, at), &files)
    }
}

impl Builtin {
    pub(super) fn doc_type(&self) -> DocumentType {
        self.manifest.doc_type
    }

    /// Whether this template can print what `request` asks for.
    pub(super) fn require_fit(&self, request: &TemplateRequest) -> Result<()> {
        let why = if self.manifest.doc_type != request.doc_type {
            Incompatibility::DocumentType
        } else if self.manifest.schema_major != request.schema_major {
            Incompatibility::SchemaMajor
        } else if !self.manifest.languages.contains(&request.language) {
            Incompatibility::Language
        } else {
            return Ok(());
        };
        Err(BackendError::TemplateIncompatible(why))
    }

    fn read(packager: &dyn TemplatePackager, mut files: Vec<PackageFile>) -> Result<Self> {
        files.sort_by(|left, right| left.path.cmp(&right.path));
        let manifest_json = files
            .iter()
            .find(|file| file.path.0 == MANIFEST_PATH)
            .ok_or(BackendError::TemplateInvalid)?;
        let manifest = packager.manifest(&manifest_json.bytes)?;
        let code = manifest.code.as_bytes();
        let content = files
            .iter()
            .flat_map(|file| [file.path.0.as_bytes(), &file.bytes[..]]);
        let parts: Vec<&[u8]> = std::iter::once(code).chain(content).collect();
        Ok(Self {
            template: TemplateId(stable_id(&[code])),
            version: TemplateVersionId(stable_id(&parts)),
            manifest,
            files,
        })
    }

    fn row(&self, at: UtcTimestamp) -> StoredTemplate {
        StoredTemplate {
            id: self.template,
            code: self.manifest.code.clone(),
            doc_type: self.manifest.doc_type,
            origin: TemplateOrigin::Builtin,
            name: self.manifest.name.clone(),
            derived_from: None,
            created_at: at,
            revision: 0,
        }
    }

    fn published(&self, version_no: u32, at: UtcTimestamp) -> StoredTemplateVersion {
        StoredTemplateVersion {
            id: self.version,
            template: self.template,
            version_no,
            state: VersionState::Published,
            schema_major: self.manifest.schema_major,
            languages: self.manifest.languages.clone(),
            parent: None,
            published_at: Some(at),
            created_at: at,
            revision: 0,
        }
    }

    /// This content among the stored `versions`, or the next one.
    fn reference(&self, versions: &[StoredTemplateVersion]) -> TemplateVersionRef {
        let stored = versions.iter().find(|version| version.id == self.version);
        let next = versions.last().map_or(1, |last| last.version_no + 1);
        TemplateVersionRef {
            template: self.template,
            version: self.version,
            version_no: stored.map_or(next, |version| version.version_no),
        }
    }

    /// The version of a built-in that has no rows.
    fn view(&self, tx: &mut impl BusinessTx) -> Result<TemplateVersionView> {
        Ok(TemplateVersionView {
            reference: self.reference(&[]),
            state: VersionState::Published,
            schema_major: self.manifest.schema_major,
            languages: self.manifest.languages.clone(),
            used: false,
            files: self.files.iter().map(|file| file.path.clone()).collect(),
            revision: shown(tx, 0)?,
        })
    }
}

/// The time of a row made up for a built-in that has none.
fn epoch_start() -> Result<UtcTimestamp> {
    UtcTimestamp::from_unix_millis(0).ok_or(BackendError::InvalidValue)
}

pub(super) fn reference(version: &StoredTemplateVersion) -> TemplateVersionRef {
    TemplateVersionRef {
        template: version.template,
        version: version.id,
        version_no: version.version_no,
    }
}

/// Extensions of font files, compared without case.
const FONT_EXTENSIONS: [&str; 5] = ["ttf", "otf", "ttc", "woff", "woff2"];
/// How a font container starts: TrueType, CFF OpenType, a collection, Apple
/// TrueType, WOFF and WOFF2.
const FONT_MAGICS: [&[u8]; 6] = [&[0, 1, 0, 0], b"OTTO", b"ttcf", b"true", b"wOFF", b"wOF2"];

/// Documents use exactly the fonts of the compiler (AD-09): a template never
/// supplies one, whatever the file is called. The refusal is the one of a
/// WebAssembly module.
pub(super) fn refuse_font(path: &str, bytes: &[u8]) -> Result<()> {
    let name = path.rsplit('/').next().unwrap_or(path);
    let named = name.rsplit_once('.').is_some_and(|(_, extension)| {
        FONT_EXTENSIONS
            .iter()
            .any(|font| extension.eq_ignore_ascii_case(font))
    });
    if named || FONT_MAGICS.iter().any(|magic| bytes.starts_with(magic)) {
        return Err(BackendError::ImportUnsafeEntry);
    }
    Ok(())
}

fn role_of(path: &str) -> TemplateFileRole {
    match path {
        MANIFEST_PATH => TemplateFileRole::Manifest,
        PARAMS_PATH => TemplateFileRole::Params,
        SAMPLE_PATH => TemplateFileRole::Sample,
        source if source.ends_with(".typ") => TemplateFileRole::Source,
        _ => TemplateFileRole::Asset,
    }
}

/// An id that depends only on `parts`: two lanes of FNV-1a.
fn stable_id(parts: &[&[u8]]) -> RecordId {
    let lane = |seed: u64| {
        parts.iter().fold(seed, |hash, part| {
            let length = (part.len() as u64).to_le_bytes();
            length.iter().chain(part.iter()).fold(hash, |hash, byte| {
                (hash ^ u64::from(*byte)).wrapping_mul(0x0000_0100_0000_01b3)
            })
        })
    };
    let high = u128::from(lane(0xcbf2_9ce4_8422_2325)) << 64;
    let low = u128::from(lane(0x8422_2325_cbf2_9ce4));
    RecordId::from_bytes((high | low).to_be_bytes())
}
