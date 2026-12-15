//! Folder layouts and the folder of each record.

use rusqlite::{Row, params};
use wl_application::{
    documents::RecordKey,
    files::{FolderOrigin, FolderTx, StoredFolderTemplate, StoredRecordFolder},
};
use wl_backend_api::{BackendError, FolderKind, Result};
use wl_domain::files::RelPath;

use super::location::{columns, read_location};
use crate::{
    SqliteBusinessTx,
    repo::row::{Word, column, id, record_kind, stored, time, word},
};

const SELECT_FOLDER: &str = "SELECT owner_kind, owner_id, mode, rel_path, external_path, origin,
    created_at, revision FROM fs_record_folder";

impl FolderTx for SqliteBusinessTx<'_> {
    fn folder_template(&mut self, kind: FolderKind) -> Result<Option<StoredFolderTemplate>> {
        self.fetch_one(
            "SELECT kind, name_pattern, subfolders, created_at, revision
                FROM fs_folder_template WHERE kind=?1",
            [kind.word()],
            read_template,
        )
    }

    fn save_folder_template(&mut self, template: &StoredFolderTemplate) -> Result<()> {
        let subfolders: Vec<_> = template.subfolders.iter().map(RelPath::as_str).collect();
        let subfolders = serde_json::to_string(&subfolders).map_err(|_| BackendError::Storage)?;
        self.exec(
            "INSERT INTO fs_folder_template(kind, name_pattern, subfolders, created_at, revision)
                VALUES (?1, ?2, ?3, ?4, ?5)
                ON CONFLICT(kind) DO UPDATE SET name_pattern=excluded.name_pattern,
                    subfolders=excluded.subfolders, created_at=excluded.created_at,
                    revision=excluded.revision",
            params![
                template.kind.word(),
                template.name_pattern,
                subfolders,
                template.created_at.to_rfc3339(),
                template.revision,
            ],
        )?;
        Ok(())
    }

    fn record_folder(&mut self, owner: RecordKey) -> Result<Option<StoredRecordFolder>> {
        self.fetch_one(
            &format!("{SELECT_FOLDER} WHERE owner_kind=?1 AND owner_id=?2"),
            params![owner.kind.code(), owner.id.to_string()],
            read_folder,
        )
    }

    fn folder_by_fold_key(&mut self, fold_key: &str) -> Result<Option<StoredRecordFolder>> {
        self.fetch_one(
            &format!("{SELECT_FOLDER} WHERE mode='managed' AND fold_key=?1"),
            [fold_key],
            read_folder,
        )
    }

    fn record_folders(&mut self) -> Result<Vec<StoredRecordFolder>> {
        self.fetch_all(
            &format!("{SELECT_FOLDER} ORDER BY owner_kind, owner_id"),
            [],
            read_folder,
        )
    }

    fn save_record_folder(&mut self, folder: &StoredRecordFolder) -> Result<()> {
        let at = columns(&folder.location)?;
        let origin = match folder.origin {
            FolderOrigin::Created => "created",
            FolderOrigin::Adopted => "adopted",
        };
        self.exec(
            "INSERT INTO fs_record_folder(owner_kind, owner_id, mode, rel_path, fold_key,
                    external_path, origin, created_at, revision)
                VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)
                ON CONFLICT(owner_kind, owner_id) DO UPDATE SET mode=excluded.mode,
                    rel_path=excluded.rel_path, fold_key=excluded.fold_key,
                    external_path=excluded.external_path, origin=excluded.origin,
                    created_at=excluded.created_at, revision=excluded.revision",
            params![
                folder.owner.kind.code(),
                folder.owner.id.to_string(),
                at.mode,
                at.rel_path,
                at.fold_key,
                at.external_path,
                origin,
                folder.created_at.to_rfc3339(),
                folder.revision,
            ],
        )?;
        Ok(())
    }
}

fn read_template(row: &Row<'_>) -> Result<StoredFolderTemplate> {
    let subfolders: Vec<String> = serde_json::from_str(&column::<String>(row, 2)?)
        .map_err(|_| BackendError::DatasetDamaged)?;
    Ok(StoredFolderTemplate {
        kind: word(row, 0)?,
        name_pattern: column(row, 1)?,
        subfolders: subfolders
            .iter()
            .map(|path| stored(path, RelPath::parse))
            .collect::<Result<_>>()?,
        created_at: time(row, 3)?,
        revision: column(row, 4)?,
    })
}

fn read_folder(row: &Row<'_>) -> Result<StoredRecordFolder> {
    Ok(StoredRecordFolder {
        owner: RecordKey {
            kind: record_kind(row, 0)?,
            id: id(row, 1)?,
        },
        location: read_location(row, 2, 3, 4)?,
        origin: match column::<String>(row, 5)?.as_str() {
            "created" => FolderOrigin::Created,
            "adopted" => FolderOrigin::Adopted,
            _ => return Err(BackendError::DatasetDamaged),
        },
        created_at: time(row, 6)?,
        revision: column(row, 7)?,
    })
}
