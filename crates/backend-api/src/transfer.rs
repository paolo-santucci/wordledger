//! Structured export and import (FR-72..FR-77).
//!
//! An import request carries bytes, never a path: the command line reads the
//! file the user named and sends its content, and the graphical interface may
//! pass a [UserChosenPath] that no JSON reader can produce. A row report names
//! the row, the column header and a code, never the cell value.

use std::fmt;

use serde::{Deserialize, Deserializer, Serialize};
use wl_domain::RecordId;

use crate::{
    BackendError, CancelToken, ClientQuery, ColumnId, CreditNoteQuery, ErrorCode, ExportedFile,
    FieldError, FieldId, FieldReason, Fields, IdempotencyKey, InvoiceQuery, JobQuery,
    MappingProblem, ProgressSink, ProjectQuery, QuoteQuery, RequestProblem, Result, UserChosenPath,
};

/// Largest import file, in bytes: 256 MiB.
pub const MAX_IMPORT_BYTES: usize = 256 << 20;
/// Most rows one import run reads.
pub const MAX_IMPORT_ROWS: u64 = 100_000;
/// Most mapped columns: an XLSX sheet holds at most 256.
pub const MAX_IMPORT_MAPPINGS: usize = 256;
/// Most columns one export names.
pub const MAX_EXPORT_COLUMNS: usize = 64;

/// The row-report code for a value that does not match the chosen
/// [NumberLocale] or [DateOrder] exactly. It is never a [BackendError].
pub const IMPORT_AMBIGUOUS_VALUE: &str = "IMPORT_AMBIGUOUS_VALUE";

impl ErrorCode {
    /// `IMPORT_AMBIGUOUS_VALUE`: a row code only.
    pub fn import_ambiguous_value() -> Self {
        Self(IMPORT_AMBIGUOUS_VALUE.to_owned())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct ImportRunId(pub RecordId);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TabularFormat {
    Csv,
    Json,
    Xlsx,
}

/// What an import creates. No financial record can be imported.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ImportScenario {
    Clients,
    Contacts,
    Jobs,
}

/// How numbers are written in the file. Both separators are chosen, never
/// guessed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NumberLocale {
    /// `.` or `,`.
    pub decimal: char,
    /// `None`, `.`, `,`, a space or a no-break space; not the decimal mark.
    #[serde(default)]
    pub group: Option<char>,
}

impl NumberLocale {
    pub fn validate(&self) -> Result<()> {
        let decimal = matches!(self.decimal, '.' | ',');
        let group = match self.group {
            None => true,
            Some(mark) => matches!(mark, '.' | ',' | ' ' | '\u{a0}') && mark != self.decimal,
        };
        if decimal && group {
            return Ok(());
        }
        Err(BackendError::Validation(FieldError {
            field: FieldId::ImportLocale,
            reason: FieldReason::Malformed,
        }))
    }
}

/// The order of the parts of a date. A four-digit year is required.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DateOrder {
    Dmy,
    Mdy,
    Ymd,
}

/// One file column written to one target field of the scenario.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FieldMapping {
    /// The header of the column in the file.
    pub column: String,
    /// The scenario field it fills, by its code.
    pub target: String,
}

/// Where the bytes of an import come from.
#[derive(Clone, PartialEq, Eq)]
pub enum ImportSource {
    /// The bytes themselves, at most [MAX_IMPORT_BYTES].
    Inline(Vec<u8>),
    /// A file the owner chose in the graphical interface; opened read-only.
    Chosen(UserChosenPath),
}

/// A debug print shows the size and never the content or the path.
impl fmt::Debug for ImportSource {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Inline(bytes) => write!(f, "Inline({} bytes)", bytes.len()),
            Self::Chosen(_) => f.write_str("Chosen"),
        }
    }
}

/// The JSON shape of a source: `Chosen` is not in it.
#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
enum InlineSource {
    Inline(Vec<u8>),
}

impl<'de> Deserialize<'de> for ImportSource {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> std::result::Result<Self, D::Error> {
        match InlineSource::deserialize(deserializer)? {
            InlineSource::Inline(bytes) => Ok(Self::Inline(bytes)),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ImportRequest {
    pub scenario: ImportScenario,
    pub format: TabularFormat,
    pub source: ImportSource,
    /// The sheet of an XLSX file; the first one when absent.
    #[serde(default)]
    pub sheet: Option<String>,
    pub mapping: Vec<FieldMapping>,
    pub numbers: NumberLocale,
    pub dates: DateOrder,
    /// Required to run; a dry run ignores it.
    #[serde(default)]
    pub idempotency_key: Option<IdempotencyKey>,
}

impl ImportRequest {
    /// The checks that need no file: size, mapping shape and separators.
    /// Whether a column or a target exists is known only against the file.
    pub fn validate(&self) -> Result<()> {
        if let ImportSource::Inline(bytes) = &self.source
            && bytes.len() > MAX_IMPORT_BYTES
        {
            return Err(BackendError::ImportTooLarge);
        }
        self.validate_mapping()?;
        self.numbers.validate()
    }

    /// [Self::validate], and a well-formed key: a run is retried by its key.
    pub fn validate_run(&self) -> Result<()> {
        self.validate()?;
        match &self.idempotency_key {
            Some(key) => key.validate(),
            None => Err(BackendError::InvalidRequest(RequestProblem::IdempotencyKey)),
        }
    }

    fn validate_mapping(&self) -> Result<()> {
        let refused = |reason| {
            Err(BackendError::Validation(FieldError {
                field: FieldId::ImportMapping,
                reason,
            }))
        };
        if self.mapping.is_empty() {
            return refused(FieldReason::Required);
        }
        if self.mapping.len() > MAX_IMPORT_MAPPINGS {
            return refused(FieldReason::TooLong);
        }
        if self
            .mapping
            .iter()
            .any(|mapping| mapping.column.is_empty() || mapping.target.is_empty())
        {
            return refused(FieldReason::Required);
        }
        let mut targets: Vec<&str> = self.mapping.iter().map(|m| m.target.as_str()).collect();
        targets.sort_unstable();
        if targets.windows(2).any(|pair| pair[0] == pair[1]) {
            return Err(BackendError::ImportMappingInvalid(
                MappingProblem::DuplicateTarget,
            ));
        }
        Ok(())
    }
}

impl Fields for ImportRequest {
    fn fields(&self) -> Vec<FieldId> {
        vec![
            FieldId::ImportScenario,
            FieldId::ImportMapping,
            FieldId::ImportLocale,
        ]
    }
}

/// One rejected row. It holds no cell value.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct RowProblem {
    /// 1-based, header excluded.
    pub row: u64,
    /// The header of the column, as the file spells it.
    pub column: String,
    pub code: ErrorCode,
}

/// What a dry run found, or what a run did.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ImportRunReport {
    /// `None` for a dry run, which writes nothing.
    pub run: Option<ImportRunId>,
    pub rows: u64,
    pub valid: u64,
    pub rejected: Vec<RowProblem>,
    pub created: u64,
    /// Rows a retry found already done.
    pub skipped_done: u64,
}

/// The records an export lists, by the module that shows them. The set is
/// closed: no module can be named that the list operations do not offer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "module", rename_all = "snake_case")]
pub enum ExportQuery {
    Clients(ClientQuery),
    Projects(ProjectQuery),
    Jobs(JobQuery),
    Quotes(QuoteQuery),
    Invoices(InvoiceQuery),
    CreditNotes(CreditNoteQuery),
}

impl ExportQuery {
    /// The code of the module, as the catalogue of columns names it.
    pub fn module_code(&self) -> &'static str {
        match self {
            Self::Clients(_) => "clients",
            Self::Projects(_) => "projects",
            Self::Jobs(_) => "jobs",
            Self::Quotes(_) => "quotes",
            Self::Invoices(_) => "invoices",
            Self::CreditNotes(_) => "credit_notes",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ExportRecords {
    pub format: TabularFormat,
    pub query: ExportQuery,
    /// In this order; empty means the module's default columns.
    #[serde(default)]
    pub columns: Vec<ColumnId>,
}

impl ExportRecords {
    pub fn validate(&self) -> Result<()> {
        let mut seen: Vec<&ColumnId> = self.columns.iter().collect();
        seen.sort_unstable();
        let repeated = seen.windows(2).any(|pair| pair[0] == pair[1]);
        if repeated || self.columns.len() > MAX_EXPORT_COLUMNS {
            return Err(BackendError::InvalidValue);
        }
        Ok(())
    }
}

/// `OperationId::ExportRecords`, `ImportDryRun`, `ImportRun` and `ImportGet`.
pub trait TransferBackend {
    /// A module or column the caller may not list is refused, as in its list.
    fn export_records(&self, req: &ExportRecords, cancel: &CancelToken) -> Result<ExportedFile>;
    /// Writes nothing.
    fn import_dry_run(&self, req: &ImportRequest, cancel: &CancelToken) -> Result<ImportRunReport>;
    /// Needs the request's key; a retry creates no record twice.
    fn import_run(
        &self,
        req: &ImportRequest,
        cancel: &CancelToken,
        progress: &dyn ProgressSink,
    ) -> Result<ImportRunReport>;
    fn import_get(&self, id: ImportRunId) -> Result<ImportRunReport>;
}
