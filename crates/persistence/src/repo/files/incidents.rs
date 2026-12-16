//! Integrity incidents, listed newest first: the keyset key of a page is the
//! detection time, ties broken by id.

use rusqlite::{Row, named_params, params};
use wl_application::{
    files::{IncidentResolution, IncidentTx, StoredIncident, StoredSubject},
    query::Keyset,
};
use wl_backend_api::{BackendError, FileEntryId, IncidentId, IncidentQuery, Result};
use wl_domain::UtcTimestamp;

use crate::{
    SqliteBusinessTx,
    repo::row::{Word, column, id, optional_time, stored, time},
};

const SELECT: &str = "SELECT id, subject_kind, subject_id, expected_sha256, observed_sha256,
    detected_at, resolved_at, resolution FROM fs_incident";

/// `subject_kind` and `subject_id`; a blob is named by its expected digest.
fn subject_columns(subject: &StoredSubject, expected: &str) -> (&'static str, String) {
    match subject {
        StoredSubject::Blob => ("blob", expected.to_owned()),
        StoredSubject::FileEntry(entry) => ("fs_entry", entry.0.to_string()),
    }
}

impl IncidentTx for SqliteBusinessTx<'_> {
    fn list_incidents(
        &mut self,
        query: &IncidentQuery,
        after: Option<&Keyset>,
        limit: u16,
    ) -> Result<Vec<StoredIncident>> {
        let list = format!(
            "{SELECT} WHERE (:after_key IS NULL OR (detected_at, id) < (:after_key, :after_id))
                AND (NOT :open_only OR resolved_at IS NULL)
                ORDER BY detected_at DESC, id DESC LIMIT :limit"
        );
        self.fetch_all(
            &list,
            named_params! {
                ":after_key": after.map(|after| after.key.as_str()),
                ":after_id": after.map(|after| after.id.to_string()),
                ":open_only": query.open_only,
                ":limit": limit,
            },
            read_incident,
        )
    }

    fn open_incident(
        &mut self,
        subject: &StoredSubject,
        expected_sha256: &str,
    ) -> Result<Option<StoredIncident>> {
        let (kind, id) = subject_columns(subject, expected_sha256);
        let query = format!(
            "{SELECT} WHERE subject_kind=?1 AND subject_id=?2 AND expected_sha256=?3
                AND resolved_at IS NULL"
        );
        self.fetch_one(&query, params![kind, id, expected_sha256], read_incident)
    }

    fn insert_incident(&mut self, incident: &StoredIncident) -> Result<()> {
        let (kind, subject) = subject_columns(&incident.subject, &incident.expected_sha256);
        self.exec(
            "INSERT INTO fs_incident(id, subject_kind, subject_id, expected_sha256,
                    observed_sha256, detected_at, resolved_at, resolution)
                VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            params![
                incident.id.0.to_string(),
                kind,
                subject,
                incident.expected_sha256,
                incident.observed_sha256,
                incident.detected_at.to_rfc3339(),
                incident.resolved.map(|(at, _)| at.to_rfc3339()),
                incident.resolved.map(|(_, resolution)| resolution.word()),
            ],
        )?;
        Ok(())
    }

    /// Only an open incident can be resolved.
    fn resolve_incident(
        &mut self,
        id: IncidentId,
        at: UtcTimestamp,
        resolution: IncidentResolution,
    ) -> Result<()> {
        self.exec_existing(
            "UPDATE fs_incident SET resolved_at=?2, resolution=?3
                WHERE id=?1 AND resolved_at IS NULL",
            params![id.0.to_string(), at.to_rfc3339(), resolution.word()],
        )
    }
}

fn read_incident(row: &Row<'_>) -> Result<StoredIncident> {
    let subject = match column::<String>(row, 1)?.as_str() {
        "blob" => StoredSubject::Blob,
        "fs_entry" => StoredSubject::FileEntry(FileEntryId(stored(
            &column::<String>(row, 2)?,
            wl_domain::RecordId::parse,
        )?)),
        _ => return Err(BackendError::DatasetDamaged),
    };
    let resolution = column::<Option<String>>(row, 7)?
        .map(|text| IncidentResolution::from_word(&text))
        .transpose()?;
    Ok(StoredIncident {
        id: IncidentId(id(row, 0)?),
        subject,
        expected_sha256: column(row, 3)?,
        observed_sha256: column(row, 4)?,
        detected_at: time(row, 5)?,
        resolved: optional_time(row, 6)?.zip(resolution),
    })
}
