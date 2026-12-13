//! The business database files.

use crate::{
    audit,
    connection::{self, Access},
    copy_aside,
    error::sql,
    export,
    files::{claim, discard},
    inspection,
    migrations::{CHAIN, DatasetIdentity, initialize_empty, migrate_chain},
    snapshot, staged,
};
use rusqlite::{Connection, OpenFlags, TransactionBehavior};
use std::path::Path;
use wl_application::{
    AuditAction, AuditEntry, AuditSeq, DatasetFiles, DatasetLocation, ExportReport, InspectDepth,
    MigrationOutcome, NewDatasetInfo, SnapshotInfo,
};
use wl_backend_api::{BackendError, CopyAsideReport, DatasetState, Result};
use wl_domain::{DatasetSummary, RecordId};

#[derive(Debug, Clone, Copy, Default)]
pub struct SqliteDatasetFiles;

impl DatasetFiles for SqliteDatasetFiles {
    fn inspect(&self, location: &DatasetLocation, depth: InspectDepth) -> Result<DatasetState> {
        Ok(inspection::inspect(location, depth))
    }

    /// Creates a store at the current schema. An existing file is left alone.
    fn create(&self, location: &DatasetLocation, info: NewDatasetInfo) -> Result<()> {
        let path = location.database();
        claim(&path)?;
        build(&path, &info).inspect_err(|_| discard(&path))
    }

    fn migrate(&self, location: &DatasetLocation, audit: AuditEntry) -> Result<MigrationOutcome> {
        migrate_chain(location, &CHAIN, audit)
    }

    fn snapshot(&self, source: &DatasetLocation, target: &Path) -> Result<SnapshotInfo> {
        snapshot::snapshot(source, target)
    }

    fn verify_snapshot(&self, snapshot: &Path) -> Result<SnapshotInfo> {
        snapshot::verify(snapshot)
    }

    fn export(&self, snapshot: &Path, out_dir: &Path, schema: u32) -> Result<ExportReport> {
        export::export(snapshot, out_dir, schema)
    }

    fn verify_staged(
        &self,
        staged: &DatasetLocation,
        expected: &DatasetSummary,
        schema: u32,
    ) -> Result<SnapshotInfo> {
        staged::verify(staged, expected, schema)
    }

    fn staged_identity(&self, staged: &DatasetLocation) -> Result<(RecordId, bool)> {
        staged::identity(staged)
    }

    fn staged_digest(&self, staged: &DatasetLocation) -> Result<String> {
        staged::digest(staged)
    }

    fn append_audit(&self, location: &DatasetLocation, entry: AuditEntry) -> Result<()> {
        let mut database = connection::open(&location.database(), Access::Write).map_err(sql)?;
        let transaction = database
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(sql)?;
        audit::append_audit(&transaction, &entry)?;
        transaction.commit().map_err(sql)
    }

    fn append_staged_audit(&self, staged: &DatasetLocation, entry: AuditEntry) -> Result<()> {
        staged::append_audit(staged, &entry)
    }

    fn business_write_after(&self, source: &DatasetLocation, seq: AuditSeq) -> Result<bool> {
        inspection::open_read_only(&source.database())?
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM audit_event
                    WHERE category='business' AND seq>?1)",
                [seq.0],
                |row| row.get(0),
            )
            .map_err(sql)
    }

    fn copy_aside(&self, source: &DatasetLocation, target: &Path) -> Result<CopyAsideReport> {
        copy_aside::copy_aside(source, target)
    }

    fn copied_aside(&self, source: &DatasetLocation, quarantine: &Path) -> Result<bool> {
        copy_aside::copied_aside(source, quarantine)
    }

    fn lineage_id(&self, location: &DatasetLocation) -> Result<RecordId> {
        let lineage: String = inspection::open_read_only(&location.database())?
            .query_row(
                "SELECT lineage_id FROM dataset_info WHERE id=1",
                [],
                |row| row.get(0),
            )
            .map_err(sql)?;
        RecordId::parse(&lineage).map_err(|_| BackendError::DatasetDamaged)
    }
}

fn build(path: &Path, info: &NewDatasetInfo) -> Result<()> {
    let mut database =
        Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_WRITE).map_err(sql)?;
    connection::configure(&database, Access::Write).map_err(sql)?;
    if !connection::enable_wal(&database).map_err(sql)? {
        return Err(BackendError::Storage);
    }
    let identity = DatasetIdentity {
        lineage_id: Some(info.lineage_id),
        synthetic: info.synthetic,
        created_at: info.created_at,
        created_by_version: &info.created_by_version,
    };
    let audit = AuditEntry::succeeded(info.created_at, info.actor, AuditAction::DatasetCreate);
    initialize_empty(&mut database, &identity, &audit)
}
