//! Saved views over the local profile (FR-25, FR-33, FR-60). They are the
//! owner's: only `GuiBackend` implements `ViewAdmin`, and the registry keeps
//! `view.*` hidden from the command line and MCP.

use wl_application::views::{ViewService, ViewStore, builtin_catalogs};
use wl_application::{LockKind, ProfileLock};
use wl_backend_api::{ModuleId, OperationId, Result, SaveView, SavedView, ViewId, ViewKind};
use wl_platform::RandomIdSource;

use crate::{LocalBackend, SharedClock};

/// Runs `action` as `operation` with the dataset held shared, over the views
/// service composed for this backend.
fn serving<T>(
    backend: &LocalBackend,
    operation: OperationId,
    action: impl FnOnce(&ViewService<'_>) -> Result<T>,
) -> Result<T> {
    backend.precheck(operation)?;
    let _held = backend.locks()?.acquire(LockKind::DatasetShared)?;
    let store = backend.store();
    let clock = SharedClock(std::sync::Arc::clone(&backend.clock));
    let catalogs = builtin_catalogs();
    action(&ViewService {
        store: &store as &dyn ViewStore,
        catalogs: &catalogs,
        clock: &clock,
        ids: &RandomIdSource,
        actor: backend.actor(),
    })
}

pub(super) fn list_views(
    backend: &LocalBackend,
    module: ModuleId,
    kind: ViewKind,
) -> Result<Vec<SavedView>> {
    serving(backend, OperationId::ViewList, |views| {
        views.list(&module, kind)
    })
}

pub(super) fn save_view(backend: &LocalBackend, request: &SaveView) -> Result<SavedView> {
    serving(backend, OperationId::ViewSave, |views| views.save(request))
}

pub(super) fn rename_view(
    backend: &LocalBackend,
    id: ViewId,
    name: String,
    expected_revision: i64,
) -> Result<SavedView> {
    serving(backend, OperationId::ViewRename, |views| {
        views.rename(id, &name, expected_revision)
    })
}

pub(super) fn delete_view(
    backend: &LocalBackend,
    id: ViewId,
    expected_revision: i64,
) -> Result<()> {
    serving(backend, OperationId::ViewDelete, |views| {
        views.delete(id, expected_revision)
    })
}
