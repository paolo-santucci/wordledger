//! Core records over a real store: code allocation, summary, known values, bulk
//! load and the schema and audit rules they rely on. Synthetic data only.

use std::{collections::BTreeSet, fs, path::Path, thread};

use rusqlite::Connection;
use sha2::{Digest, Sha256};
use wl_application::{
    Activation, AuditActor, BusinessStore, BusinessTx, CodeSeries, DatasetFiles, DatasetLocation,
    DatasetOrigin, NewDatasetInfo, ProfileCatalog,
};
use wl_backend_api::{BackendError, Result};
use wl_domain::{
    AllocationRow, CivilDate, ClientRow, FileRow, FixtureBatch, HumanCode, InvoiceLineRow,
    InvoiceRow, JobRow, KnownValueProbe, PaymentRow, ProbeField, Quantity, Rate, RecordId,
    UtcTimestamp,
};
use wl_persistence::{SqliteBusinessStore, SqliteDatasetFiles, SqliteProfileCatalog};

const NAME: &str = "Zeta Sintetica àè 東京";
const HUGE: i64 = i64::MAX - 7;
const DOCUMENT_TABLES: [&str; 16] = [
    "doc_facts",
    "doc_issue_journal",
    "doc_issuer",
    "doc_rendition",
    "fs_entry",
    "fs_entry_version",
    "fs_folder_template",
    "fs_incident",
    "fs_operation",
    "fs_operation_step",
    "fs_record_folder",
    "tpl_default",
    "tpl_legacy_source",
    "tpl_template",
    "tpl_version",
    "tpl_version_file",
];
const M6_TABLES: [&str; 18] = [
    "act_proposal",
    "act_proposal_target",
    "ui_saved_view",
    "time_session",
    "time_interval",
    "time_entry",
    "time_entry_correction",
    "kb_article",
    "kb_attachment",
    "cal_reminder",
    "imp_run",
    "imp_row",
    "mig_run",
    "mig_source_file",
    "mig_id_map",
    "mig_payload",
    "mig_skipped",
    "mig_signoff",
];
const FINANCE_TABLES: [&str; 21] = [
    "fin_bank_fee",
    "fin_batch_item",
    "fin_batch_run",
    "fin_cash_reversal",
    "fin_component",
    "fin_credit_note",
    "fin_credit_note_line",
    "fin_document_number",
    "fin_exchange_rate",
    "fin_invoice",
    "fin_invoice_line",
    "fin_job_billing",
    "fin_numbering_counter",
    "fin_numbering_sequence",
    "fin_payment",
    "fin_rate_snapshot",
    "fin_refund",
    "fin_reversal",
    "fin_settlement",
    "fin_settlement_leg",
    "fin_share_adjustment",
];

struct Profile {
    directory: tempfile::TempDir,
    location: DatasetLocation,
}

impl Profile {
    /// A registered, active dataset at the current schema.
    fn new(synthetic: bool) -> Self {
        let directory = tempfile::tempdir().unwrap();
        let location = DatasetLocation::new(directory.path().join("datasets").join(text_id(1)));
        let catalog = SqliteProfileCatalog::new(directory.path());
        catalog.prepare().unwrap();
        fs::create_dir_all(location.directory()).unwrap();
        SqliteDatasetFiles
            .create(
                &location,
                NewDatasetInfo {
                    lineage_id: id(200),
                    synthetic,
                    created_at: now(),
                    created_by_version: "9.9.9".into(),
                    actor: AuditActor::Gui,
                },
            )
            .unwrap();
        catalog
            .register_and_activate(Activation {
                instance: id(1),
                location: location.clone(),
                lineage_id: id(200),
                synthetic,
                origin: DatasetOrigin::Created,
                epoch: 0,
                activated_at: now(),
                replaced: None,
                staged_restore: None,
            })
            .unwrap();
        Self {
            directory,
            location,
        }
    }

    fn store(&self) -> SqliteBusinessStore {
        SqliteBusinessStore::registered(SqliteProfileCatalog::new(self.directory.path()))
    }

    fn raw(&self) -> Connection {
        let connection = Connection::open(self.location.database()).unwrap();
        connection.execute_batch("PRAGMA foreign_keys=ON").unwrap();
        connection
    }

    fn load(&self, batch: &FixtureBatch) -> Result<()> {
        self.store()
            .write(|tx| tx.bulk_load(batch, now(), AuditActor::Diagnostics))
    }

    fn allocate(&self, series: CodeSeries) -> Result<HumanCode> {
        self.store()
            .write(|tx| tx.allocate_code(series, now(), AuditActor::Cli))
    }

    fn probe(&self, field: ProbeField, code: &str) -> Option<String> {
        let probe = KnownValueProbe {
            field,
            code: code_of(code),
        };
        self.store().read(|tx| tx.known_value(&probe)).unwrap()
    }
}

fn now() -> UtcTimestamp {
    UtcTimestamp::parse_rfc3339("2026-12-12T10:00:00.000Z").unwrap()
}

fn id(byte: u8) -> RecordId {
    RecordId::from_bytes([byte; 16])
}

fn text_id(byte: u8) -> String {
    id(byte).to_string()
}

fn code_of(text: &str) -> HumanCode {
    HumanCode::parse(text).unwrap()
}

fn count(database: &Connection, query: &str) -> i64 {
    database.query_row(query, [], |row| row.get(0)).unwrap()
}

fn client(byte: u8, code: &str) -> ClientRow {
    ClientRow {
        id: id(byte),
        code: code_of(code),
        display_name: NAME.into(),
        default_currency: "ZZQ".into(),
        created_at: now(),
    }
}

fn job(byte: u8, code: &str, status: &str, currency: &str, amount: i64) -> JobRow {
    JobRow {
        id: id(byte),
        code: code_of(code),
        client_id: id(10),
        title: NAME.into(),
        status: status.into(),
        currency: currency.into(),
        quantity: Quantity::parse("1.5").unwrap(),
        unit_price_minor: 100,
        amount_minor: amount,
        created_at: now(),
    }
}

/// One cross-currency invoice and unknown status, currency and fee kind.
fn batch() -> FixtureBatch {
    FixtureBatch {
        lineage_id: id(77),
        clients: vec![client(10, "CL-000001")],
        jobs: vec![
            job(20, "JB-000001", "open", "EUR", HUGE),
            job(21, "JB-000002", "LEGACY_STATUS_7", "EUR", HUGE),
            job(22, "JB-000007", "open", "ZZQ", 5),
        ],
        invoices: vec![InvoiceRow {
            id: id(30),
            code: code_of("IV-000001"),
            client_id: id(10),
            status: "issued".into(),
            currency: "USD".into(),
            issue_date: CivilDate::parse("2025-03-01").unwrap(),
            total_minor: 1000,
            base_currency: "EUR".into(),
            base_total_minor: 900,
            fx_rate: Some(Rate::parse("0.9").unwrap()),
            created_at: now(),
        }],
        invoice_lines: vec![InvoiceLineRow {
            id: id(40),
            invoice_id: id(30),
            line_no: 1,
            job_id: Some(id(20)),
            description: NAME.into(),
            quantity: Quantity::parse("2").unwrap(),
            unit_price_minor: 500,
            amount_minor: 1000,
        }],
        payments: vec![PaymentRow {
            id: id(50),
            code: code_of("PM-000001"),
            client_id: id(10),
            currency: "USD".into(),
            amount_minor: 400,
            received_on: CivilDate::parse("2025-04-01").unwrap(),
            fee_kind: Some("wire_legacy".into()),
            fee_minor: Some(3),
            created_at: now(),
        }],
        allocations: vec![AllocationRow {
            id: id(60),
            payment_id: id(50),
            invoice_id: id(30),
            currency: "USD".into(),
            amount_minor: 400,
            base_amount_minor: 360,
            created_at: now(),
        }],
        files: vec![file(70, 'b', 9), file(71, 'a', 10)],
        business: Default::default(),
    }
}

fn file(byte: u8, digit: char, byte_len: u64) -> FileRow {
    FileRow {
        id: id(byte),
        sha256: digit.to_string().repeat(64),
        byte_len,
        media_type: "text/plain".into(),
        original_name: NAME.into(),
        owner_kind: Some("job".into()),
        owner_id: Some(id(20)),
        created_at: now(),
    }
}

fn business_rows(database: &Connection) -> i64 {
    [
        "client",
        "job",
        "invoice",
        "invoice_line",
        "payment",
        "allocation",
        "file",
        "code_allocation",
    ]
    .iter()
    .map(|table| count(database, &format!("SELECT COUNT(*) FROM {table}")))
    .sum()
}

#[test]
fn concurrent_allocations_yield_distinct_codes() {
    let profile = Profile::new(true);
    let codes: BTreeSet<HumanCode> = thread::scope(|scope| {
        let workers: Vec<_> = (0..2)
            .map(|_| {
                scope.spawn(|| {
                    (0..500)
                        .map(|_| profile.allocate(CodeSeries::Job).unwrap())
                        .collect::<Vec<_>>()
                })
            })
            .collect();
        workers
            .into_iter()
            .flat_map(|worker| worker.join().unwrap())
            .collect()
    });
    assert_eq!(codes.len(), 1000);
    assert!(codes.contains(&code_of("JB-000001")));
    assert!(codes.contains(&code_of("JB-001000")));
}

#[test]
fn codes_are_sequential_per_series_and_each_leaves_one_audit_row() {
    let profile = Profile::new(true);
    for (series, expected) in [
        (CodeSeries::Client, "CL-000001"),
        (CodeSeries::Job, "JB-000001"),
        (CodeSeries::Invoice, "IV-000001"),
        (CodeSeries::Payment, "PM-000001"),
        (CodeSeries::Client, "CL-000002"),
    ] {
        assert_eq!(profile.allocate(series).unwrap(), code_of(expected));
    }
    let linked = count(
        &profile.raw(),
        "SELECT COUNT(*) FROM code_allocation c JOIN audit_event a ON a.seq = c.audit_seq
            WHERE a.action='code.allocate' AND a.category='business' AND a.actor='cli'
              AND a.occurred_at='2026-12-12T10:00:00.000Z' AND c.allocated_at=a.occurred_at",
    );
    assert_eq!(linked, 5);
}

#[test]
fn a_committed_code_is_never_reissued_but_a_rolled_back_one_may_be() {
    let profile = Profile::new(true);
    let abandoned: Result<()> = profile.store().write(|tx| {
        tx.allocate_code(CodeSeries::Client, now(), AuditActor::Cli)?;
        Err(BackendError::InvalidValue)
    });
    assert!(abandoned.is_err());
    let code = profile.allocate(CodeSeries::Client).unwrap();
    assert_eq!(code, code_of("CL-000001"));

    let database = profile.raw();
    database
        .execute(
            "INSERT INTO client(id,code,display_name,default_currency,created_at)
                VALUES (?1,?2,'x','EUR','t')",
            [text_id(10), code.to_string()],
        )
        .unwrap();
    database.execute("DELETE FROM client", []).unwrap();

    assert_eq!(
        profile.allocate(CodeSeries::Client).unwrap(),
        code_of("CL-000002")
    );
    for (code, series) in [("CL-000001", "client"), ("XX-000001", "unknown")] {
        let inserted = database.execute(
            "INSERT INTO code_allocation VALUES (?1,?2,'t',1)",
            [code, series],
        );
        assert!(inserted.is_err(), "{code} {series}");
    }
}

#[test]
fn bulk_load_stores_rows_lineage_codes_and_one_audit_row() {
    let profile = Profile::new(true);
    profile.load(&batch()).unwrap();

    let database = profile.raw();
    let lineage: String = database
        .query_row("SELECT lineage_id FROM dataset_info", [], |row| row.get(0))
        .unwrap();
    assert_eq!(lineage, text_id(77));
    assert_eq!(business_rows(&database), 10 + 6);
    assert_eq!(
        count(
            &database,
            "SELECT COUNT(*) FROM audit_event WHERE action='fixture.seed'"
        ),
        1
    );
    // Allocation continues above the loaded codes, gaps included.
    assert_eq!(
        profile.allocate(CodeSeries::Job).unwrap(),
        code_of("JB-000008")
    );
    assert_eq!(profile.load(&batch()), Err(BackendError::DatasetNotEmpty));
}

#[test]
fn bulk_load_is_refused_without_a_synthetic_and_empty_dataset() {
    let real = Profile::new(false);
    assert_eq!(real.load(&batch()), Err(BackendError::SyntheticRequired));
    assert_eq!(business_rows(&real.raw()), 0);

    let used = Profile::new(true);
    used.allocate(CodeSeries::Client).unwrap();
    assert_eq!(used.load(&batch()), Err(BackendError::DatasetNotEmpty));
}

#[test]
fn a_failing_last_row_rolls_back_everything_even_if_the_caller_commits() {
    let profile = Profile::new(true);
    let mut broken = batch();
    broken.files.push(file(70, 'c', 1));
    profile
        .store()
        .write(|tx| {
            assert!(
                tx.bulk_load(&broken, now(), AuditActor::Diagnostics)
                    .is_err()
            );
            Ok(())
        })
        .unwrap();

    let database = profile.raw();
    assert_eq!(business_rows(&database), 0);
    assert_eq!(
        count(
            &database,
            "SELECT COUNT(*) FROM audit_event WHERE action='fixture.seed'"
        ),
        0
    );
    assert_eq!(
        profile.allocate(CodeSeries::Job).unwrap(),
        code_of("JB-000001")
    );
}

#[test]
fn a_code_from_another_series_is_refused() {
    let profile = Profile::new(true);
    let mut wrong = batch();
    wrong.clients[0].code = code_of("JB-000009");
    assert_eq!(profile.load(&wrong), Err(BackendError::InvalidValue));
    assert_eq!(business_rows(&profile.raw()), 0);
}

#[test]
fn summary_is_exact_over_unknown_currencies_and_huge_values() {
    let profile = Profile::new(true);
    profile.load(&batch()).unwrap();
    let summary = profile.store().read(|tx| tx.summary()).unwrap();
    let json = serde_json::to_value(&summary).unwrap();

    let mut counts = serde_json::json!({
        "client": "1", "job": "3", "invoice": "1", "invoice_line": "1",
        "payment": "1", "allocation": "1", "file": "2", "audit_event": "2",
        "contact": "0", "party_channel": "0", "client_category": "0", "client_history": "0",
        "service_group": "0", "service": "0", "unit": "0", "unit_ratio": "0", "price": "0",
        "special_status": "0", "project": "0", "quote": "0", "quote_item": "0",
        "job_special_status": "0", "project_special_status": "0", "job_membership_change": "0",
        "idempotency_record": "0"
    });
    // The finance tables of schema 5 hold nothing here.
    for table in FINANCE_TABLES {
        counts[table] = "0".into();
    }
    // Nor do the documents, files and templates tables of schema 6, but for the
    // blobs, which are not counted.
    for table in DOCUMENT_TABLES {
        counts[table] = "0".into();
    }
    // Nor do the tables of schema 7.
    for table in M6_TABLES {
        counts[table] = "0".into();
    }
    assert_eq!(json["counts"], counts);

    let twice = (i128::from(HUGE) * 2).to_string();
    let expected: Vec<serde_json::Value> = [
        ("allocation.amount_minor", "USD", "400"),
        ("allocation.base_amount_minor", "EUR", "360"),
        ("invoice.base_total_minor", "EUR", "900"),
        ("invoice.total_minor", "USD", "1000"),
        ("invoice_line.amount_minor", "USD", "1000"),
        ("job.amount_minor", "EUR", twice.as_str()),
        ("job.amount_minor", "ZZQ", "5"),
        ("payment.amount_minor", "USD", "400"),
        ("payment.fee_minor", "USD", "3"),
    ]
    .into_iter()
    .map(|(column, currency, sum)| {
        serde_json::json!({ "column": column, "currency": currency, "sum_minor": sum })
    })
    .collect();
    assert_eq!(json["totals"], serde_json::Value::Array(expected));

    let lines = format!("{} 10\n{} 9\n", "a".repeat(64), "b".repeat(64));
    let digest: String = Sha256::digest(lines.as_bytes())
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    assert_eq!(summary.files.count, 2);
    assert_eq!(summary.files.bytes, 19);
    assert_eq!(summary.files.digest, digest);
    // Client currency, job status, job currency and fee kind.
    assert_eq!(summary.unknown_values, 4);
}

#[test]
fn known_values_are_read_as_stored_text_and_missing_ones_are_none() {
    let profile = Profile::new(true);
    profile.load(&batch()).unwrap();
    for field in ProbeField::ALL {
        let code = match field.entity() {
            wl_domain::ProbeEntity::Client => "CL-000001",
            wl_domain::ProbeEntity::Job => "JB-000001",
            wl_domain::ProbeEntity::Invoice => "IV-000001",
            wl_domain::ProbeEntity::Payment => "PM-000001",
        };
        assert!(profile.probe(field, code).is_some(), "{field:?}");
    }
    let value = |field, code| profile.probe(field, code);
    assert_eq!(
        value(ProbeField::JobQuantity, "JB-000001").as_deref(),
        Some("1.5")
    );
    assert_eq!(
        value(ProbeField::JobAmountMinor, "JB-000001"),
        Some(HUGE.to_string())
    );
    assert_eq!(
        value(ProbeField::PaymentFeeKind, "PM-000001").as_deref(),
        Some("wire_legacy")
    );
    assert_eq!(value(ProbeField::JobTitle, "JB-000099"), None);
}

#[test]
fn business_text_never_appears_in_audit_columns() {
    let profile = Profile::new(true);
    profile.load(&batch()).unwrap();
    profile.allocate(CodeSeries::Client).unwrap();
    let database = profile.raw();
    let mut statement = database
        .prepare(
            "SELECT concat_ws('|', occurred_at, actor, category, action, subject_kind,
                subject_id, outcome, detail_code) FROM audit_event",
        )
        .unwrap();
    let rows: Vec<String> = statement
        .query_map([], |row| row.get(0))
        .unwrap()
        .map(|row| row.unwrap())
        .collect();
    assert_eq!(rows.len(), 3);
    assert!(rows.iter().all(|row| !row.contains("Sintetica")));
}

#[test]
fn core_tables_are_strict_and_reject_broken_references_only() {
    let profile = Profile::new(true);
    profile.load(&batch()).unwrap();
    let database = profile.raw();

    let strict = count(
        &database,
        "SELECT COUNT(*) FROM pragma_table_list WHERE strict=1 AND name IN
            ('client','job','invoice','invoice_line','payment','allocation','file','audit_event')",
    );
    assert_eq!(strict, 8);
    assert_eq!(
        count(
            &database,
            "SELECT COUNT(*) FROM sqlite_schema WHERE type='trigger' AND tbl_name IN
                ('client','job','invoice','invoice_line','payment','allocation','file','audit_event')"
        ),
        0
    );
    for statement in [
        "UPDATE job SET client_id=printf('%032d',9)",
        "UPDATE invoice_line SET invoice_id=printf('%032d',9)",
        "UPDATE invoice_line SET job_id=printf('%032d',9)",
        "UPDATE allocation SET payment_id=printf('%032d',9)",
        "INSERT INTO invoice_line SELECT printf('%032d',9),invoice_id,line_no,job_id,
            description,quantity,unit_price_minor,amount_minor FROM invoice_line",
        "UPDATE file SET id='short'",
        "UPDATE job SET amount_minor='text'",
    ] {
        assert!(database.execute(statement, []).is_err(), "{statement}");
    }
    database
        .execute_batch(
            "UPDATE job SET status='legacy-x', currency='QQQ';
             UPDATE payment SET fee_kind='legacy-x';",
        )
        .unwrap();

    // Changing a code keeps the identifier and what refers to it.
    let spare = profile.allocate(CodeSeries::Job).unwrap();
    database
        .execute(
            "UPDATE job SET code=?1 WHERE id=?2",
            [spare.to_string(), text_id(20)],
        )
        .unwrap();
    assert_eq!(
        count(
            &database,
            "SELECT COUNT(*) FROM invoice_line l JOIN job j ON j.id=l.job_id"
        ),
        1
    );

    // An audit sequence number is never reused.
    let last = count(&database, "SELECT MAX(seq) FROM audit_event");
    database
        .execute("DELETE FROM audit_event WHERE seq=?1", [last])
        .unwrap();
    profile.allocate(CodeSeries::Job).unwrap();
    assert_eq!(
        count(&database, "SELECT MAX(seq) FROM audit_event"),
        last + 1
    );
}

#[test]
fn no_source_file_sums_in_sql() {
    let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut pending = vec![source];
    while let Some(path) = pending.pop() {
        if path.is_dir() {
            let entries = fs::read_dir(path).unwrap();
            pending.extend(entries.map(|entry| entry.unwrap().path()));
            continue;
        }
        let text = fs::read_to_string(&path).unwrap().to_ascii_uppercase();
        for call in ["SUM(", "TOTAL("] {
            let used = text.match_indices(call).any(|(at, _)| {
                let before = text[..at].chars().next_back();
                !before.is_some_and(|c| c.is_ascii_alphanumeric() || c == '_')
            });
            assert!(!used, "{} uses SQL {call}", path.display());
        }
    }
}
