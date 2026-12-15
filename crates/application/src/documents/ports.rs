//! The ports of the document use cases (SP-spec M5 5.1.7): rendering,
//! validation, the content store, and one transaction port per aggregate with
//! the stored rows it carries. The rows mirror the schema-6 tables; revisions
//! are the stored counters, without the dataset epoch.

use std::sync::Arc;

use wl_backend_api::{
    ArchiveChoice, BackendError, CancelToken, DocumentQuery, DocumentType, IdempotencyKey,
    Language, PdfFormat, RasterPage, RecordKind, RenderDenial, RenderDiagnostic, RenderLimitKind,
    RenditionId, RenditionRole, Result, TemplateVersionId, UnavailableValidator, ValidatorStatus,
    VirtualPath,
};
use wl_domain::{CivilDate, RecordId, UtcTimestamp};

use crate::query::Keyset;

// Rendering.

/// One compilation by the render worker. It carries resolved bytes only.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RenderJob {
    pub operation: RenderOperation,
    /// The source file of `files` that is compiled.
    pub main: VirtualPath,
    pub files: Vec<RenderFile>,
    /// The date the template sees as today, taken from the snapshot.
    pub today: CivilDate,
    pub limits: WorkerLimits,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RenderOperation {
    Pdf {
        format: PdfFormat,
        /// The snapshot hash, 64 lowercase hex digits.
        ident: String,
        timestamp: UtcTimestamp,
    },
    /// Pages are numbered from 1; at most 8 per job.
    Raster {
        first_page: u32,
        last_page: u32,
        /// Decimal text from 0.25 to 4.
        pixels_per_pt: String,
    },
    /// Compile and lay out without producing output.
    Check,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RenderFile {
    pub path: VirtualPath,
    pub kind: RenderFileKind,
    pub bytes: Arc<[u8]>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RenderFileKind {
    Source,
    Data,
    Asset,
    Font,
}

/// What one compilation may consume (AD-10).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WorkerLimits {
    pub memory_bytes: u64,
    pub max_pages: u32,
    pub max_output_bytes: u64,
    pub max_diagnostics: u16,
}

impl Default for WorkerLimits {
    fn default() -> Self {
        Self {
            memory_bytes: 1 << 30,
            max_pages: 500,
            max_output_bytes: 50 << 20,
            max_diagnostics: 50,
        }
    }
}

/// What the worker answered. A failed compilation is an outcome, so that its
/// diagnostics reach the caller.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RenderOutput {
    /// Such as `typst 0.14.2`.
    pub compiler: String,
    pub fonts_sha256: String,
    pub outcome: RenderOutcome,
    pub warnings: Vec<RenderDiagnostic>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RenderOutcome {
    Pdf {
        page_count: u32,
        bytes: Vec<u8>,
    },
    Raster {
        page_count: u32,
        pages: Vec<RasterPage>,
    },
    Checked {
        page_count: u32,
    },
    Failed {
        failure: RenderFailure,
        diagnostics: Vec<RenderDiagnostic>,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RenderFailure {
    Compile,
    Denied(RenderDenial),
    Limit(RenderLimitKind),
    InvalidRequest,
}

impl From<RenderFailure> for BackendError {
    fn from(failure: RenderFailure) -> Self {
        match failure {
            RenderFailure::Compile | RenderFailure::InvalidRequest => Self::RenderFailed,
            RenderFailure::Denied(denial) => Self::RenderDenied(denial),
            RenderFailure::Limit(limit) => Self::RenderLimit(limit),
        }
    }
}

/// The render worker.
pub trait RenderPort: Send + Sync {
    /// Runs one job. A cancelled job is `Cancelled`; a worker that cannot run or
    /// answer is `RenderFailed`; an exceeded time or memory limit may come back
    /// as a `Failed` outcome.
    fn render(&self, job: &RenderJob, cancel: &CancelToken) -> Result<RenderOutput>;
}

// Validation.

/// What one validator run reported, with the report to keep.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ValidationReport {
    pub tool: String,
    pub version: String,
    pub profile: String,
    pub report: Vec<u8>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ValidationOutcome {
    Passed(ValidationReport),
    Failed(ValidationReport),
    TimedOut,
    Unavailable(UnavailableValidator),
}

/// The external PDF/A validator (AD-13).
pub trait ValidatorPort: Send + Sync {
    /// Only a PDF/A-2u pass is `Passed`. A caller that cancelled checks its
    /// token and ignores the outcome.
    fn validate(&self, pdf: &[u8], cancel: &CancelToken) -> ValidationOutcome;
    fn status(&self) -> ValidatorStatus;
}

// Content store.

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BlobRef {
    /// 64 lowercase hex digits.
    pub sha256: String,
    pub byte_len: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BlobState {
    Present,
    Missing,
    Altered,
}

/// The content store of the dataset (AD-01, AD-02). Nothing stored is ever
/// rewritten.
pub trait BlobStore: Send + Sync {
    /// Stores `bytes` once. Stored bytes that differ from their name are
    /// `BlobIntegrity` and stay as they are.
    fn put(&self, bytes: &[u8]) -> Result<BlobRef>;
    /// The bytes named `sha256`, verified: `BlobIntegrity` if missing or altered.
    fn get(&self, sha256: &str) -> Result<Vec<u8>>;
    fn state(&self, sha256: &str) -> Result<BlobState>;
    /// The blobs stored before `cutoff`, referenced or not.
    fn stored_before(&self, cutoff: UtcTimestamp) -> Result<Vec<BlobRef>>;
    /// Removes a blob that no row references; only the orphan sweep calls it.
    fn remove(&self, sha256: &str) -> Result<()>;
}

// Transaction ports.

/// The record a stored row belongs to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RecordKey {
    pub kind: RecordKind,
    pub id: RecordId,
}

pub trait BlobTx {
    /// Registers a blob, keeping an existing row. A different length under the
    /// same name is `DatasetDamaged`.
    fn register_blob(&mut self, blob: &BlobRef, at: UtcTimestamp) -> Result<()>;
    fn blob(&mut self, sha256: &str) -> Result<Option<BlobRef>>;
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredIssuer {
    pub legal_name: String,
    pub address: String,
    pub country: Option<String>,
    pub vat_id: Option<String>,
    pub tax_code: Option<String>,
    pub email: Option<String>,
    pub phone: Option<String>,
    pub payment_details: Option<String>,
    pub logo_sha256: Option<String>,
    pub revision: i64,
}

pub trait IssuerTx {
    fn issuer(&mut self) -> Result<Option<StoredIssuer>>;
    /// Creates or replaces the single issuer row.
    fn save_issuer(&mut self, issuer: &StoredIssuer) -> Result<()>;
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredFacts {
    pub id: RecordId,
    pub record: RecordKey,
    pub schema_type: DocumentType,
    pub schema_major: u32,
    pub language: Language,
    pub facts_sha256: String,
    pub issuer_revision: i64,
    pub captured_after_issue: bool,
    pub created_at: UtcTimestamp,
}

/// Frozen facts are inserted once and never changed.
pub trait FactsTx {
    fn facts(&mut self, id: RecordId) -> Result<Option<StoredFacts>>;
    fn facts_of(&mut self, record: RecordKey) -> Result<Option<StoredFacts>>;
    fn insert_facts(&mut self, facts: &StoredFacts) -> Result<()>;
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ValidationState {
    Passed,
    Failed,
    TimedOut,
    Unavailable,
    NotRequested,
}

/// The recorded validation of a PDF. The run members are present when the
/// validator produced a report.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredValidation {
    pub state: ValidationState,
    pub tool: Option<String>,
    pub version: Option<String>,
    pub profile: Option<String>,
    pub report_sha256: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredRendition {
    pub id: RenditionId,
    pub record: RecordKey,
    pub doc_type: DocumentType,
    pub role: RenditionRole,
    pub facts: Option<RecordId>,
    pub snapshot_sha256: String,
    /// A published version.
    pub template_version: TemplateVersionId,
    pub language: Language,
    pub format: PdfFormat,
    pub choice: ArchiveChoice,
    pub pdf_sha256: String,
    pub bundle_sha256: String,
    pub page_count: u32,
    pub compiler: String,
    pub fonts_sha256: String,
    pub validation: StoredValidation,
    pub warnings: Vec<RenderDiagnostic>,
    pub journal: Option<RecordId>,
    pub created_at: UtcTimestamp,
}

/// Renditions are inserted once and never changed.
pub trait RenditionTx {
    fn rendition(&mut self, id: RenditionId) -> Result<Option<StoredRendition>>;
    /// Up to `limit` renditions of `query` after `after`, newest first.
    fn list_renditions(
        &mut self,
        query: &DocumentQuery,
        after: Option<&Keyset>,
        limit: u16,
    ) -> Result<Vec<StoredRendition>>;
    fn original_of(&mut self, record: RecordKey) -> Result<Option<StoredRendition>>;
    /// Whether a document was rendered from `version`.
    fn version_is_used(&mut self, version: TemplateVersionId) -> Result<bool>;
    /// A second original for one record is `OriginalExists`.
    fn insert_rendition(&mut self, rendition: &StoredRendition) -> Result<()>;
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum JournalStage {
    Prepared,
    Rendered,
    Committed,
    Published,
    Failed,
    Abandoned,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredIssueJournal {
    pub id: RecordId,
    pub key: IdempotencyKey,
    pub request_sha256: String,
    /// The operation code, such as `invoice.issue`.
    pub operation: String,
    pub record: RecordKey,
    pub stage: JournalStage,
    pub attempt: u32,
    pub provisional_number: String,
    /// At most 4 MiB.
    pub facts_json: String,
    pub pdf_sha256: Option<String>,
    pub bundle_sha256: Option<String>,
    pub report_sha256: Option<String>,
    pub validation: Option<ValidationState>,
    pub error_code: Option<String>,
    pub created_at: UtcTimestamp,
    pub updated_at: UtcTimestamp,
}

pub trait IssueJournalTx {
    /// The newest row under `key`, terminal or not.
    fn journal_by_key(&mut self, key: &IdempotencyKey) -> Result<Option<StoredIssueJournal>>;
    /// Rows that are neither published, failed nor abandoned, oldest first.
    fn unfinished_journals(&mut self) -> Result<Vec<StoredIssueJournal>>;
    /// A second live row under one key is refused.
    fn insert_journal(&mut self, row: &StoredIssueJournal) -> Result<()>;
    /// Stores the row by id. A stage that moves backwards is refused, except
    /// rendered to prepared with the next attempt.
    fn update_journal(&mut self, row: &StoredIssueJournal) -> Result<()>;
}
