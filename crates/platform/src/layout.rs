//! Where one profile keeps its datasets, snapshots and transient files.

use std::{
    fs, io,
    path::{Path, PathBuf},
    sync::Arc,
};
use wl_application::{DatasetLayout, DatasetLocation, HeldLock};
use wl_backend_api::Result;
use wl_domain::{Clock, RecordId};

use crate::{
    FileProfileLock,
    lock::{Mode, lock_file, try_lock_file},
    owner_only,
};

const REGISTRY_FILE: &str = "profile.sqlite";
const SNAPSHOT_FILE: &str = "business.sqlite";
const REVIEW_LOCK: &str = "review.lock";
const DATASETS: &str = "datasets";
const PROTECTION: &str = "protection";
const QUARANTINE: &str = "quarantine";
const STAGING: &str = "staging";

/// The file a reviewer of one staged restore holds.
pub(crate) fn review_lock(root: &Path, id: RecordId) -> PathBuf {
    root.join(STAGING).join(id.to_string()).join(REVIEW_LOCK)
}

/// The owner-only directory tree of one profile.
#[derive(Clone)]
pub struct ProfileLayout {
    root: PathBuf,
    /// Stamps the names of protection snapshots and quarantined stores.
    clock: Arc<dyn Clock>,
}

impl ProfileLayout {
    /// Creates the root if needed and restricts what the profile already holds.
    /// No business file is created or changed beyond its permissions.
    pub fn open(root: impl Into<PathBuf>, clock: Arc<dyn Clock>) -> Result<Self> {
        let root = root.into();
        owner_only::ensure_directory(&root)?;
        owner_only::restrict_files(&root)?;
        for area in [DATASETS, PROTECTION, QUARANTINE, STAGING] {
            let area = root.join(area);
            if area.is_dir() {
                owner_only::restrict_tree(&area, 1)?;
            }
        }
        Ok(Self { root, clock })
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    /// The dataset registry and preferences database.
    pub fn registry(&self) -> PathBuf {
        self.root.join(REGISTRY_FILE)
    }

    pub fn locks(&self) -> FileProfileLock {
        FileProfileLock::new(&self.root)
    }

    /// Creates the transient plaintext directory of a backup run or restore.
    pub fn new_staging(&self, id: RecordId) -> Result<PathBuf> {
        self.new_directory(STAGING, &id.to_string())
    }

    /// Held by the process reviewing a staged restore, so that the cleanup of
    /// another process leaves it alone.
    pub fn lock_review(&self, id: RecordId) -> Result<HeldLock> {
        lock_file(&review_lock(&self.root, id), Mode::Exclusive)
    }

    /// The staging directories present, in id order. Other entries are ignored.
    pub fn staging_entries(&self) -> Result<Vec<RecordId>> {
        let entries = match fs::read_dir(self.root.join(STAGING)) {
            Ok(entries) => entries,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(error) => return Err(owner_only::storage_error(error)),
        };
        let mut ids = Vec::new();
        for entry in entries {
            let entry = entry.map_err(owner_only::storage_error)?;
            let is_directory = entry
                .file_type()
                .map_err(owner_only::storage_error)?
                .is_dir();
            let name = entry.file_name();
            if let Some(Ok(id)) = name.to_str().map(RecordId::parse)
                && is_directory
            {
                ids.push(id);
            }
        }
        ids.sort_unstable();
        Ok(ids)
    }

    /// Deletes one staging directory and its plaintext; absent is success.
    pub fn remove_staging(&self, id: RecordId) -> Result<()> {
        match fs::remove_dir_all(self.staging(id)) {
            Err(error) if error.kind() != io::ErrorKind::NotFound => {
                Err(owner_only::storage_error(error))
            }
            _ => Ok(()),
        }
    }

    /// Deletes every staging directory that no process is reviewing and returns
    /// their ids. The caller must hold the maintenance lock, under which alone
    /// staging directories are created.
    pub fn remove_abandoned_staging(&self) -> Result<Vec<RecordId>> {
        let mut removed = Vec::new();
        for id in self.staging_entries()? {
            let review = review_lock(&self.root, id);
            // Released before deleting: Windows may refuse to remove an open file.
            if try_lock_file(&review, Mode::Exclusive)?.is_some() {
                self.remove_staging(id)?;
                removed.push(id);
            }
        }
        Ok(removed)
    }

    fn staging(&self, id: RecordId) -> PathBuf {
        self.root.join(STAGING).join(id.to_string())
    }

    /// `name` is built from a record id and a timestamp only, so it is always a
    /// single path component.
    fn new_directory(&self, area: &str, name: &str) -> Result<PathBuf> {
        let area = self.root.join(area);
        owner_only::ensure_directory(&area)?;
        let directory = area.join(name);
        owner_only::create_directory(&directory)?;
        Ok(directory)
    }

    /// `YYYYMMDDTHHMMSSZ-<id>`.
    fn stamped(&self, id: RecordId) -> String {
        let now = self.clock.now().to_rfc3339();
        let to_the_second: String = now
            .chars()
            .take_while(|&character| character != '.')
            .filter(|&character| character != '-' && character != ':')
            .collect();
        format!("{to_the_second}Z-{id}")
    }
}

impl DatasetLayout for ProfileLayout {
    fn legacy(&self) -> DatasetLocation {
        DatasetLocation::new(&self.root)
    }

    fn new_dataset(&self, instance: RecordId) -> Result<DatasetLocation> {
        self.new_directory(DATASETS, &instance.to_string())
            .map(DatasetLocation::new)
    }

    fn new_protection_snapshot(&self, id: RecordId) -> Result<PathBuf> {
        let directory = self.new_directory(PROTECTION, &self.stamped(id))?;
        Ok(directory.join(SNAPSHOT_FILE))
    }

    fn quarantine(&self) -> PathBuf {
        self.root.join(QUARANTINE)
    }

    fn new_quarantine(&self, id: RecordId) -> Result<PathBuf> {
        self.new_directory(QUARANTINE, &self.stamped(id))
    }
}
