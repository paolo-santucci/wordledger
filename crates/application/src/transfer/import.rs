//! The structured-import service.
//!
//! A dry run types every row and writes nothing. A run is keyed by the SHA-256
//! of the file bytes and the mapping, commits in chunks of [CHUNK_ROWS] rows
//! and records each row, so a retry skips what is done. A record is created by
//! the existing use case behind [ImportSink], under a key made of the run key
//! and the row number, so a crash between a creation and its record cannot
//! create it twice. Nothing here keeps or logs a cell value past the call that
//! types it.

use std::borrow::Cow;
use std::collections::HashSet;

use wl_backend_api::{
    BackendError, CancelToken, ErrorCode, IdempotencyKey, ImportRequest, ImportRunId,
    ImportRunReport, ImportSource, MAX_IMPORT_BYTES, MAX_IMPORT_ROWS, OperationId, Result,
    RowProblem,
};
use wl_domain::UtcTimestamp;

use super::import_rows::{Draft, RowParser};
use super::{
    ContentHasher, ImportRunStore, ImportSink, RowOutcome, RowResult, RunKey, RunState, Sheet,
    SourceFiles, StoredRun, TabularCodec, TransferEvent, TransferGate, TransferLog,
};

/// Rows committed together.
const CHUNK_ROWS: u64 = 500;
/// Characters of the run key kept in a creation key: with the row number it
/// fits the 64 characters a key may have.
const KEY_PREFIX_CHARS: usize = 40;

pub struct ImportService<'a> {
    pub gate: &'a dyn TransferGate,
    pub files: &'a dyn SourceFiles,
    pub codec: &'a dyn TabularCodec,
    pub hasher: &'a dyn ContentHasher,
    pub runs: &'a dyn ImportRunStore,
    pub sink: &'a dyn ImportSink,
    pub log: &'a dyn TransferLog,
}

/// The file, read and matched to the mapping.
struct Prepared {
    sheet: Sheet,
    parser: RowParser,
    key: RunKey,
}

/// A failure of one record's creation that leaves the rest of the file fine.
fn is_row_level(error: BackendError) -> bool {
    matches!(
        error,
        BackendError::Validation(_)
            | BackendError::Rule(_)
            | BackendError::NotFound
            | BackendError::InvalidValue
            | BackendError::InvalidRequest(_)
            | BackendError::UnknownCurrency
            | BackendError::CurrencyMismatch
            | BackendError::ArithmeticOverflow
    )
}

fn row_count(sheet: &Sheet) -> u64 {
    sheet.rows.len() as u64
}

impl ImportService<'_> {
    /// Types every row and reports; writes nothing.
    pub fn dry_run(&self, req: &ImportRequest, cancel: &CancelToken) -> Result<ImportRunReport> {
        self.gate.allow(OperationId::ImportDryRun)?;
        req.validate()?;
        let prepared = self.prepare(req, cancel)?;
        let mut rejected = Vec::new();
        for (index, cells) in prepared.sheet.rows.iter().enumerate() {
            if let Err(problem) = prepared.parser.row(index as u64 + 1, cells) {
                rejected.push(problem);
            }
        }
        let rows = row_count(&prepared.sheet);
        let valid = rows - rejected.len() as u64;
        self.log.event(&TransferEvent::DryRun {
            rows,
            valid,
            rejected: rejected.len() as u64,
        });
        Ok(ImportRunReport {
            run: None,
            rows,
            valid,
            rejected,
            created: 0,
            skipped_done: 0,
        })
    }

    /// Creates the valid rows, once each. `at` is the time the run is begun.
    pub fn run(
        &self,
        req: &ImportRequest,
        cancel: &CancelToken,
        at: UtcTimestamp,
    ) -> Result<ImportRunReport> {
        self.gate.allow(OperationId::ImportRun)?;
        req.validate_run()?;
        let prepared = self.prepare(req, cancel)?;
        let rows = row_count(&prepared.sheet);
        let run = self.runs.begin(&prepared.key, req.scenario, rows, at)?;
        if run.state == RunState::Done {
            return self.report(&run, rows);
        }
        let outcome = self.commit_chunks(&prepared, &run, cancel);
        let state = match outcome {
            Ok(_) => RunState::Done,
            Err(BackendError::Cancelled) => RunState::Cancelled,
            Err(_) => RunState::Failed,
        };
        // The first error is the one to report; a failure to record the state
        // would hide it.
        let finished = self.runs.finish(run.id, state);
        self.log
            .event(&TransferEvent::RunFinished { run: run.id, state });
        let skipped = outcome?;
        self.report(&finished?, skipped)
    }

    /// The report of a stored run. Its rows carry codes, never values.
    pub fn get(&self, id: ImportRunId) -> Result<ImportRunReport> {
        self.gate.allow(OperationId::ImportGet)?;
        let run = self.runs.get(id)?;
        self.report(&run, 0)
    }

    fn report(&self, run: &StoredRun, skipped_done: u64) -> Result<ImportRunReport> {
        let rejected = self.runs.rejected(run.id)?;
        Ok(ImportRunReport {
            run: Some(run.id),
            rows: run.rows,
            valid: run.rows.saturating_sub(rejected.len() as u64),
            rejected,
            created: run.created,
            skipped_done,
        })
    }

    fn prepare(&self, req: &ImportRequest, cancel: &CancelToken) -> Result<Prepared> {
        if cancel.is_cancelled() {
            return Err(BackendError::Cancelled);
        }
        let bytes: Cow<'_, [u8]> = match &req.source {
            ImportSource::Inline(bytes) => Cow::Borrowed(bytes),
            ImportSource::Chosen(path) => Cow::Owned(self.files.read(path, MAX_IMPORT_BYTES)?),
        };
        if bytes.len() > MAX_IMPORT_BYTES {
            return Err(BackendError::ImportTooLarge);
        }
        let sheet = self.codec.read(req.format, &bytes, req.sheet.as_deref())?;
        if row_count(&sheet) > MAX_IMPORT_ROWS {
            return Err(BackendError::ImportTooLarge);
        }
        let parser = RowParser::resolve(
            req.scenario,
            &req.mapping,
            &sheet.headers,
            req.numbers,
            req.dates,
        )?;
        let key = self.run_key(req, &bytes);
        Ok(Prepared { sheet, parser, key })
    }

    /// The hash of the bytes, then the hash of that and everything else that
    /// changes what the file means: scenario, sheet, formats and mapping.
    fn run_key(&self, req: &ImportRequest, bytes: &[u8]) -> RunKey {
        let mut mapping: Vec<String> = req
            .mapping
            .iter()
            .map(|field| format!("{}\u{1f}{}", field.column, field.target))
            .collect();
        mapping.sort();
        let meaning = format!(
            "{}\n{:?}\n{:?}\n{:?}\n{}{:?}\n{:?}\n{}",
            self.hasher.sha256_hex(bytes),
            req.scenario,
            req.format,
            req.sheet,
            req.numbers.decimal,
            req.numbers.group,
            req.dates,
            mapping.join("\n"),
        );
        RunKey(self.hasher.sha256_hex(meaning.as_bytes()))
    }

    /// Commits the file in chunks; returns the rows a retry found done.
    fn commit_chunks(
        &self,
        prepared: &Prepared,
        run: &StoredRun,
        cancel: &CancelToken,
    ) -> Result<u64> {
        let rows = row_count(&prepared.sheet);
        let mut skipped_done = 0;
        let mut first = 1;
        while first <= rows {
            if cancel.is_cancelled() {
                return Err(BackendError::Cancelled);
            }
            let last = rows.min(first + CHUNK_ROWS - 1);
            let done: HashSet<u64> = self
                .runs
                .done_rows(run.id, first, last)?
                .into_iter()
                .collect();
            skipped_done += done.len() as u64;
            let mut outcomes = Vec::new();
            let mut fatal = None;
            for row in (first..=last).filter(|row| !done.contains(row)) {
                match self.create_row(prepared, run, row) {
                    Ok(result) => outcomes.push(RowOutcome { row, result }),
                    Err(error) => {
                        fatal = Some(error);
                        break;
                    }
                }
            }
            self.record_chunk(run, first, last, skipped_done, &outcomes)?;
            if let Some(error) = fatal {
                return Err(error);
            }
            first = last + 1;
        }
        Ok(skipped_done)
    }

    fn record_chunk(
        &self,
        run: &StoredRun,
        first: u64,
        last: u64,
        skipped_done: u64,
        outcomes: &[RowOutcome],
    ) -> Result<()> {
        if !outcomes.is_empty() {
            self.runs.record(run.id, outcomes)?;
        }
        let created = outcomes
            .iter()
            .filter(|outcome| outcome.result == RowResult::Created)
            .count() as u64;
        self.log.event(&TransferEvent::ChunkDone {
            first,
            last,
            created,
            rejected: outcomes.len() as u64 - created,
            skipped_done,
        });
        Ok(())
    }

    /// One row: typed, then created. A refusal of the row is its result; a
    /// failure of the store ends the run.
    fn create_row(&self, prepared: &Prepared, run: &StoredRun, row: u64) -> Result<RowResult> {
        let cells = &prepared.sheet.rows[(row - 1) as usize];
        let draft = match prepared.parser.row(row, cells) {
            Ok(draft) => draft,
            Err(problem) => return Ok(self.rejected(problem)),
        };
        let key = IdempotencyKey(creation_key(&run.key, row));
        match self.create(&draft, &key) {
            Ok(()) => Ok(RowResult::Created),
            Err(error) if is_row_level(error) => Ok(self.rejected(RowProblem {
                row,
                column: String::new(),
                code: ErrorCode::of(error),
            })),
            Err(error) => Err(error),
        }
    }

    fn create(&self, draft: &Draft, key: &IdempotencyKey) -> Result<()> {
        match draft {
            Draft::Client(new) => self.sink.create_client(new, key),
            Draft::Contact(contact) => self.sink.create_contact(contact, key),
            Draft::Job(job) => self.sink.create_job(job, key),
        }
    }

    fn rejected(&self, problem: RowProblem) -> RowResult {
        self.log.event(&TransferEvent::RowRejected {
            row: problem.row,
            code: problem.code.clone(),
        });
        RowResult::Rejected {
            column: problem.column,
            code: problem.code,
        }
    }
}

/// Letters, digits and `-`, at most 64 characters.
fn creation_key(run: &RunKey, row: u64) -> String {
    let prefix: String = run.0.chars().take(KEY_PREFIX_CHARS).collect();
    format!("imp-{prefix}-{row}")
}
