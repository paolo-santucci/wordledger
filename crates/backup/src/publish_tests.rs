use std::fs::{self, File};
use std::io::{self, ErrorKind, Write};
use std::path::{Path, PathBuf};

use sha2::{Digest, Sha256};
use wl_application::{CopyRecord, CopyState, Publisher, SealedArchive};
use wl_backend_api::{BackupRunId, CopyFailure};
use wl_domain::{FixedClock, RecordId, UtcTimestamp};

use crate::files::{self, CopyError};
use crate::publish::{FolderPublisher, Seams};

const CONTENT: &[u8] = b"synthetic sealed archive";
const NAME: &str = "wordlegger-20261212T100000Z-abababab.zip.age";

fn instant(text: &str) -> UtcTimestamp {
    UtcTimestamp::parse_rfc3339(text).unwrap()
}

fn publisher() -> FolderPublisher<FixedClock> {
    FolderPublisher::new(FixedClock::new(instant("2026-12-12T10:05:00.000Z")))
}

fn with(seams: Seams) -> FolderPublisher<FixedClock> {
    let mut publisher = publisher();
    publisher.seams = seams;
    publisher
}

fn run(byte: u8) -> BackupRunId {
    BackupRunId(RecordId::from_bytes([byte; 16]))
}

fn partial_name() -> String {
    format!(".wordlegger-partial-{}.tmp", "ab".repeat(16))
}

fn sha256(bytes: &[u8]) -> String {
    files::hex(&Sha256::digest(bytes))
}

struct Fixture {
    staging: tempfile::TempDir,
    destination: tempfile::TempDir,
}

impl Fixture {
    fn new() -> Self {
        let staging = tempfile::tempdir().unwrap();
        fs::write(staging.path().join("plain.zip.age"), CONTENT).unwrap();
        Self {
            staging,
            destination: tempfile::tempdir().unwrap(),
        }
    }

    fn archive(&self) -> SealedArchive {
        SealedArchive {
            path: self.staging.path().join("plain.zip.age"),
            bytes: CONTENT.len() as u64,
            sha256: sha256(CONTENT),
            created_at: instant("2026-12-12T10:00:00.000Z"),
            encrypted: true,
        }
    }

    fn path(&self, name: &str) -> PathBuf {
        self.destination.path().join(name)
    }

    fn names(&self) -> Vec<String> {
        let mut names: Vec<String> = fs::read_dir(self.destination.path())
            .unwrap()
            .map(|entry| entry.unwrap().file_name().into_string().unwrap())
            .collect();
        names.sort();
        names
    }

    fn publish(&self, publisher: &FolderPublisher<FixedClock>) -> CopyRecord {
        publisher
            .publish(&self.archive(), self.destination.path(), run(0xab))
            .unwrap()
    }

    /// Writes `content` under `name` and returns the record that describes it.
    fn copy(&self, byte: u8, name: &str, content: &[u8]) -> CopyRecord {
        fs::write(self.path(name), content).unwrap();
        record(byte, name, content)
    }

    fn prune(&self, current: &CopyRecord, delete: &[CopyRecord]) -> Vec<CopyRecord> {
        publisher()
            .prune(self.destination.path(), current, delete)
            .unwrap()
    }
}

fn record(byte: u8, name: &str, content: &[u8]) -> CopyRecord {
    CopyRecord {
        run: run(byte),
        file_name: name.to_owned(),
        state: CopyState::LocallyVerified,
        bytes: Some(content.len() as u64),
        sha256: Some(sha256(content)),
        verified_at: Some(instant("2026-12-12T10:05:00.000Z")),
    }
}

fn failed(failure: CopyFailure) -> CopyRecord {
    CopyRecord {
        run: run(0xab),
        file_name: NAME.to_owned(),
        state: CopyState::Failed(failure),
        bytes: None,
        sha256: None,
        verified_at: None,
    }
}

/// The partial must carry its exact name and the final one must not exist yet.
fn checked_link(partial: &Path, published: &Path) -> io::Result<()> {
    assert_eq!(partial.file_name().unwrap(), partial_name().as_str());
    assert!(!published.exists());
    fs::hard_link(partial, published)
}

fn no_hard_links(_: &Path, _: &Path) -> io::Result<()> {
    Err(io::Error::from(ErrorKind::Unsupported))
}

/// The name is taken between the write and the publication.
fn taken_then_link(partial: &Path, published: &Path) -> io::Result<()> {
    fs::write(published, b"old")?;
    fs::hard_link(partial, published)
}

fn taken_without_links(partial: &Path, published: &Path) -> io::Result<()> {
    fs::write(published, b"old")?;
    no_hard_links(partial, published)
}

fn corrupting(source: &mut File, target: &mut File) -> Result<(), CopyError> {
    files::copy(source, target)?;
    target.write_all(b"!").map_err(CopyError::Write)
}

fn fail_writing(target: &mut File, kind: ErrorKind) -> Result<(), CopyError> {
    target.write_all(b"part").map_err(CopyError::Write)?;
    Err(CopyError::Write(io::Error::from(kind)))
}

fn full_disk(_: &mut File, target: &mut File) -> Result<(), CopyError> {
    fail_writing(target, ErrorKind::StorageFull)
}

fn denied(_: &mut File, target: &mut File) -> Result<(), CopyError> {
    fail_writing(target, ErrorKind::PermissionDenied)
}

#[test]
fn a_verified_copy_appears_under_its_final_name() {
    for seams in [
        Seams {
            link: checked_link,
            ..Seams::default()
        },
        Seams {
            link: no_hard_links,
            ..Seams::default()
        },
    ] {
        let fixture = Fixture::new();
        let copy = fixture.publish(&with(seams));

        assert_eq!(copy, record(0xab, NAME, CONTENT));
        assert_eq!(fixture.names(), [NAME]);
        assert_eq!(fs::read(fixture.path(NAME)).unwrap(), CONTENT);
    }
}

#[test]
fn a_plaintext_copy_is_named_zip() {
    let fixture = Fixture::new();
    let archive = SealedArchive {
        encrypted: false,
        ..fixture.archive()
    };
    let copy = publisher()
        .publish(&archive, fixture.destination.path(), run(0xab))
        .unwrap();
    assert_eq!(copy.file_name, "wordlegger-20261212T100000Z-abababab.zip");
}

#[test]
fn a_failed_copy_leaves_nothing_behind() {
    for (copy, failure) in [
        (
            corrupting as fn(&mut File, &mut File) -> _,
            CopyFailure::VerificationMismatch,
        ),
        (full_disk, CopyFailure::DiskFull),
        (denied, CopyFailure::PermissionDenied),
    ] {
        let fixture = Fixture::new();
        let publisher = with(Seams {
            copy,
            ..Seams::default()
        });

        assert_eq!(fixture.publish(&publisher), failed(failure));
        assert!(fixture.names().is_empty(), "{failure:?}");
    }
}

#[test]
fn an_existing_name_is_never_overwritten() {
    for link in [
        taken_then_link as fn(&Path, &Path) -> _,
        taken_without_links,
    ] {
        let fixture = Fixture::new();
        let publisher = with(Seams {
            link,
            ..Seams::default()
        });

        let copy = fixture.publish(&publisher);

        assert_eq!(copy, failed(CopyFailure::NameCollision));
        assert_eq!(fixture.names(), [NAME]);
        assert_eq!(fs::read(fixture.path(NAME)).unwrap(), b"old");
    }
}

#[test]
fn a_partial_it_did_not_create_is_left_alone() {
    let fixture = Fixture::new();
    fs::write(fixture.path(&partial_name()), b"other").unwrap();

    assert_eq!(fixture.publish(&publisher()), failed(CopyFailure::Io));
    assert_eq!(fixture.names(), [partial_name()]);
    assert_eq!(fs::read(fixture.path(&partial_name())).unwrap(), b"other");
}

#[test]
fn a_missing_destination_is_not_created() {
    let fixture = Fixture::new();
    let gone = fixture.path("unplugged");

    let copy = publisher()
        .publish(&fixture.archive(), &gone, run(0xab))
        .unwrap();

    assert_eq!(copy, failed(CopyFailure::DestinationMissing));
    assert!(!gone.exists());
}

#[test]
fn an_unreadable_staged_archive_is_an_error() {
    let fixture = Fixture::new();
    let archive = fixture.archive();
    fs::remove_file(&archive.path).unwrap();

    let result = publisher().publish(&archive, fixture.destination.path(), run(0xab));

    assert!(result.is_err());
    assert!(fixture.names().is_empty());
}

#[test]
fn prune_deletes_only_files_that_match_their_record() {
    let fixture = Fixture::new();
    let current = fixture.copy(1, "wordlegger-current.zip", b"current");
    let old = fixture.copy(2, "wordlegger-old.zip", b"old");
    let altered = fixture.copy(3, "wordlegger-altered.zip", b"altered");
    fs::write(fixture.path(&altered.file_name), b"ALTERED").unwrap();
    let absent = record(4, "wordlegger-absent.zip", b"absent");
    fixture.copy(5, "wordlegger-look-alike.zip", b"old");
    let failed = CopyRecord {
        state: CopyState::Failed(CopyFailure::Io),
        ..fixture.copy(6, "wordlegger-failed.zip", b"failed")
    };
    let delete = [
        old.clone(),
        altered.clone(),
        absent.clone(),
        failed,
        current.clone(),
    ];

    let changed = fixture.prune(&current, &delete);

    let state = |record, state| CopyRecord { state, ..record };
    assert_eq!(
        changed,
        [
            state(old, CopyState::Pruned),
            state(altered, CopyState::MissingOrChanged),
            state(absent, CopyState::MissingOrChanged),
        ]
    );
    assert_eq!(
        fixture.names(),
        [
            "wordlegger-altered.zip",
            "wordlegger-current.zip",
            "wordlegger-failed.zip",
            "wordlegger-look-alike.zip",
        ]
    );
}

#[test]
fn nothing_is_pruned_when_the_current_copy_fails_its_check() {
    for damage in [Some(&b"changed"[..]), None] {
        let fixture = Fixture::new();
        let current = fixture.copy(1, "wordlegger-current.zip", b"current");
        let old = fixture.copy(2, "wordlegger-old.zip", b"old");
        match damage {
            Some(bytes) => fs::write(fixture.path(&current.file_name), bytes).unwrap(),
            None => fs::remove_file(fixture.path(&current.file_name)).unwrap(),
        }

        let changed = fixture.prune(&current, std::slice::from_ref(&old));

        assert_eq!(
            changed,
            [CopyRecord {
                state: CopyState::MissingOrChanged,
                ..current
            }]
        );
        assert!(fixture.path(&old.file_name).exists());
    }
}

#[test]
fn prune_never_leaves_the_destination() {
    let fixture = Fixture::new();
    let current = fixture.copy(1, "wordlegger-current.zip", b"current");
    let outside = fixture.staging.path().join("plain.zip.age");
    let absolute = record(2, outside.to_str().unwrap(), CONTENT);
    let up = record(3, "../wordlegger-up.zip", CONTENT);

    assert!(fixture.prune(&current, &[absolute, up]).is_empty());
    assert!(outside.exists());
}

#[test]
fn an_absent_destination_changes_no_record() {
    let fixture = Fixture::new();
    let current = record(1, "wordlegger-current.zip", b"current");
    let gone = fixture.path("unplugged");

    let changed = publisher()
        .prune(&gone, &current, std::slice::from_ref(&current))
        .unwrap();

    assert!(changed.is_empty());
}

#[test]
fn a_copy_that_cannot_be_deleted_stays_listed() {
    fn refuse(_: &Path) -> io::Result<()> {
        Err(io::Error::from(ErrorKind::PermissionDenied))
    }
    let fixture = Fixture::new();
    let current = fixture.copy(1, "wordlegger-current.zip", b"current");
    let old = fixture.copy(2, "wordlegger-old.zip", b"old");
    let publisher = with(Seams {
        remove: refuse,
        ..Seams::default()
    });

    let changed = publisher
        .prune(
            fixture.destination.path(),
            &current,
            std::slice::from_ref(&old),
        )
        .unwrap();

    assert!(changed.is_empty());
    assert!(fixture.path(&old.file_name).exists());
}
