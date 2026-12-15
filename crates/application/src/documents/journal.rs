//! The issue journal and its recovery (AD-12). A committed row is never failed
//! or abandoned: its record is issued, only the working copy may be pending.

use wl_backend_api::{BackendError, IdempotencyKey, Result};
use wl_domain::UtcTimestamp;

use super::{IssueJournalTx, JournalStage, StoredIssueJournal};
use crate::runner::JournalEntry;

/// Whether a row may move from `from` to `to`.
pub fn permits(from: JournalStage, to: JournalStage) -> bool {
    use JournalStage as S;
    match from {
        S::Prepared => matches!(to, S::Prepared | S::Rendered | S::Failed | S::Abandoned),
        S::Rendered => matches!(to, S::Prepared | S::Committed | S::Failed | S::Abandoned),
        S::Committed => to == S::Published,
        S::Published | S::Failed | S::Abandoned => false,
    }
}

/// Stores `row` in its next stage, refusing a transition that is not permitted.
pub(crate) fn advance(
    tx: &mut impl IssueJournalTx,
    mut row: StoredIssueJournal,
    to: JournalStage,
    at: UtcTimestamp,
) -> Result<()> {
    if !permits(row.stage, to) {
        return Err(BackendError::Storage);
    }
    row.stage = to;
    row.updated_at = at;
    tx.update_journal(&row)
}

/// The row of `key`, live or not; one kept for another request is a mismatch.
pub(crate) fn row_of(
    tx: &mut impl IssueJournalTx,
    key: &IdempotencyKey,
    request_sha256: &str,
    operation: &str,
) -> Result<Option<StoredIssueJournal>> {
    let row = tx.journal_by_key(key)?;
    match &row {
        Some(row) if row.request_sha256 != request_sha256 || row.operation != operation => {
            Err(BackendError::IdempotencyMismatch)
        }
        _ => Ok(row),
    }
}

/// The row an attempt owns, still in `stage`. A row another process took over,
/// finished or recovered makes the attempt stale.
pub(crate) fn owned(
    tx: &mut impl IssueJournalTx,
    key: &IdempotencyKey,
    entry: JournalEntry,
    stage: JournalStage,
) -> Result<StoredIssueJournal> {
    tx.journal_by_key(key)?
        .filter(|row| row.id == entry.id && row.attempt == entry.attempt && row.stage == stage)
        .ok_or(BackendError::PlanStale)
}

pub(crate) fn is_live(stage: JournalStage) -> bool {
    !matches!(stage, JournalStage::Failed | JournalStage::Abandoned)
}

/// Run at startup, when no issue is under way: abandons every row that never
/// committed, so that a retry starts again, and returns the committed rows whose
/// working copy is still to be written.
pub fn recover(tx: &mut impl IssueJournalTx, at: UtcTimestamp) -> Result<Vec<StoredIssueJournal>> {
    let mut committed = Vec::new();
    for row in tx.unfinished_journals()? {
        match row.stage {
            JournalStage::Committed => committed.push(row),
            _ => advance(tx, row, JournalStage::Abandoned, at)?,
        }
    }
    Ok(committed)
}
