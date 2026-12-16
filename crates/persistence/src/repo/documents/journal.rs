//! The issue journal. The schema keeps one live row per key and refuses a stage
//! that moves backwards.

use rusqlite::{Row, params};
use wl_application::documents::{IssueJournalTx, JournalStage, RecordKey, StoredIssueJournal};
use wl_backend_api::{BackendError, IdempotencyKey, Result};

use crate::{
    SqliteBusinessTx,
    repo::row::{Word, column, id, record_kind, time, word},
};

const SELECT: &str = "SELECT id, idempotency_key, request_sha256, operation, record_kind,
    record_id, stage, attempt, provisional_number, facts_json, pdf_sha256, bundle_sha256,
    report_sha256, validation, error_code, created_at, updated_at FROM doc_issue_journal";

// ?N is the N-th column of SELECT, in both statements.
const INSERT: &str = "INSERT INTO doc_issue_journal(id, idempotency_key, request_sha256,
    operation, record_kind, record_id, stage, attempt, provisional_number, facts_json, pdf_sha256,
    bundle_sha256, report_sha256, validation, error_code, created_at, updated_at)
    VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17)";

const UPDATE: &str = "UPDATE doc_issue_journal SET idempotency_key=?2, request_sha256=?3,
    operation=?4, record_kind=?5, record_id=?6, stage=?7, attempt=?8, provisional_number=?9,
    facts_json=?10, pdf_sha256=?11, bundle_sha256=?12, report_sha256=?13, validation=?14,
    error_code=?15, created_at=?16, updated_at=?17 WHERE id=?1";

impl IssueJournalTx for SqliteBusinessTx<'_> {
    /// The live row if there is one, else the latest attempt.
    fn journal_by_key(&mut self, key: &IdempotencyKey) -> Result<Option<StoredIssueJournal>> {
        self.fetch_one(
            &format!(
                "{SELECT} WHERE idempotency_key=?1
                    ORDER BY stage IN ('failed', 'abandoned'), attempt DESC, created_at DESC,
                        rowid DESC LIMIT 1"
            ),
            [&key.0],
            read_journal,
        )
    }

    fn unfinished_journals(&mut self) -> Result<Vec<StoredIssueJournal>> {
        self.fetch_all(
            &format!(
                "{SELECT} WHERE stage NOT IN ('published', 'failed', 'abandoned')
                    ORDER BY created_at, id"
            ),
            [],
            read_journal,
        )
    }

    fn insert_journal(&mut self, row: &StoredIssueJournal) -> Result<()> {
        self.write_journal(INSERT, row)?;
        Ok(())
    }

    fn update_journal(&mut self, row: &StoredIssueJournal) -> Result<()> {
        match self.write_journal(UPDATE, row)? {
            0 => Err(BackendError::NotFound),
            _ => Ok(()),
        }
    }
}

impl SqliteBusinessTx<'_> {
    /// Runs `statement`, which binds the columns of a journal row.
    fn write_journal(&self, statement: &str, row: &StoredIssueJournal) -> Result<usize> {
        self.exec(
            statement,
            params![
                row.id.to_string(),
                row.key.0,
                row.request_sha256,
                row.operation,
                row.record.kind.code(),
                row.record.id.to_string(),
                row.stage.word(),
                row.attempt,
                row.provisional_number,
                row.facts_json,
                row.pdf_sha256,
                row.bundle_sha256,
                row.report_sha256,
                row.validation.map(Word::word),
                row.error_code,
                row.created_at.to_rfc3339(),
                row.updated_at.to_rfc3339(),
            ],
        )
    }
}

fn read_journal(row: &Row<'_>) -> Result<StoredIssueJournal> {
    Ok(StoredIssueJournal {
        id: id(row, 0)?,
        key: IdempotencyKey(column(row, 1)?),
        request_sha256: column(row, 2)?,
        operation: column(row, 3)?,
        record: RecordKey {
            kind: record_kind(row, 4)?,
            id: id(row, 5)?,
        },
        stage: word::<JournalStage>(row, 6)?,
        attempt: u32::try_from(column::<i64>(row, 7)?).map_err(|_| BackendError::DatasetDamaged)?,
        provisional_number: column(row, 8)?,
        facts_json: column(row, 9)?,
        pdf_sha256: column(row, 10)?,
        bundle_sha256: column(row, 11)?,
        report_sha256: column(row, 12)?,
        validation: column::<Option<String>>(row, 13)?
            .map(|text| Word::from_word(&text))
            .transpose()?,
        error_code: column(row, 14)?,
        created_at: time(row, 15)?,
        updated_at: time(row, 16)?,
    })
}
