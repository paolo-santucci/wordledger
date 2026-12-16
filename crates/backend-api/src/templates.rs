//! The template library (SP-spec M5 5.1.4): views, requests and the
//! [`TemplateBackend`] and [`TemplateAdmin`] traits.

use serde::{Deserialize, Serialize};
use wl_domain::UtcTimestamp;

use crate::{
    CancelToken, ClientId, DocumentType, Language, LegacySourceId, Page, PageRequest, ParamValue,
    ParamValues, RenderDiagnostic, Result, TemplateId, TemplateVersionId, UserChosenPath,
    VariableReference,
};

/// A `/`-separated path inside a template package. The service validates it
/// before any use.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct VirtualPath(pub String);

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LocalizedText {
    pub it: String,
    pub en: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum TemplateOrigin {
    Builtin,
    Imported,
    Derived,
    Legacy,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum VersionState {
    Draft,
    Published,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct TemplateVersionRef {
    pub template: TemplateId,
    pub version: TemplateVersionId,
    pub version_no: u32,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct TemplateQuery {
    pub doc_type: Option<DocumentType>,
    pub page: PageRequest,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct TemplateRow {
    pub id: TemplateId,
    pub code: String,
    pub doc_type: DocumentType,
    pub origin: TemplateOrigin,
    pub name: LocalizedText,
    pub latest_published: Option<TemplateVersionRef>,
    /// False for a built-in the dataset does not hold yet.
    pub registered: bool,
    pub revision: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct TemplateView {
    pub row: TemplateRow,
    pub description: Option<LocalizedText>,
    pub versions: Vec<TemplateVersionView>,
    pub parameters: Vec<ParameterView>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct TemplateVersionView {
    pub reference: TemplateVersionRef,
    pub state: VersionState,
    pub schema_major: u32,
    pub languages: Vec<Language>,
    /// A document was rendered from it.
    pub used: bool,
    pub files: Vec<VirtualPath>,
    pub revision: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ParameterKind {
    Colour,
    Decimal,
    Integer,
    Boolean,
    Choice,
    Text,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ParameterView {
    pub key: String,
    pub kind: ParameterKind,
    pub label: LocalizedText,
    pub default: ParamValue,
    pub min: Option<String>,
    pub max: Option<String>,
    pub choices: Vec<String>,
    pub max_chars: Option<u32>,
}

/// The step of the resolution order a candidate comes from (FR-20).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ResolutionStep {
    Explicit,
    Client,
    Global,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Incompatibility {
    DocumentType,
    SchemaMajor,
    Language,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Resolution {
    pub resolved: Option<TemplateVersionRef>,
    pub source: Option<ResolutionStep>,
    pub rejected: Vec<(ResolutionStep, TemplateVersionRef, Incompatibility)>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct DraftFile {
    pub path: VirtualPath,
    pub text: String,
    pub sha256: String,
    pub revision: i64,
}

/// A highlighted byte range of a source text.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct HighlightSpan {
    pub start: u32,
    pub end: u32,
    pub tag: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct CheckReport {
    pub ok: bool,
    pub page_count: Option<u32>,
    pub diagnostics: Vec<RenderDiagnostic>,
}

/// The owner-only workspace a draft was written to.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Checkout {
    pub directory_display: String,
    pub files: Vec<VirtualPath>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DraftSide {
    App,
    Disk,
}

/// How a conflicting file is resolved on reload.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FileChoice {
    pub path: VirtualPath,
    pub keep: DraftSide,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ReloadReport {
    pub applied: Vec<String>,
    pub conflicts: Vec<DraftFileConflict>,
}

/// A file changed both in the application and on disk. `None`: absent there.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct DraftFileConflict {
    pub path: VirtualPath,
    pub base_sha256: Option<String>,
    pub app_sha256: Option<String>,
    pub disk_sha256: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DefaultScope {
    Global,
    Client(ClientId),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DefaultChoice {
    pub template: TemplateId,
    /// `None`: the latest published version.
    pub version: Option<TemplateVersionId>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct DefaultView {
    pub scope: DefaultScope,
    pub doc_type: DocumentType,
    pub choice: Option<DefaultChoice>,
    pub revision: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ImportReport {
    pub draft: TemplateVersionRef,
    pub files: u32,
    pub warnings: Vec<RenderDiagnostic>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum LegacyKind {
    Template,
    Document,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct LegacySourceView {
    pub id: LegacySourceId,
    pub kind: LegacyKind,
    pub original_name: String,
    pub sha256: String,
    pub byte_len: u64,
    pub mapped_template: Option<TemplateId>,
    pub created_at: UtcTimestamp,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct LegacyConstruct {
    /// Byte offset in the retained source.
    pub offset: u64,
    pub construct: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct LegacyMappingReport {
    pub source: LegacySourceId,
    pub draft: TemplateVersionRef,
    pub mapped: Vec<LegacyConstruct>,
    pub unmapped: Vec<LegacyConstruct>,
}

/// Reads of the template library.
pub trait TemplateBackend {
    /// `OperationId::TemplateList`
    fn template_list(&self, q: &TemplateQuery) -> Result<Page<TemplateRow>>;
    /// `OperationId::TemplateGet`
    fn template_get(&self, id: TemplateId) -> Result<TemplateView>;
    /// `OperationId::TemplateResolve`
    fn template_resolve(
        &self,
        doc_type: DocumentType,
        client: Option<ClientId>,
        language: Language,
    ) -> Result<Resolution>;
    /// `OperationId::TemplateVariables`
    fn template_variables(&self, doc_type: DocumentType) -> Result<VariableReference>;
}

/// Changes to the template library; the graphical composition only.
pub trait TemplateAdmin {
    /// `OperationId::TemplateDerive`
    fn template_derive(
        &self,
        from: TemplateVersionId,
        name: LocalizedText,
    ) -> Result<TemplateVersionView>;
    /// `OperationId::TemplateCustomize`
    fn template_customize(
        &self,
        from: TemplateVersionId,
        params: &ParamValues,
    ) -> Result<TemplateVersionView>;
    /// `OperationId::TemplateDraftFileGet`
    fn template_draft_file_get(
        &self,
        draft: TemplateVersionId,
        path: &VirtualPath,
    ) -> Result<DraftFile>;
    /// `OperationId::TemplateDraftFilePut`
    fn template_draft_file_put(
        &self,
        draft: TemplateVersionId,
        expected_revision: i64,
        path: &VirtualPath,
        text: &str,
    ) -> Result<TemplateVersionView>;
    /// `OperationId::TemplateHighlight`
    fn template_highlight(&self, text: &str) -> Result<Vec<HighlightSpan>>;
    /// `OperationId::TemplateCheck`
    fn template_check(
        &self,
        version: TemplateVersionId,
        cancel: &CancelToken,
    ) -> Result<CheckReport>;
    /// `OperationId::TemplateCheckout`
    fn template_checkout(
        &self,
        draft: TemplateVersionId,
        expected_revision: i64,
    ) -> Result<Checkout>;
    /// `OperationId::TemplateReload`
    fn template_reload(
        &self,
        draft: TemplateVersionId,
        expected_revision: i64,
        choices: &[FileChoice],
    ) -> Result<ReloadReport>;
    /// `OperationId::TemplatePromote`
    fn template_promote(
        &self,
        draft: TemplateVersionId,
        expected_revision: i64,
        cancel: &CancelToken,
    ) -> Result<TemplateVersionView>;
    /// `OperationId::TemplateDiscardDraft`
    fn template_discard_draft(
        &self,
        draft: TemplateVersionId,
        expected_revision: i64,
    ) -> Result<()>;
    /// `OperationId::TemplateSetDefault`
    fn template_set_default(
        &self,
        scope: DefaultScope,
        doc_type: DocumentType,
        choice: Option<DefaultChoice>,
        expected_revision: Option<i64>,
    ) -> Result<DefaultView>;
    /// `OperationId::TemplateImport`
    fn template_import(&self, zip: &UserChosenPath, cancel: &CancelToken) -> Result<ImportReport>;
    /// `OperationId::TemplateExport`
    fn template_export(&self, version: TemplateVersionId, target: &UserChosenPath) -> Result<()>;
    /// `OperationId::LegacyCatalogue`
    fn legacy_catalogue(&self, rtf: &UserChosenPath, kind: LegacyKind) -> Result<LegacySourceView>;
    /// `OperationId::LegacyMap`
    fn legacy_map(&self, source: LegacySourceId) -> Result<LegacyMappingReport>;
}
