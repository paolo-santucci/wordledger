//! The TO3000 import load: what a staged run writes into the dataset it stages
//! into, beside `bulk_load` (FR-91, FR-93, FR-94, FR-95; NFR-M6-09).
//!
//! One call is one immediate transaction:
//! - the run is idempotent on the source-set digest: a source set that has a run
//!   returns it, and nothing is written, not even the content store;
//! - every source row has one `mig_id_map` row, every skipped table one
//!   `mig_skipped` row, every source file one `mig_source_file` row;
//! - an opaque payload is a content-store blob registered in `blob`, so a
//!   backup carries it byte-exact; the bytes are put through the caller's
//!   [`ContentSink`] before the row that names them, and a payload whose bytes
//!   are not its digest is refused whole. A rolled-back load can leave a blob in
//!   the content store that nothing refers to; the unreferenced-blob sweep owns it;
//! - a preserved source number is stored with origin `legacy` and no sequence. It
//!   counts as taken for the numbering rule (`number_taken` ignores origin), and
//!   every internal code series it could fall in is moved past it, so internal
//!   allocation can never produce it.
//!
//! The rows of the business tables are not loaded here: the mapping sheet's
//! entities (client, job, invoice, ...) have no agreed column mapping to the
//! schema yet, so what is loaded is the provenance every later step relies on.
//! It writes no cell value.

use rusqlite::params;
use sha2::{Digest, Sha256};
use wl_application::{
    AuditAction, AuditActor, AuditEntry, AuditSeq, AuditSubject, BusinessStore, BusinessTx,
    IdMapping, MigrationIdMap, MigrationPayloads, MigrationSkipLog, MigrationStaging,
    NewMigrationRun, OpaquePayload, StoredMigrationRun,
};
use wl_backend_api::{BackendError, MigrationRunId, OperationId, Result, SkipLine, SourceFileInfo};
use wl_domain::finance::codes::{DocumentKind, NumberOrigin};
use wl_domain::{CodeSet, RecordId, UtcTimestamp};

use crate::{SqliteBusinessStore, SqliteBusinessTx, error::sql, sha256_hex};

/// The longest source number kept, in bytes.
const MAX_NUMBER_BYTES: usize = 64;
const NUMBER_ID_DOMAIN: &str = "wordledger.migration.number.v1";

/// Where an opaque payload's bytes are kept: the content store of the dataset
/// being staged. The composition implements it with its own content writer.
pub trait ContentSink {
    /// Stores `bytes` under `sha256`, their lowercase hex digest. Putting
    /// the same bytes again is not an error.
    fn put(&mut self, sha256: &str, bytes: &[u8]) -> Result<()>;
}

/// An opaque column with its bytes. `payload.blob_sha256` must be their digest.
#[derive(Clone, PartialEq, Eq)]
pub struct ImportPayload {
    pub payload: OpaquePayload,
    pub bytes: Vec<u8>,
}

/// A debug print names the cell, never its bytes.
impl std::fmt::Debug for ImportPayload {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "ImportPayload({}, {}, {})",
            self.payload.source_table, self.payload.source_key, self.payload.column
        )
    }
}

/// A legal number of the source, kept as it was written.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LegacyNumber {
    pub kind: DocumentKind,
    pub number: String,
}

/// Everything one staged run records.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImportBatch {
    pub run: NewMigrationRun,
    pub files: Vec<SourceFileInfo>,
    pub ids: Vec<IdMapping>,
    pub payloads: Vec<ImportPayload>,
    pub skipped: Vec<SkipLine>,
    pub numbers: Vec<LegacyNumber>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ImportOutcome {
    /// The run was written, in the `staged` state.
    Loaded(StoredMigrationRun),
    /// The source set had a run already; nothing was written.
    AlreadyStaged(StoredMigrationRun),
}

/// Loads `batch` into the dataset `store` opens, or returns the run its
/// source set already has.
pub fn import_load(
    store: &SqliteBusinessStore,
    batch: &ImportBatch,
    content: &mut dyn ContentSink,
    actor: AuditActor,
    at: UtcTimestamp,
) -> Result<ImportOutcome> {
    check(batch)?;
    store.write(|tx| {
        if let Some(existing) = tx.run_for_source_set(&batch.run.source_set_sha256)? {
            return Ok(ImportOutcome::AlreadyStaged(existing));
        }
        let entry = AuditEntry {
            subject: Some(AuditSubject {
                kind: "migration_run",
                id: batch.run.id.0,
            }),
            ..AuditEntry::succeeded(
                at,
                actor,
                AuditAction::Business(OperationId::MigrationStage),
            )
        };
        let audit_seq = tx.append_audit(entry)?;
        load(tx, batch, content, audit_seq)?;
        let loaded = tx.run(batch.run.id)?.ok_or(BackendError::Storage)?;
        Ok(ImportOutcome::Loaded(loaded))
    })
}

/// What can be refused before anything is written.
fn check(batch: &ImportBatch) -> Result<()> {
    for entry in &batch.payloads {
        if sha256_hex(&entry.bytes) != entry.payload.blob_sha256 {
            return Err(BackendError::InvalidValue);
        }
    }
    let mut seen: Vec<(&str, &str)> = Vec::with_capacity(batch.numbers.len());
    for number in &batch.numbers {
        let text = number.number.as_str();
        let plain = !text.is_empty()
            && text.len() <= MAX_NUMBER_BYTES
            && !text.chars().any(char::is_control);
        if !plain {
            return Err(BackendError::InvalidValue);
        }
        let key = (number.kind.code(), text);
        if seen.contains(&key) {
            return Err(BackendError::Conflict);
        }
        seen.push(key);
    }
    Ok(())
}

fn load(
    tx: &mut SqliteBusinessTx<'_>,
    batch: &ImportBatch,
    content: &mut dyn ContentSink,
    audit_seq: AuditSeq,
) -> Result<()> {
    let run = batch.run.id;
    tx.insert_run(&batch.run, &batch.files)?;
    for mapping in &batch.ids {
        tx.put_id(run, mapping)?;
    }
    for entry in &batch.payloads {
        register_blob(tx, entry, batch.run.created_at)?;
        content.put(&entry.payload.blob_sha256, &entry.bytes)?;
        tx.put_payload(run, &entry.payload)?;
    }
    for line in &batch.skipped {
        tx.record_skip(run, line)?;
    }
    for number in &batch.numbers {
        keep_number(tx, run, number, batch.run.created_at, audit_seq)?;
    }
    Ok(())
}

fn register_blob(tx: &SqliteBusinessTx<'_>, entry: &ImportPayload, at: UtcTimestamp) -> Result<()> {
    let byte_len = i64::try_from(entry.bytes.len()).map_err(|_| BackendError::InvalidValue)?;
    tx.connection()
        .execute(
            "INSERT INTO blob(sha256, byte_len, created_at) VALUES (?1, ?2, ?3)
                ON CONFLICT(sha256) DO NOTHING",
            params![entry.payload.blob_sha256, byte_len, at.to_rfc3339()],
        )
        .map_err(sql)?;
    Ok(())
}

/// Stores the number as it was written and keeps internal allocation clear of it.
fn keep_number(
    tx: &SqliteBusinessTx<'_>,
    run: MigrationRunId,
    number: &LegacyNumber,
    at: UtcTimestamp,
    audit_seq: AuditSeq,
) -> Result<()> {
    let text = number.number.as_str();
    let database = tx.connection();
    let held: bool = database
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM fin_document_number WHERE document_kind = ?1 AND number = ?2)
                OR EXISTS(SELECT 1 FROM code_allocation WHERE code = ?2)",
            params![number.kind.code(), text],
            |row| row.get(0),
        )
        .map_err(sql)?;
    if held {
        return Err(BackendError::Conflict);
    }
    database
        .execute(
            "INSERT INTO fin_document_number(id, document_kind, number, origin, sequence_id,
                period_key, value, allocated_at, audit_seq)
             VALUES (?1, ?2, ?3, ?4, NULL, NULL, NULL, ?5, ?6)",
            params![
                number_id(run, number).to_string(),
                number.kind.code(),
                text,
                NumberOrigin::Legacy.code(),
                at.to_rfc3339(),
                audit_seq.0,
            ],
        )
        .map_err(sql)?;
    move_series_past(tx, text)
}

/// A number written like an internal code (`IV-0020`, or `IV-20`) moves its
/// series past it, so the series can never produce it.
fn move_series_past(tx: &SqliteBusinessTx<'_>, text: &str) -> Result<()> {
    let Some((prefix, digits)) = text.split_once('-') else {
        return Ok(());
    };
    if digits.is_empty() || !digits.bytes().all(|byte| byte.is_ascii_digit()) {
        return Ok(());
    }
    // Digits that overflow are far beyond any series, which then stays put.
    let Some(following) = digits.parse::<i64>().ok().and_then(|n| n.checked_add(1)) else {
        return Ok(());
    };
    tx.connection()
        .execute(
            "UPDATE code_series SET next_value = max(next_value, ?2) WHERE prefix = ?1",
            params![prefix, following],
        )
        .map_err(sql)?;
    Ok(())
}

/// Derived from the run and the number, so a retried load names the same row.
fn number_id(run: MigrationRunId, number: &LegacyNumber) -> RecordId {
    let mut hasher = Sha256::new();
    for part in [
        NUMBER_ID_DOMAIN,
        &run.0.to_string(),
        number.kind.code(),
        &number.number,
    ] {
        hasher.update(u64::try_from(part.len()).unwrap_or(u64::MAX).to_be_bytes());
        hasher.update(part.as_bytes());
    }
    let digest = hasher.finalize();
    let mut bytes = [0_u8; 16];
    bytes.copy_from_slice(&digest[..16]);
    RecordId::from_bytes(bytes)
}
