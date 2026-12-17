//! The composed transfer operations with a fault or a log of the test's own.

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};

use wl_application::transfer::{ImportSink, NoTransferLog, TransferEvent, TransferLog};
use wl_application::{BusinessStore, BusinessTx};
use wl_backend_api::{
    CancelToken, ClientQuery, CrmBackend, DateOrder, FieldMapping, IdempotencyKey, ImportRequest,
    ImportRunReport, ImportScenario, ImportSource, NewClient, NumberLocale, PageRequest, PartyKind,
    TabularFormat,
};
use wl_domain::DatasetSummary;
use wl_persistence::{SqliteBusinessStore, SqliteProfileCatalog};

use super::run_logged;
use super::sink::LocalSink;
use crate::business::test_support::Profile;

const CLIENTS: u64 = 1_200;
/// Rows a chunk commits together.
const CHUNK: u64 = 500;

fn csv_of_clients(count: u64) -> String {
    let mut text = String::from("Name\r\n");
    for number in 1..=count {
        text.push_str(&format!("Synthetic client {number:04}\r\n"));
    }
    text
}

fn request(csv: String, key: &str) -> ImportRequest {
    ImportRequest {
        scenario: ImportScenario::Clients,
        format: TabularFormat::Csv,
        source: ImportSource::Inline(csv.into_bytes()),
        sheet: None,
        mapping: vec![FieldMapping {
            column: "Name".into(),
            target: "name".into(),
        }],
        numbers: NumberLocale {
            decimal: ',',
            group: Some('.'),
        },
        dates: DateOrder::Dmy,
        idempotency_key: Some(IdempotencyKey(key.into())),
    }
}

fn new_client(name: &str) -> NewClient {
    NewClient {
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
    }
}

fn client_count(profile: &Profile) -> usize {
    let mut count = 0;
    let mut page = PageRequest {
        limit: Some(500),
        cursor: None,
    };
    loop {
        let rows = profile
            .gui
            .list_clients(&ClientQuery::default(), &page)
            .unwrap();
        count += rows.rows.len();
        match rows.next {
            Some(cursor) => page.cursor = Some(cursor),
            None => return count,
        }
    }
}

fn summary(profile: &Profile) -> DatasetSummary {
    SqliteBusinessStore::registered(SqliteProfileCatalog::new(&profile.gui.0.root))
        .read(|tx| tx.summary())
        .unwrap()
}

/// Stops the process-like way: unwinds out of the run once the n-th chunk is
/// recorded, so the run is never finished and its state stays as it was.
struct KillAfterChunks(AtomicU64);

impl TransferLog for KillAfterChunks {
    fn event(&self, event: &TransferEvent) {
        if matches!(event, TransferEvent::ChunkDone { .. })
            && self.0.fetch_add(1, Ordering::SeqCst) + 1 == 2
        {
            panic!("injected fault after the second chunk");
        }
    }
}

#[derive(Default)]
struct Captured(Mutex<Vec<String>>);

impl TransferLog for Captured {
    fn event(&self, event: &TransferEvent) {
        self.0.lock().unwrap().push(format!("{event:?}"));
    }
}

fn run_clean(profile: &Profile, csv: String, key: &str) -> ImportRunReport {
    run_logged(
        &profile.gui.0,
        &request(csv, key),
        &CancelToken::default(),
        &NoTransferLog,
    )
    .unwrap()
}

#[test]
fn fr_other_04_import_kill() {
    let killed = Profile::new();
    let csv = csv_of_clients(CLIENTS);

    let crashed = catch_unwind(AssertUnwindSafe(|| {
        run_logged(
            &killed.gui.0,
            &request(csv.clone(), "kill-key"),
            &CancelToken::default(),
            &KillAfterChunks(AtomicU64::new(0)),
        )
    }));
    assert!(crashed.is_err(), "the fault must interrupt the run");
    assert_eq!(client_count(&killed), (2 * CHUNK) as usize);

    // The same file under the same key resumes where the run stopped.
    let resumed = run_clean(&killed, csv.clone(), "kill-key");
    assert_eq!(resumed.rows, CLIENTS);
    assert_eq!(resumed.created, CLIENTS);
    assert_eq!(resumed.skipped_done, 2 * CHUNK);
    assert!(resumed.rejected.is_empty());
    assert_eq!(client_count(&killed), CLIENTS as usize);

    // Run again: the finished run answers, nothing is created.
    let finished = run_clean(&killed, csv.clone(), "kill-key");
    assert_eq!(finished.run, resumed.run);
    assert_eq!(client_count(&killed), CLIENTS as usize);

    // The tables hold what one uninterrupted run leaves.
    let clean = Profile::new();
    let single = run_clean(&clean, csv, "kill-key");
    assert_eq!(single.created, CLIENTS);
    assert_eq!(single.skipped_done, 0);
    assert_eq!(summary(&killed), summary(&clean));
}

#[test]
fn fr_other_04_creation_key_replay_creates_one_record() {
    let profile = Profile::new();
    let sink = LocalSink::new(&profile.gui.0);
    let key = IdempotencyKey("imp-replay-1".into());
    let client = new_client("Replayed synthetic client");

    sink.create_client(&client, &key).unwrap();
    sink.create_client(&client, &key).unwrap();

    assert_eq!(client_count(&profile), 1);
}

#[test]
fn fr_other_04_log_names_no_cell_value() {
    let profile = Profile::new();
    let secret = "SENTINEL-cell-value";
    let csv = format!("Name,Other\r\n\"=cmd|{secret}\",{secret}\r\n\"\",{secret}\r\n");
    let log = Captured::default();

    let report = run_logged(
        &profile.gui.0,
        &request(csv, "log-key"),
        &CancelToken::default(),
        &log,
    )
    .unwrap();

    assert_eq!(
        (report.rows, report.created, report.rejected.len()),
        (2, 1, 1)
    );
    let lines = log.0.lock().unwrap();
    assert!(!lines.is_empty());
    assert!(lines.iter().all(|line| !line.contains(secret)), "{lines:?}");
    assert!(!format!("{report:?}").contains(secret));
}
