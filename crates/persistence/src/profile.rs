//! The dataset registry and preferences database, `profile.sqlite`. Reads never
//! create it; the first write does. Dataset rows are never deleted.

use std::{
    fs,
    io::{self, Write},
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
};

use rusqlite::{
    Connection, OpenFlags, OptionalExtension, Transaction, TransactionBehavior, params,
};
use wl_application::{
    Activation, ActiveDataset, CopyRecord, DatasetLocation, DatasetOrigin, DestinationRecord,
    InspectDepth, MaintenanceEntry, NewDestination, ProfileCatalog, ProtectionRecord,
    ReplacedDataset, ReplacedState, RunRecord, SettingsChange, StagedRestoreRecord,
    StagedRestoreState,
};
use wl_backend_api::{
    BackendError, BackupSettingsView, DestinationId, Language, ProtectionInfo, Result,
    StagedRestoreId,
};
use wl_domain::{RecordId, UtcTimestamp};

use crate::{
    connection::{self, Access},
    error::{self, sql},
    files,
    inspection::{REGISTRY_FILE, is_instance, open_read_only, registry_damaged},
    migrations, profile_backup,
};

mod settings;

const DATASETS: &str = "datasets";
const SNAPSHOT_MANIFEST: &str = "snapshot.json";
/// How the profile root itself, home of a version-1 store, is recorded.
const PROFILE_ROOT: &str = ".";

/// The registry of one profile. Every call opens and checks the database.
#[derive(Debug, Clone)]
pub struct SqliteProfileCatalog {
    root: PathBuf,
}

impl SqliteProfileCatalog {
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self { root: root.into() }
    }

    /// Where a version-1 store lives.
    pub(crate) fn legacy(&self) -> DatasetLocation {
        DatasetLocation::new(&self.root)
    }

    fn path(&self) -> PathBuf {
        self.root.join(REGISTRY_FILE)
    }

    /// True when there is a registry to use. An untrusted one, or one missing
    /// while datasets exist, is `DatasetDamaged`.
    fn exists(&self) -> Result<bool> {
        if registry_damaged(&self.legacy(), InspectDepth::Ordinary)? {
            return Err(BackendError::DatasetDamaged);
        }
        self.path().try_exists().map_err(error::io)
    }

    /// Runs `work` over the registry, or returns the default when there is none.
    fn read<T: Default>(&self, work: impl FnOnce(&Connection) -> Result<T>) -> Result<T> {
        if !self.exists()? {
            return Ok(T::default());
        }
        work(&open_read_only(&self.path())?)
    }

    /// Runs `work` in one writer transaction, creating the registry first.
    fn write<T>(&self, work: impl FnOnce(&Transaction<'_>) -> Result<T>) -> Result<T> {
        self.prepare()?;
        let mut database = connection::open(&self.path(), Access::Write).map_err(sql)?;
        let transaction = database
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(sql)?;
        migrations::upgrade_profile(&transaction)?;
        let output = work(&transaction)?;
        transaction.commit().map_err(sql)?;
        Ok(output)
    }

    /// Builds the registry aside and links it into place, so that it is only
    /// ever absent or complete. A concurrent creator that links first wins.
    fn create(&self) -> Result<()> {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let number = NEXT.fetch_add(1, Ordering::Relaxed);
        let aside = self.root.join(format!(
            "{REGISTRY_FILE}.{}-{number}.new",
            std::process::id()
        ));
        // Only a dead process that had this id can have left these behind.
        files::discard(&aside);
        files::claim(&aside)?;
        let published = build(&aside).and_then(|()| publish(&aside, &self.path()));
        files::discard(&aside);
        published?;
        files::sync_directory(&self.root).map_err(error::io)
    }

    /// The path of `location` relative to the profile root, refusing any other
    /// place.
    fn relative(&self, location: &DatasetLocation) -> Result<String> {
        let directory = location.directory();
        if directory == self.root {
            return Ok(PROFILE_ROOT.to_owned());
        }
        let name = directory.file_name().and_then(|name| name.to_str());
        match name {
            Some(name)
                if is_instance(location) && directory == self.root.join(DATASETS).join(name) =>
            {
                Ok(format!("{DATASETS}/{name}"))
            }
            _ => Err(BackendError::InvalidValue),
        }
    }

    /// An active row is followed only to its own directory under `datasets`.
    fn resolve(&self, row: (String, String, bool, u32)) -> Result<ActiveDataset> {
        let (instance, rel_path, synthetic, epoch) = row;
        let instance = RecordId::parse(&instance).map_err(|_| BackendError::DatasetDamaged)?;
        if rel_path != format!("{DATASETS}/{instance}") {
            return Err(BackendError::DatasetDamaged);
        }
        Ok(ActiveDataset {
            instance,
            location: DatasetLocation::new(self.root.join(DATASETS).join(instance.to_string())),
            epoch,
            synthetic,
        })
    }
}

impl SqliteProfileCatalog {
    /// How a staged restore stands: `None` while it is still verified, or when
    /// there is no such restore.
    pub fn staged_restore_state(&self, id: StagedRestoreId) -> Result<Option<StagedRestoreState>> {
        let state: Option<String> = self.read(|database| {
            database
                .query_row(
                    "SELECT state FROM staged_restore WHERE id=?1",
                    [id.0.to_string()],
                    |row| row.get(0),
                )
                .optional()
                .map_err(sql)
        })?;
        Ok(match state.as_deref() {
            Some("activated") => Some(StagedRestoreState::Activated),
            Some("discarded") => Some(StagedRestoreState::Discarded),
            Some("failed") => Some(StagedRestoreState::Failed),
            _ => None,
        })
    }
}

impl ProfileCatalog for SqliteProfileCatalog {
    fn prepare(&self) -> Result<()> {
        if self.exists()? {
            return Ok(());
        }
        self.create()
    }

    fn active(&self) -> Result<Option<ActiveDataset>> {
        self.read(|database| {
            let row = database
                .query_row(
                    "SELECT d.instance_id, d.rel_path, d.synthetic, a.epoch
                        FROM active_dataset a JOIN dataset d USING (instance_id)",
                    [],
                    |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
                )
                .optional()
                .map_err(sql)?;
            row.map(|row| self.resolve(row)).transpose()
        })
    }

    fn register_and_activate(&self, change: Activation) -> Result<ActiveDataset> {
        let rel_path = self.relative(&change.location)?;
        let replaced_path = change
            .replaced
            .as_ref()
            .map(|replaced| self.relative(&replaced.location))
            .transpose()?;
        self.write(|transaction| {
            transaction
                .execute(
                    "UPDATE dataset SET state='retained' WHERE state='active'",
                    [],
                )
                .map_err(sql)?;
            if let (Some(replaced), Some(path)) = (&change.replaced, &replaced_path) {
                record_replaced(transaction, replaced, path, change.activated_at)?;
            }
            activate(transaction, &change, &rel_path)?;
            change.staged_restore.map_or(Ok(()), |id| {
                end_staged(transaction, id, StagedRestoreState::Activated)
            })
        })?;
        Ok(ActiveDataset {
            instance: change.instance,
            location: change.location,
            epoch: change.epoch,
            synthetic: change.synthetic,
        })
    }

    fn record_protection_snapshot(&self, record: ProtectionRecord) -> Result<()> {
        let rel_path = record
            .location
            .strip_prefix(&self.root)
            .ok()
            .and_then(Path::to_str)
            .ok_or(BackendError::InvalidValue)?;
        describe_snapshot(&record)?;
        self.write(|transaction| {
            transaction
                .execute(
                    "INSERT INTO protection_snapshot(id, rel_path, operation, instance_id,
                        schema_version, sha256, audit_seq, created_at)
                        VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
                    params![
                        record.id.to_string(),
                        rel_path,
                        record.operation.code(),
                        record.instance.to_string(),
                        record.snapshot.schema_version,
                        record.snapshot.sha256,
                        record.snapshot.audit_seq.map(|seq| seq.0),
                        record.created_at.to_rfc3339(),
                    ],
                )
                .map_err(sql)?;
            Ok(())
        })
    }

    fn latest_protection_snapshot(&self) -> Result<Option<ProtectionInfo>> {
        let latest = self.read(|database| {
            database
                .query_row(
                    "SELECT created_at, rel_path FROM protection_snapshot
                        ORDER BY created_at DESC, rowid DESC LIMIT 1",
                    [],
                    |row| Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?)),
                )
                .optional()
                .map_err(sql)
        })?;
        latest
            .map(|(created_at, rel_path)| {
                Ok(ProtectionInfo {
                    created_at: UtcTimestamp::parse_rfc3339(&created_at)
                        .map_err(|_| BackendError::DatasetDamaged)?,
                    location_display: self.root.join(rel_path).display().to_string(),
                    // Only verified snapshots are ever recorded.
                    verified: true,
                })
            })
            .transpose()
    }

    fn record_lineage(&self, instance: RecordId, lineage_id: RecordId) -> Result<()> {
        self.write(|transaction| {
            let changed = transaction
                .execute(
                    "UPDATE dataset SET lineage_id=?2 WHERE instance_id=?1",
                    [instance.to_string(), lineage_id.to_string()],
                )
                .map_err(sql)?;
            if changed != 1 {
                return Err(BackendError::InvalidValue);
            }
            Ok(())
        })
    }

    fn registered_instances(&self) -> Result<Vec<RecordId>> {
        self.read(|database| {
            let mut statement = database
                .prepare("SELECT instance_id FROM dataset")
                .map_err(sql)?;
            let rows = statement
                .query_map([], |row| row.get::<_, String>(0))
                .map_err(sql)?;
            rows.map(|row| {
                RecordId::parse(&row.map_err(sql)?).map_err(|_| BackendError::DatasetDamaged)
            })
            .collect()
        })
    }

    fn language(&self) -> Result<Language> {
        let code = self.read(|database| {
            database
                .query_row(
                    "SELECT language FROM backup_settings WHERE id=1",
                    [],
                    |row| row.get::<_, String>(0),
                )
                .optional()
                .map_err(sql)
        })?;
        match code.as_deref() {
            None => Ok(Language::default()),
            Some("it") => Ok(Language::It),
            Some("en") => Ok(Language::En),
            Some(_) => Err(BackendError::DatasetDamaged),
        }
    }

    fn set_language(&self, language: Language) -> Result<()> {
        let code = match language {
            Language::It => "it",
            Language::En => "en",
        };
        self.write(|transaction| {
            transaction
                .execute(
                    "INSERT INTO backup_settings(id, encryption, onboarding, language, revision)
                        VALUES (1, 'unset', 'not_started', ?1, 0)
                        ON CONFLICT(id) DO UPDATE SET language = excluded.language",
                    [code],
                )
                .map_err(sql)?;
            Ok(())
        })
    }

    fn settings(&self) -> Result<BackupSettingsView> {
        self.read(profile_backup::settings)
    }

    fn update_settings(
        &self,
        change: SettingsChange,
        expected_revision: i64,
    ) -> Result<BackupSettingsView> {
        profile_backup::check_change(&change)?;
        self.write(|transaction| {
            profile_backup::update_settings(transaction, &change, expected_revision)
        })
    }

    fn destinations(&self) -> Result<Vec<DestinationRecord>> {
        self.read(profile_backup::destinations)
    }

    fn add_destination(&self, destination: NewDestination) -> Result<DestinationRecord> {
        self.write(|transaction| profile_backup::add_destination(transaction, destination))
    }

    fn remove_destination(
        &self,
        id: DestinationId,
        expected_revision: i64,
        removed_at: UtcTimestamp,
    ) -> Result<()> {
        self.write(|transaction| {
            profile_backup::remove_destination(transaction, id, expected_revision, removed_at)
        })
    }

    fn record_run(&self, run: &RunRecord) -> Result<()> {
        self.write(|transaction| profile_backup::record_run(transaction, run))
    }

    fn runs(&self) -> Result<Vec<RunRecord>> {
        self.read(profile_backup::runs)
    }

    fn copies(&self, destination: DestinationId) -> Result<Vec<CopyRecord>> {
        self.read(|database| profile_backup::copies(database, destination))
    }

    fn log(&self, entry: MaintenanceEntry) -> Result<()> {
        self.write(|transaction| profile_backup::log(transaction, entry))
    }

    fn record_staged_restore(&self, staged: &StagedRestoreRecord) -> Result<()> {
        self.write(|transaction| {
            transaction
                .execute(
                    "INSERT INTO staged_restore(id, created_at, manifest_sha256, schema_version,
                        synthetic, staged_db_sha256, state)
                        VALUES (?1, ?2, ?3, ?4, ?5, ?6, 'verified')",
                    params![
                        staged.id.0.to_string(),
                        staged.created_at.to_rfc3339(),
                        staged.files_digest,
                        staged.schema_version,
                        staged.synthetic,
                        staged.database_sha256,
                    ],
                )
                .map_err(sql)?;
            Ok(())
        })
    }

    fn end_staged_restore(&self, id: StagedRestoreId, state: StagedRestoreState) -> Result<()> {
        // Nothing was staged in a profile without a registry: none is created.
        if !self.exists()? {
            return Ok(());
        }
        self.write(|transaction| end_staged(transaction, id, state))
    }
}

/// Writes `snapshot.json` beside the snapshot, so that the copy stays
/// verifiable without the registry. It is durable before the row names it.
fn describe_snapshot(record: &ProtectionRecord) -> Result<()> {
    let manifest = serde_json::json!({
        "id": record.id.to_string(),
        "instance_id": record.instance.to_string(),
        "operation": record.operation.code(),
        "schema_version": record.snapshot.schema_version,
        "sha256": record.snapshot.sha256,
        "audit_seq": record.snapshot.audit_seq.map(|seq| seq.0),
        "created_at": record.created_at.to_rfc3339(),
    });
    let directory = record.location.parent().ok_or(BackendError::InvalidValue)?;
    let mut file = files::claim(&directory.join(SNAPSHOT_MANIFEST))?;
    file.write_all(manifest.to_string().as_bytes())
        .and_then(|()| file.sync_all())
        .and_then(|()| files::sync_directory(directory))
        .map_err(error::io)
}

/// Fills the claimed file `path` with an empty registry. Closing the connection
/// folds the WAL back into the file.
fn build(path: &Path) -> Result<()> {
    let mut database =
        Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_WRITE).map_err(sql)?;
    connection::configure(&database, Access::Write).map_err(sql)?;
    if !connection::enable_wal(&database).map_err(sql)? {
        return Err(BackendError::Storage);
    }
    migrations::initialize_profile(&mut database)?;
    database.close().map_err(|(_, cause)| sql(cause))
}

fn publish(aside: &Path, registry: &Path) -> Result<()> {
    match fs::hard_link(aside, registry) {
        Err(cause) if cause.kind() != io::ErrorKind::AlreadyExists => Err(error::io(cause)),
        _ => Ok(()),
    }
}

/// Keeps the row of a replaced dataset, adding it for a store never registered.
fn record_replaced(
    transaction: &Transaction<'_>,
    replaced: &ReplacedDataset,
    rel_path: &str,
    now: UtcTimestamp,
) -> Result<()> {
    let state = match replaced.state {
        ReplacedState::Retained => "retained",
        ReplacedState::Damaged => "damaged",
    };
    transaction
        .execute(
            "INSERT INTO dataset(instance_id, rel_path, synthetic, origin, state, created_at)
                VALUES (?1, ?2, 0, 'adopted', ?3, ?4)
                ON CONFLICT(instance_id) DO UPDATE SET state = excluded.state",
            params![
                replaced.instance.to_string(),
                rel_path,
                state,
                now.to_rfc3339()
            ],
        )
        .map_err(sql)?;
    Ok(())
}

/// Only a restore still verified can end.
fn end_staged(
    transaction: &Transaction<'_>,
    id: StagedRestoreId,
    state: StagedRestoreState,
) -> Result<()> {
    let state = match state {
        StagedRestoreState::Activated => "activated",
        StagedRestoreState::Discarded => "discarded",
        StagedRestoreState::Failed => "failed",
    };
    transaction
        .execute(
            "UPDATE staged_restore SET state=?2 WHERE id=?1 AND state='verified'",
            [id.0.to_string().as_str(), state],
        )
        .map_err(sql)?;
    Ok(())
}

fn activate(transaction: &Transaction<'_>, change: &Activation, rel_path: &str) -> Result<()> {
    let instance = change.instance.to_string();
    let origin = match change.origin {
        DatasetOrigin::Created => "created",
        DatasetOrigin::Adopted => "adopted",
        DatasetOrigin::Restored => "restored",
        DatasetOrigin::Fixture => "fixture",
        DatasetOrigin::Imported => "imported",
    };
    let now = change.activated_at.to_rfc3339();
    transaction
        .execute(
            "INSERT INTO dataset(instance_id, rel_path, lineage_id, synthetic, origin, state,
                created_at, activated_at) VALUES (?1, ?2, ?3, ?4, ?5, 'active', ?6, ?6)",
            params![
                instance,
                rel_path,
                change.lineage_id.to_string(),
                change.synthetic,
                origin,
                now
            ],
        )
        .map_err(sql)?;
    transaction
        .execute(
            "INSERT INTO active_dataset(id, instance_id, epoch) VALUES (1, ?1, ?2)
                ON CONFLICT(id) DO UPDATE SET instance_id = excluded.instance_id,
                    epoch = excluded.epoch",
            params![instance, change.epoch],
        )
        .map_err(sql)?;
    Ok(())
}
