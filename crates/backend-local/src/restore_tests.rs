//! Restore through the composed GUI backend: stage, review, activate or
//! discard, over real files in a temporary profile, plus damaged databases.

use super::backup_tests::{Profile, on, quiet, tree};
use super::*;
use std::{fs, path::Path};
use wl_application::{
    ArchiveCodec, ArchiveManifest, AuditSeq, BusinessStore, BusinessTx, DatasetFiles,
    DatasetLocation, InspectDepth,
};
use wl_backend_api::{
    ActivationReport, ArchiveRejection, BackupAdmin, BuildInfo, FixtureAdmin, FixtureSize,
    OperationStage, PreOperationBackup, RestoreAdmin, StageRestore, StagedRestore, StagedRestoreId,
};
use wl_backup::ZipAgeCodec;
use wl_domain::{DatasetSummary, RecordId};
use wl_persistence::{SqliteDatasetFiles, sha256_hex};
use wl_platform::ProfileLayout;

const EPOCH_ONE: i64 = 1 << 32;

fn stage(gui: &GuiBackend, archive: &Path, identity: Option<PathBuf>) -> Result<StagedRestore> {
    gui.stage_restore(
        StageRestore {
            archive: archive.to_path_buf(),
            identity,
        },
        &quiet(),
        &CancelToken::default(),
    )
}

fn activate(gui: &GuiBackend, staged: StagedRestoreId) -> Result<ActivationReport> {
    gui.activate_restore(staged, UserConfirmed::by_owner(), &quiet())
}

fn identity(profile: &Profile) -> Option<PathBuf> {
    Some(profile.path("keys/identity.txt"))
}

fn increment(gui: &GuiBackend) -> DemoRecord {
    let current = gui.read_demo().unwrap();
    gui.increment_demo(current.revision).unwrap()
}

/// A configured profile holding demo value 1 in a published archive.
fn backed_up() -> (Profile, PathBuf) {
    let profile = Profile::configured();
    increment(&profile.gui());
    profile.run().unwrap();
    let archive = profile.files("first").remove(0);
    (profile, archive)
}

fn active_directory(root: &Path) -> PathBuf {
    let active = SqliteProfileCatalog::new(root).active().unwrap().unwrap();
    active.location.directory().to_path_buf()
}

fn summary(root: &Path) -> DatasetSummary {
    let store = SqliteBusinessStore::registered(SqliteProfileCatalog::new(root));
    store.read(|tx| tx.summary()).unwrap()
}

fn datasets(root: &Path) -> usize {
    fs::read_dir(root.join("datasets")).map_or(0, Iterator::count)
}

/// Every byte a restore must leave alone when it refuses.
fn untouched(root: &Path) -> Vec<(PathBuf, Vec<u8>)> {
    let mut files = tree(root);
    files.retain(|path| {
        let name = path.file_name().unwrap().to_str().unwrap();
        !name.ends_with(".lock") && !name.ends_with("-shm")
    });
    files.sort();
    files
        .into_iter()
        .map(|path| {
            let bytes = fs::read(&path).unwrap();
            (path, bytes)
        })
        .collect()
}

/// [`untouched`], without the two databases that hold the audit trail and the
/// maintenance log.
fn all_but_trails(root: &Path) -> Vec<(PathBuf, Vec<u8>)> {
    let mut files = untouched(root);
    files.retain(|(path, _)| {
        let name = path.file_name().unwrap().to_str().unwrap();
        !name.starts_with("business.sqlite") && !name.starts_with("profile.sqlite")
    });
    files
}

fn staged_directory(root: &Path, id: StagedRestoreId) -> PathBuf {
    root.join("staging").join(id.0.to_string()).join("dataset")
}

fn flip_last_byte(path: &Path) {
    let mut bytes = fs::read(path).unwrap();
    *bytes.last_mut().unwrap() ^= 1;
    fs::write(path, bytes).unwrap();
}

#[test]
fn activation_replaces_the_data_keeps_the_prior_dataset_and_refuses_old_revisions() {
    let (profile, archive) = backed_up();
    let gui = profile.gui();
    let before_restore = increment(&gui);
    let prior = active_directory(&profile.root());
    let policy = fs::read(profile.root().join("access.sqlite")).unwrap();
    let chosen = gui.backup_overview().unwrap();

    let staged = stage(&gui, &archive, identity(&profile)).unwrap();

    assert!(staged.encrypted && staged.active_dataset_present);
    assert!(staged.writes_since_last_backup);
    assert!(!staged.synthetic);
    assert_eq!(staged.schema_version, 7);
    // Review holds neither the maintenance nor the dataset lock.
    increment(&gui);

    let report = activate(&gui, staged.id).unwrap();

    assert_eq!(report.retained_previous, Some(prior.display().to_string()));
    assert!(matches!(
        report.pre_operation,
        Some(PreOperationBackup::Archive(_))
    ));
    assert_eq!(
        gui.read_demo(),
        Ok(DemoRecord {
            value: 1,
            revision: EPOCH_ONE + 1
        })
    );
    // REG-6: the archive holds stored revision 1, read before the restore as 1.
    for stale in [1, before_restore.revision] {
        assert_eq!(gui.increment_demo(stale), Err(BackendError::Conflict));
    }
    assert_eq!(datasets(&profile.root()), 2);
    let kept = SqliteDatasetFiles.inspect(&DatasetLocation::new(&prior), InspectDepth::Startup);
    assert_eq!(kept, Ok(DatasetState::Ready { schema: 7 }));
    assert_eq!(
        fs::read(profile.root().join("access.sqlite")).unwrap(),
        policy
    );
    let after = gui.backup_overview().unwrap();
    assert_eq!(after.settings, chosen.settings);
    assert_eq!(after.destinations.len(), chosen.destinations.len());
    let restored = summary(&profile.root()).counts.audit_event;
    assert_eq!(restored, staged.summary.counts.audit_event + 1);
    assert_eq!(restore_rows(&profile), 1);
    assert!(profile.staging_is_empty());
    assert_eq!(activate(&gui, staged.id), Err(BackendError::InvalidValue));
}

/// `restore.activate` rows of the active dataset, read through an export.
fn restore_rows(profile: &Profile) -> usize {
    let out = tempfile::tempdir().unwrap();
    let location = DatasetLocation::new(active_directory(&profile.root()));
    let snapshot = out.path().join("snapshot.sqlite");
    SqliteDatasetFiles.snapshot(&location, &snapshot).unwrap();
    SqliteDatasetFiles
        .export(&snapshot, out.path(), wl_persistence::SUPPORTED_SCHEMA)
        .unwrap();
    let rows = fs::read_to_string(out.path().join("export/json/audit_event.json")).unwrap();
    rows.matches("restore.activate").count()
}

#[test]
fn a_tampered_staged_database_is_a_hash_mismatch_and_changes_nothing() {
    let (profile, archive) = backed_up();
    let gui = profile.gui();
    let current = increment(&gui);
    let staged = stage(&gui, &archive, identity(&profile)).unwrap();
    flip_last_byte(&staged_directory(&profile.root(), staged.id).join("business.sqlite"));

    let refused = activate(&gui, staged.id);

    assert_eq!(
        refused,
        Err(BackendError::ArchiveRejected(
            ArchiveRejection::HashMismatch
        ))
    );
    assert_eq!(gui.read_demo(), Ok(current));
    assert_eq!(datasets(&profile.root()), 1);
    assert!(profile.staging_is_empty());
    assert_eq!(profile.files("first").len(), 1);
    assert_eq!(activate(&gui, staged.id), Err(BackendError::InvalidValue));
}

#[test]
fn only_the_reviewing_backend_can_activate_or_discard_and_cleanup_spares_its_staging() {
    let (profile, archive) = backed_up();
    let reviewer = profile.gui();
    let staged = stage(&reviewer, &archive, identity(&profile)).unwrap();

    // A second start runs the startup cleanup.
    let other = profile.gui();

    assert!(staged_directory(&profile.root(), staged.id).is_dir());
    assert_eq!(activate(&other, staged.id), Err(BackendError::InvalidValue));
    assert_eq!(
        other.discard_staged(staged.id),
        Err(BackendError::InvalidValue)
    );
    reviewer.discard_staged(staged.id).unwrap();
    assert!(profile.staging_is_empty());
    assert_eq!(
        activate(&reviewer, staged.id),
        Err(BackendError::InvalidValue)
    );
    let unknown = StagedRestoreId(RecordId::from_bytes([9; 16]));
    assert_eq!(
        activate(&reviewer, unknown),
        Err(BackendError::InvalidValue)
    );

    let abandoned = stage(&reviewer, &archive, identity(&profile)).unwrap();
    drop(reviewer);
    profile.gui();
    assert!(!staged_directory(&profile.root(), abandoned.id).exists());
}

#[test]
fn a_failed_pre_operation_backup_changes_nothing_and_keeps_the_review() {
    let (profile, archive) = backed_up();
    let gui = profile.gui();
    let current = increment(&gui);
    let staged = stage(&gui, &archive, identity(&profile)).unwrap();
    for folder in ["first", "second"] {
        fs::rename(
            profile.path(folder),
            profile.path(&format!("{folder}-away")),
        )
        .unwrap();
    }

    assert_eq!(
        activate(&gui, staged.id),
        Err(BackendError::PreOperationBackupFailed)
    );
    assert_eq!(gui.read_demo(), Ok(current));
    assert_eq!(datasets(&profile.root()), 1);

    for folder in ["first", "second"] {
        fs::rename(
            profile.path(&format!("{folder}-away")),
            profile.path(folder),
        )
        .unwrap();
    }
    activate(&gui, staged.id).unwrap();
}

#[test]
fn a_plaintext_archive_restores_into_a_fresh_profile_without_a_pre_operation_backup() {
    let source = Profile::new();
    source.add("first");
    source
        .gui()
        .set_plaintext(UserConfirmed::by_owner(), source.revision())
        .unwrap();
    increment(&source.gui());
    source.run().unwrap();
    let archive = source.files("first").remove(0);
    let target = tempfile::tempdir().unwrap();
    let gui = GuiBackend::initialize(target.path(), Arc::new(SystemClock)).unwrap();

    let staged = stage(&gui, &archive, None).unwrap();
    assert!(!staged.encrypted && !staged.active_dataset_present);
    assert!(!staged.writes_since_last_backup);
    let report = activate(&gui, staged.id).unwrap();

    assert_eq!(
        (report.pre_operation, report.retained_previous),
        (None, None)
    );
    assert_eq!(
        gui.read_demo(),
        Ok(DemoRecord {
            value: 1,
            revision: EPOCH_ONE + 1
        })
    );
}

#[test]
fn a_synthetic_dataset_is_restored_with_its_files_and_fixture_manifest() {
    let profile = Profile::new();
    fs::remove_dir_all(profile.root()).unwrap();
    let build = BuildInfo {
        git_sha: "0".to_owned(),
        toolchain: "stable".to_owned(),
        profile: "debug".to_owned(),
    };
    let diagnostics = DiagnosticsBackend::at(profile.root(), build, profile.clock.clone());
    diagnostics.seed(FixtureSize::Small, 1).unwrap();
    profile.add("first");
    profile.identity();
    profile.run().unwrap();
    let archive = profile.files("first").remove(0);
    let gui = profile.gui();

    let tampered = stage(&gui, &archive, identity(&profile)).unwrap();
    let files = tree(&staged_directory(&profile.root(), tampered.id).join("files"));
    flip_last_byte(&files[0]);
    assert_eq!(
        activate(&gui, tampered.id),
        Err(BackendError::ArchiveRejected(
            ArchiveRejection::HashMismatch
        ))
    );

    let staged = stage(&gui, &archive, identity(&profile)).unwrap();
    assert!(staged.synthetic);
    activate(&gui, staged.id).unwrap();

    let restored = summary(&profile.root());
    assert_eq!(restored.files, staged.summary.files);
    assert_eq!(restored.totals, staged.summary.totals);
    diagnostics.check().unwrap();
}

#[test]
fn a_cancel_during_extraction_leaves_no_staging() {
    let (profile, archive) = backed_up();
    let cancel = CancelToken::default();
    let token = cancel.clone();
    let stages = on(move |stage| {
        if *stage == OperationStage::Extracting {
            token.cancel();
        }
    });
    let request = StageRestore {
        archive,
        identity: identity(&profile),
    };

    let cancelled = profile.gui().stage_restore(request, &stages, &cancel);

    assert_eq!(cancelled, Err(BackendError::Cancelled));
    assert!(profile.staging_is_empty());
}

#[test]
fn a_damaged_database_is_copied_aside_before_a_restore_replaces_it() {
    let (profile, archive) = backed_up();
    let database = active_directory(&profile.root()).join("business.sqlite");
    fs::write(&database, b"damaged").unwrap();
    let gui = profile.gui();
    assert_eq!(gui.increment_demo(1), Err(BackendError::DatasetDamaged));
    let staged = stage(&gui, &archive, identity(&profile)).unwrap();
    assert!(staged.active_dataset_present && staged.writes_since_last_backup);

    let report = activate(&gui, staged.id).unwrap();

    assert_eq!(report.pre_operation, None);
    assert_eq!(fs::read(&database).unwrap(), b"damaged");
    let copies = tree(&profile.root().join("quarantine"));
    assert!(copies.iter().any(|path| path.ends_with("copy.json")));
    assert!(
        copies
            .iter()
            .any(|path| fs::read(path).unwrap() == b"damaged")
    );
    assert_eq!(gui.read_demo().unwrap().value, 1);
}

#[test]
fn a_damaged_or_missing_database_without_backup_allows_creation_only_after_copy_aside() {
    for damage in [Some(&b"damaged"[..]), None] {
        let profile = Profile::new();
        let database = active_directory(&profile.root()).join("business.sqlite");
        match damage {
            Some(bytes) => fs::write(&database, bytes).unwrap(),
            None => fs::remove_file(&database).unwrap(),
        }
        let gui = profile.gui();
        let before = untouched(&profile.root());

        assert_eq!(gui.increment_demo(0), Err(BackendError::DatasetDamaged));
        assert_eq!(
            gui.create_dataset(UserConfirmed::by_owner()),
            Err(BackendError::DatasetDamaged)
        );
        assert_eq!(untouched(&profile.root()), before);

        gui.copy_aside_damaged(&quiet()).unwrap();
        gui.create_dataset(UserConfirmed::by_owner()).unwrap();

        assert_eq!(database.exists(), damage.is_some());
        assert_eq!(datasets(&profile.root()), 2);
    }
}

#[test]
fn a_damaged_registry_refuses_restore_and_creation_and_writes_nothing() {
    let (profile, archive) = backed_up();
    fs::write(profile.root().join("profile.sqlite"), b"damaged").unwrap();
    let gui = profile.gui();
    let before = untouched(&profile.root());

    let refused = stage(&gui, &archive, identity(&profile));

    assert_eq!(refused, Err(BackendError::DatasetDamaged));
    assert_eq!(
        gui.create_dataset(UserConfirmed::by_owner()),
        Err(BackendError::DatasetDamaged)
    );
    assert_eq!(untouched(&profile.root()), before);
    gui.copy_aside_damaged(&quiet()).unwrap();
}

#[test]
fn a_legacy_store_is_protected_by_a_snapshot_and_retained() {
    let (source, archive) = backed_up();
    let target = tempfile::tempdir().unwrap();
    fs::write(target.path().join("business.sqlite"), M1_STORE).unwrap();
    let gui = GuiBackend::initialize(target.path(), Arc::new(SystemClock)).unwrap();

    let staged = stage(&gui, &archive, identity(&source)).unwrap();
    let report = activate(&gui, staged.id).unwrap();

    assert!(matches!(
        report.pre_operation,
        Some(PreOperationBackup::ProtectionSnapshot(_))
    ));
    assert_eq!(
        fs::read(target.path().join("business.sqlite")).unwrap(),
        M1_STORE
    );
    assert_eq!(gui.read_demo().unwrap().value, 1);
}

// Hostile and incompatible archives.

/// One entry of a hand-written ZIP: name, content and Unix mode.
type Entry<'a> = (&'a str, &'a [u8], u32);

const REGULAR: u32 = 0o100_600;
const SYMLINK: u32 = 0o120_777;
const DATABASE: &str = "database/business.sqlite";

fn crc32(bytes: &[u8]) -> u32 {
    !bytes.iter().fold(!0, |crc, byte| {
        (0..8).fold(crc ^ u32::from(*byte), |crc, _| {
            (crc >> 1) ^ (0xedb8_8320 & (crc & 1).wrapping_neg())
        })
    })
}

/// A ZIP with stored entries, so that any name and mode can be written.
fn zip(entries: &[Entry<'_>]) -> Vec<u8> {
    fn words(out: &mut Vec<u8>, values: &[u16]) {
        values.iter().for_each(|v| out.extend(v.to_le_bytes()));
    }
    fn longs(out: &mut Vec<u8>, values: &[u32]) {
        values.iter().for_each(|v| out.extend(v.to_le_bytes()));
    }
    let (mut body, mut directory) = (Vec::new(), Vec::new());
    for (name, content, mode) in entries {
        let offset = body.len() as u32;
        let (crc, size) = (crc32(content), content.len() as u32);
        longs(&mut body, &[0x0403_4b50]);
        words(&mut body, &[20, 0, 0, 0, 0x21]);
        longs(&mut body, &[crc, size, size]);
        words(&mut body, &[name.len() as u16, 0]);
        body.extend(name.as_bytes());
        body.extend(*content);
        longs(&mut directory, &[0x0201_4b50]);
        words(&mut directory, &[(3 << 8) | 20, 20, 0, 0, 0, 0x21]);
        longs(&mut directory, &[crc, size, size]);
        words(&mut directory, &[name.len() as u16, 0, 0, 0, 0]);
        longs(&mut directory, &[mode << 16, offset]);
        directory.extend(name.as_bytes());
    }
    let (offset, size) = (body.len() as u32, directory.len() as u32);
    let count = entries.len() as u16;
    body.extend(directory);
    longs(&mut body, &[0x0605_4b50]);
    words(&mut body, &[0, 0, count, count]);
    longs(&mut body, &[size, offset]);
    words(&mut body, &[0]);
    body
}

/// A manifest listing the database with this declared size and content.
fn manifest(format_version: u32, declared: usize, content: &[u8]) -> Vec<u8> {
    let zero = |names: &[&str]| {
        let fields: Vec<_> = names.iter().map(|n| format!("\"{n}\":\"0\"")).collect();
        fields.join(",")
    };
    let counts = zero(&[
        "client",
        "job",
        "invoice",
        "invoice_line",
        "payment",
        "allocation",
        "file",
        "audit_event",
    ]);
    format!(
        "{{\"format\":\"wordlegger-archive\",\"format_version\":{format_version},\
         \"created_at\":\"2026-12-12T10:00:00.000Z\",\"app_version\":\"0.1.0\",\
         \"schema_version\":3,\"lineage_id\":\"{}\",\"synthetic\":false,\"audit_seq\":\"1\",\
         \"entries\":[{{\"path\":\"{DATABASE}\",\"size\":\"{declared}\",\"sha256\":\"{}\"}}],\
         \"sections\":{{\"documents\":\"empty\",\"templates\":\"empty\",\"assets\":\"empty\",\
         \"legacy\":\"empty\"}},\"summary\":{{\"counts\":{{{counts}}},\"totals\":[],\
         \"files\":{{{},\"digest\":\"{}\"}},\"unknown_values\":\"0\"}},\"excluded\":[]}}",
        "ab".repeat(16),
        sha256_hex(content),
        zero(&["count", "bytes"]),
        sha256_hex(b""),
    )
    .into_bytes()
}

/// Hand-written archives, one per structural rule.
fn structural_cases() -> Vec<(ArchiveRejection, Vec<u8>)> {
    use ArchiveRejection::*;
    let data: &[u8] = b"data";
    let good = manifest(1, data.len(), data);
    let newer = manifest(2, data.len(), data);
    let short = manifest(1, data.len() - 1, data);
    let listing: [Entry<'_>; 2] = [
        ("manifest.json", &good, REGULAR),
        ("SHA256SUMS", b"", REGULAR),
    ];
    let database: Entry<'_> = (DATABASE, data, REGULAR);
    let with = |extra: &[Entry<'_>]| zip(&[&listing[..], &[database], extra].concat());
    let described = |document: &[u8], content: &[u8]| {
        zip(&[
            ("manifest.json", document, REGULAR),
            ("SHA256SUMS", b"", REGULAR),
            (DATABASE, content, REGULAR),
        ])
    };
    let cut = with(&[]);
    vec![
        (NotAnArchive, b"plain text".to_vec()),
        (Truncated, cut[..cut.len() / 2].to_vec()),
        (ManifestMissing, zip(&[database])),
        (ManifestInvalid, described(b"{}", data)),
        (UnsupportedFormatVersion, described(&newer, data)),
        (HashMismatch, described(&good, b"DATA")),
        (Oversize, described(&short, data)),
        (UnsafePath, with(&[("../escape", data, REGULAR)])),
        (LinkEntry, with(&[("export/json/a.json", data, SYMLINK)])),
        (
            DuplicateEntry,
            with(&[
                ("README-RECOVERY.txt", data, REGULAR),
                ("readme-recovery.txt", data, REGULAR),
            ]),
        ),
        (
            UnlistedEntry,
            with(&[("export/json/a.json", data, REGULAR)]),
        ),
        (MissingEntry, zip(&listing)),
        (ForbiddenContent, with(&[("access.sqlite", data, REGULAR)])),
    ]
}

/// Well-formed archives of a database the staged checks must refuse.
fn database_cases(profile: &Profile, work: &Path) -> Vec<(ArchiveRejection, Vec<u8>)> {
    use ArchiveRejection::*;
    let location = DatasetLocation::new(active_directory(&profile.root()));
    let snapshot = work.join("snapshot.sqlite");
    SqliteDatasetFiles.snapshot(&location, &snapshot).unwrap();
    let sound = fs::read(snapshot).unwrap();
    let lineage_id = SqliteDatasetFiles.lineage_id(&location).unwrap();
    let true_summary = summary(&profile.root());
    let patched = |offset: usize, value: u32| {
        let mut bytes = sound.clone();
        bytes[offset..offset + 4].copy_from_slice(&value.to_be_bytes());
        bytes
    };
    let mut wrong_counts = true_summary.clone();
    wrong_counts.counts.client += 1;
    [
        (SchemaTooNew, patched(60, 99), true_summary.clone()),
        (ForeignDataset, patched(68, 0), true_summary.clone()),
        (IntegrityFailed, vec![7; 4096], true_summary.clone()),
        (ReconciliationMismatch, sound.clone(), wrong_counts),
    ]
    .into_iter()
    .enumerate()
    .map(|(number, (reason, database, summary))| {
        let tree = work.join(number.to_string());
        fs::create_dir_all(tree.join("database")).unwrap();
        fs::write(tree.join(DATABASE), database).unwrap();
        let manifest = ArchiveManifest {
            created_at: profile.clock.now(),
            app_version: "0.1.0".to_owned(),
            schema_version: wl_persistence::SUPPORTED_SCHEMA,
            lineage_id,
            synthetic: false,
            audit_seq: AuditSeq(1),
            entries: Vec::new(),
            summary,
        };
        let plain = ZipAgeCodec::new(SystemClock)
            .build(&tree, &manifest)
            .unwrap();
        (reason, fs::read(plain.path).unwrap())
    })
    .collect()
}

#[test]
fn every_archive_rejection_leaves_no_staging_and_changes_nothing() {
    use ArchiveRejection::*;
    let (profile, encrypted) = backed_up();
    let work = tempfile::tempdir().unwrap();
    let wrong_identity = work.path().join("wrong.txt");
    ZipAgeCodec::new(SystemClock)
        .generate_identity(&wrong_identity)
        .unwrap();
    let mut cases = vec![
        (DecryptionFailed, encrypted.clone(), Some(wrong_identity)),
        (IdentityUnreadable, encrypted, None),
    ];
    let written = structural_cases()
        .into_iter()
        .chain(database_cases(&profile, work.path()));
    for (number, (reason, bytes)) in written.enumerate() {
        let archive = work.path().join(format!("{number}.zip"));
        fs::write(&archive, bytes).unwrap();
        cases.push((reason, archive, None));
    }
    assert_eq!(cases.len(), 19);
    let gui = profile.gui();
    let before = all_but_trails(&profile.root());
    let mut expected = summary(&profile.root());

    for (reason, archive, identity) in cases {
        assert_eq!(
            stage(&gui, &archive, identity),
            Err(BackendError::ArchiveRejected(reason)),
            "{reason:?}"
        );
        assert!(profile.staging_is_empty(), "{reason:?}");
        assert_eq!(all_but_trails(&profile.root()), before, "{reason:?}");
        // Each refusal is audited and nothing else changes.
        expected.counts.audit_event += 1;
        assert_eq!(summary(&profile.root()), expected, "{reason:?}");
    }
    assert!(ProfileLayout::open(profile.root(), Arc::new(SystemClock)).is_ok());
}
