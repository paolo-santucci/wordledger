//! The knowledgebase repository of schema 7: `kb_article` and `kb_attachment` behind
//! the application's `ArticleStore` port.
//!
//! Every write is one immediate transaction, so an article row, its
//! attachments and its audit row commit or roll back together.
//!
//! Conventions that callers rely on:
//! - a new article is stored at revision 0, as the schema defaults it, and every
//!   write that changes the article adds 1;
//! - `sort_order` of a new article is one more than its largest sibling's, or 0;
//!   a replace keeps it;
//! - `created_at` is the time of the audit entry that inserted the article;
//! - the article's file is the managed `fs_entry` whose path is `record.file` and
//!   that is not removed, and its content must already be a `blob`; either one
//!   missing is `NOT_FOUND`. The repository never creates or deletes either;
//! - a clash of folded sibling titles is checked in the transaction and answered
//!   as `KB_TITLE_TAKEN`; the unique indexes are the backstop;
//! - children are listed by `sort_order` then id, and the cursor is the keyset codec
//!   of `wl_application::query` carrying the sort order as a decimal.

use rusqlite::{Row, params};
use wl_application::knowledge::{ArticleRecord, ArticleStore, StoredArticle};
use wl_application::query::{Keyset, decode_cursor, encode_cursor};
use wl_application::{AuditEntry, BusinessStore, BusinessTx};
use wl_backend_api::{
    ArticleId, BackendError, FileEntryId, OperationId, Page, PageRequest, RequestProblem, Result,
};
use wl_domain::files::RelPath;

use super::row::{column, id, optional_id, parsed};
use crate::{SqliteBusinessStore, SqliteBusinessTx};

/// The article with the path of its file, read from [`FROM`].
const COLUMNS: &str = "a.id, a.parent_id, a.title, a.title_fold, a.sort_order, a.content_sha256,
    a.revision, e.rel_path";
const FROM: &str = "kb_article a JOIN fs_entry e ON e.id=a.fs_entry_id";

/// Deeper than any tree the service lets be built; it stops a damaged cycle.
const MAX_DEPTH: i64 = 4096;

impl ArticleStore for SqliteBusinessStore {
    fn children(
        &self,
        parent: Option<ArticleId>,
        page: &PageRequest,
    ) -> Result<Page<StoredArticle>> {
        self.read(|tx| children(tx, parent, page))
    }

    fn get(&self, id: ArticleId) -> Result<StoredArticle> {
        self.read(|tx| load(tx, id))
    }

    fn sibling(&self, parent: Option<ArticleId>, title_fold: &str) -> Result<Option<ArticleId>> {
        self.read(|tx| sibling(tx, parent, title_fold, None))
    }

    fn ancestors(&self, id: ArticleId) -> Result<Vec<ArticleId>> {
        self.read(|tx| ancestors(tx, id))
    }

    fn insert(
        &self,
        id: ArticleId,
        record: &ArticleRecord,
        audit: AuditEntry,
    ) -> Result<StoredArticle> {
        self.write(|tx| {
            if exists(tx, id)? {
                return Err(BackendError::Conflict);
            }
            check_parent(tx, record.parent)?;
            refuse_clash(tx, record, None)?;
            let (entry, blob) = file_of(tx, record)?;
            let sort_order = next_sort_order(tx, record.parent)?;
            tx.exec(
                "INSERT INTO kb_article(id, parent_id, title, title_fold, sort_order, fs_entry_id,
                    content_sha256, created_at, revision) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, 0)",
                params![
                    id.0.to_string(),
                    record.parent.map(|parent| parent.0.to_string()),
                    record.title,
                    record.title_fold,
                    sort_order,
                    entry,
                    blob,
                    audit.occurred_at.to_rfc3339(),
                ],
            )?;
            tx.append_audit(audit)?;
            load(tx, id)
        })
    }

    fn replace(
        &self,
        id: ArticleId,
        expected_revision: i64,
        record: &ArticleRecord,
        audit: AuditEntry,
    ) -> Result<StoredArticle> {
        self.write(|tx| {
            load_checked(tx, id, expected_revision)?;
            check_parent(tx, record.parent)?;
            refuse_clash(tx, record, Some(id))?;
            let (entry, blob) = file_of(tx, record)?;
            let changed = tx.exec(
                "UPDATE kb_article SET parent_id=?1, title=?2, title_fold=?3, fs_entry_id=?4,
                    content_sha256=?5, revision=revision+1 WHERE id=?6 AND revision=?7",
                params![
                    record.parent.map(|parent| parent.0.to_string()),
                    record.title,
                    record.title_fold,
                    entry,
                    blob,
                    id.0.to_string(),
                    expected_revision
                ],
            )?;
            expect_one(changed)?;
            tx.append_audit(audit)?;
            load(tx, id)
        })
    }

    fn delete_subtree(
        &self,
        id: ArticleId,
        expected_revision: i64,
        audit: AuditEntry,
    ) -> Result<Vec<StoredArticle>> {
        self.write(|tx| {
            load_checked(tx, id, expected_revision)?;
            let branch = subtree(tx, id)?;
            // Deepest first, so a parent is never deleted above a child.
            for article in branch.iter().rev() {
                let key = article.id.0.to_string();
                tx.exec("DELETE FROM kb_attachment WHERE article_id=?1", [&key])?;
                tx.exec("DELETE FROM kb_article WHERE id=?1", [&key])?;
            }
            tx.append_audit(audit)?;
            Ok(branch)
        })
    }

    fn attach(
        &self,
        id: ArticleId,
        expected_revision: i64,
        file: FileEntryId,
        audit: AuditEntry,
    ) -> Result<StoredArticle> {
        self.write(|tx| {
            let current = load_checked(tx, id, expected_revision)?;
            let known = tx.fetch_one(
                "SELECT 1 FROM fs_entry WHERE id=?1",
                [file.0.to_string()],
                |row| column::<i64>(row, 0),
            )?;
            if known.is_none() {
                return Err(BackendError::NotFound);
            }
            if current.attachments.contains(&file) {
                return Ok(current);
            }
            tx.exec(
                "INSERT INTO kb_attachment(article_id, fs_entry_id) VALUES (?1, ?2)",
                params![id.0.to_string(), file.0.to_string()],
            )?;
            let changed = tx.exec(
                "UPDATE kb_article SET revision=revision+1 WHERE id=?1 AND revision=?2",
                params![id.0.to_string(), expected_revision],
            )?;
            expect_one(changed)?;
            tx.append_audit(audit)?;
            load(tx, id)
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

fn exists(tx: &SqliteBusinessTx<'_>, id: ArticleId) -> Result<bool> {
    Ok(tx
        .fetch_one(
            "SELECT 1 FROM kb_article WHERE id=?1",
            [id.0.to_string()],
            |row| column::<i64>(row, 0),
        )?
        .is_some())
}

fn check_parent(tx: &SqliteBusinessTx<'_>, parent: Option<ArticleId>) -> Result<()> {
    match parent {
        Some(parent) if !exists(tx, parent)? => Err(BackendError::NotFound),
        _ => Ok(()),
    }
}

/// The sibling of `parent` with the folded title, leaving `ignoring` out.
fn sibling(
    tx: &SqliteBusinessTx<'_>,
    parent: Option<ArticleId>,
    title_fold: &str,
    ignoring: Option<ArticleId>,
) -> Result<Option<ArticleId>> {
    tx.fetch_one(
        "SELECT id FROM kb_article WHERE parent_id IS ?1 AND title_fold=?2 AND id IS NOT ?3",
        params![
            parent.map(|parent| parent.0.to_string()),
            title_fold,
            ignoring.map(|article| article.0.to_string())
        ],
        |row| Ok(ArticleId(id(row, 0)?)),
    )
}

fn refuse_clash(
    tx: &SqliteBusinessTx<'_>,
    record: &ArticleRecord,
    ignoring: Option<ArticleId>,
) -> Result<()> {
    match sibling(tx, record.parent, &record.title_fold, ignoring)? {
        Some(_) => Err(BackendError::KbTitleTaken),
        None => Ok(()),
    }
}

/// The registry entry of the article's file and the blob of its content.
fn file_of(tx: &SqliteBusinessTx<'_>, record: &ArticleRecord) -> Result<(String, String)> {
    let entry = tx
        .fetch_one(
            "SELECT id FROM fs_entry WHERE mode='managed' AND rel_path=?1 AND state<>'removed'",
            [record.file.as_str()],
            |row| column::<String>(row, 0),
        )?
        .ok_or(BackendError::NotFound)?;
    let blob = tx
        .fetch_one(
            "SELECT sha256 FROM blob WHERE sha256=?1",
            [&record.content_sha256],
            |row| column::<String>(row, 0),
        )?
        .ok_or(BackendError::NotFound)?;
    Ok((entry, blob))
}

fn next_sort_order(tx: &SqliteBusinessTx<'_>, parent: Option<ArticleId>) -> Result<i64> {
    let largest = tx
        .fetch_one(
            "SELECT MAX(sort_order) FROM kb_article WHERE parent_id IS ?1",
            [parent.map(|parent| parent.0.to_string())],
            |row| column::<Option<i64>>(row, 0),
        )?
        .flatten();
    largest.map_or(Ok(0), |largest| {
        largest.checked_add(1).ok_or(BackendError::InvalidValue)
    })
}

fn load_checked(
    tx: &SqliteBusinessTx<'_>,
    id: ArticleId,
    expected_revision: i64,
) -> Result<StoredArticle> {
    let current = load(tx, id)?;
    if current.revision == expected_revision {
        Ok(current)
    } else {
        Err(BackendError::Conflict)
    }
}

fn load(tx: &SqliteBusinessTx<'_>, id: ArticleId) -> Result<StoredArticle> {
    let sql = format!("SELECT {COLUMNS} FROM {FROM} WHERE a.id=?1");
    tx.fetch_one(&sql, [id.0.to_string()], read_row)?
        .map(|article| attachments(tx, article))
        .transpose()?
        .ok_or(BackendError::NotFound)
}

fn children(
    tx: &SqliteBusinessTx<'_>,
    parent: Option<ArticleId>,
    page: &PageRequest,
) -> Result<Page<StoredArticle>> {
    let limit = usize::from(page.limit()?);
    let after = page
        .cursor
        .as_ref()
        .map(|cursor| decode_cursor(OperationId::KbList, cursor))
        .transpose()?;
    let (after_order, after_id) = match after {
        Some(position) => {
            let order = position
                .key
                .parse::<i64>()
                .map_err(|_| BackendError::InvalidRequest(RequestProblem::Cursor))?;
            (Some(order), Some(position.id.to_string()))
        }
        None => (None, None),
    };
    let sql = format!(
        "SELECT {COLUMNS} FROM {FROM}
            WHERE a.parent_id IS ?1
              AND (?2 IS NULL OR a.sort_order>?2 OR (a.sort_order=?2 AND a.id>?3))
            ORDER BY a.sort_order, a.id LIMIT ?4"
    );
    let fetch = i64::try_from(limit + 1).map_err(|_| BackendError::InvalidValue)?;
    let mut rows = tx.fetch_all(
        &sql,
        params![
            parent.map(|parent| parent.0.to_string()),
            after_order,
            after_id,
            fetch
        ],
        read_row,
    )?;
    let more = rows.len() > limit;
    rows.truncate(limit);
    let next = match (more, rows.last()) {
        (true, Some(last)) => Some(encode_cursor(
            OperationId::KbList,
            &Keyset {
                key: last.sort_order.to_string(),
                id: last.id.0,
            },
        )?),
        _ => None,
    };
    let rows = rows
        .into_iter()
        .map(|article| attachments(tx, article))
        .collect::<Result<_>>()?;
    Ok(Page {
        rows,
        next,
        total: None,
    })
}

/// The ancestors of `article`, nearest first. `NOT_FOUND` if there is no such article.
fn ancestors(tx: &SqliteBusinessTx<'_>, article: ArticleId) -> Result<Vec<ArticleId>> {
    load(tx, article)?;
    tx.fetch_all(
        "WITH RECURSIVE up(id, depth) AS (
            SELECT parent_id, 1 FROM kb_article WHERE id=?1 AND parent_id IS NOT NULL
            UNION ALL
            SELECT a.parent_id, up.depth+1 FROM kb_article a JOIN up ON a.id=up.id
                WHERE a.parent_id IS NOT NULL AND up.depth<?2)
         SELECT id FROM up ORDER BY depth",
        params![article.0.to_string(), MAX_DEPTH],
        |row| Ok(ArticleId(id(row, 0)?)),
    )
}

/// The article and everything below it, the article first and a parent always
/// before its children.
fn subtree(tx: &SqliteBusinessTx<'_>, id: ArticleId) -> Result<Vec<StoredArticle>> {
    let sql = format!(
        "WITH RECURSIVE down(id, depth) AS (
            SELECT id, 0 FROM kb_article WHERE id=?1
            UNION ALL
            SELECT c.id, down.depth+1 FROM kb_article c JOIN down ON c.parent_id=down.id
                WHERE down.depth<?2)
         SELECT {COLUMNS} FROM {FROM} JOIN down ON down.id=a.id
            ORDER BY down.depth, a.sort_order, a.id"
    );
    tx.fetch_all(&sql, params![id.0.to_string(), MAX_DEPTH], read_row)?
        .into_iter()
        .map(|article| attachments(tx, article))
        .collect()
}

/// A row without its attachments, which [`attachments`] adds.
fn read_row(row: &Row<'_>) -> Result<StoredArticle> {
    Ok(StoredArticle {
        id: ArticleId(id(row, 0)?),
        revision: column(row, 6)?,
        record: ArticleRecord {
            parent: optional_id(row, 1)?.map(ArticleId),
            title: column(row, 2)?,
            title_fold: column(row, 3)?,
            file: parsed(row, 7, RelPath::parse)?,
            content_sha256: column(row, 5)?,
        },
        sort_order: column(row, 4)?,
        attachments: Vec::new(),
    })
}

fn attachments(tx: &SqliteBusinessTx<'_>, mut article: StoredArticle) -> Result<StoredArticle> {
    article.attachments = tx.fetch_all(
        "SELECT fs_entry_id FROM kb_attachment WHERE article_id=?1 ORDER BY rowid",
        [article.id.0.to_string()],
        |row| Ok(FileEntryId(id(row, 0)?)),
    )?;
    Ok(article)
}
