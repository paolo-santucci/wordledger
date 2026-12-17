//! Reads the stored records the index is derived from, on a read-only
//! connection. Only structured text is read: no file, blob or attachment is ever
//! opened. Knowledgebase text comes through the [`ArticleText`] port.

use std::path::PathBuf;

use rusqlite::{Connection, OptionalExtension, params};
use wl_application::search::{
    ArticleText, SearchDocument, SearchSource, SourceBatch, SourceChange, SourceCursor,
};
use wl_backend_api::{BackendError, RecordId, RecordKind, RecordRef, Result, SearchKind};

use crate::error::sql;
use crate::inspection::open_read_only;

/// The kinds of record an audit entry can change a document of.
const WATCHED: [RecordKind; 8] = [
    RecordKind::Client,
    RecordKind::HistoryEntry,
    RecordKind::Project,
    RecordKind::Job,
    RecordKind::Quote,
    RecordKind::Invoice,
    RecordKind::LegacyInvoice,
    RecordKind::Article,
];

/// The tables a rebuild scans, in order, and the record kind of each.
const SCANNED: [(&str, RecordKind); 7] = [
    ("client", RecordKind::Client),
    ("project", RecordKind::Project),
    ("job", RecordKind::Job),
    ("quote", RecordKind::Quote),
    ("fin_invoice", RecordKind::Invoice),
    ("invoice", RecordKind::LegacyInvoice),
    ("kb_article", RecordKind::Article),
];

pub struct SqliteSearchSource {
    database: PathBuf,
    articles: Option<Box<dyn ArticleText>>,
}

impl SqliteSearchSource {
    /// Without an article reader, a knowledgebase article is found by its title.
    pub fn new(database: PathBuf, articles: Option<Box<dyn ArticleText>>) -> Self {
        Self { database, articles }
    }

    fn open(&self) -> Result<Connection> {
        open_read_only(&self.database)
    }

    fn documents(
        &self,
        connection: &Connection,
        record: &RecordRef,
    ) -> Result<Vec<SearchDocument>> {
        let id = record.id.to_string();
        match record.kind {
            RecordKind::Client => client_documents(connection, &id),
            RecordKind::Project => project_documents(connection, &id),
            RecordKind::Job => job_documents(connection, &id),
            RecordKind::Quote => quote_documents(connection, &id),
            RecordKind::Invoice => invoice_documents(connection, &id),
            RecordKind::LegacyInvoice => legacy_invoice_documents(connection, &id),
            RecordKind::Article => self.article_documents(connection, &id),
            _ => Ok(Vec::new()),
        }
    }

    fn article_documents(&self, connection: &Connection, id: &str) -> Result<Vec<SearchDocument>> {
        let stored = connection
            .query_row(
                "SELECT title, content_sha256 FROM kb_article WHERE id = ?1",
                [id],
                |row| Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?)),
            )
            .optional()
            .map_err(sql)?;
        let Some((title, sha256)) = stored else {
            return Ok(Vec::new());
        };
        let body = match &self.articles {
            Some(articles) => articles.plain_text(&sha256)?.unwrap_or_default(),
            None => String::new(),
        };
        let record = reference(RecordKind::Article, id, None, None)?;
        Ok(vec![SearchDocument {
            kind: SearchKind::Article,
            record,
            title,
            body,
            archived: false,
        }])
    }
}

impl SearchSource for SqliteSearchSource {
    fn dataset_instance(&self) -> Result<String> {
        self.open()?
            .query_row(
                "SELECT lineage_id FROM dataset_info WHERE id = 1",
                [],
                |row| row.get(0),
            )
            .map_err(sql)
    }

    fn latest_audit_seq(&self) -> Result<u64> {
        let latest: i64 = self
            .open()?
            .query_row("SELECT coalesce(max(seq), 0) FROM audit_event", [], |row| {
                row.get(0)
            })
            .map_err(sql)?;
        u64::try_from(latest).map_err(|_| BackendError::Storage)
    }

    fn changes_after(&self, after: u64, limit: u32) -> Result<Vec<SourceChange>> {
        let connection = self.open()?;
        let kinds: Vec<String> = WATCHED
            .iter()
            .map(|kind| format!("'{}'", kind.code()))
            .collect();
        // A subject that is not a record identifier is not a change of a document,
        // and is left out here so that a full page still means "more to read".
        let text = format!(
            "SELECT seq, subject_kind, subject_id FROM audit_event
             WHERE seq > ?1 AND subject_kind IN ({}) AND length(subject_id) = 32
               AND subject_id NOT GLOB '*[^0-9a-f]*'
             ORDER BY seq LIMIT ?2",
            kinds.join(", ")
        );
        let mut statement = connection.prepare(&text).map_err(sql)?;
        let rows = statement
            .query_map(params![after as i64, limit], |row| {
                Ok((
                    row.get::<_, i64>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, String>(2)?,
                ))
            })
            .map_err(sql)?
            .collect::<rusqlite::Result<Vec<_>>>()
            .map_err(sql)?;
        rows.into_iter()
            .map(|(seq, kind, id)| change(&connection, seq, &kind, &id))
            .collect()
    }

    fn documents_of(&self, record: &RecordRef) -> Result<Vec<SearchDocument>> {
        self.documents(&self.open()?, record)
    }

    fn scan(&self, cursor: Option<&SourceCursor>, limit: u32) -> Result<SourceBatch> {
        let (stage, after) =
            cursor.map_or(Ok((0, String::new())), |cursor| parse_cursor(&cursor.0))?;
        let connection = self.open()?;
        let (table, kind) = SCANNED[stage];
        let ids = ids_after(&connection, table, &after, limit)?;
        let mut documents = Vec::new();
        for id in &ids {
            documents.extend(self.documents(&connection, &reference(kind, id, None, None)?)?);
        }
        let next = if ids.len() == limit as usize {
            ids.last().map(|last| format_cursor(stage, last))
        } else if stage + 1 < SCANNED.len() {
            Some(format_cursor(stage + 1, ""))
        } else {
            None
        };
        Ok(SourceBatch {
            documents,
            next: next.map(SourceCursor),
        })
    }
}

fn format_cursor(stage: usize, after: &str) -> String {
    format!("{stage}:{after}")
}

fn parse_cursor(text: &str) -> Result<(usize, String)> {
    let (stage, after) = text.split_once(':').ok_or(BackendError::Storage)?;
    let stage: usize = stage.parse().map_err(|_| BackendError::Storage)?;
    if stage >= SCANNED.len() {
        return Err(BackendError::Storage);
    }
    Ok((stage, after.to_owned()))
}

/// \`table\` is one of the fixed names of [`SCANNED`].
fn ids_after(connection: &Connection, table: &str, after: &str, limit: u32) -> Result<Vec<String>> {
    let text = format!("SELECT id FROM {table} WHERE id > ?1 ORDER BY id LIMIT ?2");
    let mut statement = connection.prepare(&text).map_err(sql)?;
    statement
        .query_map(params![after, limit], |row| row.get(0))
        .map_err(sql)?
        .collect::<rusqlite::Result<Vec<String>>>()
        .map_err(sql)
}

/// The record an audit entry changes. A history entry belongs to a client; one
/// that no longer resolves names itself, which has no documents.
fn change(connection: &Connection, seq: i64, kind: &str, id: &str) -> Result<SourceChange> {
    let seq = u64::try_from(seq).map_err(|_| BackendError::Storage)?;
    let kind = WATCHED.into_iter().find(|watched| watched.code() == kind);
    let kind = kind.ok_or(BackendError::Storage)?;
    let record = if kind == RecordKind::HistoryEntry {
        let client: Option<String> = connection
            .query_row(
                "SELECT client_id FROM client_history WHERE id = ?1",
                [id],
                |row| row.get(0),
            )
            .optional()
            .map_err(sql)?;
        match client {
            Some(client) => reference(RecordKind::Client, &client, None, None)?,
            None => reference(kind, id, None, None)?,
        }
    } else {
        reference(kind, id, None, None)?
    };
    Ok(SourceChange { seq, record })
}

fn reference(
    kind: RecordKind,
    id: &str,
    code: Option<String>,
    number: Option<String>,
) -> Result<RecordRef> {
    let id = RecordId::parse(id).map_err(|_| BackendError::Storage)?;
    Ok(RecordRef {
        kind,
        id,
        code,
        number,
    })
}

fn document(
    kind: SearchKind,
    record: &RecordRef,
    title: String,
    body: String,
    archived: bool,
) -> SearchDocument {
    SearchDocument {
        kind,
        record: record.clone(),
        title,
        body,
        archived,
    }
}

/// Non-empty parts, one per line.
fn lines(parts: &[Option<String>]) -> String {
    let kept: Vec<&str> = parts
        .iter()
        .filter_map(|part| part.as_deref())
        .filter(|part| !part.trim().is_empty())
        .collect();
    kept.join("\n")
}

fn titled(code: &str, name: &str) -> String {
    format!("{code} {name}")
}

/// The client, its notes and every history entry. All of them are archived with
/// the client.
fn client_documents(connection: &Connection, id: &str) -> Result<Vec<SearchDocument>> {
    let stored = connection
        .query_row(
            "SELECT code, display_name, company, notes, archived_at IS NOT NULL
             FROM client WHERE id = ?1",
            [id],
            |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, Option<String>>(2)?,
                    row.get::<_, Option<String>>(3)?,
                    row.get::<_, bool>(4)?,
                ))
            },
        )
        .optional()
        .map_err(sql)?;
    let Some((code, name, company, notes, archived)) = stored else {
        return Ok(Vec::new());
    };
    let record = reference(RecordKind::Client, id, Some(code.clone()), None)?;
    let title = titled(&code, &name);
    let mut documents = vec![document(
        SearchKind::Client,
        &record,
        title.clone(),
        lines(&[company]),
        archived,
    )];
    let mut texts = vec![notes];
    let mut statement = connection
        .prepare("SELECT text FROM client_history WHERE client_id = ?1 ORDER BY occurred_on, rowid")
        .map_err(sql)?;
    let history = statement
        .query_map([id], |row| row.get::<_, Option<String>>(0))
        .map_err(sql)?
        .collect::<rusqlite::Result<Vec<_>>>()
        .map_err(sql)?;
    texts.extend(history);
    for text in texts
        .into_iter()
        .flatten()
        .filter(|text| !text.trim().is_empty())
    {
        documents.push(document(
            SearchKind::Note,
            &record,
            title.clone(),
            text,
            archived,
        ));
    }
    Ok(documents)
}

fn project_documents(connection: &Connection, id: &str) -> Result<Vec<SearchDocument>> {
    let stored = connection
        .query_row(
            "SELECT code, name, description FROM project WHERE id = ?1",
            [id],
            |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, String>(1)?,
                    row.get(2)?,
                ))
            },
        )
        .optional()
        .map_err(sql)?;
    let Some((code, name, description)) = stored else {
        return Ok(Vec::new());
    };
    let record = reference(RecordKind::Project, id, Some(code.clone()), None)?;
    Ok(vec![document(
        SearchKind::Project,
        &record,
        titled(&code, &name),
        lines(&[description]),
        false,
    )])
}

/// A job's title is its name; the work notes and instructions are its text.
fn job_documents(connection: &Connection, id: &str) -> Result<Vec<SearchDocument>> {
    let stored = connection
        .query_row(
            "SELECT code, title, work_notes, instructions FROM job WHERE id = ?1",
            [id],
            |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, String>(1)?,
                    row.get(2)?,
                    row.get(3)?,
                ))
            },
        )
        .optional()
        .map_err(sql)?;
    let Some((code, title, notes, instructions)) = stored else {
        return Ok(Vec::new());
    };
    let record = reference(RecordKind::Job, id, Some(code.clone()), None)?;
    let body = lines(&[notes, instructions]);
    Ok(vec![document(
        SearchKind::Job,
        &record,
        titled(&code, &title),
        body,
        false,
    )])
}

fn quote_documents(connection: &Connection, id: &str) -> Result<Vec<SearchDocument>> {
    let stored = connection
        .query_row(
            "SELECT code, title, notes FROM quote WHERE id = ?1",
            [id],
            |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, String>(1)?,
                    row.get(2)?,
                ))
            },
        )
        .optional()
        .map_err(sql)?;
    let Some((code, title, notes)) = stored else {
        return Ok(Vec::new());
    };
    let record = reference(RecordKind::Quote, id, Some(code.clone()), None)?;
    Ok(vec![document(
        SearchKind::Quote,
        &record,
        titled(&code, &title),
        lines(&[notes]),
        false,
    )])
}

/// An invoice is found by its internal code and, once issued, by its legal number.
fn invoice_documents(connection: &Connection, id: &str) -> Result<Vec<SearchDocument>> {
    let stored = connection
        .query_row(
            "SELECT i.code, n.number, i.notes FROM fin_invoice i
             LEFT JOIN fin_document_number n ON n.id = i.number_id WHERE i.id = ?1",
            [id],
            |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, Option<String>>(1)?,
                    row.get(2)?,
                ))
            },
        )
        .optional()
        .map_err(sql)?;
    let Some((code, number, notes)) = stored else {
        return Ok(Vec::new());
    };
    let record = reference(RecordKind::Invoice, id, Some(code.clone()), number.clone())?;
    let title = number
        .as_deref()
        .map_or(code.clone(), |number| titled(&code, number));
    Ok(vec![document(
        SearchKind::Invoice,
        &record,
        title,
        lines(&[notes]),
        false,
    )])
}

fn legacy_invoice_documents(connection: &Connection, id: &str) -> Result<Vec<SearchDocument>> {
    let code: Option<String> = connection
        .query_row("SELECT code FROM invoice WHERE id = ?1", [id], |row| {
            row.get(0)
        })
        .optional()
        .map_err(sql)?;
    let Some(code) = code else {
        return Ok(Vec::new());
    };
    let record = reference(RecordKind::LegacyInvoice, id, Some(code.clone()), None)?;
    Ok(vec![document(
        SearchKind::Invoice,
        &record,
        code,
        String::new(),
        false,
    )])
}
