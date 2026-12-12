//! Contracts for restoring an archive: stage and verify first, then activate or
//! discard. Implemented only by the owner-facing compositions.

use std::path::PathBuf;

use serde::Serialize;
use wl_domain::{DatasetSummary, RecordId, UtcTimestamp};

use crate::{CancelToken, PreOperationBackup, ProgressSink, Result, UserConfirmed};

pub trait RestoreAdmin {
    /// Verifies an archive in a staging area, leaving the active data alone.
    fn stage_restore(
        &self,
        request: StageRestore,
        progress: &dyn ProgressSink,
        cancel: &CancelToken,
    ) -> Result<StagedRestore>;

    fn activate_restore(
        &self,
        staged: StagedRestoreId,
        confirmed: UserConfirmed,
        progress: &dyn ProgressSink,
    ) -> Result<ActivationReport>;

    fn discard_staged(&self, staged: StagedRestoreId) -> Result<()>;
}

/// Opaque identifier of one staged restore.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize)]
pub struct StagedRestoreId(pub RecordId);

#[derive(Debug, Clone)]
pub struct StageRestore {
    pub archive: PathBuf,
    /// The identity file of an encrypted archive; never the key itself.
    pub identity: Option<PathBuf>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct StagedRestore {
    pub id: StagedRestoreId,
    pub created_at: UtcTimestamp,
    pub schema_version: u32,
    pub synthetic: bool,
    pub summary: DatasetSummary,
    pub encrypted: bool,
    pub active_dataset_present: bool,
    pub writes_since_last_backup: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ActivationReport {
    pub activated_at: UtcTimestamp,
    pub retained_previous: Option<String>,
    pub pre_operation: Option<PreOperationBackup>,
}
