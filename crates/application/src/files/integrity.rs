//! Incidents, the orphan sweep and what a backup will miss.

use wl_backend_api::{
    FileEntryId, FileState, IncidentQuery, IncidentSubject, IncidentView, OperationId, Page,
    RecoveryRoute, Result, SweepReport,
};

use super::folders::{self, Done, FilePorts, dataset_subject, require_idle};
use super::{FileEntryTx, IncidentTx, StoredIncident, StoredSubject};
use crate::documents::BlobTx;
use crate::query::{Keyset, decode_row_cursor, encode_row_cursor};
use crate::runner::UseCase;
use crate::{AccessGate, BusinessStore, Fingerprinter, ProfileLock};

/// How long an unreferenced blob is kept, so that one being written is safe.
const ORPHAN_AGE_MILLIS: i64 = 24 * 60 * 60 * 1000;

fn incident_view(tx: &mut impl FileEntryTx, incident: &StoredIncident) -> Result<IncidentView> {
    let (subject, recovery) = match incident.subject {
        StoredSubject::Blob => (IncidentSubject::Blob, RecoveryRoute::RestoreArchive),
        StoredSubject::FileEntry(id) => {
            let managed = tx
                .file_entry(id)?
                .is_none_or(|entry| folders::is_managed(&entry.location));
            let recovery = if managed {
                RecoveryRoute::RestoreWorkingCopy
            } else {
                RecoveryRoute::Relink
            };
            (IncidentSubject::FileEntry(id), recovery)
        }
    };
    Ok(IncidentView {
        id: incident.id,
        subject,
        expected_sha256: incident.expected_sha256.clone(),
        observed_sha256: incident.observed_sha256.clone(),
        detected_at: incident.detected_at,
        resolved_at: incident.resolved.map(|(at, _)| at),
        recovery,
    })
}

/// Incidents, newest first.
pub fn incidents<S, L, G, F>(
    runner: &UseCase<S, L, G, F>,
    query: &IncidentQuery,
) -> Result<Page<IncidentView>>
where
    S: BusinessStore,
    L: ProfileLock,
    G: AccessGate,
    F: Fingerprinter,
{
    let op = OperationId::FileIncidentList;
    let limit = query.page.limit()?;
    let after = query
        .page
        .cursor
        .as_ref()
        .map(|cursor| decode_row_cursor(op, cursor, |_| Ok(None)))
        .transpose()?;
    runner.read(op, |tx, _| {
        let mut found = tx.list_incidents(query, after.as_ref(), limit + 1)?;
        let more = found.len() > usize::from(limit);
        found.truncate(usize::from(limit));
        let next = found
            .last()
            .filter(|_| more)
            .map(|last| {
                let keyset = Keyset {
                    key: last.detected_at.to_rfc3339(),
                    id: last.id.0,
                };
                encode_row_cursor(op, &keyset)
            })
            .transpose()?;
        let rows = found
            .iter()
            .map(|incident| incident_view(tx, incident))
            .collect::<Result<_>>()?;
        Ok(Page {
            rows,
            next,
            total: None,
        })
    })
}

/// Removes stored content that no row names and that is older than a day.
pub fn sweep_orphans<S, L, G, F, Fs, C>(
    runner: &UseCase<S, L, G, F>,
    ports: &FilePorts<'_, Fs, C>,
) -> Result<SweepReport>
where
    S: BusinessStore,
    L: ProfileLock,
    G: AccessGate,
    F: Fingerprinter,
{
    // Inside the writer's transaction, so that no row can name a blob between
    // the look and the removal.
    let done = runner.write(OperationId::FilesSweepOrphans, &[], |tx, ctx| {
        require_idle(tx)?;
        let mut report = SweepReport {
            removed: 0,
            bytes: 0,
        };
        let Some(cutoff) = ctx.now.checked_add_millis(-ORPHAN_AGE_MILLIS) else {
            return Ok(Done::new(report, dataset_subject(tx, "blob_sweep")?));
        };
        for blob in ports.blobs.stored_before(cutoff)? {
            if tx.blob(&blob.sha256)?.is_none() {
                ports.blobs.remove(&blob.sha256)?;
                report.removed += 1;
                report.bytes += blob.byte_len;
            }
        }
        Ok(Done::new(report, dataset_subject(tx, "blob_sweep")?))
    })?;
    Ok(done.value)
}

/// The linked files selected for backup whose source is gone, for the report of
/// a backup run.
pub fn linked_content_missing(tx: &mut impl FileEntryTx) -> Result<Vec<FileEntryId>> {
    Ok(tx
        .live_file_entries(None)?
        .into_iter()
        .filter(|entry| entry.include_content && entry.state == FileState::Missing)
        .map(|entry| entry.id)
        .collect())
}
