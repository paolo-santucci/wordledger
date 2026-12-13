//! The archive codec: determinism, manifest, verification, sealing and opening.

use std::fs;
use std::io::{Cursor, Read, Write};
use std::path::{Path, PathBuf};

use proptest::prelude::*;
use sha2::{Digest, Sha256};
use wl_application::{
    ArchiveCodec, ArchiveManifest, AuditSeq, ExtractLimits, ManifestEntry, PlainArchive,
};
use wl_backend_api::{ArchiveRejection, BackendError, PathRejection};
use wl_backup::ZipAgeCodec;
use wl_domain::{DatasetSummary, FixedClock, RecordId, UtcTimestamp};
use zip::ZipWriter;
use zip::write::SimpleFileOptions;

const FILE_BYTES: &[u8] = b"synthetic attachment";
const DATABASE: &str = "database/business.sqlite";

type Entries = Vec<(String, Vec<u8>)>;
type Change<'a> = &'a dyn Fn(&mut Entries);

fn codec() -> ZipAgeCodec<FixedClock> {
    ZipAgeCodec::new(FixedClock::new(instant()))
}

fn instant() -> UtcTimestamp {
    UtcTimestamp::parse_rfc3339("2026-12-12T10:00:00.000Z").unwrap()
}

fn hex(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

fn managed_file() -> String {
    let sha = hex(FILE_BYTES);
    format!("files/{}/{sha}", &sha[..2])
}

fn put(root: &Path, name: &str, bytes: &[u8]) {
    let path = root.join(name);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, bytes).unwrap();
}

fn staging() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    put(dir.path(), DATABASE, &[7; 4096]);
    put(
        dir.path(),
        "schema/schema.sql",
        b"CREATE TABLE client(id);\n",
    );
    put(dir.path(), "export/json/client.json", b"{}");
    put(dir.path(), "export/csv/client.csv", b"id\r\n");
    put(dir.path(), &managed_file(), FILE_BYTES);
    fs::create_dir(dir.path().join("documents")).unwrap();
    dir
}

fn manifest() -> ArchiveManifest {
    let mut summary = DatasetSummary::default();
    summary.files.count = 1;
    summary.files.bytes = FILE_BYTES.len() as u64;
    summary.files.digest = hex(format!("{} {}\n", hex(FILE_BYTES), FILE_BYTES.len()).as_bytes());
    ArchiveManifest {
        created_at: instant(),
        app_version: "0.1.0".to_owned(),
        schema_version: 3,
        lineage_id: RecordId::from_bytes([0xab; 16]),
        synthetic: false,
        audit_seq: AuditSeq(1234),
        // Ignored by build.
        entries: vec![ManifestEntry {
            path: "bogus".to_owned(),
            size: 1,
            sha256: String::new(),
        }],
        summary,
    }
}

fn entries_of(path: &Path) -> Vec<(String, Vec<u8>)> {
    let mut archive = zip::ZipArchive::new(fs::File::open(path).unwrap()).unwrap();
    (0..archive.len())
        .map(|index| {
            let mut entry = archive.by_index(index).unwrap();
            let name = entry.name().unwrap().into_owned();
            let mut bytes = Vec::new();
            entry.read_to_end(&mut bytes).unwrap();
            (name, bytes)
        })
        .collect()
}

fn described(path: PathBuf) -> PlainArchive {
    let bytes = fs::read(&path).unwrap();
    PlainArchive {
        path,
        bytes: bytes.len() as u64,
        sha256: hex(&bytes),
        created_at: instant(),
    }
}

/// Writes a zip holding exactly these entries.
fn craft(dir: &Path, entries: &[(String, Vec<u8>)]) -> PlainArchive {
    let mut writer = ZipWriter::new(Cursor::new(Vec::new()));
    for (name, bytes) in entries {
        writer
            .start_file(name.as_str(), SimpleFileOptions::default())
            .unwrap();
        writer.write_all(bytes).unwrap();
    }
    let path = dir.join("crafted.zip");
    fs::write(&path, writer.finish().unwrap().into_inner()).unwrap();
    described(path)
}

fn rejected(reason: ArchiveRejection) -> BackendError {
    BackendError::ArchiveRejected(reason)
}

struct Sealed {
    staging: tempfile::TempDir,
    keys: tempfile::TempDir,
    plain: PlainArchive,
    identity: PathBuf,
    recipient: String,
}

fn sealed() -> (Sealed, PathBuf) {
    let staging = staging();
    let keys = tempfile::tempdir().unwrap();
    let identity = keys.path().join("identity.txt");
    let recipient = codec().generate_identity(&identity).unwrap();
    let plain = codec().build(staging.path(), &manifest()).unwrap();
    let sealed = codec()
        .seal(&plain, std::slice::from_ref(&recipient))
        .unwrap();
    assert!(sealed.encrypted);
    assert_eq!(sealed.created_at, instant());
    let bytes = fs::read(&sealed.path).unwrap();
    assert_eq!(
        (sealed.bytes, sealed.sha256),
        (bytes.len() as u64, hex(&bytes))
    );
    assert!(bytes.starts_with(b"age-encryption.org/v1\n-> X25519 "));
    let context = Sealed {
        staging,
        keys,
        plain,
        identity,
        recipient,
    };
    (context, sealed.path)
}

fn open(archive: &Path, identity: Option<&Path>) -> Result<PlainArchive, BackendError> {
    let target = tempfile::tempdir().unwrap();
    let result = codec().open(archive, identity, target.path());
    if result.is_err() {
        assert_eq!(fs::read_dir(target.path()).unwrap().count(), 0);
    }
    result
}

#[test]
fn two_builds_of_the_same_tree_are_byte_identical() {
    let (first_tree, second_tree) = (staging(), staging());
    let first = codec().build(first_tree.path(), &manifest()).unwrap();
    let again = codec().build(first_tree.path(), &manifest()).unwrap();
    let other = codec().build(second_tree.path(), &manifest()).unwrap();

    assert_eq!(first, again);
    assert_eq!(first.sha256, other.sha256);
    assert_eq!(first, described(first.path.clone()));
    let names: Vec<String> = entries_of(&first.path).into_iter().map(|e| e.0).collect();
    let mut sorted = names.clone();
    sorted.sort();
    assert_eq!(names, sorted);
    let mut archive = zip::ZipArchive::new(fs::File::open(&first.path).unwrap()).unwrap();
    for index in 0..archive.len() {
        let entry = archive.by_index(index).unwrap();
        assert_eq!(entry.unix_mode(), Some(0o100_600));
        assert_eq!(entry.last_modified(), Some(zip::DateTime::default()));
    }
}

#[test]
fn manifest_keys_sums_and_files_digest_follow_the_format() {
    let tree = staging();
    let plain = codec().build(tree.path(), &manifest()).unwrap();
    let entries = entries_of(&plain.path);
    let content = |name: &str| {
        let found = entries.iter().find(|entry| entry.0 == name).unwrap();
        String::from_utf8(found.1.clone()).unwrap()
    };
    let text = content("manifest.json");

    let keys = [
        "format",
        "format_version",
        "created_at",
        "app_version",
        "schema_version",
        "lineage_id",
        "synthetic",
        "audit_seq",
        "entries",
        "sections",
        "summary",
        "excluded",
    ];
    let positions: Vec<usize> = keys
        .iter()
        .map(|key| text.find(&format!("\n  \"{key}\":")).unwrap())
        .collect();
    assert!(positions.windows(2).all(|pair| pair[0] < pair[1]), "{text}");
    assert!(text.ends_with("}\n") && !text.contains('\r'));
    let json: serde_json::Value = serde_json::from_str(&text).unwrap();
    assert_eq!(json["format"], "wordlegger-archive");
    assert_eq!(json["audit_seq"], "1234");
    assert_eq!(
        json["summary"]["files"]["digest"],
        manifest().summary.files.digest
    );
    assert_eq!(json["sections"]["legacy"], "empty");
    assert_eq!(json["entries"][0]["path"], "README-RECOVERY.txt");
    assert_eq!(json["entries"][1]["path"], DATABASE);
    assert_eq!(json["entries"][1]["size"], "4096");
    assert_eq!(json["entries"][1]["sha256"], hex(&[7; 4096]));

    let sums: String = entries
        .iter()
        .filter(|entry| entry.0 != "SHA256SUMS")
        .map(|(name, bytes)| format!("{}  {name}\n", hex(bytes)))
        .collect();
    assert_eq!(content("SHA256SUMS"), sums);

    let read = codec().verify(&plain).unwrap();
    assert_eq!(read.entries.len(), entries.len() - 2);
    assert_eq!(
        ArchiveManifest {
            entries: manifest().entries,
            ..read
        },
        manifest()
    );
}

#[test]
fn build_refuses_content_outside_the_layout() {
    for name in [
        "access.sqlite",
        "profile.sqlite",
        "manifest.json",
        "documents/letter.txt",
        "database/business.sqlite-wal",
        "files/ab/short",
    ] {
        let tree = staging();
        put(tree.path(), name, b"x");
        assert_eq!(
            codec().build(tree.path(), &manifest()),
            Err(rejected(ArchiveRejection::ForbiddenContent)),
            "{name}"
        );
    }
    let tree = staging();
    put(tree.path(), "fixtures/fixture-manifest.json", b"{}");
    assert_eq!(
        codec().build(tree.path(), &manifest()),
        Err(rejected(ArchiveRejection::ForbiddenContent))
    );
    let synthetic = ArchiveManifest {
        synthetic: true,
        ..manifest()
    };
    assert!(codec().build(tree.path(), &synthetic).is_ok());

    let tree = staging();
    fs::remove_file(tree.path().join(DATABASE)).unwrap();
    assert_eq!(
        codec().build(tree.path(), &manifest()),
        Err(rejected(ArchiveRejection::MissingEntry))
    );
}

#[cfg(unix)]
#[test]
fn build_refuses_a_link() {
    let tree = staging();
    std::os::unix::fs::symlink("/etc/hostname", tree.path().join("schema/link")).unwrap();
    assert_eq!(
        codec().build(tree.path(), &manifest()),
        Err(rejected(ArchiveRejection::LinkEntry))
    );
}

#[test]
fn a_changed_missing_or_extra_file_fails_verification() {
    let tree = staging();
    let plain = codec().build(tree.path(), &manifest()).unwrap();
    let original = entries_of(&plain.path);
    let check = |change: Change| {
        let mut entries = original.clone();
        change(&mut entries);
        codec().verify(&craft(tree.path(), &entries))
    };
    let at = |entries: &[(String, Vec<u8>)], name: &str| {
        entries.iter().position(|entry| entry.0 == name).unwrap()
    };

    assert!(check(&|_| {}).is_ok());
    let cases: [(Change, ArchiveRejection); 6] = [
        (
            &|e| {
                let index = at(e, DATABASE);
                e[index].1[0] ^= 1;
            },
            ArchiveRejection::HashMismatch,
        ),
        (
            &|e| {
                let index = at(e, DATABASE);
                e[index].1.push(0);
            },
            ArchiveRejection::Oversize,
        ),
        (
            &|e| {
                e.remove(at(e, DATABASE));
            },
            ArchiveRejection::MissingEntry,
        ),
        (
            &|e| e.push(("export/json/extra.json".to_owned(), Vec::new())),
            ArchiveRejection::UnlistedEntry,
        ),
        (
            &|e| {
                let index = at(e, "SHA256SUMS");
                e[index].1[0] ^= 1;
            },
            ArchiveRejection::HashMismatch,
        ),
        (
            &|e| {
                e.remove(at(e, "manifest.json"));
            },
            ArchiveRejection::ManifestMissing,
        ),
    ];
    for (change, reason) in cases {
        assert_eq!(check(change), Err(rejected(reason)));
    }
}

#[test]
fn an_invalid_or_newer_manifest_is_rejected() {
    let tree = staging();
    let plain = codec().build(tree.path(), &manifest()).unwrap();
    for (from, to, reason) in [
        (
            "\"format_version\": 1",
            "\"format_version\": 2",
            ArchiveRejection::UnsupportedFormatVersion,
        ),
        (
            "\"audit_seq\": \"1234\"",
            "\"audit_seq\": 1234",
            ArchiveRejection::ManifestInvalid,
        ),
        (
            "wordlegger-archive",
            "other",
            ArchiveRejection::ManifestInvalid,
        ),
    ] {
        let mut entries = entries_of(&plain.path);
        for entry in entries.iter_mut().filter(|e| e.0 == "manifest.json") {
            let text = String::from_utf8(entry.1.clone()).unwrap();
            entry.1 = text.replace(from, to).into_bytes();
        }
        let crafted = craft(tree.path(), &entries);
        assert_eq!(codec().verify(&crafted), Err(rejected(reason)));
        assert_eq!(open(&crafted.path, None), Err(rejected(reason)));
    }
}

#[test]
fn seal_and_open_round_trip() {
    let (context, sealed) = sealed();
    let target = tempfile::tempdir().unwrap();
    let opened = codec()
        .open(&sealed, Some(&context.identity), target.path())
        .unwrap();

    assert_eq!(opened.sha256, context.plain.sha256);
    assert_eq!(opened.created_at, instant());
    assert!(opened.path.starts_with(target.path()));
    assert!(codec().verify(&opened).is_ok());
    let unencrypted = open(&context.plain.path, None).unwrap();
    assert_eq!(unencrypted.sha256, context.plain.sha256);
    assert!(context.staging.path().exists());
}

#[test]
fn a_wrong_or_unusable_identity_is_rejected() {
    let (context, sealed) = sealed();
    let other = context.keys.path().join("other.txt");
    codec().generate_identity(&other).unwrap();
    let garbage = context.keys.path().join("garbage.txt");
    fs::write(&garbage, "not a key\n").unwrap();
    let empty = context.keys.path().join("empty.txt");
    fs::write(&empty, "# nothing\n").unwrap();

    assert_eq!(
        open(&sealed, Some(&other)),
        Err(rejected(ArchiveRejection::DecryptionFailed))
    );
    for identity in [&garbage, &empty, &context.keys.path().join("absent")] {
        assert_eq!(
            open(&sealed, Some(identity)),
            Err(rejected(ArchiveRejection::IdentityUnreadable))
        );
    }
    assert_eq!(
        open(&sealed, None),
        Err(rejected(ArchiveRejection::IdentityUnreadable))
    );
}

#[test]
fn a_passphrase_file_is_rejected_without_a_prompt() {
    let dir = tempfile::tempdir().unwrap();
    let identity = dir.path().join("identity.txt");
    codec().generate_identity(&identity).unwrap();
    let passphrase = age::secrecy::SecretString::from("synthetic passphrase".to_owned());
    let mut recipient = age::scrypt::Recipient::new(passphrase);
    recipient.set_work_factor(2);
    let ciphertext = age::encrypt(&recipient, b"content").unwrap();
    let path = dir.path().join("passphrase.age");
    fs::write(&path, ciphertext).unwrap();

    assert_eq!(
        open(&path, Some(&identity)),
        Err(rejected(ArchiveRejection::DecryptionFailed))
    );
}

#[test]
fn an_identity_is_written_once_in_age_keygen_shape() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("identity.txt");
    let recipient = codec().generate_identity(&path).unwrap();
    let text = fs::read_to_string(&path).unwrap();
    let lines: Vec<&str> = text.lines().collect();

    assert_eq!(lines.len(), 3);
    assert_eq!(lines[0], "# created: 2026-12-12T10:00:00.000Z");
    assert_eq!(lines[1], format!("# public key: {recipient}"));
    assert!(lines[2].starts_with("AGE-SECRET-KEY-1"));
    assert!(recipient.starts_with("age1"));
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = fs::metadata(&path).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o600);
    }

    let exists = BackendError::IdentityLocationRejected(PathRejection::AlreadyExists);
    assert_eq!(codec().generate_identity(&path), Err(exists));
    assert_eq!(fs::read_to_string(&path).unwrap(), text);
    #[cfg(unix)]
    {
        let link = dir.path().join("dangling");
        std::os::unix::fs::symlink(dir.path().join("target"), &link).unwrap();
        assert_eq!(codec().generate_identity(&link), Err(exists));
        assert!(!dir.path().join("target").exists());
    }
}

#[test]
fn a_private_key_or_garbage_is_not_a_recipient() {
    let (context, _) = sealed();
    let text = fs::read_to_string(&context.identity).unwrap();
    let secret = text.lines().last().unwrap().to_owned();
    let inputs: [Vec<String>; 4] = [
        vec![secret.clone()],
        vec!["garbage".to_owned()],
        vec![context.recipient.clone(), secret.clone()],
        Vec::new(),
    ];
    for recipients in inputs {
        let error = codec().seal(&context.plain, &recipients).unwrap_err();
        assert_eq!(error, BackendError::RecipientInvalid);
        assert!(!format!("{error} {error:?}").contains(&secret));
    }
}

#[test]
fn input_that_is_not_an_archive_is_named() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("input");
    for (bytes, reason) in [
        (&b""[..], ArchiveRejection::NotAnArchive),
        (b"random bytes here", ArchiveRejection::NotAnArchive),
        (b"age-encr", ArchiveRejection::Truncated),
        (b"PK\x03\x04 no directory", ArchiveRejection::Truncated),
    ] {
        fs::write(&path, bytes).unwrap();
        assert_eq!(open(&path, None), Err(rejected(reason)));
    }
}

#[test]
fn cut_or_altered_ciphertext_is_rejected() {
    let (context, sealed) = sealed();
    let bytes = fs::read(&sealed).unwrap();
    let damaged = context.keys.path().join("damaged.age");
    let header = bytes.windows(4).position(|w| w == b"\n---").unwrap();

    for cut in [30, header, bytes.len() / 2, bytes.len() - 1] {
        fs::write(&damaged, &bytes[..cut]).unwrap();
        assert_eq!(
            open(&damaged, Some(&context.identity)),
            Err(rejected(ArchiveRejection::Truncated)),
            "cut at {cut}"
        );
    }
    let mut flipped = bytes.clone();
    flipped[bytes.len() - 20] ^= 1;
    fs::write(&damaged, flipped).unwrap();
    assert!(open(&damaged, Some(&context.identity)).is_err());
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(256))]

    #[test]
    fn mutated_archives_never_panic_or_change_content(
        position in any::<prop::sample::Index>(),
        mask in 1u8..,
        cut in any::<bool>(),
    ) {
        let tree = staging();
        let plain = codec().build(tree.path(), &manifest()).unwrap();
        let expected = codec().verify(&plain).unwrap();
        let mut bytes = fs::read(&plain.path).unwrap();
        let at = position.index(bytes.len());
        if cut {
            bytes.truncate(at);
        } else {
            bytes[at] ^= mask;
        }
        fs::write(&plain.path, bytes).unwrap();

        match codec().verify(&described(plain.path.clone())) {
            Ok(read) => prop_assert_eq!(read, expected),
            Err(error) => prop_assert!(
                matches!(error, BackendError::ArchiveRejected(_)),
                "{error:?} at {at}, cut {cut}, {}", expected.entries.len()
            ),
        }
        let _ = open(&plain.path, None);
    }
}

// Extraction.

/// An extraction target inside an otherwise empty staging directory.
struct Target {
    root: tempfile::TempDir,
    dataset: PathBuf,
}

fn target() -> Target {
    let root = tempfile::tempdir().unwrap();
    fs::create_dir(root.path().join("staging")).unwrap();
    let dataset = root.path().join("staging/dataset");
    Target { root, dataset }
}

/// Every file and directory below `root`, relative and sorted.
fn tree_of(root: &Path) -> Vec<String> {
    let mut found = Vec::new();
    let mut pending = vec![root.to_owned()];
    while let Some(directory) = pending.pop() {
        for entry in fs::read_dir(directory).unwrap() {
            let path = entry.unwrap().path();
            let name = path.strip_prefix(root).unwrap().to_str().unwrap();
            found.push(name.replace(std::path::MAIN_SEPARATOR, "/"));
            if path.is_dir() {
                pending.push(path);
            }
        }
    }
    found.sort();
    found
}

/// Extracts, and on failure proves that nothing at all was written.
fn extract(plain: &PlainArchive, limits: &ExtractLimits) -> Result<ArchiveManifest, BackendError> {
    let target = target();
    let result = codec().extract(plain, limits, &target.dataset);
    if result.is_err() {
        assert_eq!(tree_of(target.root.path()), ["staging"]);
    }
    result
}

/// The entries of a sound archive of the synthetic staging tree.
fn sound() -> (tempfile::TempDir, Entries) {
    let tree = staging();
    let plain = codec().build(tree.path(), &manifest()).unwrap();
    let entries = entries_of(&plain.path);
    (tree, entries)
}

/// Replaces `from` with `to` in every zip header, for names a writer refuses.
fn rename_raw(plain: &PlainArchive, from: &str, to: &str) -> PlainArchive {
    assert_eq!(from.len(), to.len());
    let mut bytes = fs::read(&plain.path).unwrap();
    for at in 0..=bytes.len() - from.len() {
        if &bytes[at..at + from.len()] == from.as_bytes() {
            bytes[at..at + to.len()].copy_from_slice(to.as_bytes());
        }
    }
    fs::write(&plain.path, bytes).unwrap();
    described(plain.path.clone())
}

/// Gives one central directory record a Unix file mode.
fn set_mode(plain: &PlainArchive, name: &str, mode: u32) -> PlainArchive {
    let mut bytes = fs::read(&plain.path).unwrap();
    let at = (0..bytes.len() - 46)
        .find(|&at| {
            bytes[at..].starts_with(b"PK\x01\x02") && bytes[at + 46..].starts_with(name.as_bytes())
        })
        .unwrap();
    bytes[at + 5] = 3;
    bytes[at + 38..at + 42].copy_from_slice(&(mode << 16).to_le_bytes());
    fs::write(&plain.path, bytes).unwrap();
    described(plain.path.clone())
}

#[test]
fn extraction_lays_out_a_dataset_directory() {
    let tree = staging();
    put(tree.path(), "fixtures/fixture-manifest.json", b"{}");
    put(tree.path(), "settings/profile-settings.json", b"{}");
    let synthetic = ArchiveManifest {
        synthetic: true,
        ..manifest()
    };
    let plain = codec().build(tree.path(), &synthetic).unwrap();
    let target = target();

    let read = codec()
        .extract(&plain, &ExtractLimits::default(), &target.dataset)
        .unwrap();

    assert_eq!(read, codec().verify(&plain).unwrap());
    let file = managed_file();
    let shard = file.rsplit_once('/').unwrap().0;
    assert_eq!(
        tree_of(&target.dataset),
        [
            "business.sqlite",
            "files",
            shard,
            &file,
            "fixture-manifest.json"
        ]
    );
    let content = |name: &str| fs::read(target.dataset.join(name)).unwrap();
    assert_eq!(content("business.sqlite"), [7; 4096]);
    assert_eq!(content(&file), FILE_BYTES);
    assert_eq!(content("fixture-manifest.json"), b"{}");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = |name: &str| {
            let metadata = fs::metadata(target.dataset.join(name)).unwrap();
            metadata.permissions().mode() & 0o777
        };
        assert_eq!(mode("business.sqlite"), 0o600);
        assert_eq!(mode("files"), 0o700);
    }
}

#[test]
fn extraction_refuses_to_reuse_a_directory() {
    let tree = staging();
    let plain = codec().build(tree.path(), &manifest()).unwrap();
    let target = target();
    put(&target.dataset, "business.sqlite", b"keep");

    let result = codec().extract(&plain, &ExtractLimits::default(), &target.dataset);

    assert_eq!(result, Err(BackendError::Storage));
    assert_eq!(
        fs::read(target.dataset.join("business.sqlite")).unwrap(),
        b"keep"
    );
}

#[test]
fn hostile_names_are_rejected_before_anything_is_written() {
    let (tree, entries) = sound();
    for (name, reason) in [
        ("../escape", ArchiveRejection::UnsafePath),
        ("files/../../escape", ArchiveRejection::UnsafePath),
        ("/etc/escape", ArchiveRejection::UnsafePath),
        ("C:/escape", ArchiveRejection::UnsafePath),
        ("..\\escape", ArchiveRejection::UnsafePath),
        ("export//escape", ArchiveRejection::UnsafePath),
        ("./escape", ArchiveRejection::UnsafePath),
        ("esc\0ape", ArchiveRejection::UnsafePath),
        // Only ASCII names exist in the layout, so no normalization is needed.
        ("caf\u{e9}", ArchiveRejection::UnsafePath),
        ("cafe\u{301}", ArchiveRejection::UnsafePath),
        ("Database/Business.sqlite", ArchiveRejection::DuplicateEntry),
        ("access.sqlite", ArchiveRejection::ForbiddenContent),
        ("profile.sqlite", ArchiveRejection::ForbiddenContent),
        ("identity.txt", ArchiveRejection::ForbiddenContent),
        ("maintenance.lock", ArchiveRejection::ForbiddenContent),
        ("staging/1/plain.zip", ArchiveRejection::ForbiddenContent),
        ("export/json/extra.json", ArchiveRejection::UnlistedEntry),
    ] {
        let mut hostile = entries.clone();
        hostile.push((name.to_owned(), b"x".to_vec()));
        let plain = craft(tree.path(), &hostile);
        let result = extract(&plain, &ExtractLimits::default());
        assert_eq!(result, Err(rejected(reason)), "{name:?}");
        assert_eq!(codec().verify(&plain), Err(rejected(reason)), "{name:?}");
    }
}

#[test]
fn a_repeated_link_or_device_entry_is_rejected() {
    let (tree, mut entries) = sound();
    entries.push(("export/json/clienu.json".to_owned(), b"x".to_vec()));
    let twice = rename_raw(
        &craft(tree.path(), &entries),
        "export/json/clienu.json",
        "export/json/client.json",
    );
    assert_eq!(
        extract(&twice, &ExtractLimits::default()),
        Err(rejected(ArchiveRejection::DuplicateEntry))
    );

    // A symlink, a character device, a block device and a pipe.
    for mode in [0o120_600, 0o020_600, 0o060_600, 0o010_600] {
        let (tree, entries) = sound();
        let plain = set_mode(&craft(tree.path(), &entries), DATABASE, mode);
        assert_eq!(
            extract(&plain, &ExtractLimits::default()),
            Err(rejected(ArchiveRejection::LinkEntry)),
            "{mode:o}"
        );
    }
}

#[test]
fn wrong_content_is_rejected_before_any_entry_is_written() {
    let (tree, entries) = sound();
    let managed = managed_file();
    let cases: [(Change, ArchiveRejection); 5] = [
        (
            // The last entry listed, so the others were already checked.
            &|e| {
                let found = e.iter_mut().find(|entry| entry.0 == managed).unwrap();
                found.1[0] ^= 1;
            },
            ArchiveRejection::HashMismatch,
        ),
        (
            &|e| {
                let found = e.iter_mut().find(|entry| entry.0 == DATABASE).unwrap();
                found.1.push(0);
            },
            ArchiveRejection::Oversize,
        ),
        (
            // A decompression bomb: far more than the manifest declares.
            &|e| {
                let found = e.iter_mut().find(|entry| entry.0 == DATABASE).unwrap();
                found.1 = vec![0; 8 << 20];
            },
            ArchiveRejection::Oversize,
        ),
        (
            &|e| e.retain(|entry| entry.0 != managed),
            ArchiveRejection::MissingEntry,
        ),
        (
            &|e| e.retain(|entry| entry.0 != "manifest.json"),
            ArchiveRejection::ManifestMissing,
        ),
    ];
    for (change, reason) in cases {
        let mut hostile = entries.clone();
        change(&mut hostile);
        let plain = craft(tree.path(), &hostile);
        assert_eq!(
            extract(&plain, &ExtractLimits::default()),
            Err(rejected(reason))
        );
    }
}

#[test]
fn a_high_ratio_entry_within_its_declared_size_is_accepted() {
    let tree = staging();
    put(tree.path(), DATABASE, &vec![0; 8 << 20]);
    let plain = codec().build(tree.path(), &manifest()).unwrap();
    assert!(plain.bytes < 1 << 20);
    assert!(extract(&plain, &ExtractLimits::default()).is_ok());
}

#[test]
fn entry_count_and_declared_total_are_limited() {
    let tree = staging();
    let plain = codec().build(tree.path(), &manifest()).unwrap();
    let listed = codec().verify(&plain).unwrap().entries;
    let exact = ExtractLimits {
        // The manifest and the sums are entries too.
        max_entries: listed.len() as u64 + 2,
        max_total_bytes: listed.iter().map(|entry| entry.size).sum(),
    };
    assert!(extract(&plain, &exact).is_ok());
    for limits in [
        ExtractLimits {
            max_entries: exact.max_entries - 1,
            ..exact
        },
        ExtractLimits {
            max_total_bytes: exact.max_total_bytes - 1,
            ..exact
        },
    ] {
        assert_eq!(
            extract(&plain, &limits),
            Err(rejected(ArchiveRejection::Oversize))
        );
    }
    assert_eq!(
        ExtractLimits::default(),
        ExtractLimits {
            max_entries: 2_000_000,
            max_total_bytes: 32 << 30,
        }
    );
}
