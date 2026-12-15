//! What the M5 composition tests share: synthetic profiles in a data directory of
//! their own, records, and hand-made ZIP archives.

// Each test binary uses what it needs of this.
#![allow(dead_code)]

use std::{
    collections::BTreeSet,
    env, fs,
    path::{Path, PathBuf},
    process::Command,
};

use wl_application::ProfileCatalog;
use wl_backend_api::{
    CrmBackend, DatasetAdmin, FileAdmin, NewClient, PartyKind, RecordKind, RecordRef,
    UserChosenPath, UserConfirmed,
};
use wl_backend_local::GuiBackend;
use wl_persistence::{SqliteBusinessStore, SqliteProfileCatalog};

const CHILD: &str = "WL_M5_CHILD";

/// Runs `body` in a child of this test binary whose data directory and
/// development profile are its own. `test` is the name of the calling test.
pub fn isolated(test: &str, body: impl FnOnce(&Path)) {
    if let Some(work) = env::var_os(CHILD) {
        return body(Path::new(&work));
    }
    let work = tempfile::tempdir().unwrap();
    let mut name = format!("m5-{}-{}", std::process::id(), test.replace('_', "-"));
    // A profile name has at most 64 characters, and a role is added to it.
    name.truncate(48);
    let status = Command::new(env::current_exe().unwrap())
        .args(["--exact", test, "--include-ignored", "--nocapture"])
        .env(CHILD, work.path())
        .env("XDG_DATA_HOME", work.path().join("data"))
        .env(wl_platform::DEVELOPMENT_PROFILE_ENV, name)
        .status()
        .unwrap();
    assert!(status.success(), "{test} failed in its child process");
}

/// The name of the profile of this child, or one of its own for `role`.
pub fn profile_name(role: &str) -> String {
    let name = env::var(wl_platform::DEVELOPMENT_PROFILE_ENV).expect("a test profile");
    format!("{name}-{role}")
}

pub fn root_of(name: &str) -> PathBuf {
    wl_platform::development_profile_dir(name).unwrap()
}

/// A profile with an empty dataset of its owner.
pub fn created(name: &str) -> GuiBackend {
    let gui = GuiBackend::open_profile(name).unwrap();
    gui.create_dataset(UserConfirmed::by_owner()).unwrap();
    gui
}

pub fn folder(parent: &Path, name: &str) -> PathBuf {
    let path = parent.join(name);
    fs::create_dir_all(&path).unwrap();
    path.canonicalize().unwrap()
}

pub fn chosen(path: &Path) -> UserChosenPath {
    UserChosenPath::new(path.to_path_buf())
}

pub fn client(gui: &GuiBackend, name: &str) -> RecordRef {
    let client = NewClient {
        kind: PartyKind::Client,
        name: name.into(),
        company: None,
        salutation: None,
        address: None,
        country: None,
        website: None,
        application_info: None,
        vat_id: None,
        tax_code: None,
        categories: Vec::new(),
        notes: None,
        locale: None,
        emails: Vec::new(),
        phones: Vec::new(),
        currency: None,
        minimum_fee: None,
        invoice_threshold: None,
        invoice_period: None,
        payment_terms_days: None,
    };
    let id = gui.create_client(&client, None).unwrap().id;
    RecordRef {
        kind: RecordKind::Client,
        id: id.0,
        code: None,
        number: None,
    }
}

/// A Business root under `work`, set and returned.
pub fn business_root(gui: &GuiBackend, work: &Path) -> PathBuf {
    let root = folder(work, "business");
    gui.business_root_set(&chosen(&root)).unwrap();
    root
}

pub fn store(name: &str) -> SqliteBusinessStore {
    SqliteBusinessStore::registered(SqliteProfileCatalog::new(root_of(name)))
}

pub fn dataset_directory(name: &str) -> PathBuf {
    let catalog = SqliteProfileCatalog::new(root_of(name));
    let active = catalog.active().unwrap().expect("an active dataset");
    active.location.directory().to_path_buf()
}

/// The names of the files stored under the dataset's content store.
pub fn blobs(name: &str) -> BTreeSet<String> {
    let mut found = BTreeSet::new();
    let mut pending = vec![dataset_directory(name).join("files")];
    while let Some(directory) = pending.pop() {
        let Ok(entries) = fs::read_dir(directory) else {
            continue;
        };
        for entry in entries {
            let path = entry.unwrap().path();
            if path.is_dir() {
                pending.push(path);
            } else {
                found.insert(path.file_name().unwrap().to_str().unwrap().to_owned());
            }
        }
    }
    found
}

/// One entry of a hand-made archive; `mode` is a Unix file mode.
pub struct Entry<'a> {
    pub name: &'a str,
    pub bytes: &'a [u8],
    pub mode: u32,
}

pub fn entry<'a>(name: &'a str, bytes: &'a [u8]) -> Entry<'a> {
    Entry {
        name,
        bytes,
        mode: 0o100_644,
    }
}

fn crc32(bytes: &[u8]) -> u32 {
    !bytes.iter().fold(!0_u32, |crc, byte| {
        (0..8).fold(crc ^ u32::from(*byte), |crc, _| {
            (crc >> 1) ^ (0xEDB8_8320 & 0_u32.wrapping_sub(crc & 1))
        })
    })
}

/// A ZIP of stored entries, written by hand so that it can say what no packer
/// would.
pub fn stored_zip(entries: &[Entry<'_>]) -> Vec<u8> {
    fn words(into: &mut Vec<u8>, values: &[u16]) {
        values.iter().for_each(|v| into.extend(v.to_le_bytes()));
    }
    fn longs(into: &mut Vec<u8>, values: &[u32]) {
        values.iter().for_each(|v| into.extend(v.to_le_bytes()));
    }
    let (mut data, mut central) = (Vec::new(), Vec::new());
    for one in entries {
        let offset = data.len() as u32;
        let crc = crc32(one.bytes);
        let size = one.bytes.len() as u32;
        let name = one.name.len() as u16;
        longs(&mut data, &[0x0403_4b50]);
        words(&mut data, &[20, 0, 0, 0, 0x21]);
        longs(&mut data, &[crc, size, size]);
        words(&mut data, &[name, 0]);
        data.extend(one.name.as_bytes());
        data.extend(one.bytes);
        longs(&mut central, &[0x0201_4b50]);
        words(&mut central, &[0x0314, 20, 0, 0, 0, 0x21]);
        longs(&mut central, &[crc, size, size]);
        words(&mut central, &[name, 0, 0, 0, 0]);
        longs(&mut central, &[one.mode << 16, offset]);
        central.extend(one.name.as_bytes());
    }
    let start = data.len() as u32;
    let count = entries.len() as u16;
    let size = central.len() as u32;
    data.extend(central);
    longs(&mut data, &[0x0605_4b50]);
    words(&mut data, &[0, 0, count, count]);
    longs(&mut data, &[size, start]);
    words(&mut data, &[0]);
    data
}
