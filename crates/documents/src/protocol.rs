//! Worker protocol v2: the private header types and their bounds.
//!
//! [`crate::framing`] puts these on the pipes. Both sides validate every header
//! they write or read.

use std::fmt;

use serde::{Deserialize, Serialize};

use crate::vpath::{VirtualPath, case_fold_duplicate};

pub const PROTOCOL_VERSION: u32 = 2;
pub const MAX_HEADER_BYTES: usize = 1024 * 1024;
pub const MAX_REQUEST_BYTES: u64 = 64 * 1024 * 1024;
pub const MAX_FILES: usize = 500;
pub const MAX_FILE_BYTES: u64 = 20 * 1024 * 1024;
pub const MAX_PAGES: u32 = 500;
pub const MAX_PDF_BYTES: u64 = 50 * 1024 * 1024;
pub const MAX_RASTER_BYTES: u64 = 64 * 1024 * 1024;
pub const MAX_RASTER_PAGES: u32 = 8;
pub const MAX_DIAGNOSTICS: u16 = 50;
pub const MAX_MESSAGE_CHARS: usize = 512;
const MAX_REQUEST_ID_BYTES: usize = 64;
/// 0.25 to 4 pixels per point, in thousandths.
const PIXELS_PER_PT_RANGE: std::ops::RangeInclusive<u32> = 250..=4000;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RenderRequest {
    pub protocol: u32,
    /// 1 to 64 characters of `[A-Za-z0-9_-]`, echoed by the response.
    pub request_id: String,
    pub operation: Operation,
    /// The source file in `files` that is compiled.
    pub main: VirtualPath,
    /// Blob `i` of the frame belongs to `files[i]`.
    pub files: Vec<FileEntry>,
    /// `YYYY-MM-DD`, taken from the snapshot, never from the host clock.
    pub today: String,
    pub limits: WorkerLimits,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "snake_case")]
pub enum Operation {
    Pdf {
        standard: PdfStandard,
        /// 64 lowercase hex digits: the snapshot hash.
        ident: String,
        timestamp_unix: i64,
    },
    /// Pages are numbered from 1; at most [`MAX_RASTER_PAGES`] per request.
    Raster {
        first_page: u32,
        last_page: u32,
        /// Decimal text from `0.25` to `4`; see [`pixels_per_pt_thousandths`].
        pixels_per_pt: String,
    },
    /// Compile and lay out without producing output.
    Check,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PdfStandard {
    A2u,
    Plain,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FileEntry {
    pub path: VirtualPath,
    pub kind: FileKind,
    pub len: u64,
    pub sha256: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FileKind {
    Source,
    Data,
    Asset,
    Font,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WorkerLimits {
    pub memory_bytes: u64,
    pub max_pages: u32,
    pub max_output_bytes: u64,
    pub max_diagnostics: u16,
}

impl Default for WorkerLimits {
    fn default() -> Self {
        Self {
            memory_bytes: 1024 * 1024 * 1024,
            max_pages: MAX_PAGES,
            max_output_bytes: MAX_PDF_BYTES,
            max_diagnostics: MAX_DIAGNOSTICS,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RenderResponse {
    pub protocol: u32,
    pub request_id: String,
    /// For example `typst 0.14.2`.
    pub compiler: String,
    pub fonts_sha256: String,
    pub outcome: ResponseOutcome,
    pub warnings: Vec<Diagnostic>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "snake_case")]
pub enum ResponseOutcome {
    /// Blob 0 is the PDF.
    Pdf {
        page_count: u32,
        sha256: String,
    },
    /// One RGBA8 blob per entry of `pages`.
    Raster {
        page_count: u32,
        pages: Vec<PageHeader>,
    },
    Checked {
        page_count: u32,
    },
    Failed {
        class: FailureClass,
        diagnostics: Vec<Diagnostic>,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PageHeader {
    /// Page number, from 1.
    pub index: u32,
    pub width: u32,
    pub height: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FailureClass {
    Compile,
    Denied(Denial),
    Limit(LimitKind),
    InvalidRequest,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Denial {
    Plugin,
    Package,
    Path,
    Wasm,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LimitKind {
    Pages,
    Output,
    Memory,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Diagnostic {
    pub severity: Severity,
    pub path: Option<VirtualPath>,
    pub line: Option<u32>,
    pub column: Option<u32>,
    /// At most [`MAX_MESSAGE_CHARS`] characters, without any host path.
    pub message: String,
    pub missing_glyph: Option<char>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Severity {
    Error,
    Warning,
}

/// A frame or header that breaks the protocol. Reasons are fixed texts, so no
/// path or payload reaches a diagnostic.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProtocolError {
    Malformed(&'static str),
    TooLarge(&'static str),
}

impl fmt::Display for ProtocolError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Malformed(reason) => write!(formatter, "protocol error: {reason}"),
            Self::TooLarge(reason) => write!(formatter, "protocol limit exceeded: {reason}"),
        }
    }
}

impl std::error::Error for ProtocolError {}

pub(crate) fn ensure(holds: bool, reason: &'static str) -> Result<(), ProtocolError> {
    holds.then_some(()).ok_or(ProtocolError::Malformed(reason))
}

fn ensure_within(holds: bool, reason: &'static str) -> Result<(), ProtocolError> {
    holds.then_some(()).ok_or(ProtocolError::TooLarge(reason))
}

impl RenderRequest {
    /// Checks everything that can be checked without the blobs.
    pub fn validate(&self) -> Result<(), ProtocolError> {
        ensure(self.protocol == PROTOCOL_VERSION, "unsupported protocol")?;
        ensure(is_request_id(&self.request_id), "invalid request id")?;
        ensure(is_date(&self.today), "invalid date")?;
        self.operation.validate()?;
        self.limits.validate()?;
        self.validate_files()
    }

    fn validate_files(&self) -> Result<(), ProtocolError> {
        ensure_within(self.files.len() <= MAX_FILES, "too many files")?;
        let mut total = 0;
        for file in &self.files {
            ensure_within(file.len <= MAX_FILE_BYTES, "file is too large")?;
            ensure(is_sha256(&file.sha256), "invalid file hash")?;
            total += file.len;
        }
        ensure_within(total <= MAX_REQUEST_BYTES, "request is too large")?;
        let paths = self.files.iter().map(|file| &file.path);
        ensure(case_fold_duplicate(paths).is_none(), "duplicate file path")?;
        let main_is_a_source = self
            .files
            .iter()
            .any(|file| file.path == self.main && file.kind == FileKind::Source);
        ensure(main_is_a_source, "main is not a source file of the request")
    }
}

impl Operation {
    fn validate(&self) -> Result<(), ProtocolError> {
        match self {
            Self::Pdf { ident, .. } => ensure(is_sha256(ident), "invalid document identifier"),
            Self::Raster {
                first_page,
                last_page,
                pixels_per_pt,
            } => {
                let pages = last_page.checked_sub(*first_page);
                ensure(
                    *first_page >= 1 && pages.is_some_and(|extra| extra < MAX_RASTER_PAGES),
                    "invalid page range",
                )?;
                ensure(
                    pixels_per_pt_thousandths(pixels_per_pt).is_some(),
                    "invalid pixels per point",
                )
            }
            Self::Check => Ok(()),
        }
    }
}

impl WorkerLimits {
    fn validate(&self) -> Result<(), ProtocolError> {
        ensure(
            self.memory_bytes > 0
                && self.max_pages <= MAX_PAGES
                && self.max_output_bytes <= MAX_PDF_BYTES
                && self.max_diagnostics <= MAX_DIAGNOSTICS,
            "invalid worker limits",
        )
    }
}

impl RenderResponse {
    /// Checks everything that can be checked without the blobs.
    pub fn validate(&self) -> Result<(), ProtocolError> {
        ensure(self.protocol == PROTOCOL_VERSION, "unsupported protocol")?;
        ensure(is_request_id(&self.request_id), "invalid request id")?;
        ensure(is_sha256(&self.fonts_sha256), "invalid font hash")?;
        validate_diagnostics(&self.warnings)?;
        match &self.outcome {
            ResponseOutcome::Pdf { sha256, .. } => ensure(is_sha256(sha256), "invalid PDF hash"),
            ResponseOutcome::Raster { pages, .. } => ensure_within(
                pages.len() <= MAX_RASTER_PAGES as usize,
                "too many raster pages",
            ),
            ResponseOutcome::Failed { diagnostics, .. } => validate_diagnostics(diagnostics),
            ResponseOutcome::Checked { .. } => Ok(()),
        }
    }
}

fn validate_diagnostics(diagnostics: &[Diagnostic]) -> Result<(), ProtocolError> {
    ensure_within(
        diagnostics.len() <= usize::from(MAX_DIAGNOSTICS),
        "too many diagnostics",
    )?;
    ensure_within(
        diagnostics
            .iter()
            .all(|item| item.message.chars().count() <= MAX_MESSAGE_CHARS),
        "diagnostic message is too long",
    )
}

/// The scale of a raster request in thousandths, if it is a plain decimal from
/// `0.25` to `4` with at most three decimals.
pub fn pixels_per_pt_thousandths(text: &str) -> Option<u32> {
    let (whole, fraction) = match text.split_once('.') {
        Some((whole, fraction)) if !fraction.is_empty() => (whole, fraction),
        Some(_) => return None,
        None => (text, ""),
    };
    let digits = |part: &str| part.bytes().all(|byte| byte.is_ascii_digit());
    if whole.len() != 1 || fraction.len() > 3 || !digits(whole) || !digits(fraction) {
        return None;
    }
    let thousandths = format!("{whole}{fraction:0<3}").parse().ok()?;
    PIXELS_PER_PT_RANGE
        .contains(&thousandths)
        .then_some(thousandths)
}

fn is_request_id(id: &str) -> bool {
    (1..=MAX_REQUEST_ID_BYTES).contains(&id.len())
        && id
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-'))
}

fn is_sha256(text: &str) -> bool {
    text.len() == 64
        && text
            .bytes()
            .all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f'))
}

/// Shape and range of `YYYY-MM-DD`; the compiler rejects impossible days.
fn is_date(text: &str) -> bool {
    let number = |range: std::ops::Range<usize>| {
        text.get(range)
            .filter(|part| part.bytes().all(|byte| byte.is_ascii_digit()))
            .and_then(|part| part.parse::<u32>().ok())
    };
    text.len() == 10
        && &text.as_bytes()[4..5] == b"-"
        && &text.as_bytes()[7..8] == b"-"
        && number(0..4).is_some()
        && number(5..7).is_some_and(|month| (1..=12).contains(&month))
        && number(8..10).is_some_and(|day| (1..=31).contains(&day))
}
