//! The proposal repository of schema 7: `act_proposal` and
//! `act_proposal_target` behind the application's `ProposalStore` port.
//!
//! Every write is one immediate transaction, so a proposal row, its targets, its
//! audit row and, for an execution, the business write commit or roll back as
//! one. The schema's triggers keep what was prepared frozen and closed rows
//! closed; the checks here refuse the same moves earlier, with a typed error.
//!
//! Conventions that callers rely on:
//! - a new proposal is stored at revision 1 and every write adds 1;
//! - `audit_event_id` is the integer `audit_event.seq` of the execution event. An
//!   [`AuditEventId`] carries it in the low eight bytes, big-endian, the high
//!   eight being zero; any other value is refused;
//! - rows are listed oldest first, by `created_at` then id, and the cursor is the
//!   keyset codec of `wl_application::query`.

use rusqlite::{Row, params};
use wl_application::proposals::{NewProposal, ProposalRecord, ProposalStore, StateChange};
use wl_application::query::{Keyset, decode_cursor, encode_cursor};
use wl_application::{AuditEntry, BusinessStore, BusinessTx};
use wl_backend_api::{
    AuditEventId, BackendError, ErrorCode, IdempotencyKey, OperationId, Page, ProposalId,
    ProposalQuery, ProposalResult, RecordRevision, Result, RuleViolation,
};
use wl_domain::proposal::{self, ProposalState};
use wl_domain::{ExternalInterface, RecordId, UtcTimestamp};

use super::row::{column, id, optional_time, record_kind, stored, time};
use crate::{SqliteBusinessStore, SqliteBusinessTx};

const COLUMNS: &str = "id, kind, payload, payload_sha256, plan, plan_sha256, source,
    source_policy_revision, origin_instance, note, idempotency_key, state, state_reason,
    last_failure, created_at, expires_at, reviewed_at, executed_at, result, audit_event_id,
    revision";

const INVALID_TRANSITION: BackendError = BackendError::Rule(RuleViolation::InvalidTransition);

impl ProposalStore for SqliteBusinessStore {
    fn insert(&self, new: &NewProposal, audit: AuditEntry) -> Result<ProposalRecord> {
        self.write(|tx| {
            if find_by_key(tx, &new.idempotency_key)?.is_some() {
                return Err(BackendError::IdempotencyMismatch);
            }
            tx.append_audit(audit)?;
            insert_rows(tx, new)?;
            load(tx, new.id)
        })
    }

    fn get(&self, id: ProposalId) -> Result<ProposalRecord> {
        self.read(|tx| load(tx, id))
    }

    fn find_by_key(&self, key: &IdempotencyKey) -> Result<Option<ProposalRecord>> {
        self.read(|tx| find_by_key(tx, key))
    }

    fn list(&self, query: &ProposalQuery) -> Result<Page<ProposalRecord>> {
        self.read(|tx| list(tx, query))
    }

    fn transition(
        &self,
        id: ProposalId,
        expected_revision: i64,
        change: &StateChange,
        audit: Option<AuditEntry>,
    ) -> Result<ProposalRecord> {
        self.write(|tx| {
            let current = load_checked(tx, id, expected_revision)?;
            check_change(current.state, change)?;
            if let Some(audit) = audit {
                tx.append_audit(audit)?;
            }
            apply_change(tx, id, expected_revision, change)?;
            load(tx, id)
        })
    }

    fn record_failure(
        &self,
        id: ProposalId,
        expected_revision: i64,
        failure: &ErrorCode,
    ) -> Result<ProposalRecord> {
        self.write(|tx| {
            load_checked(tx, id, expected_revision)?;
            let changed = tx.exec(
                "UPDATE act_proposal SET last_failure=?1, revision=revision+1
                    WHERE id=?2 AND revision=?3",
                params![failure.0, id.0.to_string(), expected_revision],
            );
            expect_one(changed?)?;
            load(tx, id)
        })
    }

    fn mark_executed_in_tx(
        &self,
        id: ProposalId,
        expected_revision: i64,
        executed_at: UtcTimestamp,
        run: &mut dyn FnMut(&mut dyn BusinessTx) -> Result<ProposalResult>,
    ) -> Result<ProposalRecord> {
        self.write(|tx| {
            let current = load_checked(tx, id, expected_revision)?;
            proposal::transition(current.state, ProposalState::Executed)
                .map_err(|_| INVALID_TRANSITION)?;
            let result = run(&mut *tx)?;
            let text = serde_json::to_string(&result).map_err(|_| BackendError::Storage)?;
            let changed = tx.exec(
                "UPDATE act_proposal SET state='executed', executed_at=?1, result=?2,
                    audit_event_id=?3, revision=revision+1 WHERE id=?4 AND revision=?5",
                params![
                    executed_at.to_rfc3339(),
                    text,
                    audit_seq(result.audit_event)?,
                    id.0.to_string(),
                    expected_revision
                ],
            );
            expect_one(changed?)?;
            load(tx, id)
        })
    }
}

fn insert_rows(tx: &SqliteBusinessTx<'_>, new: &NewProposal) -> Result<()> {
    let proposal_id = new.id.0.to_string();
    tx.exec(
        "INSERT INTO act_proposal(id, kind, payload, payload_sha256, plan, plan_sha256, source,
            source_policy_revision, origin_instance, note, idempotency_key, state, created_at,
            expires_at, revision)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, 'prepared', ?12, ?13, 1)",
        params![
            proposal_id,
            new.kind.code(),
            new.payload,
            new.payload_sha256,
            new.plan,
            new.plan_sha256,
            new.source.as_str(),
            new.source_policy_revision,
            new.origin_instance,
            new.note,
            new.idempotency_key.0,
            new.created_at.to_rfc3339(),
            new.expires_at.to_rfc3339(),
        ],
    )?;
    for (seq, target) in new.targets.iter().enumerate() {
        let seq = i64::try_from(seq).map_err(|_| BackendError::InvalidValue)?;
        tx.exec(
            "INSERT INTO act_proposal_target(proposal_id, seq, record_kind, record_id,
                expected_revision) VALUES (?1, ?2, ?3, ?4, ?5)",
            params![
                proposal_id,
                seq,
                target.kind.code(),
                target.id.to_string(),
                target.revision
            ],
        )?;
    }
    Ok(())
}

/// The move must be on the transition table, never to `executed` (only
/// [`ProposalStore::mark_executed_in_tx`] stores a result), and carry a reason
/// exactly when it goes stale.
fn check_change(from: ProposalState, change: &StateChange) -> Result<()> {
    if change.to == ProposalState::Executed {
        return Err(INVALID_TRANSITION);
    }
    proposal::transition(from, change.to).map_err(|_| INVALID_TRANSITION)?;
    match (change.to, change.reason) {
        (ProposalState::Stale, Some(_)) => Ok(()),
        (ProposalState::Stale, None) | (_, Some(_)) => Err(BackendError::InvalidValue),
        (_, None) => Ok(()),
    }
}

fn apply_change(
    tx: &SqliteBusinessTx<'_>,
    id: ProposalId,
    expected_revision: i64,
    change: &StateChange,
) -> Result<()> {
    let reviewed = matches!(change.to, ProposalState::Approved | ProposalState::Rejected)
        .then(|| change.at.to_rfc3339());
    let changed = tx.exec(
        "UPDATE act_proposal SET state=?1, state_reason=?2,
            reviewed_at=COALESCE(?3, reviewed_at), revision=revision+1
            WHERE id=?4 AND revision=?5",
        params![
            change.to.as_str(),
            change.reason.map(|reason| reason.as_str()),
            reviewed,
            id.0.to_string(),
            expected_revision
        ],
    );
    expect_one(changed?)
}

/// A write that matched no row lost a race inside the transaction.
fn expect_one(changed: usize) -> Result<()> {
    match changed {
        1 => Ok(()),
        _ => Err(BackendError::Conflict),
    }
}

fn load_checked(
    tx: &SqliteBusinessTx<'_>,
    id: ProposalId,
    expected_revision: i64,
) -> Result<ProposalRecord> {
    let current = load(tx, id)?;
    if current.revision == expected_revision {
        Ok(current)
    } else {
        Err(BackendError::Conflict)
    }
}

fn load(tx: &SqliteBusinessTx<'_>, id: ProposalId) -> Result<ProposalRecord> {
    let sql = format!("SELECT {COLUMNS} FROM act_proposal WHERE id=?1");
    tx.fetch_one(&sql, [id.0.to_string()], read_record)?
        .map(|record| with_targets(tx, record))
        .transpose()?
        .ok_or(BackendError::NotFound)
}

fn find_by_key(tx: &SqliteBusinessTx<'_>, key: &IdempotencyKey) -> Result<Option<ProposalRecord>> {
    let sql = format!("SELECT {COLUMNS} FROM act_proposal WHERE idempotency_key=?1");
    tx.fetch_one(&sql, [&key.0], read_record)?
        .map(|record| with_targets(tx, record))
        .transpose()
}

fn list(tx: &SqliteBusinessTx<'_>, query: &ProposalQuery) -> Result<Page<ProposalRecord>> {
    let limit = usize::from(query.page.limit()?);
    let after = query
        .page
        .cursor
        .as_ref()
        .map(|cursor| decode_cursor(OperationId::ProposalList, cursor))
        .transpose()?;
    let (after_time, after_id) = match &after {
        Some(position) => (Some(position.key.clone()), Some(position.id.to_string())),
        None => (None, None),
    };
    let sql = format!(
        "SELECT {COLUMNS} FROM act_proposal
            WHERE (?1 IS NULL OR state=?1) AND (?2 IS NULL OR source=?2)
              AND (?3 IS NULL OR created_at>?3 OR (created_at=?3 AND id>?4))
            ORDER BY created_at, id LIMIT ?5"
    );
    let fetch = i64::try_from(limit + 1).map_err(|_| BackendError::InvalidValue)?;
    let mut rows = tx.fetch_all(
        &sql,
        params![
            query.state.map(ProposalState::as_str),
            query.source.map(ExternalInterface::as_str),
            after_time,
            after_id,
            fetch
        ],
        read_record,
    )?;
    let more = rows.len() > limit;
    rows.truncate(limit);
    let next = match (more, rows.last()) {
        (true, Some(last)) => Some(encode_cursor(
            OperationId::ProposalList,
            &Keyset {
                key: last.prepared.created_at.to_rfc3339(),
                id: last.prepared.id.0,
            },
        )?),
        _ => None,
    };
    let rows = rows
        .into_iter()
        .map(|record| with_targets(tx, record))
        .collect::<Result<_>>()?;
    Ok(Page {
        rows,
        next,
        total: None,
    })
}

fn with_targets(tx: &SqliteBusinessTx<'_>, mut record: ProposalRecord) -> Result<ProposalRecord> {
    record.prepared.targets = tx.fetch_all(
        "SELECT record_kind, record_id, expected_revision FROM act_proposal_target
            WHERE proposal_id=?1 ORDER BY seq",
        [record.prepared.id.0.to_string()],
        |row| {
            Ok(RecordRevision {
                kind: record_kind(row, 0)?,
                id: id(row, 1)?,
                revision: column::<Option<i64>>(row, 2)?.ok_or(BackendError::DatasetDamaged)?,
            })
        },
    )?;
    Ok(record)
}

/// A row without its targets, which [`with_targets`] adds.
fn read_record(row: &Row<'_>) -> Result<ProposalRecord> {
    let kind: String = column(row, 1)?;
    let source: String = column(row, 6)?;
    Ok(ProposalRecord {
        prepared: NewProposal {
            id: ProposalId(id(row, 0)?),
            kind: *OperationId::ALL
                .iter()
                .find(|operation| operation.code() == kind)
                .ok_or(BackendError::DatasetDamaged)?,
            payload: column(row, 2)?,
            payload_sha256: column(row, 3)?,
            plan: column(row, 4)?,
            plan_sha256: column(row, 5)?,
            source: word(&source)?,
            source_policy_revision: column(row, 7)?,
            origin_instance: column(row, 8)?,
            note: column(row, 9)?,
            idempotency_key: IdempotencyKey(column(row, 10)?),
            created_at: time(row, 14)?,
            expires_at: time(row, 15)?,
            targets: Vec::new(),
        },
        state: word(&column::<String>(row, 11)?)?,
        reason: column::<Option<String>>(row, 12)?
            .map(|text| word(&text))
            .transpose()?,
        last_failure: column::<Option<String>>(row, 13)?.map(ErrorCode),
        reviewed_at: optional_time(row, 16)?,
        executed_at: optional_time(row, 17)?,
        result: column(row, 18)?,
        audit_event: column::<Option<i64>>(row, 19)?
            .map(audit_event)
            .transpose()?,
        revision: column(row, 20)?,
    })
}

/// A closed word of the schema, read through its serde name.
fn word<T: serde::de::DeserializeOwned>(text: &str) -> Result<T> {
    stored(text, |text| {
        serde_json::from_value(serde_json::Value::String(text.to_owned()))
    })
}

fn audit_event(seq: i64) -> Result<AuditEventId> {
    let seq = u64::try_from(seq).map_err(|_| BackendError::DatasetDamaged)?;
    let mut bytes = [0_u8; 16];
    bytes[8..].copy_from_slice(&seq.to_be_bytes());
    Ok(AuditEventId(RecordId::from_bytes(bytes)))
}

fn audit_seq(event: AuditEventId) -> Result<i64> {
    let bytes = event.0.to_string();
    let value = u128::from_str_radix(&bytes, 16).map_err(|_| BackendError::InvalidValue)?;
    let low = u64::try_from(value).map_err(|_| BackendError::InvalidValue)?;
    i64::try_from(low).map_err(|_| BackendError::InvalidValue)
}
