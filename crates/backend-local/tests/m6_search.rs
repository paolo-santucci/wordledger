//! Global search through the composed backends (FR-61..FR-64, NFR-M6-03):
//! the access filter, the audit catch-up and the rebuild after the index file
//! is lost, the result limits, the index staying out of every archive, and the
//! query time over a large synthetic index. Synthetic data only.

#[allow(dead_code)]
#[path = "support/profile.rs"]
mod profile;

use std::{env, fs, path::PathBuf, time::Instant};

use profile::{Profile, isolated};
use wl_application::search::{IndexBatch, IndexMeta, SearchDocument, SearchIndex};
use wl_application::{DatasetLocation, ProfileCatalog};
use wl_backend_api::{
    AccessMode, AddDestination, BackendError, BackupAdmin, BackupTrigger, CancelToken, ClientId,
    CrmBackend, DestinationKind, ExternalInterface, NewClient, OperationStage, PartyKind,
    ProgressSink, RecordId, RecordKind, RecordRef, SearchAdmin, SearchBackend, SearchKind,
    SearchQuery, SearchResults, SearchText, UserConfirmed,
};
use wl_backend_local::{GuiBackend, LocalBackend};
use wl_persistence::{INDEX_FILE, SqliteProfileCatalog, SqliteSearchIndex};

struct Quiet;

impl ProgressSink for Quiet {
    fn stage(&self, _: OperationStage) {}
}

fn query(text: &str) -> SearchQuery {
    SearchQuery {
        text: SearchText::new(text).unwrap(),
        kinds: Vec::new(),
        include_archived: false,
        limit: None,
    }
}

fn limited(text: &str, limit: u16) -> SearchQuery {
    SearchQuery {
        limit: Some(limit),
        ..query(text)
    }
}

fn client(gui: &GuiBackend, name: &str) -> (ClientId, String) {
    let request = NewClient {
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
    let view = gui.create_client(&request, None).unwrap();
    (view.id, view.code)
}

fn rebuild(gui: &GuiBackend) -> u64 {
    gui.rebuild_search_index(&CancelToken::default(), &Quiet)
        .unwrap()
        .documents
}

fn dataset_directory(profile: &Profile) -> PathBuf {
    let active = SqliteProfileCatalog::new(&profile.root)
        .active()
        .unwrap()
        .unwrap();
    active.location.directory().to_owned()
}

fn index_file(profile: &Profile) -> PathBuf {
    dataset_directory(profile).join("derived").join(INDEX_FILE)
}

fn titles(results: &SearchResults) -> Vec<&str> {
    results.hits.iter().map(|hit| hit.title.as_str()).collect()
}

/// FR-61, EC-35: what a caller is not offered leaves no trace. The registry
/// offers every list operation to Read-only, so the same kinds are found there
/// as by the owner; a caller the policy refuses is turned away.
#[test]
fn fr_other_01_access_filter() {
    isolated("fr_other_01_access_filter", |profile| {
        let gui = &profile.gui;
        client(gui, "Zephyr Studio");
        rebuild(gui);

        profile.set_mode(ExternalInterface::Mcp, AccessMode::ReadOnly);
        let mcp = LocalBackend::mcp().unwrap();
        let owner = gui.search(&query("Zephyr")).unwrap();
        let external = mcp.search(&query("Zephyr")).unwrap();
        assert_eq!(titles(&owner).len(), 1);
        assert!(titles(&owner)[0].ends_with("Zephyr Studio"));
        assert_eq!(external, owner);

        // The caller asks for a kind that has no hit: nothing, and no flag.
        let quotes = SearchQuery {
            kinds: vec![SearchKind::Quote],
            ..query("Zephyr")
        };
        let none = mcp.search(&quotes).unwrap();
        assert!(none.hits.is_empty() && !none.truncated);

        // The search operation itself is refused to an interface that is off.
        profile.set_mode(ExternalInterface::Mcp, AccessMode::Disabled);
        assert_eq!(
            mcp.search(&query("Zephyr")),
            Err(BackendError::AccessDenied)
        );
        // The command line was never enabled.
        assert_eq!(
            LocalBackend::cli().unwrap().search(&query("Zephyr")),
            Err(BackendError::AccessDenied)
        );
    });
}

/// FR-62, EC-04, EC-37: a missing index is rebuilt as a job and the search
/// answers `SEARCH_INDEX_REBUILDING` meanwhile; a write after the index exists
/// is found at the next search without another rebuild.
#[test]
fn fr_other_01_catch_up() {
    isolated("fr_other_01_catch_up", |profile| {
        let gui = &profile.gui;
        assert_eq!(
            gui.search(&query("anything")),
            Err(BackendError::SearchIndexRebuilding)
        );
        rebuild(gui);

        let (_, code) = client(gui, "Catch Up Studio");
        let found = gui.search(&query(&code)).unwrap();
        assert_eq!(titles(&found).len(), 1);
        assert!(titles(&found)[0].ends_with("Catch Up Studio"));
        assert_eq!(found.hits[0].record.code.as_deref(), Some(code.as_str()));

        let before = gui.search(&query("Catch")).unwrap();
        fs::remove_file(index_file(profile)).unwrap();
        assert_eq!(
            gui.search(&query("Catch")),
            Err(BackendError::SearchIndexRebuilding)
        );
        assert!(rebuild(gui) >= 1);
        assert_eq!(gui.search(&query("Catch")).unwrap(), before);
    });
}

/// FR-61: 1..=100 hits; `truncated` says more matched than were returned.
#[test]
fn fr_other_01_limits() {
    isolated("fr_other_01_limits", |profile| {
        let gui = &profile.gui;
        for n in 0..3 {
            client(gui, &format!("Limit Studio {n}"));
        }
        rebuild(gui);

        assert!(gui.search(&limited("Limit", 100)).is_ok());
        assert!(gui.search(&limited("Limit", 1)).is_ok());
        for refused in [0, 101] {
            assert_eq!(
                gui.search(&limited("Limit", refused)).unwrap_err().code(),
                "INVALID_REQUEST"
            );
        }

        let two = gui.search(&limited("Limit", 2)).unwrap();
        assert_eq!((two.hits.len(), two.truncated), (2, true));
        let all = gui.search(&limited("Limit", 3)).unwrap();
        assert_eq!((all.hits.len(), all.truncated), (3, false));
    });
}

/// FR-62: the index is derived data and never travels in an archive.
#[test]
fn fr_other_01_index_stays_out_of_the_archive() {
    isolated("fr_other_01_index_stays_out_of_the_archive", |profile| {
        let gui = &profile.gui;
        client(gui, "Archive Studio");
        rebuild(gui);
        assert!(index_file(profile).is_file());

        let work = tempfile::tempdir().unwrap();
        let copies = work.path().join("copies");
        fs::create_dir(&copies).unwrap();
        gui.add_destination(AddDestination {
            label: "copies".into(),
            path: copies.clone(),
            kind: DestinationKind::Local,
            separate_storage: UserConfirmed::by_owner(),
        })
        .unwrap();
        let settings = gui.backup_overview().unwrap().settings.revision;
        gui.set_plaintext(UserConfirmed::by_owner(), settings)
            .unwrap();
        gui.run_backup(BackupTrigger::Manual, &Quiet, &CancelToken::default())
            .unwrap();
        let archive = fs::read_dir(&copies).unwrap().next().unwrap().unwrap();
        let bytes = fs::read(archive.path()).unwrap();
        let contains = |needle: &[u8]| bytes.windows(needle.len()).any(|part| part == needle);
        assert!(
            !contains(INDEX_FILE.as_bytes()),
            "the index is in the archive"
        );
        assert!(!contains(b"derived/"));
    });
}

fn synthetic(n: u32) -> SearchDocument {
    let mut bytes = [0u8; 16];
    bytes[..4].copy_from_slice(&n.to_be_bytes());
    bytes[15] = 1;
    SearchDocument {
        kind: SearchKind::Client,
        record: RecordRef {
            kind: RecordKind::Client,
            id: RecordId::from_bytes(bytes),
            code: Some(format!("C-{n:06}")),
            number: None,
        },
        title: format!("Studio {n} alfa{} beta{}", n % 97, n % 31),
        body: format!("note gamma{} delta{} epsilon", n % 53, n % 211),
        archived: n.is_multiple_of(10),
    }
}

/// NFR-M6-03: a query over 100,000 synthetic records, p95 of 200 queries.
#[test]
#[ignore = "measurement: run with --release -- --ignored --nocapture"]
fn nfr_m6_03_search_p95() {
    if cfg!(debug_assertions) {
        panic!("measure a release build");
    }
    const RECORDS: u32 = 100_000;
    const QUERIES: usize = 200;
    const BUDGET_MS: f64 = 300.0;
    let directory = tempfile::tempdir().unwrap();
    let index = SqliteSearchIndex::for_dataset(&DatasetLocation::new(directory.path()));
    index
        .reset(&IndexMeta {
            format_version: 1,
            dataset_instance: "synthetic".into(),
            audit_watermark: 0,
        })
        .unwrap();
    for start in (0..RECORDS).step_by(5_000) {
        index
            .apply(&IndexBatch {
                upserts: (start..(start + 5_000).min(RECORDS))
                    .map(synthetic)
                    .collect(),
                removals: Vec::new(),
                audit_watermark: 0,
            })
            .unwrap();
    }
    index.complete().unwrap();

    let mut millis: Vec<f64> = (0..QUERIES)
        .map(|n| {
            let text = match n % 4 {
                0 => format!("alfa{}", n % 97),
                1 => format!("gamma{} delta{}", n % 53, n % 211),
                2 => format!("studio {}", n * 397 % RECORDS as usize),
                _ => "epsilon".to_owned(),
            };
            let text = SearchText::new(&text).unwrap();
            let started = Instant::now();
            let hits = index.query(&text, &[], false, 51).unwrap();
            let elapsed = started.elapsed().as_secs_f64() * 1000.0;
            assert!(hits.len() <= 51);
            elapsed
        })
        .collect();
    millis.sort_by(f64::total_cmp);
    let p95 = millis[QUERIES * 95 / 100 - 1];
    let cores = std::thread::available_parallelism().map_or(0, |n| n.get());
    println!(
        "nfr_m6_03: records={RECORDS} queries={QUERIES} p50={:.2}ms p95={p95:.2}ms max={:.2}ms \
         budget={BUDGET_MS}ms cores={cores} os={}",
        millis[QUERIES / 2],
        millis[QUERIES - 1],
        env::consts::OS
    );
    assert!(
        p95 <= BUDGET_MS,
        "search p95 {p95:.2} ms over {BUDGET_MS} ms"
    );
}
