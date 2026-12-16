//! File entries and their captured versions. Entries are listed in creation
//! order, which with the id is the keyset of a page.

use rusqlite::{Row, named_params, params};
use wl_application::{
    documents::{BlobRef, BlobTx, RecordKey},
    files::{FileEntryTx, Observed, StoredFileEntry, StoredFileVersion, StoredLocation},
    query::Keyset,
};
use wl_backend_api::{BackendError, FileEntryId, FileQuery, FileState, RenditionId, Result};

use super::location::{columns, mode_word, read_location};
use crate::{
    SqliteBusinessTx,
    repo::row::{Word, column, id, optional_id, record_kind, time, word},
};

const SELECT: &str = "SELECT id, owner_kind, owner_id, mode, rel_path, external_path, file_id,
    state, include_content, protected, rendition_id, observed_len, observed_mtime_ns, created_at,
    revision FROM fs_entry";

// The same parameters, in both statements.
const INSERT: &str = "INSERT INTO fs_entry(id, owner_kind, owner_id, mode, rel_path, fold_key,
    external_path, file_id, state, include_content, protected, rendition_id, observed_len,
    observed_mtime_ns, created_at, revision)
    VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16)";

const UPDATE: &str = "UPDATE fs_entry SET owner_kind=?2, owner_id=?3, mode=?4, rel_path=?5,
    fold_key=?6, external_path=?7, file_id=?8, state=?9, include_content=?10, protected=?11,
    rendition_id=?12, observed_len=?13, observed_mtime_ns=?14, created_at=?15, revision=?16
    WHERE id=?1";

impl FileEntryTx for SqliteBusinessTx<'_> {
    fn file_entry(&mut self, id: FileEntryId) -> Result<Option<StoredFileEntry>> {
        let query = format!("{SELECT} WHERE id=?1");
        self.fetch_one(&query, [id.0.to_string()], read_entry)
    }

    /// Removed entries are listed only when the query asks for them.
    fn list_file_entries(
        &mut self,
        query: &FileQuery,
        after: Option<&Keyset>,
        limit: u16,
    ) -> Result<Vec<StoredFileEntry>> {
        let list = format!(
            "{SELECT} WHERE (:after_key IS NULL OR (created_at, id) > (:after_key, :after_id))
                AND (:kind IS NULL OR owner_kind = :kind)
                AND (:owner IS NULL OR owner_id = :owner)
                AND (:mode IS NULL OR mode = :mode)
                AND (state = :state OR (:state IS NULL AND state <> 'removed'))
                ORDER BY created_at, id LIMIT :limit"
        );
        self.fetch_all(
            &list,
            named_params! {
                ":after_key": after.map(|after| after.key.as_str()),
                ":after_id": after.map(|after| after.id.to_string()),
                ":kind": query.record.as_ref().map(|record| record.kind.code()),
                ":owner": query.record.as_ref().map(|record| record.id.to_string()),
                ":mode": query.mode.map(mode_word),
                ":state": query.state.map(Word::word),
                ":limit": limit,
            },
            read_entry,
        )
    }

    fn live_file_entries(&mut self, owner: Option<RecordKey>) -> Result<Vec<StoredFileEntry>> {
        let list = format!(
            "{SELECT} WHERE state <> 'removed'
                AND (:kind IS NULL OR owner_kind = :kind)
                AND (:owner IS NULL OR owner_id = :owner)
                ORDER BY created_at, id"
        );
        self.fetch_all(
            &list,
            named_params! {
                ":kind": owner.map(|owner| owner.kind.code()),
                ":owner": owner.map(|owner| owner.id.to_string()),
            },
            read_entry,
        )
    }

    fn entry_by_fold_key(&mut self, fold_key: &str) -> Result<Option<StoredFileEntry>> {
        let query = format!("{SELECT} WHERE mode='managed' AND fold_key=?1 AND state <> 'removed'");
        self.fetch_one(&query, [fold_key], read_entry)
    }

    /// The entry may name a version that [`FileEntryTx::insert_file_version`]
    /// records later in the same transaction: a protected entry cannot take its
    /// version afterwards. The commit fails if it never does.
    fn insert_file_entry(&mut self, entry: &StoredFileEntry) -> Result<()> {
        if let StoredLocation::Managed(path) = &entry.location
            && self
                .entry_by_fold_key(&path.fold_key())?
                .is_some_and(|taken| taken.protected)
        {
            return Err(BackendError::FileProtected);
        }
        if let Some(version) = entry.current_version
            && self.lacks_file(version)?
        {
            // Reset by SQLite when the transaction ends; checked at commit.
            self.exec("PRAGMA defer_foreign_keys=ON", [])?;
        }
        self.write_entry(INSERT, entry)?;
        Ok(())
    }

    fn update_file_entry(&mut self, entry: &StoredFileEntry) -> Result<()> {
        let stored = self.file_entry(entry.id)?.ok_or(BackendError::NotFound)?;
        if stored.protected && changes_protected_content(&stored, entry) {
            return Err(BackendError::FileProtected);
        }
        self.write_entry(UPDATE, entry)?;
        Ok(())
    }

    fn file_versions(&mut self, entry: FileEntryId) -> Result<Vec<StoredFileVersion>> {
        self.fetch_all(
            "SELECT f.id, f.sha256, f.byte_len, f.media_type, f.original_name, f.created_at
                FROM fs_entry_version v JOIN file f ON f.id = v.file_id
                WHERE v.entry_id=?1 ORDER BY f.created_at, v.rowid",
            [entry.0.to_string()],
            read_version,
        )
    }

    fn insert_file_version(
        &mut self,
        entry: &StoredFileEntry,
        version: &StoredFileVersion,
    ) -> Result<()> {
        if self.blob(&version.blob.sha256)?.as_ref() != Some(&version.blob) {
            return Err(BackendError::DatasetDamaged);
        }
        let byte_len =
            i64::try_from(version.blob.byte_len).map_err(|_| BackendError::InvalidValue)?;
        let at = version.captured_at.to_rfc3339();
        self.atomically(|database| {
            database
                .execute(
                    "INSERT INTO file(id, sha256, byte_len, media_type, original_name,
                            owner_kind, owner_id, created_at)
                        VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
                    params![
                        version.id.to_string(),
                        version.blob.sha256,
                        byte_len,
                        version.media_type,
                        version.original_name,
                        entry.owner.kind.code(),
                        entry.owner.id.to_string(),
                        at,
                    ],
                )
                .map_err(crate::error::sql)?;
            database
                .execute(
                    "INSERT INTO fs_entry_version(file_id, entry_id, created_at)
                        VALUES (?1, ?2, ?3)",
                    params![version.id.to_string(), entry.id.0.to_string(), at],
                )
                .map_err(crate::error::sql)?;
            Ok(())
        })
    }
}

impl SqliteBusinessTx<'_> {
    fn lacks_file(&self, id: wl_domain::RecordId) -> Result<bool> {
        let found = self.fetch_one("SELECT 1 FROM file WHERE id=?1", [id.to_string()], |_| {
            Ok(())
        })?;
        Ok(found.is_none())
    }

    /// Runs `statement`, which binds the columns of an entry.
    fn write_entry(&self, statement: &str, entry: &StoredFileEntry) -> Result<usize> {
        let at = columns(&entry.location)?;
        let observed_len = entry
            .observed
            .map(|seen| i64::try_from(seen.len).map_err(|_| BackendError::InvalidValue))
            .transpose()?;
        self.exec(
            statement,
            params![
                entry.id.0.to_string(),
                entry.owner.kind.code(),
                entry.owner.id.to_string(),
                at.mode,
                at.rel_path,
                at.fold_key,
                at.external_path,
                entry.current_version.map(|id| id.to_string()),
                entry.state.word(),
                entry.include_content,
                entry.protected,
                entry.rendition.map(|rendition| rendition.0.to_string()),
                observed_len,
                entry.observed.map(|seen| seen.mtime_ns),
                entry.created_at.to_rfc3339(),
                entry.revision,
            ],
        )
    }
}

/// What a protected entry keeps: its owner, path, version and rendition, and
/// that it is not removed.
fn changes_protected_content(stored: &StoredFileEntry, new: &StoredFileEntry) -> bool {
    new.state == FileState::Removed
        || !new.protected
        || new.owner != stored.owner
        || new.location != stored.location
        || new.current_version != stored.current_version
        || new.rendition != stored.rendition
}

fn read_entry(row: &Row<'_>) -> Result<StoredFileEntry> {
    let observed_len: Option<i64> = column(row, 11)?;
    let observed_mtime: Option<i64> = column(row, 12)?;
    let observed = match (observed_len, observed_mtime) {
        (Some(len), Some(mtime_ns)) => Some(Observed {
            len: u64::try_from(len).map_err(|_| BackendError::DatasetDamaged)?,
            mtime_ns,
        }),
        (None, None) => None,
        _ => return Err(BackendError::DatasetDamaged),
    };
    Ok(StoredFileEntry {
        id: FileEntryId(id(row, 0)?),
        owner: RecordKey {
            kind: record_kind(row, 1)?,
            id: id(row, 2)?,
        },
        location: read_location(row, 3, 4, 5)?,
        current_version: optional_id(row, 6)?,
        state: word(row, 7)?,
        include_content: column(row, 8)?,
        protected: column(row, 9)?,
        rendition: optional_id(row, 10)?.map(RenditionId),
        observed,
        created_at: time(row, 13)?,
        revision: column(row, 14)?,
    })
}

fn read_version(row: &Row<'_>) -> Result<StoredFileVersion> {
    Ok(StoredFileVersion {
        id: id(row, 0)?,
        blob: BlobRef {
            sha256: column(row, 1)?,
            byte_len: u64::try_from(column::<i64>(row, 2)?)
                .map_err(|_| BackendError::DatasetDamaged)?,
        },
        media_type: column(row, 3)?,
        original_name: column(row, 4)?,
        captured_at: time(row, 5)?,
    })
}
