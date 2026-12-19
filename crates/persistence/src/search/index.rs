//! The index file: an FTS5 table of documents and a table that says which
//! record each one belongs to. Every connection is opened here.

use std::collections::HashSet;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::Duration;

use rusqlite::{Connection, ErrorCode, OpenFlags, TransactionBehavior, params, params_from_iter};
use wl_application::DatasetLocation;
use wl_application::search::{IndexBatch, IndexMeta, IndexState, SearchDocument, SearchIndex};
use wl_backend_api::{
    BackendError, MAX_SNIPPET_CHARS, RecordId, RecordKind, RecordRef, Result, SearchHit,
    SearchKind, SearchText,
};

use super::query::match_expression;
use crate::error::{io as io_error, sql};

/// The directory of derived files inside a dataset directory.
pub const DERIVED_DIRECTORY: &str = "derived";
pub const INDEX_FILE: &str = "search.sqlite";

const BUSY_TIMEOUT: Duration = Duration::from_secs(3);
/// A title weighs more than a body.
const TITLE_WEIGHT: &str = "8.0";
const BODY_WEIGHT: &str = "1.0";
/// Tokens around a match in a snippet.
const SNIPPET_TOKENS: u32 = 24;

const SCHEMA: &str = "
CREATE TABLE meta(
  id INTEGER PRIMARY KEY CHECK(id = 1),
  format_version INTEGER NOT NULL,
  dataset_instance TEXT NOT NULL,
  audit_watermark INTEGER NOT NULL,
  ready INTEGER NOT NULL CHECK(ready IN (0, 1)));
CREATE VIRTUAL TABLE search_doc USING fts5(title, body, tokenize = 'unicode61 remove_diacritics 2');
CREATE TABLE search_ref(
  doc INTEGER PRIMARY KEY,
  hit_kind TEXT NOT NULL,
  rec_kind TEXT NOT NULL,
  rec_id TEXT NOT NULL,
  code TEXT,
  number TEXT,
  title TEXT NOT NULL,
  archived INTEGER NOT NULL CHECK(archived IN (0, 1)));
CREATE INDEX search_ref_record ON search_ref(rec_kind, rec_id);";

/// The kinds of record a document can belong to.
const RECORD_KINDS: [RecordKind; 7] = [
    RecordKind::Client,
    RecordKind::Project,
    RecordKind::Job,
    RecordKind::Quote,
    RecordKind::Invoice,
    RecordKind::LegacyInvoice,
    RecordKind::Article,
];

const SEARCH_KINDS: [SearchKind; 7] = [
    SearchKind::Client,
    SearchKind::Project,
    SearchKind::Job,
    SearchKind::Quote,
    SearchKind::Invoice,
    SearchKind::Note,
    SearchKind::Article,
];

fn search_kind_code(kind: SearchKind) -> &'static str {
    match kind {
        SearchKind::Client => "client",
        SearchKind::Project => "project",
        SearchKind::Job => "job",
        SearchKind::Quote => "quote",
        SearchKind::Invoice => "invoice",
        SearchKind::Note => "note",
        SearchKind::Article => "article",
    }
}

/// The index of one dataset, as a file. A connection is opened per call, so
/// nothing is held between a rebuild and a query.
#[derive(Debug, Clone)]
pub struct SqliteSearchIndex {
    path: PathBuf,
}

impl SqliteSearchIndex {
    pub fn new(path: impl Into<PathBuf>) -> Self {
        Self { path: path.into() }
    }

    pub fn for_dataset(location: &DatasetLocation) -> Self {
        Self::new(
            location
                .directory()
                .join(DERIVED_DIRECTORY)
                .join(INDEX_FILE),
        )
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    /// An existing index; a missing file is an index to rebuild.
    fn open(&self) -> Result<Connection> {
        let flags = OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_NO_MUTEX;
        let connection = Connection::open_with_flags(&self.path, flags).map_err(index_error)?;
        connection.busy_timeout(BUSY_TIMEOUT).map_err(index_error)?;
        Ok(connection)
    }

    fn remove_files(&self) -> Result<()> {
        for suffix in ["", "-wal", "-shm", "-journal"] {
            let mut name = self.path.clone().into_os_string();
            name.push(suffix);
            match fs::remove_file(&name) {
                Ok(()) => {}
                Err(cause) if cause.kind() == io::ErrorKind::NotFound => {}
                Err(cause) => return Err(io_error(cause)),
            }
        }
        Ok(())
    }
}

/// A file that is not an index, or is damaged, or lacks what a query needs is
/// rebuilt; any other failure is a storage failure.
fn index_error(cause: rusqlite::Error) -> BackendError {
    let rebuild = matches!(
        cause.sqlite_error_code(),
        Some(
            ErrorCode::NotADatabase
                | ErrorCode::DatabaseCorrupt
                | ErrorCode::CannotOpen
                | ErrorCode::Unknown
        )
    );
    if rebuild {
        BackendError::SearchIndexRebuilding
    } else {
        sql(cause)
    }
}

impl SearchIndex for SqliteSearchIndex {
    fn state(&self) -> Result<IndexState> {
        if !self.path.exists() {
            return Ok(IndexState::Missing);
        }
        let read = |connection: Connection| {
            connection.query_row(
                "SELECT format_version, dataset_instance, audit_watermark, ready FROM meta
                 WHERE id = 1",
                [],
                |row| {
                    Ok((
                        row.get::<_, i64>(0)?,
                        row.get::<_, String>(1)?,
                        row.get::<_, i64>(2)?,
                        row.get::<_, i64>(3)?,
                    ))
                },
            )
        };
        let stored = match self.open().map(read) {
            Ok(Ok(stored)) => stored,
            Err(BackendError::SearchIndexRebuilding) => return Ok(IndexState::Missing),
            Err(other) => return Err(other),
            Ok(Err(rusqlite::Error::QueryReturnedNoRows)) => return Ok(IndexState::Missing),
            Ok(Err(cause)) => {
                return match index_error(cause) {
                    BackendError::SearchIndexRebuilding => Ok(IndexState::Missing),
                    other => Err(other),
                };
            }
        };
        let (version, instance, watermark, ready) = stored;
        let (Ok(format_version), Ok(audit_watermark)) =
            (u32::try_from(version), u64::try_from(watermark))
        else {
            return Ok(IndexState::Missing);
        };
        if ready == 0 {
            return Ok(IndexState::Building);
        }
        Ok(IndexState::Present(IndexMeta {
            format_version,
            dataset_instance: instance,
            audit_watermark,
        }))
    }

    fn reset(&self, meta: &IndexMeta) -> Result<()> {
        if let Some(directory) = self.path.parent() {
            fs::create_dir_all(directory).map_err(io_error)?;
        }
        self.remove_files()?;
        let connection = Connection::open(&self.path).map_err(sql)?;
        connection.busy_timeout(BUSY_TIMEOUT).map_err(sql)?;
        // The file is derived data: losing the last commit to a crash only means
        // a rebuild.
        connection
            .query_row("PRAGMA journal_mode = WAL", [], |row| {
                row.get::<_, String>(0)
            })
            .map_err(sql)?;
        connection
            .execute_batch("PRAGMA synchronous = NORMAL;")
            .map_err(sql)?;
        connection
            .execute_batch(&format!("BEGIN; {SCHEMA} COMMIT;"))
            .map_err(sql)?;
        connection
            .execute(
                "INSERT INTO meta(id, format_version, dataset_instance, audit_watermark, ready)
                 VALUES (1, ?1, ?2, ?3, 0)",
                params![
                    meta.format_version,
                    meta.dataset_instance,
                    meta.audit_watermark as i64
                ],
            )
            .map_err(sql)?;
        Ok(())
    }

    fn complete(&self) -> Result<()> {
        let changed = self
            .open()?
            .execute("UPDATE meta SET ready = 1 WHERE id = 1", [])
            .map_err(index_error)?;
        if changed == 1 {
            Ok(())
        } else {
            Err(BackendError::SearchIndexRebuilding)
        }
    }

    fn apply(&self, batch: &IndexBatch) -> Result<()> {
        let mut connection = self.open()?;
        let tx = connection
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(index_error)?;
        let mut replaced = HashSet::new();
        let records = batch
            .removals
            .iter()
            .chain(batch.upserts.iter().map(|d| &d.record));
        for record in records {
            if replaced.insert((record.kind.code(), record.id)) {
                drop_record(&tx, record).map_err(index_error)?;
            }
        }
        for document in &batch.upserts {
            insert_document(&tx, document).map_err(index_error)?;
        }
        let changed = tx
            .execute(
                "UPDATE meta SET audit_watermark = ?1 WHERE id = 1",
                [batch.audit_watermark as i64],
            )
            .map_err(index_error)?;
        if changed != 1 {
            return Err(BackendError::SearchIndexRebuilding);
        }
        tx.commit().map_err(index_error)
    }

    fn query(
        &self,
        text: &SearchText,
        kinds: &[SearchKind],
        include_archived: bool,
        limit: u16,
    ) -> Result<Vec<SearchHit>> {
        let Some(expression) = match_expression(text) else {
            return Ok(Vec::new());
        };
        let connection = self.open()?;
        let mut values = vec![expression];
        values.extend(kinds.iter().map(|kind| search_kind_code(*kind).to_owned()));
        let sql_text = query_sql(kinds.len(), include_archived);
        let mut statement = connection.prepare(&sql_text).map_err(index_error)?;
        let mut rows = statement
            .query(params_from_iter(values))
            .map_err(index_error)?;
        let mut seen = HashSet::new();
        let mut hits = Vec::new();
        while hits.len() < usize::from(limit) {
            let Some(row) = rows.next().map_err(index_error)? else {
                break;
            };
            let stored = StoredHit::read(row).map_err(index_error)?;
            // A record with several matching documents is one hit of its kind.
            if seen.insert((
                stored.hit_kind.clone(),
                stored.rec_kind.clone(),
                stored.rec_id.clone(),
            )) {
                hits.push(stored.into_hit()?);
            }
        }
        Ok(hits)
    }
}

/// Only fixed text and placeholders: the search text and the kinds are bound.
fn query_sql(kind_count: usize, include_archived: bool) -> String {
    let mut sql = format!(
        "SELECT r.hit_kind, r.rec_kind, r.rec_id, r.code, r.number, r.archived,
                r.title, snippet(search_doc, -1, '', '', '...', {SNIPPET_TOKENS})
         FROM search_doc JOIN search_ref r ON r.doc = search_doc.rowid
         WHERE search_doc MATCH ?1"
    );
    if !include_archived {
        sql.push_str(" AND r.archived = 0");
    }
    if kind_count > 0 {
        let marks: Vec<String> = (0..kind_count).map(|n| format!("?{}", n + 2)).collect();
        sql.push_str(&format!(" AND r.hit_kind IN ({})", marks.join(", ")));
    }
    sql.push_str(&format!(
        " ORDER BY bm25(search_doc, {TITLE_WEIGHT}, {BODY_WEIGHT}), search_doc.rowid"
    ));
    sql
}

fn drop_record(connection: &Connection, record: &RecordRef) -> rusqlite::Result<()> {
    let (kind, id) = (record.kind.code(), record.id.to_string());
    connection.execute(
        "DELETE FROM search_doc WHERE rowid IN
            (SELECT doc FROM search_ref WHERE rec_kind = ?1 AND rec_id = ?2)",
        params![kind, id],
    )?;
    connection.execute(
        "DELETE FROM search_ref WHERE rec_kind = ?1 AND rec_id = ?2",
        params![kind, id],
    )?;
    Ok(())
}

fn insert_document(connection: &Connection, document: &SearchDocument) -> rusqlite::Result<()> {
    // A note shows the label of its record but is found by its text only, so that
    // a name is one hit of the record and not also one of each note.
    let indexed_title = if document.kind == SearchKind::Note {
        ""
    } else {
        &document.title
    };
    connection.execute(
        "INSERT INTO search_doc(title, body) VALUES (?1, ?2)",
        params![indexed_title, document.body],
    )?;
    let doc = connection.last_insert_rowid();
    connection.execute(
        "INSERT INTO search_ref(doc, hit_kind, rec_kind, rec_id, code, number, title, archived)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
        params![
            doc,
            search_kind_code(document.kind),
            document.record.kind.code(),
            document.record.id.to_string(),
            document.record.code,
            document.record.number,
            document.title,
            document.archived,
        ],
    )?;
    Ok(())
}

struct StoredHit {
    hit_kind: String,
    rec_kind: String,
    rec_id: String,
    code: Option<String>,
    number: Option<String>,
    archived: bool,
    title: String,
    snippet: String,
}

impl StoredHit {
    fn read(row: &rusqlite::Row<'_>) -> rusqlite::Result<Self> {
        Ok(Self {
            hit_kind: row.get(0)?,
            rec_kind: row.get(1)?,
            rec_id: row.get(2)?,
            code: row.get(3)?,
            number: row.get(4)?,
            archived: row.get(5)?,
            title: row.get(6)?,
            snippet: row.get(7)?,
        })
    }

    /// A row this version cannot read belongs to another format: rebuild.
    fn into_hit(self) -> Result<SearchHit> {
        let rebuild = BackendError::SearchIndexRebuilding;
        let kind = SEARCH_KINDS
            .into_iter()
            .find(|kind| search_kind_code(*kind) == self.hit_kind)
            .ok_or(rebuild)?;
        let record_kind = RECORD_KINDS
            .into_iter()
            .find(|kind| kind.code() == self.rec_kind)
            .ok_or(rebuild)?;
        let id = RecordId::parse(&self.rec_id).map_err(|_| rebuild)?;
        Ok(SearchHit {
            kind,
            record: RecordRef {
                kind: record_kind,
                id,
                code: self.code,
                number: self.number,
            },
            title: self.title,
            snippet: plain_snippet(&self.snippet),
            archived: self.archived,
        })
    }
}

/// Whitespace collapsed, at most [`MAX_SNIPPET_CHARS`] characters.
fn plain_snippet(snippet: &str) -> String {
    let words: Vec<&str> = snippet.split_whitespace().collect();
    words.join(" ").chars().take(MAX_SNIPPET_CHARS).collect()
}
