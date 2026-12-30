//! The composition of the TO3000 migration reads and staging (FR-90, FR-91,
//! FR-93, FR-95, FR-96; NFR-M6-12).
//!
//! Inventory, dry run, stage and report run the engine of [wl_migration] over
//! the bytes of the source files and the persistence load of
//! [wl_persistence::import_load]. Nothing here writes to the live dataset: a
//! staged run lives in a dataset directory of its own, `<profile>/imports/<run>/`,
//! which no registry names and which the owner's signoff reads through
//! `SqliteBusinessStore::staged` and moves among the datasets. It holds
//!
//! - the staged dataset (`business.sqlite`) with its content store (`files/`),
//!   which carries every opaque payload byte-exact;
//! - `staged_rows.jsonl`: the typed rows the engine staged, in which a NULL, an
//!   empty and an unknown source value stay three distinct states. The business
//!   records made of them ([wl_migration::records]) are in the dataset itself;
//! - `report.json`: the reconciliation lines, which `migration.report` reads
//!   back and checks against the digest the run recorded.
//!
//! The run id is derived from the source set and the mapping sheet, so a retry,
//! after a kill or a completed run alike, finds the same directory and the load
//! finishes what is missing: the result equals that of one clean run. The
//! directory is built under a `.partial` name and renamed once registered, so
//! a directory with the run's name is always a complete dataset. The idempotency
//! key is validated but not stored, because the live dataset is never written;
//! the run itself is idempotent on the source set.
//!
//! Sources are read through read-only handles and, for files the owner chose,
//! read again before anything is written: a file that changed in between is
//! `MIGRATION_SOURCE_CHANGED`. Confirmation of a stage is the digest of the
//! report a dry run showed ([Execution::Confirm]) or the owner's own
//! confirmation in the graphical interface; an unconfirmed call reads nothing.
//!
//! No error, log line or progress notice carries a cell value.

use std::fs::{self, DirBuilder, File, OpenOptions};
use std::io::{BufWriter, ErrorKind, Read, Write};
use std::path::{Path, PathBuf};

use serde_json::{Value, json};
use wl_application::documents::BlobStore;
use wl_application::{
    AccessGate, AuditActor, BusinessStore, DatasetFiles, DatasetLocation, MigrationRunState,
    MigrationSkipLog, MigrationStaging, NewDatasetInfo, NewMigrationRun, StoredMigrationRun,
};
use wl_backend_api::{
    BackendError, CancelToken, Execution, IdempotencyKey, Inventory, MAX_MIGRATION_BYTES,
    MappingReport, MigrationRunId, MigrationSource, OperationId, OperationStage, ProgressSink,
    ReconciliationReport, Result, ReviewLine, SourceEncoding, SourceFile, SourceFileInfo,
};
use wl_domain::finance::codes::DocumentKind;
use wl_domain::locale_parse::NumberLocale;
use wl_domain::{ImportedRecords, RecordId, UtcTimestamp};
use wl_migration::decode::{DecodeOptions, SourceValue, decode_table};
use wl_migration::dry_run::dry_run as engine_dry_run;
use wl_migration::inventory::{detect_encoding, inventory as engine_inventory, verify_unchanged};
use wl_migration::lookup::resolve_lookups;
use wl_migration::mapping::{ColumnMapping, DecimalSeparator, Disposition, Mapping};
use wl_migration::reconcile::{Summary, reconcile, summarize_source};
use wl_migration::records::{convert, parse_review_code, review_code};
use wl_migration::stage::{
    StageInput, StagedDataset, StagedPayload, StagedRow, StagedValue, UnknownKind,
    stage as engine_stage,
};
use wl_persistence::import_load::{
    ContentSink, ImportBatch, ImportPayload, LegacyNumber, import_load,
};
use wl_persistence::{SqliteBusinessStore, SqliteDatasetFiles, sha256_hex};
use wl_tabular::{Encoding, TabularError, encoding};

use crate::blobs::DatasetBlobs;
use crate::{Caller, LocalBackend};

const IMPORTS: &str = "imports";
const PARTIAL_SUFFIX: &str = ".partial";
const SHEET_DIRECTORY: &str = "migration";
const SHEET_FILE: &str = "to3000.v1.json";
const ROWS_FILE: &str = "staged_rows.jsonl";
const REPORT_FILE: &str = "report.json";
const TEMPORARY_SUFFIX: &str = ".tmp";
/// The mapping sheet's own limit; one byte more is read so that it refuses.
const MAX_SHEET_BYTES: u64 = 1 << 20;
/// Bytes of a file searched for the end of its header line.
const HEADER_SEARCH_BYTES: usize = 64 * 1024;
const CSV_EXTENSION: &str = ".csv";
/// `v2` runs hold business records; a run staged before them is another run.
const RUN_DOMAIN: &str = "wordledger.migration.run.v2";
const LINEAGE_DOMAIN: &str = "wordledger.migration.lineage.v1";
const ID_BYTES: usize = 16;

pub(crate) fn inventory(backend: &LocalBackend, src: &MigrationSource) -> Result<Inventory> {
    admit(backend, OperationId::MigrationInventory)?;
    let sheet = Sheet::load(backend)?;
    let files = read_source(src)?;
    engine_inventory(&files, &sheet.mapping)
}

pub(crate) fn dry_run(
    backend: &LocalBackend,
    src: &MigrationSource,
    cancel: &CancelToken,
) -> Result<MappingReport> {
    admit(backend, OperationId::MigrationDryRun)?;
    let sheet = Sheet::load(backend)?;
    let files = read_source(src)?;
    let run = engine_dry_run(&files, &sheet.mapping, None, cancel)?;
    // The hashes are taken before and again after: a file that moved under the
    // run is not one the report describes.
    unchanged(src, &run.inventory)?;
    Ok(run.report)
}

pub(crate) fn stage(
    backend: &LocalBackend,
    src: &MigrationSource,
    key: IdempotencyKey,
    execution: Execution,
    cancel: &CancelToken,
    progress: &dyn ProgressSink,
) -> Result<ReconciliationReport> {
    admit(backend, OperationId::MigrationStage)?;
    key.validate()?;
    require_confirmation(backend, &execution)?;
    let sheet = Sheet::load(backend)?;
    let files = read_source(src)?;
    let inventory = engine_inventory(&files, &sheet.mapping)?;
    let at = backend.clock.now();
    let prepared = prepare(&sheet, &files, &inventory, cancel, at)?;
    match &execution {
        Execution::DryRun => return Ok(prepared.report),
        Execution::Confirm(token) if token.0 != prepared.report.report_sha256 => {
            return Err(BackendError::PlanStale);
        }
        _ => {}
    }
    progress.stage(OperationStage::Migrating);
    unchanged(src, &inventory)?;
    stop_if_cancelled(cancel)?;
    load(backend, &sheet, &inventory, &prepared, at, cancel, progress)
}

pub(crate) fn report(backend: &LocalBackend, run: MigrationRunId) -> Result<ReconciliationReport> {
    admit(backend, OperationId::MigrationReport)?;
    let root = run_root(backend, run);
    if !root.is_dir() {
        return Err(BackendError::NotFound);
    }
    let store = staged_store(&root);
    let (stored, skipped) = store.read(|tx| {
        let stored = tx.run(run)?.ok_or(BackendError::NotFound)?;
        Ok((stored, tx.skipped(run)?))
    })?;
    let recorded = stored.report_sha256.ok_or(BackendError::NotFound)?;
    let (source, staged, review) = read_report_lines(&root)?;
    let report = reconcile(run, &source, &staged, &skipped, &review);
    // A report that does not hash to the one the run recorded was altered.
    if report.report_sha256 != recorded {
        return Err(BackendError::DatasetDamaged);
    }
    Ok(report)
}

/// The caller's access to `op`: the policy as it stands, read under its lock.
fn admit(backend: &LocalBackend, op: OperationId) -> Result<()> {
    backend.precheck(op)?;
    backend.gate().guarded(op, &[], |_| Ok(()))
}

/// A stage that is not confirmed reads nothing; the owner's own confirmation
/// is refused from outside the graphical interface.
fn require_confirmation(backend: &LocalBackend, execution: &Execution) -> Result<()> {
    match execution {
        Execution::Unconfirmed => Err(BackendError::ConfirmationRequired),
        Execution::Confirm(token) => token.validate(),
        Execution::DryRun => Ok(()),
        Execution::Owner(_) => match backend.caller {
            Caller::Gui | Caller::Diagnostics => Ok(()),
            Caller::External(_) => Err(BackendError::AccessDenied),
        },
    }
}

fn stop_if_cancelled(cancel: &CancelToken) -> Result<()> {
    if cancel.is_cancelled() {
        Err(BackendError::Cancelled)
    } else {
        Ok(())
    }
}

// ---- the mapping sheet ------------------------------------------------------

/// The sheet in force: the owner's copy in the profile when there is one, else
/// the one the application ships.
struct Sheet {
    mapping: Mapping,
    sha256: String,
}

impl Sheet {
    fn load(backend: &LocalBackend) -> Result<Self> {
        let path = backend.root.join(SHEET_DIRECTORY).join(SHEET_FILE);
        let mapping = match read_text(&path, MAX_SHEET_BYTES) {
            Ok(text) => Mapping::from_json(&text).map_err(|error| error.backend_error())?,
            Err(BackendError::FileMissing) => {
                Mapping::bundled().map_err(|error| error.backend_error())?
            }
            Err(error) => return Err(error),
        };
        Ok(Self {
            sha256: mapping_sha256(&mapping),
            mapping,
        })
    }
}

/// Reads a small text file the owner may have put in the profile.
fn read_text(path: &Path, limit: u64) -> Result<String> {
    let file = OpenOptions::new()
        .read(true)
        .open(path)
        .map_err(unreadable)?;
    let mut bytes = Vec::new();
    file.take(limit + 1)
        .read_to_end(&mut bytes)
        .map_err(unreadable)?;
    String::from_utf8(bytes).map_err(|_| BackendError::InvalidValue)
}

/// A digest of what the sheet says, not of how it is written down.
fn mapping_sha256(mapping: &Mapping) -> String {
    let mut out = Vec::new();
    put(&mut out, &mapping.version.to_string());
    put(&mut out, &format!("{:?}", mapping.decimal_separator));
    for table in &mapping.tables {
        put(&mut out, &table.source);
        match &table.target {
            Disposition::Entity(entity) => put(&mut out, &format!("entity:{entity}")),
            Disposition::Opaque => put(&mut out, "opaque"),
            Disposition::Excluded(reason) => put(&mut out, &format!("excluded:{reason}")),
        }
        put(&mut out, &table.key.join("\u{1f}"));
        for lookup in &table.lookups {
            for part in [&lookup.name, &lookup.column, &lookup.table, &lookup.value] {
                put(&mut out, part);
            }
            put(&mut out, lookup.parent.as_deref().unwrap_or(""));
        }
        for column in &table.columns {
            put_column(&mut out, column);
        }
    }
    sha256_hex(&out)
}

fn put_column(out: &mut Vec<u8>, column: &ColumnMapping) {
    for part in [
        column.source.as_str(),
        column.target.as_str(),
        &format!("{:?}", column.kind),
        column.unit.as_deref().unwrap_or(""),
        &column
            .null_marker
            .as_ref()
            .map_or_else(String::new, |marker| format!("m:{marker}")),
    ] {
        put(out, part);
    }
    for (code, meaning) in &column.codes {
        put(out, &format!("c:{code}"));
        put(out, meaning);
    }
}

/// Length-prefixed, so that no two sequences of parts share a canonical form.
fn put(out: &mut Vec<u8>, part: &str) {
    out.extend_from_slice(&(part.len() as u64).to_be_bytes());
    out.extend_from_slice(part.as_bytes());
}

// ---- reading the sources ----------------------------------------------------

/// The files as bytes. Files the owner chose are opened for reading only.
fn read_source(src: &MigrationSource) -> Result<Vec<SourceFile>> {
    src.validate()?;
    let files = match src {
        MigrationSource::Inline(files) => return Ok(files.clone()),
        MigrationSource::Chosen(paths) => {
            let mut budget = MAX_MIGRATION_BYTES;
            let mut files = Vec::with_capacity(paths.len());
            for chosen in paths {
                let file = read_chosen(chosen.path(), budget)?;
                budget -= file.bytes.len();
                files.push(file);
            }
            files
        }
    };
    // The names come from the files themselves: the same checks apply.
    MigrationSource::Inline(files.clone()).validate()?;
    Ok(files)
}

fn read_chosen(path: &Path, budget: usize) -> Result<SourceFile> {
    let name = path
        .file_name()
        .and_then(|name| name.to_str())
        .ok_or(BackendError::InvalidValue)?
        .to_owned();
    let file = OpenOptions::new()
        .read(true)
        .open(path)
        .map_err(unreadable)?;
    let metadata = file.metadata().map_err(unreadable)?;
    if !metadata.is_file() {
        return Err(BackendError::FileMissing);
    }
    if metadata.len() > budget as u64 {
        return Err(BackendError::ImportTooLarge);
    }
    // The file may have grown since it was measured: one byte more than the
    // budget is read, and refused.
    let mut bytes = Vec::new();
    file.take(budget as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(unreadable)?;
    if bytes.len() > budget {
        return Err(BackendError::ImportTooLarge);
    }
    Ok(SourceFile { name, bytes })
}

/// Files the owner chose are read again and compared with the inventory taken
/// of them; inline bytes cannot change.
fn unchanged(src: &MigrationSource, recorded: &Inventory) -> Result<()> {
    match src {
        MigrationSource::Inline(_) => Ok(()),
        MigrationSource::Chosen(_) => verify_unchanged(recorded, &read_source(src)?),
    }
}

fn unreadable(error: std::io::Error) -> BackendError {
    match error.kind() {
        ErrorKind::NotFound => BackendError::FileMissing,
        ErrorKind::PermissionDenied => BackendError::PermissionDenied,
        _ => BackendError::Storage,
    }
}

// ---- decoding and staging in memory ----------------------------------------

/// Everything a stage computes before it writes anything.
struct Prepared {
    run: MigrationRunId,
    source_set_sha256: String,
    dataset: StagedDataset,
    records: ImportedRecords,
    numbers: Vec<LegacyNumber>,
    report: ReconciliationReport,
}

fn prepare(
    sheet: &Sheet,
    files: &[SourceFile],
    inventory: &Inventory,
    cancel: &CancelToken,
    at: UtcTimestamp,
) -> Result<Prepared> {
    let inputs = decode_inputs(sheet, files, inventory, cancel)?;
    let stage_error = |error: wl_migration::stage::StageError| error.backend_error();
    let mut dataset = engine_stage(&sheet.mapping, &inputs).map_err(stage_error)?;
    let source = summarize_source(&sheet.mapping, &inputs).map_err(stage_error)?;
    stop_if_cancelled(cancel)?;
    let converted = convert(&sheet.mapping, &inputs, &dataset, at).map_err(stage_error)?;
    dataset.payloads.extend(converted.kept);
    let source_set_sha256 = source_set_sha256(inventory);
    let run = run_id(&source_set_sha256, &sheet.sha256);
    let report = reconcile(
        run,
        &source,
        &converted.loaded,
        &dataset.skipped,
        &converted.review,
    );
    let numbers = converted
        .numbers
        .into_iter()
        .map(|number| LegacyNumber {
            id: number.id,
            kind: DocumentKind::Invoice,
            number: number.number,
            scope: number.scope,
        })
        .collect();
    Ok(Prepared {
        run,
        source_set_sha256,
        dataset,
        records: converted.records,
        numbers,
        report,
    })
}

/// SHA-256 over the names and digests of the source files, in name order.
fn source_set_sha256(inventory: &Inventory) -> String {
    let mut out = Vec::new();
    for file in &inventory.files {
        put(&mut out, &file.name);
        put(&mut out, &file.sha256);
    }
    sha256_hex(&out)
}

/// The same source set staged under the same sheet is the same run.
fn run_id(source_set_sha256: &str, mapping_sha256: &str) -> MigrationRunId {
    MigrationRunId(derived_id(RUN_DOMAIN, &[source_set_sha256, mapping_sha256]))
}

fn derived_id(domain: &str, parts: &[&str]) -> RecordId {
    let mut out = Vec::new();
    put(&mut out, domain);
    for part in parts {
        put(&mut out, part);
    }
    let hex = sha256_hex(&out);
    let mut bytes = [0_u8; ID_BYTES];
    for (index, byte) in bytes.iter_mut().enumerate() {
        // The digest is lowercase hex, so each pair is a byte.
        *byte = u8::from_str_radix(&hex[index * 2..index * 2 + 2], 16).unwrap_or_default();
    }
    RecordId::from_bytes(bytes)
}

/// Decodes the files one at a time, in name order, as the inventory lists them.
fn decode_inputs(
    sheet: &Sheet,
    files: &[SourceFile],
    inventory: &Inventory,
    cancel: &CancelToken,
) -> Result<Vec<StageInput>> {
    let mut ordered: Vec<&SourceFile> = files.iter().collect();
    ordered.sort_by(|a, b| a.name.cmp(&b.name));
    let mut inputs = Vec::with_capacity(ordered.len());
    for (file, info) in ordered.into_iter().zip(&inventory.files) {
        stop_if_cancelled(cancel)?;
        inputs.push(decode_input(sheet, file, info)?);
    }
    resolve_lookups(&sheet.mapping, &mut inputs).map_err(|error| error.backend_error())?;
    Ok(inputs)
}

fn decode_input(sheet: &Sheet, file: &SourceFile, info: &SourceFileInfo) -> Result<StageInput> {
    let table = table_name(&sheet.mapping, &file.name);
    let markers = sheet
        .mapping
        .table(&table)
        .map(|entry| entry.null_markers())
        .unwrap_or_default();
    let source_encoding = detect_encoding(&file.bytes)?;
    let tabular = tabular_encoding(source_encoding);
    let delimiter = sniff_delimiter(&file.bytes, tabular);
    let options = DecodeOptions {
        encoding: Some(tabular),
        delimiter,
        column_null_markers: markers,
        ..DecodeOptions::default()
    };
    let data = decode_table(&file.bytes, &options).map_err(refused)?;
    // The inventory read the file with the same rules: it must agree.
    if data.rows.len() as u64 != info.rows {
        return Err(BackendError::InvalidValue);
    }
    Ok(StageInput {
        table,
        data,
        locale: number_locale(&sheet.mapping, delimiter)?,
    })
}

/// The name the sheet knows the file by: the file name without ".csv",
/// matched without regard to ASCII case. A name the sheet does not know is
/// kept as it is, and the engine refuses it.
fn table_name(mapping: &Mapping, file_name: &str) -> String {
    let stem = file_name
        .len()
        .checked_sub(CSV_EXTENSION.len())
        .and_then(|split| file_name.split_at_checked(split))
        .filter(|(_, extension)| extension.eq_ignore_ascii_case(CSV_EXTENSION))
        .map_or(file_name, |(stem, _)| stem);
    mapping
        .tables
        .iter()
        .find(|table| table.source.eq_ignore_ascii_case(stem))
        .map_or_else(|| stem.to_owned(), |table| table.source.clone())
}

fn tabular_encoding(encoding: SourceEncoding) -> Encoding {
    match encoding {
        SourceEncoding::Cp1252 => Encoding::Cp1252,
        SourceEncoding::Utf16Le => Encoding::Utf16Le,
        SourceEncoding::Utf8 => Encoding::Utf8,
    }
}

fn refused(error: TabularError) -> BackendError {
    match error {
        TabularError::TooLarge => BackendError::ImportTooLarge,
        TabularError::UnsafeEntry => BackendError::ImportUnsafeEntry,
        TabularError::Encoding => BackendError::ImportEncodingUnsupported,
        TabularError::Malformed | TabularError::ShapeMismatch | TabularError::NotCanonical => {
            BackendError::InvalidValue
        }
    }
}

/// ';' when the header line has more of them than ',' outside quotes, else ','
/// (the rule the engine's inventory reads the file by).
fn sniff_delimiter(bytes: &[u8], encoding: Encoding) -> u8 {
    let window = &bytes[..bytes.len().min(HEADER_SEARCH_BYTES)];
    let end = if encoding == Encoding::Utf16Le {
        let (units, _) = window.as_chunks::<2>();
        units
            .iter()
            .position(|unit| *unit == [b'\n', 0])
            .map_or(units.len() * 2, |index| index * 2 + 2)
    } else {
        window
            .iter()
            .position(|byte| *byte == b'\n')
            .map_or(window.len(), |index| index + 1)
    };
    let Ok(decoded) = encoding::decode(&window[..end], Some(encoding)) else {
        return b',';
    };
    let (mut commas, mut semicolons, mut quoted) = (0_usize, 0_usize, false);
    for ch in decoded.text.chars() {
        match ch {
            '"' => quoted = !quoted,
            ',' if !quoted => commas += 1,
            ';' if !quoted => semicolons += 1,
            _ => {}
        }
    }
    if semicolons > commas { b';' } else { b',' }
}

/// As the sheet says; otherwise a file written with ';' is read as the European
/// export writes numbers (decimal comma, point for thousands) and one written
/// with ',' as ISO.
fn number_locale(mapping: &Mapping, delimiter: u8) -> Result<NumberLocale> {
    let by_delimiter = if delimiter == b';' {
        DecimalSeparator::Comma
    } else {
        DecimalSeparator::Point
    };
    let locale = match mapping.decimal_separator.unwrap_or(by_delimiter) {
        DecimalSeparator::Comma => NumberLocale::new(',', Some('.')),
        DecimalSeparator::Point => NumberLocale::new('.', None),
    };
    locale.map_err(|_| BackendError::InvalidValue)
}

// ---- writing the staged run -------------------------------------------------

/// Where the run's files are: `<profile>/imports/<run>`. The run id is hex.
fn run_root(backend: &LocalBackend, run: MigrationRunId) -> PathBuf {
    backend.root.join(IMPORTS).join(run.0.to_string())
}

fn staged_store(root: &Path) -> SqliteBusinessStore {
    SqliteBusinessStore::staged(DatasetLocation::new(root))
}

fn load(
    backend: &LocalBackend,
    sheet: &Sheet,
    inventory: &Inventory,
    prepared: &Prepared,
    at: UtcTimestamp,
    cancel: &CancelToken,
    progress: &dyn ProgressSink,
) -> Result<ReconciliationReport> {
    let root = ensure_run(backend, prepared.run, at)?;
    let batch = batch(sheet, inventory, prepared, at);
    let mut content = RunContent {
        blobs: DatasetBlobs::new(&DatasetLocation::new(&root)),
        starts: table_starts(&prepared.dataset.payloads),
        puts: 0,
        cancel,
        progress,
    };
    let outcome = import_load(
        &staged_store(&root),
        &batch,
        &mut content,
        backend.actor(),
        at,
    )?;
    let stored = match outcome {
        wl_persistence::import_load::ImportOutcome::Loaded(run)
        | wl_persistence::import_load::ImportOutcome::AlreadyStaged(run) => run,
    };
    // Past the commit the run is made whole whatever the cancel token says.
    keep_once(&root.join(ROWS_FILE), |out| {
        write_rows(out, &prepared.dataset)
    })?;
    keep_once(&root.join(REPORT_FILE), |out| {
        write_report_lines(out, prepared)
    })?;
    settle(
        &staged_store(&root),
        &stored,
        &prepared.report.report_sha256,
        at,
    )?;
    Ok(prepared.report.clone())
}

fn batch(
    sheet: &Sheet,
    inventory: &Inventory,
    prepared: &Prepared,
    at: UtcTimestamp,
) -> ImportBatch {
    ImportBatch {
        run: NewMigrationRun {
            id: prepared.run,
            source_set_sha256: prepared.source_set_sha256.clone(),
            mapping_version: sheet.mapping.version.to_string(),
            mapping_sha256: sheet.sha256.clone(),
            tool_version: env!("CARGO_PKG_VERSION").to_owned(),
            created_at: at,
        },
        files: inventory.files.clone(),
        ids: prepared
            .dataset
            .rows
            .iter()
            .map(StagedRow::id_mapping)
            .collect(),
        payloads: prepared
            .dataset
            .payloads
            .iter()
            .map(|payload| ImportPayload {
                payload: payload.port_payload(),
                bytes: payload.blob().to_vec(),
            })
            .collect(),
        skipped: prepared.dataset.skipped.clone(),
        numbers: prepared.numbers.clone(),
        records: prepared.records.clone(),
    }
}

/// The position in the payload list at which each table's payloads begin.
fn table_starts(payloads: &[StagedPayload]) -> Vec<usize> {
    let mut starts = Vec::new();
    for (index, payload) in payloads.iter().enumerate() {
        if index == 0 || payloads[index - 1].table != payload.table {
            starts.push(index);
        }
    }
    starts
}

/// The content store of the run's dataset. It reports the table it is on, and
/// honours a cancellation until the commit, which it is not part of.
struct RunContent<'a> {
    blobs: DatasetBlobs,
    starts: Vec<usize>,
    puts: usize,
    cancel: &'a CancelToken,
    progress: &'a dyn ProgressSink,
}

impl ContentSink for RunContent<'_> {
    fn put(&mut self, sha256: &str, bytes: &[u8]) -> Result<()> {
        if self.starts.contains(&self.puts) {
            self.progress.stage(OperationStage::Migrating);
        }
        stop_if_cancelled(self.cancel)?;
        self.puts += 1;
        let stored = self.blobs.put(bytes)?;
        if stored.sha256 == sha256 {
            Ok(())
        } else {
            Err(BackendError::InvalidValue)
        }
    }
}

/// Moves a run that has just been loaded, or loaded earlier and not yet
/// reconciled, to `reconciled` with the digest of its report. A run that is
/// further along keeps its state.
fn settle(
    store: &SqliteBusinessStore,
    stored: &StoredMigrationRun,
    report_sha256: &str,
    at: UtcTimestamp,
) -> Result<()> {
    let from = stored.state;
    let current = stored.report_sha256.as_deref() == Some(report_sha256);
    match from {
        MigrationRunState::Staged => {}
        MigrationRunState::Reconciled if !current => {}
        _ => return Ok(()),
    }
    store.write(|tx| {
        tx.move_run(
            stored.run.id,
            from,
            MigrationRunState::Reconciled,
            Some(report_sha256),
            at,
        )
    })
}

/// The directory of the run, complete. A directory with the run's name always
/// holds a registered dataset: it is built aside and renamed.
fn ensure_run(backend: &LocalBackend, run: MigrationRunId, at: UtcTimestamp) -> Result<PathBuf> {
    let imports = backend.root.join(IMPORTS);
    let root = run_root(backend, run);
    if root.is_dir() {
        return Ok(root);
    }
    private_directory(&imports)?;
    let partial = imports.join(format!("{}{PARTIAL_SUFFIX}", run.0));
    remove_directory(&partial)?;
    let built = build_run(&partial, run, backend.actor(), at)
        .and_then(|()| fs::rename(&partial, &root).map_err(|_| BackendError::Storage));
    if built.is_err() {
        // Best effort: the next attempt removes what is left.
        let _ = remove_directory(&partial);
    }
    built?;
    Ok(root)
}

fn build_run(root: &Path, run: MigrationRunId, actor: AuditActor, at: UtcTimestamp) -> Result<()> {
    private_directory(root)?;
    SqliteDatasetFiles.create(
        &DatasetLocation::new(root),
        NewDatasetInfo {
            lineage_id: derived_id(LINEAGE_DOMAIN, &[&run.0.to_string()]),
            synthetic: false,
            created_at: at,
            created_by_version: env!("CARGO_PKG_VERSION").to_owned(),
            actor,
        },
    )
}

fn private_directory(path: &Path) -> Result<()> {
    let mut builder = DirBuilder::new();
    builder.recursive(true);
    #[cfg(unix)]
    std::os::unix::fs::DirBuilderExt::mode(&mut builder, 0o700);
    builder.create(path).map_err(|_| BackendError::Storage)
}

fn remove_directory(path: &Path) -> Result<()> {
    match fs::remove_dir_all(path) {
        Err(error) if error.kind() != ErrorKind::NotFound => Err(BackendError::Storage),
        _ => Ok(()),
    }
}

/// Writes `target` whole, through a temporary file and a rename, unless it is
/// there already: its content is a function of the run, so a kept copy is the
/// copy a rewrite would give.
fn keep_once(target: &Path, write: impl FnOnce(&mut BufWriter<File>) -> Result<()>) -> Result<()> {
    if target.is_file() {
        return Ok(());
    }
    let mut temporary = target.as_os_str().to_owned();
    temporary.push(TEMPORARY_SUFFIX);
    let temporary = PathBuf::from(temporary);
    let file = OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .open(&temporary)
        .map_err(|_| BackendError::Storage)?;
    let mut out = BufWriter::new(file);
    write(&mut out)?;
    let file = out.into_inner().map_err(|_| BackendError::Storage)?;
    file.sync_all().map_err(|_| BackendError::Storage)?;
    drop(file);
    fs::rename(&temporary, target).map_err(|_| BackendError::Storage)
}

fn line(out: &mut impl Write, value: &Value) -> Result<()> {
    serde_json::to_writer(&mut *out, value).map_err(|_| BackendError::Storage)?;
    out.write_all(b"\n").map_err(|_| BackendError::Storage)
}

/// One line per staged row and per opaque payload, in staging order. A cell
/// that is missing, empty or an unknown marker says which.
fn write_rows(out: &mut impl Write, dataset: &StagedDataset) -> Result<()> {
    for row in &dataset.rows {
        let fields: Vec<Value> = row
            .fields
            .iter()
            .map(|field| json!({"target": field.target, "value": value_json(&field.value)}))
            .collect();
        line(
            out,
            &json!({"row": {
                "table": row.table,
                "entity": row.entity,
                "key": row.key,
                "id": row.id.to_string(),
                "fields": fields,
            }}),
        )?;
    }
    for payload in &dataset.payloads {
        line(
            out,
            &json!({"payload": {
                "table": payload.table,
                "key": payload.key,
                "column": payload.column,
                "state": source_state(&payload.value),
                "sha256": payload.blob_sha256(),
            }}),
        )?;
    }
    Ok(())
}

fn value_json(value: &StagedValue) -> Value {
    match value {
        StagedValue::Unknown(kind) => json!({"kind": "unknown", "state": unknown_state(*kind)}),
        StagedValue::Text(text) => json!({"kind": "text", "text": text}),
        StagedValue::Money { minor, currency } => {
            json!({"kind": "money", "minor": minor, "currency": currency})
        }
    }
}

fn unknown_state(kind: UnknownKind) -> &'static str {
    match kind {
        UnknownKind::Null => "null",
        UnknownKind::Empty => "empty",
        UnknownKind::Marker => "marker",
    }
}

fn source_state(value: &SourceValue) -> &'static str {
    match value {
        SourceValue::Null => "null",
        SourceValue::Empty => "empty",
        SourceValue::Text(_) => "text",
    }
}

/// The reconciliation lines the report is rebuilt from.
fn write_report_lines(out: &mut impl Write, prepared: &Prepared) -> Result<()> {
    let counts: Vec<Value> = prepared
        .report
        .counts
        .iter()
        .map(|c| json!({"table": c.table, "source": c.source, "staged": c.staged}))
        .collect();
    let totals: Vec<Value> = prepared
        .report
        .totals
        .iter()
        .map(|t| {
            json!({"currency": t.currency, "source_minor": t.source_minor,
                "staged_minor": t.staged_minor})
        })
        .collect();
    let review: Vec<Value> = prepared
        .report
        .review
        .iter()
        .map(|r| json!({"table": r.table, "reason": review_code(r.reason), "count": r.count}))
        .collect();
    line(
        out,
        &json!({"counts": counts, "totals": totals, "review": review}),
    )
}

/// The source and staged summaries and the review lines the report was made from.
fn read_report_lines(root: &Path) -> Result<(Summary, Summary, Vec<ReviewLine>)> {
    let text = read_text(&root.join(REPORT_FILE), u64::MAX / 2).map_err(|error| match error {
        BackendError::FileMissing => BackendError::NotFound,
        other => other,
    })?;
    let value: Value = serde_json::from_str(&text).map_err(|_| BackendError::DatasetDamaged)?;
    let damaged = || BackendError::DatasetDamaged;
    let (mut source, mut staged) = (Summary::default(), Summary::default());
    for entry in value["counts"].as_array().ok_or_else(damaged)? {
        let table = entry["table"].as_str().ok_or_else(damaged)?;
        source.counts.insert(
            table.to_owned(),
            entry["source"].as_u64().ok_or_else(damaged)?,
        );
        staged.counts.insert(
            table.to_owned(),
            entry["staged"].as_u64().ok_or_else(damaged)?,
        );
    }
    for entry in value["totals"].as_array().ok_or_else(damaged)? {
        let currency = entry["currency"].as_str().ok_or_else(damaged)?;
        source.totals.insert(
            currency.to_owned(),
            entry["source_minor"].as_i64().ok_or_else(damaged)?,
        );
        staged.totals.insert(
            currency.to_owned(),
            entry["staged_minor"].as_i64().ok_or_else(damaged)?,
        );
    }
    let mut review = Vec::new();
    for entry in value["review"].as_array().ok_or_else(damaged)? {
        review.push(ReviewLine {
            table: entry["table"].as_str().ok_or_else(damaged)?.to_owned(),
            reason: entry["reason"]
                .as_str()
                .and_then(parse_review_code)
                .ok_or_else(damaged)?,
            count: entry["count"].as_u64().ok_or_else(damaged)?,
        });
    }
    Ok((source, staged, review))
}
