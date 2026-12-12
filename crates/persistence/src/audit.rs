use crate::error::sql;
use rusqlite::{Connection, params};
use wl_application::{AuditEntry, AuditSeq};
use wl_backend_api::Result;

/// Appends one audit row in the caller's transaction. The category is derived
/// from the action.
pub(crate) fn append_audit(connection: &Connection, entry: &AuditEntry) -> Result<AuditSeq> {
    connection
        .execute(
            "INSERT INTO audit_event(occurred_at, actor, category, action, subject_kind,
                subject_id, outcome, detail_code) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            params![
                entry.occurred_at.to_rfc3339(),
                entry.actor.code(),
                entry.action.category().code(),
                entry.action.code(),
                entry.subject.map(|subject| subject.kind),
                entry.subject.map(|subject| subject.id.to_string()),
                entry.outcome.code(),
                entry.detail_code,
            ],
        )
        .map_err(sql)?;
    Ok(AuditSeq(connection.last_insert_rowid()))
}
