//! A synthetic profile with the callers the business tests need.

use std::sync::Arc;

use tempfile::TempDir;
use wl_backend_api::{AccessMode, DatasetAdmin, ExternalInterface, PolicyAdmin, UserConfirmed};
use wl_platform::SystemClock;

use crate::{GuiBackend, LocalBackend};

/// An initialized dataset in its own directory, removed on drop. Every external
/// interface starts Disabled.
pub(crate) struct Profile {
    pub(crate) gui: GuiBackend,
    dir: TempDir,
}

impl Profile {
    pub(crate) fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let gui = GuiBackend::initialize(dir.path(), Arc::new(SystemClock)).unwrap();
        gui.create_dataset(UserConfirmed::by_owner()).unwrap();
        Self { gui, dir }
    }

    /// The backend the owner's external tool `interface` is composed with.
    pub(crate) fn external(&self, interface: ExternalInterface) -> LocalBackend {
        LocalBackend::external(self.dir.path().into(), interface)
    }

    pub(crate) fn set_mode(&self, interface: ExternalInterface, mode: AccessMode) {
        let revision = self.gui.policy(interface).unwrap().revision;
        self.gui
            .set_policy(interface, mode, revision, true)
            .unwrap();
    }
}
