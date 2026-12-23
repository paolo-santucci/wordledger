//! Issued and generated documents (SP-spec M5 5.1.3): views, requests and the
//! [`DocumentBackend`] and [`DocumentSettingsAdmin`] traits.

use std::collections::BTreeMap;
use std::fmt;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use wl_domain::{CivilDate, UtcTimestamp};

use crate::{
    BackendError, CancelToken, Execution, FieldId, Fields, FileEntryId, IdempotencyKey, Language,
    Outcome, Page, PageRequest, Patch, RecordRef, RenditionId, Result, TemplateVersionId,
    TemplateVersionRef, reported,
};

/// A path the owner picked in the graphical interface. It cannot be read from
/// or written to JSON, so no external request carries one, and it does not show
/// in debug output.
#[derive(Clone, PartialEq, Eq)]
pub struct UserChosenPath(PathBuf);

impl UserChosenPath {
    pub fn new(path: PathBuf) -> Self {
        Self(path)
    }

    pub fn path(&self) -> &Path {
        &self.0
    }
}

impl fmt::Debug for UserChosenPath {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("UserChosenPath")
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DocumentType {
    PriceList,
    Quotation,
    ProjectConfirmation,
    JobConfirmation,
    Invoice,
    CreditNote,
    PaymentSummary,
    RefundSummary,
    AccountStatement,
}

impl DocumentType {
    pub const ALL: [Self; 9] = [
        Self::PriceList,
        Self::Quotation,
        Self::ProjectConfirmation,
        Self::JobConfirmation,
        Self::Invoice,
        Self::CreditNote,
        Self::PaymentSummary,
        Self::RefundSummary,
        Self::AccountStatement,
    ];

    /// Stable identifier, as stored and as serialized.
    pub fn code(self) -> &'static str {
        match self {
            Self::PriceList => "price_list",
            Self::Quotation => "quotation",
            Self::ProjectConfirmation => "project_confirmation",
            Self::JobConfirmation => "job_confirmation",
            Self::Invoice => "invoice",
            Self::CreditNote => "credit_note",
            Self::PaymentSummary => "payment_summary",
            Self::RefundSummary => "refund_summary",
            Self::AccountStatement => "account_statement",
        }
    }
}

/// The archive format asked for an issued document.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ArchiveChoice {
    #[default]
    #[serde(rename = "default")]
    PdfA2u,
    /// The owner asked for an ordinary PDF for this one document (FR-28).
    OrdinaryConfirmed,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum PdfFormat {
    #[default]
    #[serde(rename = "pdf")]
    Pdf,
    #[serde(rename = "pdfa_2u")]
    PdfA2u,
}

/// How an issued invoice or credit note is rendered. It is part of the request,
/// so the plan token binds it; the default leaves the M4 request unchanged.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct IssueDocumentOptions {
    pub template: Option<TemplateVersionId>,
    /// `None`: the client's locale, else `DOCUMENT_LANGUAGE_REQUIRED`.
    pub language: Option<Language>,
    pub format: ArchiveChoice,
}

impl IssueDocumentOptions {
    pub fn is_default(&self) -> bool {
        *self == Self::default()
    }

    /// The writable fields that differ from the default.
    pub(crate) fn fields(&self) -> Vec<FieldId> {
        reported(
            &[],
            &[
                (self.template.is_some(), FieldId::DocumentTemplate),
                (self.language.is_some(), FieldId::DocumentLanguage),
                (
                    self.format != ArchiveChoice::default(),
                    FieldId::DocumentFormat,
                ),
            ],
        )
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct IssuedDocument {
    pub rendition: RenditionRow,
    pub working_copy: WorkingCopy,
}

/// The copy of an issued PDF in the Business root.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum WorkingCopy {
    Published(FileEntryId),
    Pending,
    Skipped(SkipReason),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum SkipReason {
    NoBusinessRoot,
    RootUnavailable,
    PathRefused,
    WriteFailed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RenditionRole {
    Original,
    Regeneration,
    Generated,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum IntegrityState {
    Intact,
    Altered,
    Missing,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct RenditionRow {
    pub id: RenditionId,
    pub record: RecordRef,
    pub doc_type: DocumentType,
    pub role: RenditionRole,
    pub language: Language,
    pub format: PdfFormat,
    pub created_at: UtcTimestamp,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct RenditionView {
    pub id: RenditionId,
    pub record: RecordRef,
    pub doc_type: DocumentType,
    pub role: RenditionRole,
    pub template: TemplateVersionRef,
    pub language: Language,
    pub format: PdfFormat,
    pub choice: ArchiveChoice,
    pub validation: ValidationView,
    pub pdf_sha256: String,
    pub pdf_bytes: u64,
    pub page_count: u32,
    pub compiler: String,
    pub fonts_sha256: String,
    pub captured_after_issue: bool,
    pub integrity: IntegrityState,
    pub warnings: Vec<RenderDiagnostic>,
    pub created_at: UtcTimestamp,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ValidationView {
    Passed(ValidatorRun),
    Failed(ValidatorRun),
    TimedOut,
    Unavailable(UnavailableValidator),
    NotRequested,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum UnavailableValidator {
    NotConfigured,
    NotRunnable,
    VersionUnreadable,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ValidatorRun {
    pub tool: String,
    pub version: String,
    pub profile: String,
    pub report_sha256: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Severity {
    Error,
    Warning,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct RenderDiagnostic {
    pub severity: Severity,
    /// A path inside the template, never a host path.
    pub path: Option<String>,
    pub line: Option<u32>,
    pub column: Option<u32>,
    /// At most 512 characters.
    pub message: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct IntegrityReport {
    pub rendition: RenditionId,
    pub state: IntegrityState,
    pub blobs: Vec<BlobCheck>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct BlobCheck {
    pub expected_sha256: String,
    pub state: IntegrityState,
}

/// A binary result. `complete` is false only for a source bundle that omits a
/// resource which may not be redistributed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ExportedFile {
    /// ASCII and safe as a file name.
    pub file_name: String,
    pub media_type: String,
    pub sha256: String,
    pub bytes: Vec<u8>,
    pub complete: bool,
    pub omitted: Vec<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct DocumentQuery {
    pub record: Option<RecordRef>,
    pub doc_type: Option<DocumentType>,
    pub role: Option<RenditionRole>,
    pub page: PageRequest,
}

/// A value of a template parameter. Colours, decimals and choices are text.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum ParamValue {
    Boolean(bool),
    Integer(i64),
    Text(String),
}

/// Parameter values by key.
pub type ParamValues = BTreeMap<String, ParamValue>;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PreviewSource {
    Record(RecordRef),
    Rendition(RenditionId),
    Sample(DocumentType),
}

/// At most this many pages per preview request.
pub const MAX_PREVIEW_PAGES: u32 = 8;

/// Accepts a range of pages numbered from 1: `first_page` is at least 1,
/// `last_page` is not before it and fewer than [`MAX_PREVIEW_PAGES`] after it.
///
/// # Errors
///
/// `InvalidValue` for any other range.
pub fn check_page_range(first_page: u32, last_page: u32) -> Result<()> {
    let span = last_page.checked_sub(first_page);
    if first_page == 0 || span.is_none_or(|span| span >= MAX_PREVIEW_PAGES) {
        return Err(BackendError::InvalidValue);
    }
    Ok(())
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PreviewRequest {
    pub source: PreviewSource,
    /// Which document of a record that has several, such as the account
    /// statement of a client. `None`: the one of the record.
    #[serde(default)]
    pub doc_type: Option<DocumentType>,
    /// The account statement only.
    #[serde(default)]
    pub period: Option<(CivilDate, CivilDate)>,
    pub template: Option<TemplateVersionId>,
    /// An unsaved customization.
    pub params: Option<ParamValues>,
    pub language: Language,
    /// The first page to render, numbered from 1.
    pub first_page: u32,
    /// The last page to render, numbered from 1; at most
    /// `MAX_PREVIEW_PAGES - 1` after `first_page`.
    pub last_page: u32,
    /// Decimal text from 0.25 to 4.
    pub pixels_per_pt: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PreviewPages {
    pub page_count: u32,
    pub draft: bool,
    pub pages: Vec<RasterPage>,
    pub warnings: Vec<RenderDiagnostic>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct RasterPage {
    /// The page number, from 1.
    pub index: u32,
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct IssuerView {
    pub state: SettingState,
    pub legal_name: Option<String>,
    pub address: Option<String>,
    pub country: Option<String>,
    pub vat_id: Option<String>,
    pub tax_code: Option<String>,
    pub email: Option<String>,
    pub phone: Option<String>,
    pub payment_details: Option<String>,
    pub logo_sha256: Option<String>,
    pub revision: Option<i64>,
}

/// Whether a lazily created setting has been saved.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum SettingState {
    NotYetCreated,
    Saved,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct IssuerInput {
    pub legal_name: String,
    pub address: String,
    pub country: Option<String>,
    pub vat_id: Option<String>,
    pub tax_code: Option<String>,
    pub email: Option<String>,
    pub phone: Option<String>,
    pub payment_details: Option<String>,
    /// Chosen in the graphical interface only.
    #[serde(skip)]
    pub logo: Patch<UserChosenPath>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GenerateDocument {
    pub record: RecordRef,
    pub doc_type: DocumentType,
    /// The account statement only.
    pub period: Option<(CivilDate, CivilDate)>,
    pub template: Option<TemplateVersionId>,
    pub language: Language,
    #[serde(default)]
    pub format: PdfFormat,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct Regenerate {
    pub template: Option<TemplateVersionId>,
    pub language: Option<Language>,
    /// `None`: the format of the original.
    pub format: Option<PdfFormat>,
}

impl Fields for Regenerate {
    fn fields(&self) -> Vec<FieldId> {
        reported(
            &[],
            &[
                (self.template.is_some(), FieldId::RegenerateTemplate),
                (self.language.is_some(), FieldId::RegenerateLanguage),
                (self.format.is_some(), FieldId::RegenerateFormat),
            ],
        )
    }
}

/// The issuer and language of a record issued before documents existed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CaptureFacts {
    pub issuer: IssuerInput,
    pub language: Language,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct FactsView {
    pub record: RecordRef,
    pub language: Language,
    pub schema_major: u32,
    pub facts_sha256: String,
    pub captured_after_issue: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ValidatorStatus {
    pub state: ValidatorState,
    pub executable_display: Option<String>,
    pub version: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ValidatorState {
    Ready,
    Unavailable(UnavailableValidator),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DesktopAction {
    Open,
    Print,
}

/// An absent OS handler is an outcome, not an error (FR-36).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum DesktopOutcome {
    Done,
    Unavailable(DesktopUnavailable),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum DesktopUnavailable {
    NoHandler,
    PortalMissing,
    Cancelled,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SaveWhat {
    Pdf,
    Bundle,
}

/// Reads of documents, previews and exports, and regeneration.
pub trait DocumentBackend {
    /// `OperationId::DocumentList`
    fn document_list(&self, q: &DocumentQuery) -> Result<Page<RenditionRow>>;
    /// `OperationId::DocumentGet`
    fn document_get(&self, id: RenditionId) -> Result<RenditionView>;
    /// `OperationId::DocumentPreview`
    fn document_preview(&self, r: &PreviewRequest, cancel: &CancelToken) -> Result<PreviewPages>;
    /// `OperationId::DocumentRegenerate`
    fn document_regenerate(
        &self,
        id: RenditionId,
        r: &Regenerate,
        key: &IdempotencyKey,
        cancel: &CancelToken,
    ) -> Result<RenditionView>;
    /// `OperationId::DocumentExportPdf`
    fn document_export_pdf(&self, id: RenditionId) -> Result<ExportedFile>;
    /// `OperationId::DocumentExportBundle`
    fn document_export_bundle(&self, id: RenditionId) -> Result<ExportedFile>;
    /// `OperationId::DocumentVerify`
    fn document_verify(&self, id: RenditionId) -> Result<IntegrityReport>;
    /// `OperationId::IssuerGet`
    fn issuer_get(&self) -> Result<IssuerView>;
}

/// The owner's document operations; the graphical composition only.
pub trait DocumentSettingsAdmin {
    /// `OperationId::DocumentGenerate`
    fn document_generate(
        &self,
        r: &GenerateDocument,
        key: &IdempotencyKey,
        cancel: &CancelToken,
    ) -> Result<RenditionView>;
    /// `OperationId::DocumentCaptureFacts`
    fn document_capture_facts(
        &self,
        record: RecordRef,
        expected_revision: i64,
        r: &CaptureFacts,
        exec: Execution,
    ) -> Result<Outcome<FactsView>>;
    /// `OperationId::DocumentOpen`
    /// `OperationId::DocumentPrint`
    fn document_open(&self, id: RenditionId, action: DesktopAction) -> Result<DesktopOutcome>;
    /// `OperationId::DocumentSaveAs`
    fn document_save_as(
        &self,
        id: RenditionId,
        what: SaveWhat,
        target: &UserChosenPath,
    ) -> Result<()>;
    /// `OperationId::IssuerSave`
    fn issuer_save(&self, expected_revision: Option<i64>, r: &IssuerInput) -> Result<IssuerView>;
    /// `OperationId::ValidatorSet`
    fn validator_set(&self, executable: Option<UserChosenPath>) -> Result<ValidatorStatus>;
    /// `OperationId::ValidatorStatus`
    fn validator_status(&self) -> Result<ValidatorStatus>;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_page_range_of_up_to_eight_pages_from_one_is_accepted() {
        for (first, last) in [(1, 1), (1, 8), (9, 16), (u32::MAX - 7, u32::MAX)] {
            assert_eq!(check_page_range(first, last), Ok(()), "{first}..={last}");
        }
    }

    #[test]
    fn a_page_range_from_zero_reversed_or_too_long_is_refused() {
        for (first, last) in [(0, 0), (0, 1), (2, 1), (1, 9), (1, u32::MAX)] {
            assert_eq!(
                check_page_range(first, last),
                Err(BackendError::InvalidValue),
                "{first}..={last}"
            );
        }
    }
}
