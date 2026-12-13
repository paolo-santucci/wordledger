//! Profiles whose dataset every interface must refuse, built without SQL from a
//! dataset the owner created: the SQLite header holds the version and the
//! application id, and the ledger holds each checksum as text.

use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
};
use wl_backend_api::{DatasetAdmin, UserConfirmed};
use wl_backend_local::GuiBackend;

/// A version-1 store, as M1 left it in the profile root.
const M1_STORE: &[u8] =
    include_bytes!("../../../../crates/backend-local/tests/fixtures/m1-store.bin");
/// Offsets of the big-endian header fields.
const USER_VERSION: usize = 60;
const APPLICATION_ID: usize = 68;
const CHECKSUM_DIGITS: usize = 64;

#[derive(Debug, Clone, Copy)]
pub enum BadDataset {
    Absent,
    Older,
    Newer,
    Foreign,
    Damaged,
    ChecksumMismatch,
}

impl BadDataset {
    pub const ALL: [Self; 6] = [
        Self::Absent,
        Self::Older,
        Self::Newer,
        Self::Foreign,
        Self::Damaged,
        Self::ChecksumMismatch,
    ];

    pub fn code(self) -> &'static str {
        match self {
            Self::Absent => "DATASET_NOT_INITIALIZED",
            Self::Older => "SCHEMA_UPGRADE_REQUIRED",
            Self::Newer => "SCHEMA_TOO_NEW",
            Self::Foreign => "DATASET_FOREIGN",
            Self::Damaged => "DATASET_DAMAGED",
            Self::ChecksumMismatch => "SCHEMA_CHECKSUM_MISMATCH",
        }
    }

    /// Puts an opened profile without a dataset into this state.
    pub fn arrange(self, gui: &GuiBackend, root: &Path) {
        match self {
            Self::Absent => {}
            Self::Older => fs::write(root.join("business.sqlite"), M1_STORE).unwrap(),
            _ => {
                gui.create_dataset(UserConfirmed::by_owner()).unwrap();
                self.spoil(&active_store(root));
            }
        }
    }

    fn spoil(self, store: &Path) {
        let wal = store.with_extension("sqlite-wal");
        assert!(
            fs::metadata(wal).map_or(0, |found| found.len()) == 0,
            "the store must be checkpointed before it is edited"
        );
        let mut bytes = fs::read(store).unwrap();
        match self {
            Self::Newer => set_header(&mut bytes, USER_VERSION, 1000),
            Self::Foreign => set_header(&mut bytes, APPLICATION_ID, 1),
            Self::Damaged => bytes = b"not a database".to_vec(),
            Self::ChecksumMismatch => alter_a_checksum(&mut bytes),
            Self::Absent | Self::Older => unreachable!("arranged without an edit"),
        }
        fs::write(store, bytes).unwrap();
    }
}

fn set_header(bytes: &mut [u8], offset: usize, value: u32) {
    bytes[offset..offset + 4].copy_from_slice(&value.to_be_bytes());
}

fn alter_a_checksum(bytes: &mut [u8]) {
    let start = bytes
        .windows(CHECKSUM_DIGITS)
        .position(|window| {
            window
                .iter()
                .all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f'))
        })
        .expect("a ledger checksum");
    bytes[start] = if bytes[start] == b'0' { b'1' } else { b'0' };
}

fn active_store(root: &Path) -> PathBuf {
    let dataset = fs::read_dir(root.join("datasets"))
        .unwrap()
        .next()
        .unwrap()
        .unwrap();
    dataset.path().join("business.sqlite")
}

/// Every file of the profile that holds data, with its bytes. The policy store,
/// lock files and SQLite's shared-memory and empty log files carry none.
pub fn data_files(root: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    let mut found = BTreeMap::new();
    let mut pending = vec![root.to_path_buf()];
    while let Some(directory) = pending.pop() {
        for entry in fs::read_dir(directory).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                pending.push(path);
                continue;
            }
            let name = path.file_name().unwrap().to_str().unwrap();
            if name == "access.sqlite" || name.ends_with(".lock") || name.ends_with("-shm") {
                continue;
            }
            let bytes = fs::read(&path).unwrap();
            if !(name.ends_with("-wal") && bytes.is_empty()) {
                found.insert(path, bytes);
            }
        }
    }
    found
}
