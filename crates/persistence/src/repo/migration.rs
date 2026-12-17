//! The TO3000 provenance repositories of schema 7: `mig_run`, `mig_source_file`,
//! `mig_id_map`, `mig_payload`, `mig_skipped` and `mig_signoff` behind the
//! application's migration ports, on the open transaction.
//!
//! Each method is one statement group of the caller's transaction, so a service
//! that stages rows, maps ids and moves the run does so atomically. Nothing here
//! reads or writes a cell value.
//!
//! Conventions that callers rely on:
//! - the run id is stored as the 32-digit hex of its record id;
//! - a source set is staged once: a second run with the same digest, or the
//!   same id, is a `CONFLICT`;
//! - a run moves forward only: `staged` to `reconciled` (again, when the report
//!   is rerun) to `signed_off` to `activated`, and `rejected` or
//!   `abandoned` from any state that has not ended; an ended run does not move;
//! - a skip is stored under a lossless reason code (`mail_credential`, `ftp_credential`,
//!   `access_policy`), a finer split than the report's;
//! - `mig_id_map` is keyed by source table and key alone, so the first target a
//!   source row got is the only one it can have.

use rusqlite::params;
use wl_application::{
    IdMapping, MigrationIdMap, MigrationPayloads, MigrationRunState, MigrationSignoffs,
    MigrationSkipLog, MigrationStaging, NewMigrationRun, OpaquePayload, StoredMigrationRun,
    StoredSignoff,
};
use wl_backend_api::{
    BackendError, MigrationRunId, MigrationSkipReason, Result, RuleViolation, Signoff, SkipLine,
    SourceEncoding, SourceFileInfo,
};

use super::row::{column, id, parsed, stored, time};
use crate::SqliteBusinessTx;

const INVALID_TRANSITION: BackendError = BackendError::Rule(RuleViolation::InvalidTransition);
const RUN_COLUMNS: &str = "id, source_set_sha256, mapping_version, mapping_sha256, tool_version,
    state, report_sha256, created_at, updated_at";

impl MigrationStaging for SqliteBusinessTx<'_> {
    fn insert_run(&mut self, run: &NewMigrationRun, files: &[SourceFileInfo]) -> Result<()> {
        let taken = self.run(run.id)?.is_some()
            || self.run_for_source_set(&run.source_set_sha256)?.is_some();
        if taken {
            return Err(BackendError::Conflict);
        }
        let at = run.created_at.to_rfc3339();
        self.exec(
            "INSERT INTO mig_run(id, source_set_sha256, mapping_version, mapping_sha256,
                tool_version, state, created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, 'staged', ?6, ?6)",
            params![
                run.id.0.to_string(),
                run.source_set_sha256,
                run.mapping_version,
                run.mapping_sha256,
                run.tool_version,
                at,
            ],
        )?;
        for file in files {
            insert_file(self, run.id, file)?;
        }
        Ok(())
    }

    fn run(&mut self, id: MigrationRunId) -> Result<Option<StoredMigrationRun>> {
        let query = format!("SELECT {RUN_COLUMNS} FROM mig_run WHERE id = ?1");
        self.fetch_one(&query, [id.0.to_string()], read_run)
    }

    fn run_for_source_set(
        &mut self,
        source_set_sha256: &str,
    ) -> Result<Option<StoredMigrationRun>> {
        let query = format!("SELECT {RUN_COLUMNS} FROM mig_run WHERE source_set_sha256 = ?1");
        self.fetch_one(&query, [source_set_sha256], read_run)
    }

    fn source_files(&mut self, id: MigrationRunId) -> Result<Vec<SourceFileInfo>> {
        self.fetch_all(
            "SELECT name, sha256, byte_len, encoding, row_count FROM mig_source_file
                WHERE run_id = ?1 ORDER BY name",
            [id.0.to_string()],
            |row| {
                Ok(SourceFileInfo {
                    name: column(row, 0)?,
                    sha256: column(row, 1)?,
                    len: unsigned(column(row, 2)?)?,
                    encoding: encoding_of(&column::<String>(row, 3)?)?,
                    rows: unsigned(column(row, 4)?)?,
                })
            },
        )
    }

    fn move_run(
        &mut self,
        id: MigrationRunId,
        from: MigrationRunState,
        to: MigrationRunState,
        report_sha256: Option<&str>,
        at: wl_domain::UtcTimestamp,
    ) -> Result<()> {
        let current = self.run(id)?.ok_or(BackendError::NotFound)?;
        if current.state != from || !may_move(from, to) {
            return Err(INVALID_TRANSITION);
        }
        // A move without a report keeps the digest the run has.
        self.exec(
            "UPDATE mig_run SET state = ?2, report_sha256 = coalesce(?3, report_sha256),
                updated_at = ?4 WHERE id = ?1 AND state = ?5",
            params![
                id.0.to_string(),
                to.code(),
                report_sha256,
                at.to_rfc3339(),
                from.code()
            ],
        )?;
        Ok(())
    }
}

fn may_move(from: MigrationRunState, to: MigrationRunState) -> bool {
    use MigrationRunState as S;
    match from {
        S::Staged => matches!(to, S::Reconciled | S::Rejected | S::Abandoned),
        S::Reconciled => matches!(
            to,
            S::Reconciled | S::SignedOff | S::Rejected | S::Abandoned
        ),
        S::SignedOff => matches!(to, S::Activated | S::Rejected | S::Abandoned),
        S::Activated | S::Rejected | S::Abandoned => false,
    }
}

fn insert_file(
    tx: &SqliteBusinessTx<'_>,
    run: MigrationRunId,
    file: &SourceFileInfo,
) -> Result<()> {
    tx.exec(
        "INSERT INTO mig_source_file(run_id, name, sha256, byte_len, encoding, row_count)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
        params![
            run.0.to_string(),
            file.name,
            file.sha256,
            signed(file.len)?,
            encoding_code(file.encoding),
            signed(file.rows)?,
        ],
    )?;
    Ok(())
}

fn read_run(row: &rusqlite::Row<'_>) -> Result<StoredMigrationRun> {
    let state: String = column(row, 5)?;
    Ok(StoredMigrationRun {
        run: NewMigrationRun {
            id: MigrationRunId(id(row, 0)?),
            source_set_sha256: column(row, 1)?,
            mapping_version: column(row, 2)?,
            mapping_sha256: column(row, 3)?,
            tool_version: column(row, 4)?,
            created_at: time(row, 7)?,
        },
        state: stored(&state, |code| MigrationRunState::from_code(code).ok_or(()))?,
        report_sha256: column(row, 6)?,
        updated_at: time(row, 8)?,
    })
}

impl MigrationIdMap for SqliteBusinessTx<'_> {
    fn put_id(&mut self, run: MigrationRunId, mapping: &IdMapping) -> Result<()> {
        if let Some(known) = self.target_of(&mapping.source_table, &mapping.source_key)? {
            return if known == *mapping {
                Ok(())
            } else {
                Err(BackendError::IdempotencyMismatch)
            };
        }
        self.exec(
            "INSERT INTO mig_id_map(run_id, source_table, source_key, target_kind, target_id)
             VALUES (?1, ?2, ?3, ?4, ?5)",
            params![
                run.0.to_string(),
                mapping.source_table,
                mapping.source_key,
                mapping.target_kind,
                mapping.target_id.to_string(),
            ],
        )?;
        Ok(())
    }

    fn target_of(&mut self, source_table: &str, source_key: &str) -> Result<Option<IdMapping>> {
        self.fetch_one(
            "SELECT source_table, source_key, target_kind, target_id FROM mig_id_map
                WHERE source_table = ?1 AND source_key = ?2",
            [source_table, source_key],
            |row| {
                Ok(IdMapping {
                    source_table: column(row, 0)?,
                    source_key: column(row, 1)?,
                    target_kind: column(row, 2)?,
                    target_id: id(row, 3)?,
                })
            },
        )
    }
}

impl MigrationPayloads for SqliteBusinessTx<'_> {
    fn put_payload(&mut self, run: MigrationRunId, payload: &OpaquePayload) -> Result<()> {
        let known: Option<String> = self.fetch_one(
            "SELECT blob_sha256 FROM mig_payload
                WHERE source_table = ?1 AND source_key = ?2 AND column_name = ?3",
            [&payload.source_table, &payload.source_key, &payload.column],
            |row| column(row, 0),
        )?;
        if let Some(known) = known {
            return if known == payload.blob_sha256 {
                Ok(())
            } else {
                Err(BackendError::IdempotencyMismatch)
            };
        }
        // The blob row is what makes a backup carry the bytes.
        let registered = self.fetch_one(
            "SELECT 1 FROM blob WHERE sha256 = ?1",
            [&payload.blob_sha256],
            |_| Ok(()),
        )?;
        if registered.is_none() {
            return Err(BackendError::NotFound);
        }
        self.exec(
            "INSERT INTO mig_payload(run_id, source_table, source_key, column_name, blob_sha256)
             VALUES (?1, ?2, ?3, ?4, ?5)",
            params![
                run.0.to_string(),
                payload.source_table,
                payload.source_key,
                payload.column,
                payload.blob_sha256,
            ],
        )?;
        Ok(())
    }

    fn payloads(&mut self, run: MigrationRunId) -> Result<Vec<OpaquePayload>> {
        self.fetch_all(
            "SELECT source_table, source_key, column_name, blob_sha256 FROM mig_payload
                WHERE run_id = ?1 ORDER BY source_table, source_key, column_name",
            [run.0.to_string()],
            |row| {
                Ok(OpaquePayload {
                    source_table: column(row, 0)?,
                    source_key: column(row, 1)?,
                    column: column(row, 2)?,
                    blob_sha256: column(row, 3)?,
                })
            },
        )
    }
}

impl MigrationSkipLog for SqliteBusinessTx<'_> {
    fn record_skip(&mut self, run: MigrationRunId, line: &SkipLine) -> Result<()> {
        let count = signed(line.count)?;
        let known: Option<i64> = self.fetch_one(
            "SELECT item_count FROM mig_skipped
                WHERE run_id = ?1 AND source_table = ?2 AND reason_code = ?3",
            params![run.0.to_string(), line.table, skip_code(line.reason)],
            |row| column(row, 0),
        )?;
        if let Some(known) = known {
            return if known == count {
                Ok(())
            } else {
                Err(BackendError::IdempotencyMismatch)
            };
        }
        self.exec(
            "INSERT INTO mig_skipped(run_id, source_table, reason_code, item_count)
             VALUES (?1, ?2, ?3, ?4)",
            params![run.0.to_string(), line.table, skip_code(line.reason), count],
        )?;
        Ok(())
    }

    fn skipped(&mut self, run: MigrationRunId) -> Result<Vec<SkipLine>> {
        self.fetch_all(
            "SELECT source_table, reason_code, item_count FROM mig_skipped
                WHERE run_id = ?1 ORDER BY source_table, reason_code",
            [run.0.to_string()],
            |row| {
                Ok(SkipLine {
                    table: column(row, 0)?,
                    reason: parsed(row, 1, skip_reason)?,
                    count: unsigned(column(row, 2)?)?,
                })
            },
        )
    }
}

impl MigrationSignoffs for SqliteBusinessTx<'_> {
    fn record_signoff(&mut self, signoff: &StoredSignoff) -> Result<()> {
        if self.run(signoff.run)?.is_none() {
            return Err(BackendError::NotFound);
        }
        if self.signoff(signoff.run)?.is_some() {
            return Err(INVALID_TRANSITION);
        }
        self.exec(
            "INSERT INTO mig_signoff(run_id, report_sha256, decision, signed_at)
             VALUES (?1, ?2, ?3, ?4)",
            params![
                signoff.run.0.to_string(),
                signoff.report_sha256,
                decision_code(signoff.decision),
                signoff.signed_at.to_rfc3339(),
            ],
        )?;
        Ok(())
    }

    fn signoff(&mut self, run: MigrationRunId) -> Result<Option<StoredSignoff>> {
        self.fetch_one(
            "SELECT report_sha256, decision, signed_at FROM mig_signoff WHERE run_id = ?1",
            [run.0.to_string()],
            |row| {
                Ok(StoredSignoff {
                    run,
                    report_sha256: column(row, 0)?,
                    decision: parsed(row, 1, decision_of)?,
                    signed_at: time(row, 2)?,
                })
            },
        )
    }
}

fn signed(value: u64) -> Result<i64> {
    i64::try_from(value).map_err(|_| BackendError::InvalidValue)
}

fn unsigned(value: i64) -> Result<u64> {
    u64::try_from(value).map_err(|_| BackendError::DatasetDamaged)
}

fn encoding_code(encoding: SourceEncoding) -> &'static str {
    match encoding {
        SourceEncoding::Cp1252 => "cp1252",
        SourceEncoding::Utf16Le => "utf16le",
        SourceEncoding::Utf8 => "utf8",
    }
}

fn encoding_of(code: &str) -> Result<SourceEncoding> {
    [
        SourceEncoding::Cp1252,
        SourceEncoding::Utf16Le,
        SourceEncoding::Utf8,
    ]
    .into_iter()
    .find(|encoding| encoding_code(*encoding) == code)
    .ok_or(BackendError::DatasetDamaged)
}

fn skip_code(reason: MigrationSkipReason) -> &'static str {
    match reason {
        MigrationSkipReason::MailCredential => "mail_credential",
        MigrationSkipReason::FtpCredential => "ftp_credential",
        MigrationSkipReason::AccessPolicy => "access_policy",
    }
}

fn skip_reason(code: &str) -> std::result::Result<MigrationSkipReason, ()> {
    [
        MigrationSkipReason::MailCredential,
        MigrationSkipReason::FtpCredential,
        MigrationSkipReason::AccessPolicy,
    ]
    .into_iter()
    .find(|reason| skip_code(*reason) == code)
    .ok_or(())
}

fn decision_code(decision: Signoff) -> &'static str {
    match decision {
        Signoff::Accept => "accepted",
        Signoff::Reject => "rejected",
    }
}

fn decision_of(code: &str) -> std::result::Result<Signoff, ()> {
    [Signoff::Accept, Signoff::Reject]
        .into_iter()
        .find(|decision| decision_code(*decision) == code)
        .ok_or(())
}
