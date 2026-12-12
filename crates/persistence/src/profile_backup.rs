//! The backup settings, destinations, runs and maintenance log of the profile
//! registry. The statements here run inside the registry's own connections.

use std::path::PathBuf;

use rusqlite::{Connection, OptionalExtension, Row, Transaction, params};
use wl_application::{
    AuditSeq, CopyRecord, CopyState, DestinationRecord, MaintenanceEntry, NewDestination,
    RunRecord, RunState, SettingsChange,
};
use wl_backend_api::{
    BackendError, BackupRunId, BackupSettingsView, BackupTrigger, CopyFailure, DestinationId,
    DestinationKind, EncryptionSetting, OnboardingState, PathRejection, Result, RetentionPolicy,
    RunOutcome,
};
use wl_domain::{RecordId, UtcTimestamp};

use crate::error::sql;

const INTERVAL_HOURS: std::ops::RangeInclusive<u16> = 1..=168;
/// The reason stored for a failed copy that retention found absent or altered.
const MISSING_OR_CHANGED: &str = "MISSING_OR_CHANGED";

/// Refuses a change that no registry could hold, before one is created.
pub(crate) fn check_change(change: &SettingsChange) -> Result<()> {
    match change {
        SettingsChange::IntervalHours(hours) if !INTERVAL_HOURS.contains(hours) => {
            Err(BackendError::InvalidValue)
        }
        _ => Ok(()),
    }
}

pub(crate) fn settings(database: &Connection) -> Result<BackupSettingsView> {
    let row = database
        .query_row(
            "SELECT encryption, recipient, interval_hours, keep_daily, keep_weekly,
                keep_monthly, onboarding, revision FROM backup_settings WHERE id=1",
            [],
            |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get(1)?,
                    row.get(2)?,
                    RetentionPolicy {
                        daily: row.get(3)?,
                        weekly: row.get(4)?,
                        monthly: row.get(5)?,
                    },
                    row.get::<_, String>(6)?,
                    row.get(7)?,
                ))
            },
        )
        .optional()
        .map_err(sql)?;
    let Some((encryption, recipient, interval_hours, retention, onboarding, revision)) = row else {
        return Ok(BackupSettingsView::default());
    };
    Ok(BackupSettingsView {
        encryption: match encryption.as_str() {
            "unset" => EncryptionSetting::Unset,
            "recipient" => EncryptionSetting::Recipient,
            "plaintext" => EncryptionSetting::PlaintextAcknowledged,
            _ => return Err(BackendError::DatasetDamaged),
        },
        recipient,
        interval_hours,
        retention,
        onboarding: match onboarding.as_str() {
            "not_started" => OnboardingState::NotStarted,
            "deferred" => OnboardingState::Deferred,
            "configured" => OnboardingState::Configured,
            _ => return Err(BackendError::DatasetDamaged),
        },
        revision,
    })
}

pub(crate) fn update_settings(
    transaction: &Transaction<'_>,
    change: &SettingsChange,
    expected_revision: i64,
) -> Result<BackupSettingsView> {
    if settings(transaction)?.revision != expected_revision {
        return Err(BackendError::Conflict);
    }
    transaction
        .execute(
            "INSERT INTO backup_settings(id, encryption, onboarding, revision)
                VALUES (1, 'unset', 'not_started', 0) ON CONFLICT(id) DO NOTHING",
            [],
        )
        .map_err(sql)?;
    apply(transaction, change)?;
    transaction
        .execute(
            "UPDATE backup_settings SET revision = revision + 1 WHERE id=1",
            [],
        )
        .map_err(sql)?;
    settings(transaction)
}

fn apply(transaction: &Transaction<'_>, change: &SettingsChange) -> Result<()> {
    match change {
        SettingsChange::Recipient(recipient) => transaction.execute(
            "UPDATE backup_settings SET encryption='recipient', recipient=?1,
                plaintext_acknowledged_at=NULL WHERE id=1",
            [recipient],
        ),
        SettingsChange::Plaintext { acknowledged_at } => transaction.execute(
            "UPDATE backup_settings SET encryption='plaintext', recipient=NULL,
                plaintext_acknowledged_at=?1 WHERE id=1",
            [acknowledged_at.to_rfc3339()],
        ),
        SettingsChange::IntervalHours(hours) => transaction.execute(
            "UPDATE backup_settings SET interval_hours=?1 WHERE id=1",
            [hours],
        ),
        SettingsChange::Onboarding(state) => transaction.execute(
            "UPDATE backup_settings SET onboarding=?1 WHERE id=1",
            [onboarding_code(*state)],
        ),
    }
    .map_err(sql)?;
    Ok(())
}

pub(crate) fn destinations(database: &Connection) -> Result<Vec<DestinationRecord>> {
    let mut statement = database
        .prepare(
            "SELECT id, label, path, kind, added_at, revision FROM backup_destination
                WHERE removed_at IS NULL ORDER BY added_at, rowid",
        )
        .map_err(sql)?;
    let rows = statement
        .query_map([], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get(1)?,
                row.get::<_, String>(2)?,
                row.get::<_, String>(3)?,
                row.get::<_, String>(4)?,
                row.get(5)?,
            ))
        })
        .map_err(sql)?;
    rows.map(|row| {
        let (id, label, path, kind, added_at, revision) = row.map_err(sql)?;
        Ok(DestinationRecord {
            id: DestinationId(record_id(&id)?),
            label,
            path: PathBuf::from(path),
            kind: match kind.as_str() {
                "local" => DestinationKind::Local,
                "external" => DestinationKind::External,
                "synced" => DestinationKind::Synced,
                _ => return Err(BackendError::DatasetDamaged),
            },
            added_at: timestamp(&added_at)?,
            revision,
        })
    })
    .collect()
}

pub(crate) fn add_destination(
    transaction: &Transaction<'_>,
    destination: NewDestination,
) -> Result<DestinationRecord> {
    let path = destination
        .path
        .to_str()
        .ok_or(BackendError::InvalidValue)?;
    let taken: bool = transaction
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM backup_destination
                WHERE path=?1 AND removed_at IS NULL)",
            [path],
            |row| row.get(0),
        )
        .map_err(sql)?;
    if taken {
        return Err(BackendError::DestinationRejected(PathRejection::Duplicate));
    }
    transaction
        .execute(
            "INSERT INTO backup_destination(id, label, path, kind, added_at, revision)
                VALUES (?1, ?2, ?3, ?4, ?5, 0)",
            params![
                destination.id.0.to_string(),
                destination.label,
                path,
                kind_code(destination.kind),
                destination.added_at.to_rfc3339(),
            ],
        )
        .map_err(sql)?;
    Ok(DestinationRecord {
        id: destination.id,
        label: destination.label,
        path: destination.path,
        kind: destination.kind,
        added_at: destination.added_at,
        revision: 0,
    })
}

pub(crate) fn remove_destination(
    transaction: &Transaction<'_>,
    id: DestinationId,
    expected_revision: i64,
    removed_at: UtcTimestamp,
) -> Result<()> {
    let id = id.0.to_string();
    let revision: i64 = transaction
        .query_row(
            "SELECT revision FROM backup_destination WHERE id=?1 AND removed_at IS NULL",
            [&id],
            |row| row.get(0),
        )
        .optional()
        .map_err(sql)?
        .ok_or(BackendError::InvalidValue)?;
    if revision != expected_revision {
        return Err(BackendError::Conflict);
    }
    transaction
        .execute(
            "UPDATE backup_destination SET removed_at=?2, revision=revision+1 WHERE id=?1",
            [id, removed_at.to_rfc3339()],
        )
        .map_err(sql)?;
    Ok(())
}

/// What started a run is fixed by its first record; later ones update the rest.
pub(crate) fn record_run(transaction: &Transaction<'_>, run: &RunRecord) -> Result<()> {
    let (finished_at, outcome) = match run.state {
        RunState::Running => (None, "running"),
        RunState::Finished { at, outcome } => (Some(at.to_rfc3339()), outcome_code(outcome)),
    };
    transaction
        .execute(
            "INSERT INTO backup_run(id, trigger, started_at, finished_at, outcome, instance_id,
                audit_seq, plaintext_sha256, ciphertext_sha256, reason_code)
                VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)
                ON CONFLICT(id) DO UPDATE SET finished_at = excluded.finished_at,
                    outcome = excluded.outcome, audit_seq = excluded.audit_seq,
                    plaintext_sha256 = excluded.plaintext_sha256,
                    ciphertext_sha256 = excluded.ciphertext_sha256,
                    reason_code = excluded.reason_code",
            params![
                run.id.0.to_string(),
                trigger_code(run.trigger),
                run.started_at.to_rfc3339(),
                finished_at,
                outcome,
                run.instance.to_string(),
                run.audit_seq.map(|seq| seq.0),
                run.plaintext_sha256,
                run.ciphertext_sha256,
                run.reason_code,
            ],
        )
        .map_err(sql)?;
    run.copies
        .iter()
        .try_for_each(|(destination, copy)| record_copy(transaction, *destination, copy))
}

fn record_copy(
    transaction: &Transaction<'_>,
    destination: DestinationId,
    copy: &CopyRecord,
) -> Result<()> {
    let (status, reason) = state_codes(copy.state);
    let bytes = copy
        .bytes
        .map(i64::try_from)
        .transpose()
        .map_err(|_| BackendError::InvalidValue)?;
    transaction
        .execute(
            "INSERT INTO backup_copy(run_id, destination_id, status, file_name, bytes, sha256,
                verified_at, reason_code) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)
                ON CONFLICT(run_id, destination_id) DO UPDATE SET status = excluded.status,
                    file_name = excluded.file_name, bytes = excluded.bytes,
                    sha256 = excluded.sha256, verified_at = excluded.verified_at,
                    reason_code = excluded.reason_code",
            params![
                copy.run.0.to_string(),
                destination.0.to_string(),
                status,
                copy.file_name,
                bytes,
                copy.sha256,
                copy.verified_at.map(UtcTimestamp::to_rfc3339),
                reason,
            ],
        )
        .map_err(sql)?;
    Ok(())
}

pub(crate) fn runs(database: &Connection) -> Result<Vec<RunRecord>> {
    let mut statement = database
        .prepare(
            "SELECT id, trigger, started_at, finished_at, outcome, instance_id, audit_seq,
                plaintext_sha256, ciphertext_sha256, reason_code FROM backup_run ORDER BY rowid",
        )
        .map_err(sql)?;
    let rows = statement
        .query_map([], |row| {
            let finished_at: Option<String> = row.get(3)?;
            let audit_seq: Option<i64> = row.get(6)?;
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, String>(2)?,
                finished_at,
                row.get::<_, String>(4)?,
                row.get::<_, String>(5)?,
                audit_seq,
                row.get(7)?,
                row.get(8)?,
                row.get(9)?,
            ))
        })
        .map_err(sql)?;
    rows.map(|row| {
        let (
            id,
            trigger,
            started_at,
            finished_at,
            outcome,
            instance,
            audit_seq,
            plaintext_sha256,
            ciphertext_sha256,
            reason_code,
        ) = row.map_err(sql)?;
        Ok(RunRecord {
            id: BackupRunId(record_id(&id)?),
            trigger: trigger_from(&trigger)?,
            started_at: timestamp(&started_at)?,
            state: run_state(finished_at.as_deref(), &outcome)?,
            instance: record_id(&instance)?,
            audit_seq: audit_seq.map(AuditSeq),
            plaintext_sha256,
            ciphertext_sha256,
            reason_code,
            copies: run_copies(database, &id)?,
        })
    })
    .collect()
}

fn run_copies(database: &Connection, run: &str) -> Result<Vec<(DestinationId, CopyRecord)>> {
    let mut statement = database
        .prepare(
            "SELECT run_id, file_name, status, reason_code, bytes, sha256, verified_at,
                destination_id FROM backup_copy WHERE run_id=?1 ORDER BY rowid",
        )
        .map_err(sql)?;
    let rows = statement
        .query_map([run], |row| Ok((copy_row(row)?, row.get::<_, String>(7)?)))
        .map_err(sql)?;
    rows.map(|row| {
        let (copy, destination) = row.map_err(sql)?;
        Ok((DestinationId(record_id(&destination)?), copy_record(copy)?))
    })
    .collect()
}

fn trigger_from(code: &str) -> Result<BackupTrigger> {
    [
        BackupTrigger::Manual,
        BackupTrigger::Scheduled,
        BackupTrigger::StartupOverdue,
        BackupTrigger::PreOperation,
    ]
    .into_iter()
    .find(|trigger| trigger_code(*trigger) == code)
    .ok_or(BackendError::DatasetDamaged)
}

fn run_state(finished_at: Option<&str>, outcome: &str) -> Result<RunState> {
    let Some(finished_at) = finished_at else {
        return match outcome {
            "running" => Ok(RunState::Running),
            _ => Err(BackendError::DatasetDamaged),
        };
    };
    let outcome = [
        RunOutcome::Succeeded,
        RunOutcome::Partial,
        RunOutcome::Failed,
    ]
    .into_iter()
    .find(|known| outcome_code(*known) == outcome)
    .ok_or(BackendError::DatasetDamaged)?;
    Ok(RunState::Finished {
        at: timestamp(finished_at)?,
        outcome,
    })
}

pub(crate) fn copies(database: &Connection, destination: DestinationId) -> Result<Vec<CopyRecord>> {
    let mut statement = database
        .prepare(
            "SELECT c.run_id, c.file_name, c.status, c.reason_code, c.bytes, c.sha256,
                c.verified_at
                FROM backup_copy c JOIN backup_run r ON r.id = c.run_id
                WHERE c.destination_id=?1 ORDER BY r.started_at, r.rowid",
        )
        .map_err(sql)?;
    let rows = statement
        .query_map([destination.0.to_string()], copy_row)
        .map_err(sql)?;
    rows.map(|row| copy_record(row.map_err(sql)?)).collect()
}

type CopyRow = (
    String,
    String,
    String,
    Option<String>,
    Option<i64>,
    Option<String>,
    Option<String>,
);

fn copy_row(row: &Row<'_>) -> rusqlite::Result<CopyRow> {
    Ok((
        row.get(0)?,
        row.get(1)?,
        row.get(2)?,
        row.get(3)?,
        row.get(4)?,
        row.get(5)?,
        row.get(6)?,
    ))
}

fn copy_record(row: CopyRow) -> Result<CopyRecord> {
    let (run, file_name, status, reason, bytes, sha256, verified_at) = row;
    Ok(CopyRecord {
        run: BackupRunId(record_id(&run)?),
        file_name,
        state: copy_state(&status, reason.as_deref())?,
        bytes: bytes
            .map(u64::try_from)
            .transpose()
            .map_err(|_| BackendError::DatasetDamaged)?,
        sha256,
        verified_at: verified_at.as_deref().map(timestamp).transpose()?,
    })
}

pub(crate) fn log(transaction: &Transaction<'_>, entry: MaintenanceEntry) -> Result<()> {
    transaction
        .execute(
            "INSERT INTO maintenance_log(occurred_at, operation, outcome, instance_id, detail_code)
                VALUES (?1, ?2, ?3, ?4, ?5)",
            params![
                entry.occurred_at.to_rfc3339(),
                entry.operation,
                entry.outcome.code(),
                entry.instance.map(|instance| instance.to_string()),
                entry.detail_code,
            ],
        )
        .map_err(sql)?;
    Ok(())
}

fn record_id(text: &str) -> Result<RecordId> {
    RecordId::parse(text).map_err(|_| BackendError::DatasetDamaged)
}

fn timestamp(text: &str) -> Result<UtcTimestamp> {
    UtcTimestamp::parse_rfc3339(text).map_err(|_| BackendError::DatasetDamaged)
}

fn onboarding_code(state: OnboardingState) -> &'static str {
    match state {
        OnboardingState::NotStarted => "not_started",
        OnboardingState::Deferred => "deferred",
        OnboardingState::Configured => "configured",
    }
}

fn kind_code(kind: DestinationKind) -> &'static str {
    match kind {
        DestinationKind::Local => "local",
        DestinationKind::External => "external",
        DestinationKind::Synced => "synced",
    }
}

fn trigger_code(trigger: BackupTrigger) -> &'static str {
    match trigger {
        BackupTrigger::Manual => "manual",
        BackupTrigger::Scheduled => "scheduled",
        BackupTrigger::StartupOverdue => "startup_overdue",
        BackupTrigger::PreOperation => "pre_operation",
    }
}

fn outcome_code(outcome: RunOutcome) -> &'static str {
    match outcome {
        RunOutcome::Succeeded => "succeeded",
        RunOutcome::Partial => "partial",
        RunOutcome::Failed => "failed",
    }
}

/// The `status` and `reason_code` columns of a copy.
fn state_codes(state: CopyState) -> (&'static str, Option<&'static str>) {
    match state {
        CopyState::Pending => ("pending", None),
        CopyState::LocallyVerified => ("locally_verified", None),
        CopyState::Failed(failure) => ("failed", Some(failure_code(failure))),
        CopyState::Pruned => ("pruned", None),
        CopyState::MissingOrChanged => ("failed", Some(MISSING_OR_CHANGED)),
    }
}

fn failure_code(failure: CopyFailure) -> &'static str {
    match failure {
        CopyFailure::DestinationMissing => "DESTINATION_MISSING",
        CopyFailure::PermissionDenied => "PERMISSION_DENIED",
        CopyFailure::DiskFull => "DISK_FULL",
        CopyFailure::VerificationMismatch => "VERIFICATION_MISMATCH",
        CopyFailure::NameCollision => "NAME_COLLISION",
        CopyFailure::Interrupted => "INTERRUPTED",
        CopyFailure::Io => "IO",
    }
}

fn copy_state(status: &str, reason: Option<&str>) -> Result<CopyState> {
    const FAILURES: [CopyFailure; 7] = [
        CopyFailure::DestinationMissing,
        CopyFailure::PermissionDenied,
        CopyFailure::DiskFull,
        CopyFailure::VerificationMismatch,
        CopyFailure::NameCollision,
        CopyFailure::Interrupted,
        CopyFailure::Io,
    ];
    match (status, reason) {
        ("pending", None) => Ok(CopyState::Pending),
        ("locally_verified", None) => Ok(CopyState::LocallyVerified),
        ("pruned", None) => Ok(CopyState::Pruned),
        ("failed", Some(MISSING_OR_CHANGED)) => Ok(CopyState::MissingOrChanged),
        ("failed", Some(reason)) => FAILURES
            .into_iter()
            .find(|failure| failure_code(*failure) == reason)
            .map(CopyState::Failed)
            .ok_or(BackendError::DatasetDamaged),
        _ => Err(BackendError::DatasetDamaged),
    }
}
