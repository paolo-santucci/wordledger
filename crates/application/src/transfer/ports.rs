//! The ports of structured export and import. Neither port ever holds a cell
//! value beyond the call that reads it: a run records row numbers and codes.

use wl_backend_api::{
    CancelToken, ChannelInput, ColumnId, ErrorCode, ExportQuery, IdempotencyKey, ImportRunId,
    ImportScenario, NewClient, OperationId, Result, RowProblem, TabularFormat, UserChosenPath,
};
use wl_domain::{CivilDate, UtcTimestamp};

/// The SHA-256 of the source bytes and the mapping, lowercase hex: a retry of
/// the same import finds the same run.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct RunKey(pub String);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RunState {
    Running,
    Done,
    Failed,
    Cancelled,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredRun {
    pub id: ImportRunId,
    pub key: RunKey,
    pub scenario: ImportScenario,
    pub state: RunState,
    pub rows: u64,
    pub created: u64,
}

/// What became of one row. It holds no cell value.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RowResult {
    Created,
    Rejected { column: String, code: ErrorCode },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RowOutcome {
    /// 1-based, header excluded.
    pub row: u64,
    pub result: RowResult,
}

/// Import runs and the rows each has finished.
pub trait ImportRunStore: Send + Sync {
    /// Creates the run, or returns the one `key` already names.
    fn begin(
        &self,
        key: &RunKey,
        scenario: ImportScenario,
        rows: u64,
        at: UtcTimestamp,
    ) -> Result<StoredRun>;
    /// `NOT_FOUND` if there is no such run.
    fn get(&self, id: ImportRunId) -> Result<StoredRun>;
    /// The rows from `first` to `last`, both counted, a retry may skip.
    fn done_rows(&self, id: ImportRunId, first: u64, last: u64) -> Result<Vec<u64>>;
    /// Records the outcomes of one chunk in one transaction, or none of them.
    fn record(&self, id: ImportRunId, outcomes: &[RowOutcome]) -> Result<()>;
    fn finish(&self, id: ImportRunId, state: RunState) -> Result<StoredRun>;
    /// The rejected rows of a run, in row order.
    fn rejected(&self, id: ImportRunId) -> Result<Vec<RowProblem>>;
}

/// A file read into text cells; an empty cell is an empty string. Typing the
/// text is the service's, with the scenario's locale.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Sheet {
    pub headers: Vec<String>,
    pub rows: Vec<Vec<String>>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExportKind {
    Text,
    Decimal,
    Date,
    Money,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExportColumn {
    pub name: String,
    pub kind: ExportKind,
}

/// One value. Decimals are canonical text and dates are ISO: no floating point.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ExportCell {
    Empty,
    Text(String),
    Decimal(String),
    Date(String),
    Money { amount: String, currency: String },
}

/// Every row has one cell per column.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExportTable {
    pub columns: Vec<ExportColumn>,
    pub rows: Vec<Vec<ExportCell>>,
}

/// The tabular reader and writer, bounded and neutralising formulas.
pub trait TabularCodec: Send + Sync {
    /// `sheet` names the sheet of a spreadsheet; the first one when absent.
    fn read(&self, format: TabularFormat, bytes: &[u8], sheet: Option<&str>) -> Result<Sheet>;
    fn write(&self, format: TabularFormat, table: &ExportTable) -> Result<Vec<u8>>;
}

/// Authorization checkpoint of the transfer operations. The backend maps the
/// operation to its capability class: an export needs the Export capability.
pub trait TransferGate: Send + Sync {
    /// `ACCESS_DENIED` when the caller may not run `op`.
    fn allow(&self, op: OperationId) -> Result<()>;
}

/// SHA-256, so the application crate stays free of a hashing dependency.
pub trait ContentHasher: Send + Sync {
    /// 64 lowercase hex digits.
    fn sha256_hex(&self, bytes: &[u8]) -> String;
}

/// The rows of an export, from the same list use case the module shows. A
/// module or column the caller may not list is refused there.
pub trait ExportSource: Send + Sync {
    fn table(
        &self,
        query: &ExportQuery,
        columns: &[ColumnId],
        cancel: &CancelToken,
    ) -> Result<ExportTable>;
}

/// Reads a file the owner chose in the graphical interface.
pub trait SourceFiles: Send + Sync {
    /// `ImportTooLarge` when the file is longer than `max_bytes`.
    fn read(&self, path: &UserChosenPath, max_bytes: usize) -> Result<Vec<u8>>;
}

/// A contact to create. The client is named by its exact name; the sink
/// resolves it and refuses the row with `NOT_FOUND` when there is none.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContactDraft {
    pub client_name: String,
    pub salutation: Option<String>,
    pub name: String,
    pub role: Option<String>,
    pub notes: Option<String>,
    pub email: Option<ChannelInput>,
    pub phone: Option<ChannelInput>,
}

/// A job to create. It carries no price: pricing is never imported, and the
/// sink gives the job the pricing the use case defaults to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JobDraft {
    pub client_name: String,
    pub name: String,
    pub client_reference: Option<String>,
    pub po_number: Option<String>,
    pub currency: Option<String>,
    pub deadline: Option<CivilDate>,
    pub work_notes: Option<String>,
    pub instructions: Option<String>,
}

/// Creation of one record through the existing use case, in its own
/// transaction. `key` makes a repeated call return the first result, so a
/// row created before a crash is never created twice.
pub trait ImportSink: Send + Sync {
    fn create_client(&self, new: &NewClient, key: &IdempotencyKey) -> Result<()>;
    fn create_contact(&self, draft: &ContactDraft, key: &IdempotencyKey) -> Result<()>;
    fn create_job(&self, draft: &JobDraft, key: &IdempotencyKey) -> Result<()>;
}

/// What the services log: codes, row numbers and counts, never a cell value.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TransferEvent {
    Exported {
        module: &'static str,
        rows: u64,
    },
    DryRun {
        rows: u64,
        valid: u64,
        rejected: u64,
    },
    RowRejected {
        row: u64,
        code: ErrorCode,
    },
    ChunkDone {
        first: u64,
        last: u64,
        created: u64,
        rejected: u64,
        skipped_done: u64,
    },
    RunFinished {
        run: ImportRunId,
        state: RunState,
    },
}

pub trait TransferLog: Send + Sync {
    fn event(&self, event: &TransferEvent);
}

/// Silent log, for a caller with nothing to record.
pub struct NoTransferLog;

impl TransferLog for NoTransferLog {
    fn event(&self, _event: &TransferEvent) {}
}
