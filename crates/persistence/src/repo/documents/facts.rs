//! Frozen print facts: inserted once.

use rusqlite::{Params, Row, params};
use wl_application::documents::{FactsTx, RecordKey, StoredFacts};
use wl_backend_api::{BackendError, Result};
use wl_domain::RecordId;

use crate::{
    SqliteBusinessTx,
    repo::row::{Word, column, document_type, id, record_kind, time, word},
};

const SELECT: &str = "SELECT id, record_kind, record_id, schema_type, schema_major, language,
    facts_sha256, issuer_revision, captured_after_issue, created_at FROM doc_facts";

impl FactsTx for SqliteBusinessTx<'_> {
    fn facts(&mut self, id: RecordId) -> Result<Option<StoredFacts>> {
        self.one_facts("id=?1", [id.to_string()])
    }

    fn facts_of(&mut self, record: RecordKey) -> Result<Option<StoredFacts>> {
        self.one_facts(
            "record_kind=?1 AND record_id=?2",
            [record.kind.code().to_owned(), record.id.to_string()],
        )
    }

    fn insert_facts(&mut self, facts: &StoredFacts) -> Result<()> {
        self.exec(
            "INSERT INTO doc_facts(id, record_kind, record_id, schema_type, schema_major,
                    language, facts_sha256, issuer_revision, captured_after_issue, created_at)
                VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
            params![
                facts.id.to_string(),
                facts.record.kind.code(),
                facts.record.id.to_string(),
                facts.schema_type.code(),
                facts.schema_major,
                facts.language.word(),
                facts.facts_sha256,
                facts.issuer_revision,
                facts.captured_after_issue,
                facts.created_at.to_rfc3339(),
            ],
        )?;
        Ok(())
    }
}

impl SqliteBusinessTx<'_> {
    fn one_facts(&self, filter: &str, parameters: impl Params) -> Result<Option<StoredFacts>> {
        self.fetch_one(&format!("{SELECT} WHERE {filter}"), parameters, read_facts)
    }
}

fn read_facts(row: &Row<'_>) -> Result<StoredFacts> {
    Ok(StoredFacts {
        id: id(row, 0)?,
        record: RecordKey {
            kind: record_kind(row, 1)?,
            id: id(row, 2)?,
        },
        schema_type: document_type(row, 3)?,
        schema_major: u32::try_from(column::<i64>(row, 4)?)
            .map_err(|_| BackendError::DatasetDamaged)?,
        language: word(row, 5)?,
        facts_sha256: column(row, 6)?,
        issuer_revision: column(row, 7)?,
        captured_after_issue: column(row, 8)?,
        created_at: time(row, 9)?,
    })
}
