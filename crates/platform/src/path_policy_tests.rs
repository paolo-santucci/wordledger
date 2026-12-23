use std::{
    fs, io,
    path::{Path, PathBuf},
};

use tempfile::TempDir;
use wl_application::PathPolicy;
use wl_backend_api::{BackupRunId, PathRejection};
use wl_domain::RecordId;

use crate::{FilesystemPathPolicy, path_policy::folder_rejection, remove_partial_copy};

/// A profile and an unrelated folder, side by side.
struct Fixture {
    directory: TempDir,
    profile: PathBuf,
    folder: PathBuf,
}

impl Fixture {
    fn new() -> Self {
        let directory = tempfile::tempdir().unwrap();
        let base = fs::canonicalize(directory.path()).unwrap();
        let profile = base.join("profile");
        let folder = base.join("backups");
        fs::create_dir_all(profile.join("datasets")).unwrap();
        fs::create_dir(&folder).unwrap();
        Self {
            directory,
            profile,
            folder,
        }
    }

    fn base(&self) -> PathBuf {
        fs::canonicalize(self.directory.path()).unwrap()
    }

    fn policy(&self) -> FilesystemPathPolicy {
        FilesystemPathPolicy::new(&self.profile).unwrap()
    }

    /// A policy that sees every volume as case-insensitive.
    fn folding_policy(&self) -> FilesystemPathPolicy {
        let mut policy = self.policy();
        policy.probe = |_| Ok(true);
        policy
    }

    fn unwritable_policy(&self) -> FilesystemPathPolicy {
        let mut policy = self.policy();
        policy.probe = |_| Err(io::ErrorKind::PermissionDenied.into());
        policy
    }
}

fn entries(directory: &Path) -> usize {
    fs::read_dir(directory).unwrap().count()
}

#[test]
fn a_normal_folder_is_accepted_canonically_and_left_empty() {
    let fixture = Fixture::new();
    let roundabout = fixture.profile.join("..").join("backups");

    let policy = fixture.policy();

    assert_eq!(
        policy.check_destination(&fixture.folder),
        Ok(fixture.folder.clone())
    );
    assert_eq!(
        policy.check_destination(&roundabout),
        Ok(fixture.folder.clone())
    );
    assert_eq!(entries(&fixture.folder), 0);
}

#[test]
fn a_destination_must_be_an_absolute_existing_folder() {
    let fixture = Fixture::new();
    let file = fixture.folder.join("notes.txt");
    fs::write(&file, b"keep").unwrap();
    let policy = fixture.policy();

    for (path, rejection) in [
        (PathBuf::from("backups"), PathRejection::NotAbsolute),
        (PathBuf::new(), PathRejection::NotAbsolute),
        (fixture.base().join("absent"), PathRejection::Missing),
        (file.clone(), PathRejection::NotADirectory),
        (file.join("below"), PathRejection::NotADirectory),
    ] {
        assert_eq!(policy.check_destination(&path), Err(rejection), "{path:?}");
    }
}

/// The error Windows gives for a path through a file, given on every system.
#[test]
fn a_path_reported_missing_below_a_file_is_not_a_directory() {
    let fixture = Fixture::new();
    let file = fixture.folder.join("notes.txt");
    fs::write(&file, b"keep").unwrap();
    let missing = io::Error::from(io::ErrorKind::NotFound);

    for (path, rejection) in [
        (file.join("below"), PathRejection::NotADirectory),
        (file.join("far").join("below"), PathRejection::NotADirectory),
        (fixture.folder.join("absent"), PathRejection::Missing),
    ] {
        assert_eq!(folder_rejection(&path, &missing), rejection, "{path:?}");
    }
}

#[test]
fn a_destination_must_be_writable() {
    let fixture = Fixture::new();

    assert_eq!(
        fixture
            .unwritable_policy()
            .check_destination(&fixture.folder),
        Err(PathRejection::NotWritable)
    );
}

#[test]
fn a_destination_and_the_profile_must_not_include_each_other() {
    let fixture = Fixture::new();
    let traversal = fixture.folder.join("..").join("profile");
    let policy = fixture.policy();

    for (path, rejection) in [
        (fixture.profile.clone(), PathRejection::InsideProfile),
        (
            fixture.profile.join("datasets"),
            PathRejection::InsideProfile,
        ),
        (traversal, PathRejection::InsideProfile),
        (fixture.base(), PathRejection::ContainsProfile),
    ] {
        assert_eq!(policy.check_destination(&path), Err(rejection), "{path:?}");
    }
    assert_eq!(entries(&fixture.profile), 1);
}

#[test]
fn a_case_variant_of_the_profile_is_inside_it_on_a_case_insensitive_volume() {
    let fixture = Fixture::new();
    let variant = fixture.base().join("PROFILE").join("copies");
    fs::create_dir_all(&variant).unwrap();

    assert_eq!(
        fixture.folding_policy().check_destination(&variant),
        Err(PathRejection::InsideProfile)
    );
}

#[cfg(target_os = "linux")]
#[test]
fn a_case_variant_is_another_folder_on_a_case_sensitive_volume() {
    let fixture = Fixture::new();
    let variant = fixture.base().join("PROFILE");
    fs::create_dir(&variant).unwrap();

    assert_eq!(
        fixture.policy().check_destination(&variant),
        Ok(variant.clone())
    );
}

#[test]
fn a_destination_already_chosen_is_a_duplicate() {
    let fixture = Fixture::new();
    let chosen = [fixture.folder.clone()];
    let roundabout = fixture.profile.join("..").join("backups");
    let variant = fixture.base().join("Backups");
    fs::create_dir_all(&variant).unwrap();

    let policy = fixture.policy().with_destinations(&chosen);
    for path in [&fixture.folder, &roundabout] {
        assert_eq!(
            policy.check_destination(path),
            Err(PathRejection::Duplicate),
            "{path:?}"
        );
    }
    assert_eq!(
        fixture
            .folding_policy()
            .with_destinations(&chosen)
            .check_destination(&variant),
        Err(PathRejection::Duplicate)
    );
}

#[test]
fn a_new_identity_file_outside_profile_and_destinations_is_accepted_and_not_created() {
    let fixture = Fixture::new();
    let keys = fixture.base().join("keys");
    fs::create_dir(&keys).unwrap();
    let wanted = keys.join("identity.txt");

    let checked = fixture
        .policy()
        .check_identity_location(&wanted, std::slice::from_ref(&fixture.folder));

    assert_eq!(checked, Ok(wanted));
    assert_eq!(entries(&keys), 0);
}

#[test]
fn an_identity_location_is_refused_with_its_reason() {
    let fixture = Fixture::new();
    let existing = fixture.base().join("existing.txt");
    fs::write(&existing, b"keep").unwrap();
    let destinations = [fixture.folder.clone()];
    let policy = fixture.policy();

    for (path, rejection) in [
        (PathBuf::from("identity.txt"), PathRejection::NotAbsolute),
        (existing.clone(), PathRejection::AlreadyExists),
        (fixture.folder.clone(), PathRejection::AlreadyExists),
        (
            fixture.folder.join("identity.txt"),
            PathRejection::InsideDestination,
        ),
        (
            fixture.profile.join("identity.txt"),
            PathRejection::InsideProfile,
        ),
        (
            fixture.base().join("absent").join("identity.txt"),
            PathRejection::Missing,
        ),
        (existing.join("identity.txt"), PathRejection::NotADirectory),
    ] {
        assert_eq!(
            policy.check_identity_location(&path, &destinations),
            Err(rejection),
            "{path:?}"
        );
    }
    assert_eq!(fs::read(&existing).unwrap(), b"keep");
}

#[test]
fn an_identity_location_must_be_writable() {
    let fixture = Fixture::new();

    assert_eq!(
        fixture
            .unwritable_policy()
            .check_identity_location(&fixture.folder.join("identity.txt"), &[]),
        Err(PathRejection::NotWritable)
    );
}

#[test]
fn a_case_variant_of_a_destination_holds_no_identity_on_a_case_insensitive_volume() {
    let fixture = Fixture::new();
    let variant = fixture.base().join("BACKUPS");
    fs::create_dir_all(&variant).unwrap();

    assert_eq!(
        fixture.folding_policy().check_identity_location(
            &variant.join("identity.txt"),
            std::slice::from_ref(&fixture.folder)
        ),
        Err(PathRejection::InsideDestination)
    );
}

#[cfg(unix)]
#[test]
fn symbolic_links_are_resolved_before_checking() {
    use std::os::unix::fs::symlink;

    let fixture = Fixture::new();
    let into_profile = fixture.base().join("into-profile");
    symlink(fixture.profile.join("datasets"), &into_profile).unwrap();
    let alias = fixture.base().join("alias");
    symlink(&fixture.folder, &alias).unwrap();
    let dangling = fixture.base().join("dangling");
    symlink(fixture.base().join("nowhere"), &dangling).unwrap();
    let destinations = [fixture.folder.clone()];
    let policy = fixture.policy().with_destinations(&destinations);

    assert_eq!(
        policy.check_destination(&into_profile),
        Err(PathRejection::InsideProfile)
    );
    assert_eq!(
        policy.check_destination(&alias),
        Err(PathRejection::Duplicate)
    );
    for (path, rejection) in [
        (
            into_profile.join("identity.txt"),
            PathRejection::InsideProfile,
        ),
        (alias.join("identity.txt"), PathRejection::InsideDestination),
        (dangling, PathRejection::AlreadyExists),
    ] {
        assert_eq!(
            policy.check_identity_location(&path, &destinations),
            Err(rejection),
            "{path:?}"
        );
    }
}

fn run(byte: u8) -> BackupRunId {
    BackupRunId(RecordId::from_bytes([byte; 16]))
}

fn partial_of(directory: &Path, run: BackupRunId) -> PathBuf {
    directory.join(format!(".wordledger-partial-{}.tmp", run.0))
}

#[test]
fn only_the_partial_copy_of_the_given_run_is_removed() {
    let fixture = Fixture::new();
    let interrupted = partial_of(&fixture.folder, run(1));
    let kept = [
        partial_of(&fixture.folder, run(2)),
        fixture
            .folder
            .join("wordledger-20260304T050607Z-01010101.zip.age"),
        fixture.folder.join("notes.tmp"),
    ];
    for file in kept.iter().chain([&interrupted]) {
        fs::write(file, b"bytes").unwrap();
    }

    assert_eq!(remove_partial_copy(&fixture.folder, run(1)), Ok(()));

    assert!(!interrupted.exists());
    assert!(kept.iter().all(|file| file.is_file()));
    // What is already gone, folder included, is not a failure.
    assert_eq!(remove_partial_copy(&fixture.folder, run(1)), Ok(()));
    let unplugged = fixture.base().join("unplugged");
    assert_eq!(remove_partial_copy(&unplugged, run(1)), Ok(()));
}
