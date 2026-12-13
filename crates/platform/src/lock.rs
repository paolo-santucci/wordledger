//! Cross-process profile locks on the standard library's file locks. The
//! operating system releases them when the holding process dies.

use std::{
    fs::TryLockError,
    path::{Path, PathBuf},
    thread,
    time::{Duration, Instant},
};
use wl_application::{HeldLock, LockKind, ProfileLock};
use wl_backend_api::{BackendError, Result};

use crate::owner_only;

const POLL_INTERVAL: Duration = Duration::from_millis(50);
const WAIT_LIMIT: Duration = Duration::from_secs(2);
const MAINTENANCE_LOCK: &str = "maintenance.lock";
const DATASET_LOCK: &str = "dataset.lock";

#[derive(Debug, Clone, Copy)]
pub(crate) enum Mode {
    Shared,
    Exclusive,
}

/// The maintenance and dataset locks of one profile. Each acquisition opens its
/// own handle, so two holders in one process conflict like two processes.
#[derive(Debug, Clone)]
pub struct FileProfileLock {
    root: PathBuf,
}

impl FileProfileLock {
    pub(crate) fn new(root: impl Into<PathBuf>) -> Self {
        Self { root: root.into() }
    }

    /// A single attempt: `None` when another holder has the lock.
    pub fn try_acquire(&self, kind: LockKind) -> Result<Option<HeldLock>> {
        let (path, mode) = self.target(kind);
        try_lock_file(&path, mode)
    }

    fn target(&self, kind: LockKind) -> (PathBuf, Mode) {
        let (name, mode) = match kind {
            LockKind::MaintenanceExclusive => (MAINTENANCE_LOCK, Mode::Exclusive),
            LockKind::DatasetShared => (DATASET_LOCK, Mode::Shared),
            LockKind::DatasetExclusive => (DATASET_LOCK, Mode::Exclusive),
            LockKind::StagingReview(staged) => {
                let review = crate::layout::review_lock(&self.root, staged.0);
                return (review, Mode::Exclusive);
            }
        };
        (self.root.join(name), mode)
    }
}

impl ProfileLock for FileProfileLock {
    /// Polls for two seconds, then returns [`BackendError::Busy`].
    fn acquire(&self, kind: LockKind) -> Result<HeldLock> {
        let (path, mode) = self.target(kind);
        lock_file(&path, mode)
    }
}

pub(crate) fn lock_file(path: &Path, mode: Mode) -> Result<HeldLock> {
    let deadline = Instant::now() + WAIT_LIMIT;
    loop {
        if let Some(held) = try_lock_file(path, mode)? {
            return Ok(held);
        }
        if Instant::now() >= deadline {
            return Err(BackendError::Busy);
        }
        thread::sleep(POLL_INTERVAL);
    }
}

pub(crate) fn try_lock_file(path: &Path, mode: Mode) -> Result<Option<HeldLock>> {
    let file = owner_only::open_file(path)?;
    let attempt = match mode {
        Mode::Shared => file.try_lock_shared(),
        Mode::Exclusive => file.try_lock(),
    };
    match attempt {
        Ok(()) => Ok(Some(HeldLock::new(file))),
        Err(TryLockError::WouldBlock) => Ok(None),
        Err(TryLockError::Error(error)) => Err(owner_only::storage_error(error)),
    }
}
