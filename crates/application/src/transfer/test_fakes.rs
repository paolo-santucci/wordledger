//! Fakes of the transfer ports, shared by the service tests.

use std::collections::HashMap;
use std::sync::Mutex;

use wl_backend_api::{
    BackendError, CancelToken, ColumnId, DateOrder, ErrorCode, ExportQuery, FieldMapping,
    IdempotencyKey, ImportRequest, ImportRunId, ImportScenario, ImportSource, NewClient,
    NumberLocale, OperationId, Result, RowProblem, TabularFormat, UserChosenPath,
};
use wl_domain::{RecordId, UtcTimestamp};

use super::{
    ContactDraft, ContentHasher, ExportSource, ExportTable, ImportRunStore, ImportSink, JobDraft,
    RowOutcome, RowResult, RunKey, RunState, Sheet, SourceFiles, StoredRun, TabularCodec,
    TransferEvent, TransferGate, TransferLog,
};

pub fn text(value: &str) -> String {
    value.to_owned()
}

pub fn at() -> UtcTimestamp {
    UtcTimestamp::from_unix_millis(1_700_000_000_000).expect("in range")
}

pub fn run_id(n: u8) -> ImportRunId {
    ImportRunId(RecordId::from_bytes([n; 16]))
}

/// Refuses the operations it is told to.
#[derive(Default)]
pub struct FakeGate {
    pub denied: Vec<OperationId>,
}

impl TransferGate for FakeGate {
    fn allow(&self, op: OperationId) -> Result<()> {
        if self.denied.contains(&op) {
            Err(BackendError::AccessDenied)
        } else {
            Ok(())
        }
    }
}

/// Not SHA-256, but 64 hex digits that differ for different bytes.
pub struct FakeHasher;

impl ContentHasher for FakeHasher {
    fn sha256_hex(&self, bytes: &[u8]) -> String {
        (0..4u64)
            .map(|seed| {
                let hash = bytes.iter().fold(0xcbf2_9ce4_8422_2325 ^ seed, |h, b| {
                    (h ^ u64::from(*b)).wrapping_mul(0x0100_0000_01b3)
                });
                format!("{hash:016x}")
            })
            .collect()
    }
}

/// Reads whatever sheet it holds, whatever the bytes; writes what the
/// export gave it, remembered for the test to read.
#[derive(Default)]
pub struct FakeCodec {
    pub sheet: Mutex<Option<Sheet>>,
    pub written: Mutex<Vec<ExportTable>>,
}

impl TabularCodec for FakeCodec {
    fn read(&self, _format: TabularFormat, _bytes: &[u8], _sheet: Option<&str>) -> Result<Sheet> {
        self.sheet
            .lock()
            .expect("sheet lock")
            .clone()
            .ok_or(BackendError::InvalidValue)
    }

    fn write(&self, _format: TabularFormat, table: &ExportTable) -> Result<Vec<u8>> {
        self.written
            .lock()
            .expect("written lock")
            .push(table.clone());
        Ok(b"exported".to_vec())
    }
}

pub struct FakeSource(pub ExportTable);

impl ExportSource for FakeSource {
    fn table(&self, _q: &ExportQuery, _c: &[ColumnId], _x: &CancelToken) -> Result<ExportTable> {
        Ok(self.0.clone())
    }
}

pub struct NoFiles;

impl SourceFiles for NoFiles {
    fn read(&self, _path: &UserChosenPath, _max: usize) -> Result<Vec<u8>> {
        Err(BackendError::Unsupported)
    }
}

#[derive(Default)]
pub struct StoreCounters {
    pub begin: u32,
    pub record: u32,
    pub finish: u32,
}

struct Run {
    stored: StoredRun,
    outcomes: Vec<RowOutcome>,
}

/// An in-memory run store that counts every call it gets.
#[derive(Default)]
pub struct FakeStore {
    runs: Mutex<Vec<Run>>,
    pub counters: Mutex<StoreCounters>,
}

impl FakeStore {
    pub fn calls(&self) -> (u32, u32, u32) {
        let counters = self.counters.lock().expect("counters lock");
        (counters.begin, counters.record, counters.finish)
    }
}

impl ImportRunStore for FakeStore {
    fn begin(
        &self,
        key: &RunKey,
        scenario: ImportScenario,
        rows: u64,
        _at: UtcTimestamp,
    ) -> Result<StoredRun> {
        self.counters.lock().expect("counters lock").begin += 1;
        let mut runs = self.runs.lock().expect("runs lock");
        if let Some(run) = runs.iter().find(|run| run.stored.key == *key) {
            return Ok(run.stored.clone());
        }
        let stored = StoredRun {
            id: run_id(u8::try_from(runs.len() + 1).expect("few runs")),
            key: key.clone(),
            scenario,
            state: RunState::Running,
            rows,
            created: 0,
        };
        runs.push(Run {
            stored: stored.clone(),
            outcomes: Vec::new(),
        });
        Ok(stored)
    }

    fn get(&self, id: ImportRunId) -> Result<StoredRun> {
        let runs = self.runs.lock().expect("runs lock");
        runs.iter()
            .find(|run| run.stored.id == id)
            .map(|run| run.stored.clone())
            .ok_or(BackendError::NotFound)
    }

    fn done_rows(&self, id: ImportRunId, first: u64, last: u64) -> Result<Vec<u64>> {
        let runs = self.runs.lock().expect("runs lock");
        let run = runs
            .iter()
            .find(|run| run.stored.id == id)
            .ok_or(BackendError::NotFound)?;
        Ok(run
            .outcomes
            .iter()
            .map(|outcome| outcome.row)
            .filter(|row| (first..=last).contains(row))
            .collect())
    }

    fn record(&self, id: ImportRunId, outcomes: &[RowOutcome]) -> Result<()> {
        self.counters.lock().expect("counters lock").record += 1;
        let mut runs = self.runs.lock().expect("runs lock");
        let run = runs
            .iter_mut()
            .find(|run| run.stored.id == id)
            .ok_or(BackendError::NotFound)?;
        for outcome in outcomes {
            if matches!(outcome.result, RowResult::Created) {
                run.stored.created += 1;
            }
            run.outcomes.push(outcome.clone());
        }
        Ok(())
    }

    fn finish(&self, id: ImportRunId, state: RunState) -> Result<StoredRun> {
        self.counters.lock().expect("counters lock").finish += 1;
        let mut runs = self.runs.lock().expect("runs lock");
        let run = runs
            .iter_mut()
            .find(|run| run.stored.id == id)
            .ok_or(BackendError::NotFound)?;
        run.stored.state = state;
        Ok(run.stored.clone())
    }

    fn rejected(&self, id: ImportRunId) -> Result<Vec<RowProblem>> {
        let runs = self.runs.lock().expect("runs lock");
        let run = runs
            .iter()
            .find(|run| run.stored.id == id)
            .ok_or(BackendError::NotFound)?;
        let mut problems: Vec<RowProblem> = run
            .outcomes
            .iter()
            .filter_map(|outcome| match &outcome.result {
                RowResult::Rejected { column, code } => Some(RowProblem {
                    row: outcome.row,
                    column: column.clone(),
                    code: code.clone(),
                }),
                RowResult::Created => None,
            })
            .collect();
        problems.sort_by_key(|problem| problem.row);
        Ok(problems)
    }
}

/// Creates records by key, so a repeated key is a no-op as in the use cases.
#[derive(Default)]
pub struct FakeSink {
    /// Names created, by key.
    pub created: Mutex<HashMap<String, String>>,
    /// Calls that created something new, in order.
    pub fresh_calls: Mutex<u64>,
    /// A storage failure at this many fresh creations, once.
    pub fail_after: Mutex<Option<u64>>,
    /// Refuses a name with a row-level error.
    pub refuse_name: Option<String>,
}

impl FakeSink {
    fn create(&self, name: &str, key: &IdempotencyKey) -> Result<()> {
        if self.refuse_name.as_deref() == Some(name) {
            return Err(BackendError::InvalidValue);
        }
        let mut created = self.created.lock().expect("created lock");
        if created.contains_key(&key.0) {
            return Ok(());
        }
        let mut fresh = self.fresh_calls.lock().expect("fresh lock");
        let mut fail_after = self.fail_after.lock().expect("fail lock");
        if *fail_after == Some(*fresh) {
            *fail_after = None;
            return Err(BackendError::Storage);
        }
        *fresh += 1;
        created.insert(key.0.clone(), name.to_owned());
        Ok(())
    }

    pub fn names(&self) -> Vec<String> {
        let mut names: Vec<String> = self
            .created
            .lock()
            .expect("created lock")
            .values()
            .cloned()
            .collect();
        names.sort();
        names
    }
}

impl ImportSink for FakeSink {
    fn create_client(&self, new: &NewClient, key: &IdempotencyKey) -> Result<()> {
        self.create(&new.name, key)
    }

    fn create_contact(&self, draft: &ContactDraft, key: &IdempotencyKey) -> Result<()> {
        self.create(&draft.name, key)
    }

    fn create_job(&self, draft: &JobDraft, key: &IdempotencyKey) -> Result<()> {
        self.create(&draft.name, key)
    }
}

/// Keeps every event so a test can search what was logged.
#[derive(Default)]
pub struct CapturingLog(pub Mutex<Vec<TransferEvent>>);

impl TransferLog for CapturingLog {
    fn event(&self, event: &TransferEvent) {
        self.0.lock().expect("log lock").push(event.clone());
    }
}

impl CapturingLog {
    /// Everything logged, as one text.
    pub fn dump(&self) -> String {
        format!("{:?}", self.0.lock().expect("log lock"))
    }
}

pub fn sheet(headers: &[&str], rows: Vec<Vec<String>>) -> Sheet {
    Sheet {
        headers: headers.iter().map(|header| (*header).to_owned()).collect(),
        rows,
    }
}

pub fn map(column: &str, target: &str) -> FieldMapping {
    FieldMapping {
        column: column.to_owned(),
        target: target.to_owned(),
    }
}

pub fn request(scenario: ImportScenario, mapping: Vec<FieldMapping>) -> ImportRequest {
    ImportRequest {
        scenario,
        format: TabularFormat::Csv,
        source: ImportSource::Inline(b"file".to_vec()),
        sheet: None,
        mapping,
        numbers: NumberLocale {
            decimal: ',',
            group: Some('.'),
        },
        dates: DateOrder::Dmy,
        idempotency_key: Some(IdempotencyKey("import-1".to_owned())),
    }
}

pub fn ambiguous() -> ErrorCode {
    ErrorCode::import_ambiguous_value()
}
