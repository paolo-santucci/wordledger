//! A synthetic development profile of its own. Each test runs again in a child
//! of its test binary, because the external backends find their profile only
//! through the environment. Where `XDG_DATA_HOME` is not honoured, the profile
//! is removed at the end.

use std::{env, fs, path::PathBuf, process::Command};

use wl_backend_api::{AccessMode, DatasetAdmin, ExternalInterface, PolicyAdmin, UserConfirmed};
use wl_backend_local::GuiBackend;

#[path = "issuing.rs"]
pub mod issuing;

const CHILD: &str = "WL_MATRIX_CHILD";

/// An initialized dataset; every external interface starts Disabled.
pub struct Profile {
    pub gui: GuiBackend,
    /// The profile directory.
    pub root: PathBuf,
}

impl Profile {
    fn open() -> Self {
        let name = env::var(wl_platform::DEVELOPMENT_PROFILE_ENV).expect("a test profile");
        let gui = GuiBackend::open_profile(&name).unwrap();
        gui.create_dataset(UserConfirmed::by_owner()).unwrap();
        issuing::ready(&gui);
        let root = wl_platform::development_profile_dir(&name).unwrap();
        Self { gui, root }
    }

    pub fn set_mode(&self, interface: ExternalInterface, mode: AccessMode) {
        let revision = self.gui.policy(interface).unwrap().revision;
        self.gui
            .set_policy(interface, mode, revision, true)
            .unwrap();
    }
}

impl Drop for Profile {
    fn drop(&mut self) {
        // Best effort: only synthetic data can be left.
        let _ = fs::remove_dir_all(&self.root);
    }
}

/// Runs `body` over a new profile, in a child of this test binary whose data
/// directory is its own. `test` is the name of the calling test.
pub fn isolated(test: &str, body: impl FnOnce(&Profile)) {
    if env::var_os(CHILD).is_some() {
        return body(&Profile::open());
    }
    let work = tempfile::tempdir().unwrap();
    // Unique per run and per test, within the 64 characters of a profile name.
    let mut name = format!("m3-{}-{}", std::process::id(), test.replace('_', "-"));
    name.truncate(64);
    let status = Command::new(env::current_exe().unwrap())
        .args(["--exact", test, "--include-ignored", "--nocapture"])
        .env(CHILD, "1")
        .env("XDG_DATA_HOME", work.path().join("data"))
        .env(wl_platform::DEVELOPMENT_PROFILE_ENV, name)
        .status()
        .unwrap();
    assert!(status.success(), "{test} failed in its child process");
}
