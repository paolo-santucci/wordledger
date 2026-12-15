//! The ports of the template use cases (SP-spec M5 5.1.7): the package codec,
//! the checkout workspace of a draft, and the template transaction port.

use std::sync::Arc;

use wl_backend_api::{
    DefaultScope, DocumentType, HighlightSpan, Language, LegacyConstruct, LegacyKind,
    LegacySourceId, LocalizedText, ParameterView, Result, TemplateId, TemplateOrigin,
    TemplateQuery, TemplateVersionId, VersionState, VirtualPath,
};
use wl_domain::{RecordId, UtcTimestamp};

use crate::query::Keyset;

// Packages.

/// What a package may hold (NFR-M5-04), given by the service.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ImportLimits {
    pub max_archive_bytes: u64,
    pub max_entries: u32,
    pub max_file_bytes: u64,
    pub max_total_bytes: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PackageFile {
    pub path: VirtualPath,
    pub bytes: Arc<[u8]>,
}

/// A validated `template.json`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TemplateManifest {
    pub code: String,
    pub doc_type: DocumentType,
    pub schema_major: u32,
    pub languages: Vec<Language>,
    pub name: LocalizedText,
    pub description: Option<LocalizedText>,
    pub main: VirtualPath,
    pub parameters: Vec<ParameterView>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnpackedPackage {
    pub manifest: TemplateManifest,
    /// Every file, `template.json` included.
    pub files: Vec<PackageFile>,
}

/// What a standalone source bundle is made of (FR-35).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BundleInput {
    /// The template files and assets.
    pub files: Vec<PackageFile>,
    pub main: VirtualPath,
    /// The stored render snapshot, byte for byte.
    pub data_json: Arc<[u8]>,
    pub original_pdf: Option<Arc<[u8]>>,
    pub compiler: String,
    pub fonts_sha256: String,
    /// Whether the compilation instructions ask for PDF/A-2u.
    pub pdf_a: bool,
    pub timestamp: UtcTimestamp,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Bundle {
    pub bytes: Vec<u8>,
    /// Resources that may not be redistributed and were left out.
    pub omitted: Vec<String>,
}

/// Template packages, their manifest and source bundles.
pub trait TemplatePackager: Send + Sync {
    /// Validates a whole package before returning any of it: `ImportTooLarge`,
    /// `ImportUnsafeEntry` or `TemplateInvalid`.
    fn unpack(&self, zip: &[u8], limits: ImportLimits) -> Result<UnpackedPackage>;
    /// The manifest of stored `template.json` bytes, or `TemplateInvalid`.
    fn manifest(&self, template_json: &[u8]) -> Result<TemplateManifest>;
    /// A package of `files`, the same bytes for the same files.
    fn pack(&self, files: &[PackageFile]) -> Result<Vec<u8>>;
    fn bundle(&self, input: &BundleInput) -> Result<Bundle>;
}

/// The Typst source that stands in for a legacy RTF source.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LegacyDraft {
    pub source: String,
    pub mapped: Vec<LegacyConstruct>,
    pub unmapped: Vec<LegacyConstruct>,
}

/// Pure analysis of source text, for the editor and the legacy migration.
pub trait SourceAnalyzer: Send + Sync {
    fn highlight(&self, text: &str) -> Result<Vec<HighlightSpan>>;
    fn map_rtf(&self, rtf: &[u8], kind: LegacyKind) -> Result<LegacyDraft>;
}

// The checkout workspace.

/// A draft as it is on disk, with what was written at checkout.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorkspaceContent {
    /// The hash of each file at checkout or at the last reload.
    pub base: Vec<(VirtualPath, String)>,
    pub files: Vec<PackageFile>,
}

/// Owner-only directories where drafts are edited externally (FR-24).
pub trait DraftWorkspace: Send + Sync {
    /// Writes `files` as the new base and returns the directory for display.
    fn write(&self, draft: TemplateVersionId, files: &[PackageFile]) -> Result<String>;
    /// `None` when the draft is not checked out.
    fn read(&self, draft: TemplateVersionId) -> Result<Option<WorkspaceContent>>;
    fn discard(&self, draft: TemplateVersionId) -> Result<()>;
}

// Transaction port.

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredTemplate {
    pub id: TemplateId,
    pub code: String,
    pub doc_type: DocumentType,
    pub origin: TemplateOrigin,
    pub name: LocalizedText,
    pub derived_from: Option<TemplateVersionId>,
    pub created_at: UtcTimestamp,
    pub revision: i64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredTemplateVersion {
    pub id: TemplateVersionId,
    pub template: TemplateId,
    pub version_no: u32,
    pub state: VersionState,
    pub schema_major: u32,
    pub languages: Vec<Language>,
    pub parent: Option<TemplateVersionId>,
    pub published_at: Option<UtcTimestamp>,
    pub created_at: UtcTimestamp,
    pub revision: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TemplateFileRole {
    Manifest,
    Source,
    Asset,
    Font,
    Params,
    Sample,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredTemplateFile {
    pub path: VirtualPath,
    pub role: TemplateFileRole,
    pub sha256: String,
    pub byte_len: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredDefault {
    pub id: RecordId,
    pub scope: DefaultScope,
    pub doc_type: DocumentType,
    pub template: TemplateId,
    /// `None`: the latest published version.
    pub version: Option<TemplateVersionId>,
    pub created_at: UtcTimestamp,
    pub revision: i64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredLegacySource {
    pub id: LegacySourceId,
    pub kind: LegacyKind,
    pub original_name: String,
    pub sha256: String,
    pub mapped_template: Option<TemplateId>,
    pub created_at: UtcTimestamp,
}

/// Writes to a published version or its files are refused by the store.
pub trait TemplateTx {
    fn template(&mut self, id: TemplateId) -> Result<Option<StoredTemplate>>;
    fn template_by_code(&mut self, code: &str) -> Result<Option<StoredTemplate>>;
    /// Up to `limit` templates of `query` after `after`, by code.
    fn list_templates(
        &mut self,
        query: &TemplateQuery,
        after: Option<&Keyset>,
        limit: u16,
    ) -> Result<Vec<StoredTemplate>>;
    fn insert_template(&mut self, template: &StoredTemplate) -> Result<()>;
    fn update_template(&mut self, template: &StoredTemplate) -> Result<()>;
    fn version(&mut self, id: TemplateVersionId) -> Result<Option<StoredTemplateVersion>>;
    /// By version number, ascending.
    fn versions_of(&mut self, template: TemplateId) -> Result<Vec<StoredTemplateVersion>>;
    /// Inserts a draft, or a built-in version that is published from the start;
    /// a published version takes its files in the same call.
    fn insert_version(
        &mut self,
        version: &StoredTemplateVersion,
        files: &[StoredTemplateFile],
    ) -> Result<()>;
    /// Updates a draft, which includes publishing it.
    fn update_version(&mut self, version: &StoredTemplateVersion) -> Result<()>;
    /// Deletes a draft and its file rows.
    fn delete_draft(&mut self, id: TemplateVersionId) -> Result<()>;
    /// By path.
    fn version_files(&mut self, id: TemplateVersionId) -> Result<Vec<StoredTemplateFile>>;
    /// Adds or replaces one file of a draft.
    fn put_version_file(
        &mut self,
        draft: TemplateVersionId,
        file: &StoredTemplateFile,
    ) -> Result<()>;
    fn remove_version_file(&mut self, draft: TemplateVersionId, path: &VirtualPath) -> Result<()>;
    fn default_for(
        &mut self,
        scope: DefaultScope,
        doc_type: DocumentType,
    ) -> Result<Option<StoredDefault>>;
    fn save_default(&mut self, default: &StoredDefault) -> Result<()>;
    fn delete_default(&mut self, scope: DefaultScope, doc_type: DocumentType) -> Result<()>;
    fn legacy_source(&mut self, id: LegacySourceId) -> Result<Option<StoredLegacySource>>;
    fn insert_legacy_source(&mut self, source: &StoredLegacySource) -> Result<()>;
    fn set_legacy_mapping(&mut self, id: LegacySourceId, template: TemplateId) -> Result<()>;
}
