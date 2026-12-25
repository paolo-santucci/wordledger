//! The TO3000 migration contract (FR-90..FR-96).
//!
//! A source is bytes, never a path: the command line reads the files the user
//! named and sends their content, and the graphical interface may pass paths
//! the owner chose, which no JSON reader can produce. Every report holds table
//! names, codes and counts, never a cell value. Signoff and activation belong to
//! [MigrationAdmin], which only the graphical interface implements.

use std::collections::BTreeSet;
use std::fmt;

use serde::{Deserialize, Deserializer, Serialize};
use wl_domain::RecordId;

use crate::plan::Execution;
use crate::{
    ActivationReport, BackendError, CancelToken, IdempotencyKey, ProgressSink, Result, RowProblem,
    UserChosenPath, UserConfirmed,
};

/// Largest source set, in bytes: 256 MiB in total.
pub const MAX_MIGRATION_BYTES: usize = 256 << 20;
/// Longest source file name, in bytes.
pub const MAX_SOURCE_NAME_BYTES: usize = 128;
/// Most files one source set holds.
pub const MAX_MIGRATION_FILES: usize = 256;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct MigrationRunId(pub RecordId);

/// One source file sent by value. It does not show in debug output.
#[derive(Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SourceFile {
    /// ASCII letters, digits, `.`, `_` and `-`; at most
    /// [MAX_SOURCE_NAME_BYTES]; not starting with a dot.
    pub name: String,
    pub bytes: Vec<u8>,
}

impl SourceFile {
    fn has_safe_name(&self) -> bool {
        let name = self.name.as_bytes();
        !name.is_empty()
            && name.len() <= MAX_SOURCE_NAME_BYTES
            && name[0] != b'.'
            && name
                .iter()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'))
    }
}

/// A debug print shows the name and the size, never the content.
impl fmt::Debug for SourceFile {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "SourceFile({}, {} bytes)", self.name, self.bytes.len())
    }
}

/// Where the files of a migration come from.
#[derive(Clone, PartialEq, Eq)]
pub enum MigrationSource {
    /// The files themselves, at most [MAX_MIGRATION_BYTES] in total.
    Inline(Vec<SourceFile>),
    /// Files the owner chose in the graphical interface; opened read-only.
    Chosen(Vec<UserChosenPath>),
}

/// A debug print shows counts, never a name, a path or a content.
impl fmt::Debug for MigrationSource {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Inline(files) => write!(f, "Inline({} files)", files.len()),
            Self::Chosen(paths) => write!(f, "Chosen({} files)", paths.len()),
        }
    }
}

/// The JSON shape of a source: `Chosen` is not in it.
#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
enum InlineSource {
    Inline(Vec<SourceFile>),
}

impl<'de> Deserialize<'de> for MigrationSource {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> std::result::Result<Self, D::Error> {
        match InlineSource::deserialize(deserializer)? {
            InlineSource::Inline(files) => Ok(Self::Inline(files)),
        }
    }
}

impl MigrationSource {
    /// The checks that need no file content: how many files, their names and the
    /// total size. What the files hold is known only to the engine.
    pub fn validate(&self) -> Result<()> {
        match self {
            Self::Inline(files) => validate_inline(files),
            Self::Chosen(paths) => within_file_limit(paths.len()),
        }
    }
}

fn within_file_limit(count: usize) -> Result<()> {
    if count == 0 || count > MAX_MIGRATION_FILES {
        return Err(BackendError::InvalidValue);
    }
    Ok(())
}

fn validate_inline(files: &[SourceFile]) -> Result<()> {
    within_file_limit(files.len())?;
    if !files.iter().all(SourceFile::has_safe_name) {
        return Err(BackendError::InvalidValue);
    }
    // A case-insensitive file system holds one file per folded name.
    let folded: BTreeSet<String> = files.iter().map(|f| f.name.to_ascii_lowercase()).collect();
    if folded.len() != files.len() {
        return Err(BackendError::InvalidValue);
    }
    let total = files
        .iter()
        .fold(0_usize, |sum, file| sum.saturating_add(file.bytes.len()));
    if total > MAX_MIGRATION_BYTES {
        return Err(BackendError::ImportTooLarge);
    }
    Ok(())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SourceEncoding {
    Cp1252,
    /// Spelled `utf16le`, as the staged table stores it.
    #[serde(rename = "utf16le")]
    Utf16Le,
    Utf8,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SourceFileInfo {
    pub name: String,
    pub sha256: String,
    pub len: u64,
    pub encoding: SourceEncoding,
    pub rows: u64,
}

/// What the source set holds. Names only.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Inventory {
    pub files: Vec<SourceFileInfo>,
    /// Files the mapping sheet does not know.
    pub unknown_files: Vec<String>,
}

/// Why a table is left out of the migrated dataset and reported by name.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum MigrationSkipReason {
    MailCredential,
    FtpCredential,
    AccessPolicy,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum TableDisposition {
    Mapped,
    /// Kept byte-exact as an opaque payload, not interpreted.
    PreservedOpaque,
    Excluded(MigrationSkipReason),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct TableMapping {
    pub source: String,
    pub disposition: TableDisposition,
    pub rows: u64,
}

/// What a dry run found. It writes nothing.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct MappingReport {
    pub tables: Vec<TableMapping>,
    pub problems: Vec<RowProblem>,
    /// Cells holding a code the mapping does not know, kept verbatim.
    pub needs_review: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct CountLine {
    pub table: String,
    pub source: u64,
    pub staged: u64,
}

/// Posted totals of one currency, in minor units.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct TotalLine {
    pub currency: String,
    pub source_minor: i64,
    pub staged_minor: i64,
}

/// A difference between the source and the staged dataset. Accept is blocked
/// while one exists.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Discrepancy {
    Count {
        table: String,
        source: u64,
        staged: u64,
    },
    Total {
        currency: String,
        source_minor: i64,
        staged_minor: i64,
    },
}

/// A table skipped by reason code and count; never a row or a value.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SkipLine {
    pub table: String,
    pub reason: MigrationSkipReason,
    pub count: u64,
}

/// Why a source row, although read, needs the owner's eye after the import.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ReviewReason {
    /// The row lacks something its record cannot be without. A row that could
    /// not be loaded at all is also a count discrepancy.
    Incomplete,
    /// It names a record that is not in the source, or is not loaded.
    MissingReference,
    /// A code is not one the application knows; it is kept as it was.
    UnknownCode,
    /// A date or a number could not be read; its text is kept.
    UnreadableValue,
    /// A mapped column has no place in the record; its value is kept.
    UnplacedColumn,
    /// A job, quote or price has no amount in the source.
    UnknownAmount,
    /// A foreign amount has neither a rate nor a base value.
    MissingRate,
    /// The rate and the posted base value disagree; the posted value stands.
    ConflictingRate,
    /// The jobs of an invoice do not add up to its posted total; the
    /// difference is an adjustment on the invoice.
    TotalAdjusted,
    /// An invoice without a due date is due on its issue date.
    MissingDueDate,
    /// The source does not say when an invoice was voided.
    UnknownVoidDate,
    /// A job or a payment could not be tied to the invoice it names.
    LinkNotLoaded,
    /// An invoice is marked paid and no payment covers it.
    PaidWithoutPayment,
    /// A newer price for the same thing exists; this one is archived.
    SupersededPrice,
    /// Credit notes reduce the invoice in the source, and they are not loaded.
    CreditNotLoaded,
}

/// How many rows of a table need review for one reason; never a row or a value.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ReviewLine {
    pub table: String,
    pub reason: ReviewReason,
    pub count: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ReconciliationReport {
    pub run: MigrationRunId,
    /// Digest of the report's lines: a signoff is bound to it.
    pub report_sha256: String,
    pub counts: Vec<CountLine>,
    pub totals: Vec<TotalLine>,
    pub discrepancies: Vec<Discrepancy>,
    pub skipped: Vec<SkipLine>,
    /// What was loaded with a doubt, or not at all. It never blocks Accept by
    /// itself.
    pub review: Vec<ReviewLine>,
}

impl ReconciliationReport {
    pub fn has_discrepancies(&self) -> bool {
        !self.discrepancies.is_empty()
    }
}

/// The owner's decision on a reconciliation report.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Signoff {
    Accept,
    Reject,
}

/// `OperationId::MigrationInventory`, `MigrationDryRun`, `MigrationStage` and
/// `MigrationReport`. Offered to the command line, never to MCP.
pub trait MigrationBackend {
    /// Reads and hashes the files; writes nothing and leaves them unchanged.
    fn migration_inventory(&self, src: &MigrationSource) -> Result<Inventory>;
    /// Writes nothing to the dataset.
    fn migration_dry_run(
        &self,
        src: &MigrationSource,
        cancel: &CancelToken,
    ) -> Result<MappingReport>;
    /// Stages a separate dataset. A file that changed since the inventory is
    /// `MIGRATION_SOURCE_CHANGED`; a retry under the same key stages nothing
    /// twice.
    fn migration_stage(
        &self,
        src: &MigrationSource,
        key: IdempotencyKey,
        execution: Execution,
        cancel: &CancelToken,
        progress: &dyn ProgressSink,
    ) -> Result<ReconciliationReport>;
    fn migration_report(&self, run: MigrationRunId) -> Result<ReconciliationReport>;
}

/// Signoff and activation: only the graphical interface implements it.
pub trait MigrationAdmin {
    /// A report hash that is not the latest reconciliation is
    /// `MIGRATION_REPORT_STALE`; Accept is blocked while a discrepancy exists.
    fn migration_signoff(
        &self,
        run: MigrationRunId,
        report_sha256: String,
        decision: Signoff,
        confirmed: UserConfirmed,
        cancel: &CancelToken,
        progress: &dyn ProgressSink,
    ) -> Result<ActivationReport>;
    fn migration_abandon(&self, run: MigrationRunId) -> Result<()>;
}
