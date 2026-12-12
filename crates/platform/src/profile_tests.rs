use std::{
    collections::HashSet,
    fs,
    path::Path,
    sync::Arc,
    time::{Duration, Instant},
};

use wl_application::{DatasetLayout, LockKind, ProfileLock};
use wl_backend_api::BackendError;
use wl_domain::{Clock, FixedClock, IdSource, RecordId, UtcTimestamp};

use crate::{FileProfileLock, ProfileLayout, RandomIdSource, SystemClock};

fn clock() -> Arc<FixedClock> {
    let now = UtcTimestamp::parse_rfc3339("2026-03-04T05:06:07.890Z").unwrap();
    Arc::new(FixedClock::new(now))
}

fn layout(root: &Path) -> ProfileLayout {
    ProfileLayout::open(root, clock()).unwrap()
}

fn id(byte: u8) -> RecordId {
    RecordId::from_bytes([byte; 16])
}

fn assert_busy_after_two_seconds(locks: &FileProfileLock, kind: LockKind) {
    let started = Instant::now();
    assert!(matches!(locks.acquire(kind), Err(BackendError::Busy)));
    let waited = started.elapsed();
    assert!(waited >= Duration::from_secs(2), "{waited:?}");
    assert!(waited < Duration::from_secs(5), "{waited:?}");
}

#[test]
fn shared_locks_coexist_and_block_an_exclusive_one() {
    let directory = tempfile::tempdir().unwrap();
    let locks = layout(directory.path()).locks();
    let _first = locks.acquire(LockKind::DatasetShared).unwrap();
    let _second = locks.acquire(LockKind::DatasetShared).unwrap();
    assert_busy_after_two_seconds(&locks, LockKind::DatasetExclusive);
}

#[test]
fn exclusive_locks_conflict_across_handles_until_dropped() {
    let directory = tempfile::tempdir().unwrap();
    let layout = layout(directory.path());
    let held = layout
        .locks()
        .acquire(LockKind::MaintenanceExclusive)
        .unwrap();
    assert_busy_after_two_seconds(&layout.locks(), LockKind::MaintenanceExclusive);
    // The dataset lock is a different file.
    let _dataset = layout.locks().acquire(LockKind::DatasetExclusive).unwrap();
    drop(held);
    layout
        .locks()
        .acquire(LockKind::MaintenanceExclusive)
        .unwrap();
}

#[test]
fn a_single_attempt_reports_a_held_lock_without_waiting() {
    let directory = tempfile::tempdir().unwrap();
    let locks = layout(directory.path()).locks();
    let held = locks.try_acquire(LockKind::MaintenanceExclusive).unwrap();
    assert!(held.is_some());
    let started = Instant::now();
    let second = locks.try_acquire(LockKind::MaintenanceExclusive).unwrap();
    assert!(second.is_none());
    assert!(started.elapsed() < Duration::from_secs(1));
}

#[test]
fn paths_stay_inside_their_areas() {
    let directory = tempfile::tempdir().unwrap();
    let root = directory.path();
    let layout = layout(root);
    assert_eq!(layout.legacy().directory(), root);
    assert_eq!(layout.registry(), root.join("profile.sqlite"));
    for byte in [0x00, 0x2e, 0x2f, 0x5c, 0xff] {
        let location = layout.new_dataset(id(byte)).unwrap();
        assert_eq!(location.directory().parent(), Some(&*root.join("datasets")));
        assert!(location.directory().is_dir());
    }
    for text in ["..", "../../../../../../../../../../etc", "/etc"] {
        assert!(RecordId::parse(text).is_err());
    }
    let stamped = format!("20260304T050607Z-{}", id(7));
    assert_eq!(
        layout.new_protection_snapshot(id(7)).unwrap(),
        root.join("protection")
            .join(&stamped)
            .join("business.sqlite")
    );
    assert_eq!(layout.quarantine(), root.join("quarantine"));
    let quarantined = layout.new_quarantine(id(7)).unwrap();
    assert_eq!(quarantined, root.join("quarantine").join(stamped));
    assert!(quarantined.is_dir());
}

#[test]
fn an_existing_dataset_directory_is_never_reused() {
    let directory = tempfile::tempdir().unwrap();
    let layout = layout(directory.path());
    layout.new_dataset(id(1)).unwrap();
    assert_eq!(layout.new_dataset(id(1)), Err(BackendError::Storage));
}

#[test]
fn abandoned_staging_is_removed_and_reviewed_staging_survives() {
    let directory = tempfile::tempdir().unwrap();
    let layout = layout(directory.path());
    let abandoned = layout.new_staging(id(1)).unwrap();
    fs::create_dir(abandoned.join("dataset")).unwrap();
    fs::write(abandoned.join("dataset").join("business.sqlite"), b"plain").unwrap();
    let reviewed = layout.new_staging(id(2)).unwrap();
    let review = layout.lock_review(id(2)).unwrap();
    let unrelated = directory.path().join("staging").join("notes.txt");
    fs::write(&unrelated, b"keep").unwrap();

    assert_eq!(layout.staging_entries(), Ok(vec![id(1), id(2)]));
    assert_eq!(layout.remove_abandoned_staging(), Ok(vec![id(1)]));
    assert!(!abandoned.exists());
    assert!(reviewed.is_dir());
    assert!(unrelated.is_file());
    assert!(matches!(layout.lock_review(id(2)), Err(BackendError::Busy)));

    drop(review);
    assert_eq!(layout.remove_abandoned_staging(), Ok(vec![id(2)]));
    assert!(!reviewed.exists());
}

const HOLDER_ROOT: &str = "WL_PLATFORM_TEST_HOLDER_ROOT";
const HOLDER_READY: &str = "holder-ready";

/// Kills the child even when an assertion fails first.
struct Killed(std::process::Child);

impl Drop for Killed {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// The reviewer is a child of this binary, killed while it holds the lock.
#[test]
fn staging_of_a_killed_reviewer_is_removed() {
    if let Some(root) = std::env::var_os(HOLDER_ROOT) {
        let root = Path::new(&root);
        let _review = layout(root).lock_review(id(5)).unwrap();
        fs::write(root.join(HOLDER_READY), b"").unwrap();
        std::thread::sleep(Duration::from_secs(60));
        return;
    }
    let directory = tempfile::tempdir().unwrap();
    let layout = layout(directory.path());
    let staging = layout.new_staging(id(5)).unwrap();
    let holder = Killed(
        std::process::Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "profile_tests::staging_of_a_killed_reviewer_is_removed",
            ])
            .env(HOLDER_ROOT, directory.path())
            .spawn()
            .unwrap(),
    );
    let started = Instant::now();
    while !directory.path().join(HOLDER_READY).exists() {
        assert!(
            started.elapsed() < Duration::from_secs(30),
            "no lock holder"
        );
        std::thread::sleep(Duration::from_millis(20));
    }
    assert_eq!(layout.remove_abandoned_staging(), Ok(Vec::new()));
    assert!(staging.is_dir());

    drop(holder);

    assert_eq!(layout.remove_abandoned_staging(), Ok(vec![id(5)]));
    assert!(!staging.exists());
}

#[test]
fn finished_staging_is_removed_by_id() {
    let directory = tempfile::tempdir().unwrap();
    let layout = layout(directory.path());
    assert_eq!(layout.staging_entries(), Ok(Vec::new()));
    let staging = layout.new_staging(id(3)).unwrap();
    layout.remove_staging(id(3)).unwrap();
    assert!(!staging.exists());
    // Removing what is already gone is not a failure.
    layout.remove_staging(id(3)).unwrap();
}

#[test]
fn ids_are_distinct() {
    let ids: HashSet<RecordId> = (0..10_000).map(|_| RandomIdSource.next_id()).collect();
    assert_eq!(ids.len(), 10_000);
}

#[test]
fn system_time_round_trips_as_a_timestamp() {
    let now = SystemClock.now();
    assert_eq!(UtcTimestamp::parse_rfc3339(&now.to_rfc3339()), Ok(now));
    assert!(now.date().year() >= 2026);
}

#[cfg(unix)]
mod unix {
    use std::{os::unix::fs::PermissionsExt, process::Command};

    use super::*;

    const UMASK_ROOT: &str = "WL_PLATFORM_TEST_UMASK_ROOT";

    fn mode(path: &Path) -> u32 {
        fs::metadata(path).unwrap().permissions().mode() & 0o777
    }

    fn set_mode(path: &Path, mode: u32) {
        fs::set_permissions(path, fs::Permissions::from_mode(mode)).unwrap();
    }

    fn create_everything_and_check_modes(root: &Path) {
        let layout = layout(root);
        let locks = layout.locks();
        let _maintenance = locks.acquire(LockKind::MaintenanceExclusive).unwrap();
        let _dataset = locks.acquire(LockKind::DatasetShared).unwrap();
        let dataset = layout.new_dataset(id(1)).unwrap();
        let snapshot = layout.new_protection_snapshot(id(2)).unwrap();
        let quarantined = layout.new_quarantine(id(3)).unwrap();
        let staging = layout.new_staging(id(4)).unwrap();
        let _review = layout.lock_review(id(4)).unwrap();

        for directory in [
            root,
            &root.join("datasets"),
            &root.join("protection"),
            &root.join("quarantine"),
            &root.join("staging"),
            dataset.directory(),
            snapshot.parent().unwrap(),
            &quarantined,
            &staging,
        ] {
            assert_eq!(mode(directory), 0o700, "{}", directory.display());
        }
        for file in [
            root.join("maintenance.lock"),
            root.join("dataset.lock"),
            staging.join("review.lock"),
        ] {
            assert_eq!(mode(&file), 0o600, "{}", file.display());
        }
    }

    /// The umask is process-wide, so the check runs in a child of this binary.
    #[test]
    fn a_permissive_umask_still_yields_owner_only_modes() {
        if let Some(root) = std::env::var_os(UMASK_ROOT) {
            create_everything_and_check_modes(Path::new(&root));
            return;
        }
        let directory = tempfile::tempdir().unwrap();
        let status = Command::new("sh")
            .args(["-c", r#"umask 000 && exec "$0" "$@""#])
            .arg(std::env::current_exe().unwrap())
            .arg("--exact")
            .arg("profile_tests::unix::a_permissive_umask_still_yields_owner_only_modes")
            .env(UMASK_ROOT, directory.path().join("nested").join("profile"))
            .status()
            .unwrap();
        assert!(status.success());
        assert!(
            directory
                .path()
                .join("nested/profile/dataset.lock")
                .is_file()
        );
    }

    #[test]
    fn broader_existing_entries_are_restricted_on_open() {
        let directory = tempfile::tempdir().unwrap();
        let root = directory.path().join("profile");
        let dataset = root.join("datasets").join(id(1).to_string());
        fs::create_dir_all(&dataset).unwrap();
        let files = [
            root.join("access.sqlite"),
            root.join("business.sqlite"),
            root.join("dataset.lock"),
            dataset.join("business.sqlite"),
        ];
        for file in &files {
            fs::write(file, b"").unwrap();
            set_mode(file, 0o666);
        }
        let directories = [&root, &root.join("datasets"), &dataset];
        for path in directories {
            set_mode(path, 0o755);
        }
        // A link is never followed out of the profile.
        let outside = directory.path().join("outside");
        fs::write(&outside, b"").unwrap();
        set_mode(&outside, 0o644);
        std::os::unix::fs::symlink(&outside, root.join("link")).unwrap();

        layout(&root);

        for path in directories {
            assert_eq!(mode(path), 0o700, "{}", path.display());
        }
        for file in &files {
            assert_eq!(mode(file), 0o600, "{}", file.display());
        }
        assert_eq!(mode(&outside), 0o644);
    }

    #[test]
    fn an_unwritable_lock_directory_is_a_permission_failure_not_busy() {
        let directory = tempfile::tempdir().unwrap();
        let locks = layout(directory.path()).locks();
        set_mode(directory.path(), 0o500);
        // A privileged user ignores modes; there is nothing to observe then.
        let privileged = fs::write(directory.path().join("probe"), b"").is_ok();
        let result = locks.acquire(LockKind::DatasetShared);
        set_mode(directory.path(), 0o700);
        if !privileged {
            assert!(matches!(result, Err(BackendError::PermissionDenied)));
        }
    }

    /// `/proc/sys` refuses mode changes from every user, so nothing is altered.
    #[cfg(target_os = "linux")]
    #[test]
    fn a_root_that_cannot_be_restricted_is_a_typed_error() {
        let result = ProfileLayout::open("/proc/sys", clock());
        assert!(matches!(result, Err(BackendError::PermissionDenied)));
    }
}
