//! What a GUI start clears away from interrupted operations.

use std::{
    fs::{self, DirBuilder},
    io,
};
use wl_application::documents::{IssueJournalTx, journal};
use wl_application::{
    BusinessStore, DatasetFiles, DatasetLayout, InspectDepth, LockKind, ProfileCatalog,
    ProfileLock, StagedRestoreState, recover_interrupted,
};
use wl_backend_api::{BackendError, DamageReason, DatasetState, Result, StagedRestoreId};
use wl_domain::{RecordId, UtcTimestamp};
use wl_persistence::{SqliteDatasetFiles, SqliteProfileCatalog};
use wl_platform::ProfileLayout;

use crate::LocalBackend;
use crate::backups::ProfileWorkspace;
use crate::business::documents::{issue_lock, publish};
use crate::business::files::recover_files;

/// Best effort: skipped while a maintenance operation runs, and a failure never
/// stops the GUI from opening. Whatever stays behind is retried at next start.
pub(crate) fn clean_up(layout: &ProfileLayout, catalog: &SqliteProfileCatalog, now: UtcTimestamp) {
    let Ok(Some(_held)) = layout.locks().try_acquire(LockKind::MaintenanceExclusive) else {
        return;
    };
    for id in layout.remove_abandoned_staging().unwrap_or_default() {
        // Backup staging has no restore record, and is ignored.
        let _ = catalog.end_staged_restore(StagedRestoreId(id), StagedRestoreState::Discarded);
    }
    let _ = recover_interrupted(catalog, &ProfileWorkspace::new(layout.clone()), now);
    let _ = quarantine_orphans(layout, catalog);
}

/// Closes the issue journals an interrupted process left, and writes the working
/// copies still owed. Skipped while any process is issuing, and, like the rest
/// of the clean-up, never stops the GUI from opening.
pub(crate) fn recover_issues(backend: &LocalBackend) {
    let _ = recover(backend);
}

/// Recovers the journaled file operations an interrupted process left, under
/// the same rule.
pub(crate) fn recover_file_operations(backend: &LocalBackend) {
    let _ = recover_files(backend);
}

fn recover(backend: &LocalBackend) -> Result<()> {
    let store = backend.store();
    if store.read(|tx| tx.unfinished_journals())?.is_empty() {
        return Ok(());
    }
    let lock = issue_lock(backend)?;
    if lock.try_lock().is_err() {
        return Ok(());
    }
    let committed = {
        let _held = backend.locks()?.acquire(LockKind::DatasetShared)?;
        store.write(|tx| journal::recover(tx, backend.clock.now()))?
    };
    for row in committed {
        publish(backend, &row)?;
    }
    Ok(())
}

/// Moves aside the dataset directories that no registry row names. Without a
/// healthy registry nothing is known to be an orphan, so nothing moves.
fn quarantine_orphans(layout: &ProfileLayout, catalog: &SqliteProfileCatalog) -> Result<()> {
    let state = SqliteDatasetFiles.inspect(&layout.legacy(), InspectDepth::Startup)?;
    if matches!(
        state,
        DatasetState::Damaged(DamageReason::RegistryDamaged) | DatasetState::Inaccessible(_)
    ) {
        return Ok(());
    }
    let entries = match fs::read_dir(layout.root().join("datasets")) {
        Ok(entries) => entries,
        Err(cause) if cause.kind() == io::ErrorKind::NotFound => return Ok(()),
        Err(_) => return Err(BackendError::Storage),
    };
    let registered = catalog.registered_instances()?;
    let mut builder = DirBuilder::new();
    builder.recursive(true);
    #[cfg(unix)]
    std::os::unix::fs::DirBuilderExt::mode(&mut builder, 0o700);
    for entry in entries {
        let entry = entry.map_err(|_| BackendError::Storage)?;
        let name = entry.file_name();
        let Some(Ok(instance)) = name.to_str().map(RecordId::parse) else {
            continue;
        };
        if registered.contains(&instance) {
            continue;
        }
        builder
            .create(layout.quarantine())
            .map_err(|_| BackendError::Storage)?;
        let target = layout.quarantine().join(format!("orphan-{instance}"));
        fs::rename(entry.path(), target).map_err(|_| BackendError::Storage)?;
    }
    Ok(())
}
