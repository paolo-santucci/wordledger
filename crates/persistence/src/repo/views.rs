//! The saved-view repository of schema 7: `ui_saved_view` behind the
//! application's `ViewStore` port.
//!
//! Every write is one immediate transaction with its audit row, so a view and
//! the record of its change commit or roll back as one. A new view is stored at
//! revision 0 and every replacement adds 1. The name rule is checked here, inside
//! the transaction, as well as by the schema's `UNIQUE(module, kind, name_fold)`,
//! so it is a typed `VIEW_NAME_TAKEN` and not a constraint failure.
//!
//! The definition is stored as the text the service wrote; it is not parsed here.

use rusqlite::{Row, params};
use wl_application::views::{NewView, StoredView, ViewContent, ViewStore};
use wl_application::{AuditEntry, BusinessStore, BusinessTx};
use wl_backend_api::{BackendError, ModuleId, Result, ViewId, ViewKind};

use super::row::{column, id, time};
use crate::{SqliteBusinessStore, SqliteBusinessTx};

const COLUMNS: &str =
    "id, module, kind, name, name_fold, definition, definition_version, created_at, revision";

impl ViewStore for SqliteBusinessStore {
    fn list(&self, module: &ModuleId, kind: ViewKind) -> Result<Vec<StoredView>> {
        self.read(|tx| {
            let sql = format!(
                "SELECT {COLUMNS} FROM ui_saved_view WHERE module=?1 AND kind=?2
                    ORDER BY name_fold, id"
            );
            tx.fetch_all(&sql, params![module.as_str(), kind_word(kind)], read_view)
        })
    }

    fn get(&self, id: ViewId) -> Result<StoredView> {
        self.read(|tx| load(tx, id))
    }

    fn insert(&self, new: &NewView, audit: AuditEntry) -> Result<StoredView> {
        self.write(|tx| {
            if name_taken(tx, &new.module, new.kind, &new.content.name_fold, None)? {
                return Err(BackendError::ViewNameTaken);
            }
            tx.append_audit(audit)?;
            tx.exec(
                "INSERT INTO ui_saved_view(id, module, kind, name, name_fold, definition,
                    definition_version, created_at, revision)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, 0)",
                params![
                    new.id.0.to_string(),
                    new.module.as_str(),
                    kind_word(new.kind),
                    new.content.name,
                    new.content.name_fold,
                    new.content.definition,
                    new.content.definition_version,
                    new.created_at.to_rfc3339(),
                ],
            )?;
            load(tx, new.id)
        })
    }

    fn replace(
        &self,
        id: ViewId,
        expected_revision: i64,
        content: &ViewContent,
        audit: AuditEntry,
    ) -> Result<StoredView> {
        self.write(|tx| {
            let current = load_checked(tx, id, expected_revision)?;
            let fold = &content.name_fold;
            if name_taken(tx, &current.module, current.kind, fold, Some(id))? {
                return Err(BackendError::ViewNameTaken);
            }
            tx.append_audit(audit)?;
            let changed = tx.exec(
                "UPDATE ui_saved_view SET name=?1, name_fold=?2, definition=?3,
                    definition_version=?4, revision=revision+1 WHERE id=?5 AND revision=?6",
                params![
                    content.name,
                    content.name_fold,
                    content.definition,
                    content.definition_version,
                    id.0.to_string(),
                    expected_revision
                ],
            )?;
            expect_one(changed)?;
            load(tx, id)
        })
    }

    fn delete(&self, id: ViewId, expected_revision: i64, audit: AuditEntry) -> Result<()> {
        self.write(|tx| {
            load_checked(tx, id, expected_revision)?;
            tx.append_audit(audit)?;
            let changed = tx.exec(
                "DELETE FROM ui_saved_view WHERE id=?1 AND revision=?2",
                params![id.0.to_string(), expected_revision],
            )?;
            expect_one(changed)
        })
    }
}

/// A write that matched no row lost a race inside the transaction.
fn expect_one(changed: usize) -> Result<()> {
    match changed {
        1 => Ok(()),
        _ => Err(BackendError::Conflict),
    }
}

/// Whether another view of the module and kind has this folded name.
fn name_taken(
    tx: &SqliteBusinessTx<'_>,
    module: &ModuleId,
    kind: ViewKind,
    fold: &str,
    except: Option<ViewId>,
) -> Result<bool> {
    let other = except.map_or_else(String::new, |view| view.0.to_string());
    let found = tx.fetch_one(
        "SELECT 1 FROM ui_saved_view WHERE module=?1 AND kind=?2 AND name_fold=?3 AND id<>?4",
        params![module.as_str(), kind_word(kind), fold, other],
        |_| Ok(()),
    )?;
    Ok(found.is_some())
}

fn load_checked(
    tx: &SqliteBusinessTx<'_>,
    id: ViewId,
    expected_revision: i64,
) -> Result<StoredView> {
    let current = load(tx, id)?;
    if current.revision == expected_revision {
        Ok(current)
    } else {
        Err(BackendError::Conflict)
    }
}

fn load(tx: &SqliteBusinessTx<'_>, id: ViewId) -> Result<StoredView> {
    let sql = format!("SELECT {COLUMNS} FROM ui_saved_view WHERE id=?1");
    tx.fetch_one(&sql, [id.0.to_string()], read_view)?
        .ok_or(BackendError::NotFound)
}

fn read_view(row: &Row<'_>) -> Result<StoredView> {
    let module: String = column(row, 1)?;
    let kind: String = column(row, 2)?;
    let version: i64 = column(row, 6)?;
    Ok(StoredView {
        id: ViewId(id(row, 0)?),
        module: ModuleId::new(&module).ok_or(BackendError::DatasetDamaged)?,
        kind: kind_of(&kind)?,
        content: ViewContent {
            name: column(row, 3)?,
            name_fold: column(row, 4)?,
            definition: column(row, 5)?,
            definition_version: u16::try_from(version).map_err(|_| BackendError::DatasetDamaged)?,
        },
        created_at: time(row, 7)?,
        revision: column(row, 8)?,
    })
}

fn kind_word(kind: ViewKind) -> &'static str {
    match kind {
        ViewKind::View => "view",
        ViewKind::Filter => "filter",
        ViewKind::Dashboard => "dashboard",
    }
}

fn kind_of(word: &str) -> Result<ViewKind> {
    [ViewKind::View, ViewKind::Filter, ViewKind::Dashboard]
        .into_iter()
        .find(|kind| kind_word(*kind) == word)
        .ok_or(BackendError::DatasetDamaged)
}
