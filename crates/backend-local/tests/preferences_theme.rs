//! The theme preference of the local backend (FR-34, FR-35, NFR-10).
//!
//! The data directory is redirected through `XDG_DATA_HOME` by running each test
//! again in a child process, so only Linux runs these.
#![cfg(target_os = "linux")]

use std::{fs, process::Command};

use wl_application::{LockKind, ProfileCatalog, ProfileLock};
use wl_backend_api::{
    BackendError, DatasetAdmin, Language, PreferenceAdmin, ThemeMode, UserConfirmed,
};
use wl_backend_local::GuiBackend;
use wl_persistence::SqliteProfileCatalog;
use wl_platform::{ProfileLayout, SystemClock};

const CHILD: &str = "WL_THEME_CHILD";
const PROFILE: &str = "theme";

/// Runs `body` in a child of this test binary whose data directory is its own.
fn isolated(test: &str, body: impl FnOnce()) {
    if std::env::var_os(CHILD).is_some() {
        return body();
    }
    let work = tempfile::tempdir().unwrap();
    let status = Command::new(std::env::current_exe().unwrap())
        .args(["--exact", test, "--nocapture"])
        .env(CHILD, "1")
        .env("XDG_DATA_HOME", work.path().join("data"))
        .status()
        .unwrap();
    assert!(status.success(), "{test} failed in its child process");
}

fn open() -> GuiBackend {
    GuiBackend::open_profile(PROFILE).unwrap()
}

#[test]
fn fr_34_the_theme_survives_a_restart() {
    isolated("fr_34_the_theme_survives_a_restart", || {
        assert_eq!(open().theme(), Ok(ThemeMode::System));
        for mode in [ThemeMode::Dark, ThemeMode::Light, ThemeMode::System] {
            open().set_theme(mode).unwrap();
            assert_eq!(open().theme(), Ok(mode));
        }
    });
}

#[test]
fn fr_34_a_held_maintenance_lock_refuses_the_theme_like_the_language() {
    isolated(
        "fr_34_a_held_maintenance_lock_refuses_the_theme_like_the_language",
        || {
            let gui = open();
            let root = wl_platform::development_profile_dir(PROFILE).unwrap();
            let locks = ProfileLayout::open(&root, std::sync::Arc::new(SystemClock))
                .unwrap()
                .locks();
            let held = locks.acquire(LockKind::MaintenanceExclusive).unwrap();

            let refused = gui.set_theme(ThemeMode::Dark).unwrap_err();

            assert_eq!(Err(refused), gui.set_language(Language::En));
            assert_eq!(refused, BackendError::Busy);
            let message = refused.to_string();
            for private in [
                root.to_str().unwrap(),
                "profile",
                "SQL",
                env!("CARGO_PKG_VERSION"),
            ] {
                assert!(!message.contains(private), "{message}");
            }
            assert_eq!(gui.theme(), Ok(ThemeMode::System));
            drop(held);
            assert_eq!(gui.set_theme(ThemeMode::Dark), Ok(()));
        },
    );
}

#[test]
fn fr_34_the_last_of_two_writers_wins() {
    isolated("fr_34_the_last_of_two_writers_wins", || {
        let (first, second) = (open(), open());
        first.set_theme(ThemeMode::Light).unwrap();
        second.set_theme(ThemeMode::Dark).unwrap();
        assert_eq!(first.theme(), Ok(ThemeMode::Dark));
    });
}

#[test]
fn nfr_10_the_theme_needs_no_business_store() {
    isolated("nfr_10_the_theme_needs_no_business_store", || {
        let gui = open();
        gui.create_dataset(UserConfirmed::by_owner()).unwrap();
        let root = wl_platform::development_profile_dir(PROFILE).unwrap();
        let active = SqliteProfileCatalog::new(&root).active().unwrap().unwrap();
        let store = active.location.directory().join("business.sqlite");

        fs::write(&store, b"not a database").unwrap();
        gui.set_theme(ThemeMode::Dark).unwrap();
        assert_eq!(open().theme(), Ok(ThemeMode::Dark));

        fs::remove_file(&store).unwrap();
        open().set_theme(ThemeMode::Light).unwrap();
        assert_eq!(open().theme(), Ok(ThemeMode::Light));
        assert!(!store.exists());
    });
}

#[test]
fn nfr_10_a_damaged_registry_reads_system() {
    isolated("nfr_10_a_damaged_registry_reads_system", || {
        let gui = open();
        let root = wl_platform::development_profile_dir(PROFILE).unwrap();
        fs::create_dir_all(&root).unwrap();
        fs::write(root.join("profile.sqlite"), b"not a database").unwrap();
        assert_eq!(gui.theme(), Ok(ThemeMode::System));
    });
}
