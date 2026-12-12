//! What a GUI start clears away from interrupted operations.

use std::{
    fs::{self, DirBuilder},
    io,
};
use wl_application::{DatasetFiles, DatasetLayout, InspectDepth, LockKind, ProfileCatalog};
use wl_backend_api::{BackendError, DamageReason, DatasetState, Result};
use wl_domain::RecordId;
use wl_persistence::{SqliteDatasetFiles, SqliteProfileCatalog};
use wl_platform::ProfileLayout;

/// Best effort: skipped while a maintenance operation runs, and a failure never
/// stops the GUI from opening. Whatever stays behind is retried at next start.
pub(crate) fn clean_up(layout: &ProfileLayout, catalog: &SqliteProfileCatalog) {
    let Ok(Some(_held)) = layout.locks().try_acquire(LockKind::MaintenanceExclusive) else {
        return;
    };
    let _ = layout.remove_abandoned_staging();
    let _ = quarantine_orphans(layout, catalog);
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
