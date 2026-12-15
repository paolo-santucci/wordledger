//! Schema 5 (M4 finance): the upgrade from older stores, the immutability
//! triggers of migration 0005, and the queries the recovery guides run.
//! Synthetic data only.

use std::{collections::BTreeSet, fs, path::Path};

use rusqlite::{Connection, params_from_iter, types::Value};
use wl_application::{
    AuditAction, AuditActor, AuditEntry, DatasetFiles, DatasetLocation, MigrationOutcome,
    NewDatasetInfo,
};
use wl_domain::{RecordId, UtcTimestamp};
use wl_persistence::{
    SCHEMA_FINGERPRINT, SUPPORTED_SCHEMA, SqliteDatasetFiles, schema_fingerprint,
};

const CHAIN_V4: [&str; 4] = [
    include_str!("../migrations/0001_demo.sql"),
    include_str!("../migrations/0002_ledger_identity.sql"),
    include_str!("../migrations/0003_core_audit.sql"),
    include_str!("../migrations/0004_business_core.sql"),
];
const FINANCE: &str = include_str!("../migrations/0005_finance.sql");
const V3_ROWS: &str = include_str!("../../../tests/fixtures/schema/v3-rows.sql");
const V4_ROWS: &str = include_str!("../../../tests/fixtures/schema/v4-rows.sql");
const RECOVERY_QUERIES: &str = "../../tests/fixtures/schema/v5-recovery-queries.sql";

const FIN_TABLES: [&str; 21] = [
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

// ---------------------------------------------------------------------------
// Helpers

/// Expands `@tag` to the quoted 32-character id that starts with `tag`, `@j1` to
/// `@j5` to the jobs of `v4-rows.sql`, `@client` to its first client and `@now`.
fn x(sql: &str) -> String {
    let mut parts = sql.split('@');
    let mut out = parts.next().unwrap_or_default().to_owned();
    for part in parts {
        let end = part
            .find(|c: char| !c.is_ascii_alphanumeric())
            .unwrap_or(part.len());
        let (tag, rest) = part.split_at(end);
        let value = match tag {
            "now" => "2027-03-01T00:00:00.000Z".to_owned(),
            "client" => "c0000000000000000000000000000001".to_owned(),
            "j1" | "j2" | "j3" | "j4" | "j5" => format!("b{:0>31}", &tag[1..]),
            _ => format!("{tag:0<32}"),
        };
        out.push_str(&format!("'{value}'{rest}"));
    }
    out
}

fn run(db: &Connection, sql: &str) {
    db.execute_batch(&x(sql))
        .unwrap_or_else(|error| panic!("{sql}: {error}"));
}

/// The error of one statement, which is always rolled back.
fn outcome(db: &Connection, sql: &str, args: &[Value]) -> Option<(i32, String)> {
    db.execute_batch("SAVEPOINT probe").unwrap();
    let result = db.execute(sql, params_from_iter(args));
    db.execute_batch("ROLLBACK TO probe; RELEASE probe")
        .unwrap();
    result.err().map(|error| match error {
        rusqlite::Error::SqliteFailure(failure, message) => {
            (failure.extended_code, message.unwrap_or_default())
        }
        other => (0, other.to_string()),
    })
}

fn posted() -> Option<(i32, String)> {
    let code = rusqlite::ffi::SQLITE_CONSTRAINT_TRIGGER;
    Some((code, "posted record".to_owned()))
}

/// What one statement does once `trigger` is gone.
fn without(db: &Connection, trigger: &str, sql: &str, args: &[Value]) -> Option<(i32, String)> {
    db.execute_batch(&format!(
        "SAVEPOINT mutant; DROP TRIGGER IF EXISTS {trigger}"
    ))
    .unwrap();
    let result = outcome(db, sql, args);
    db.execute_batch("ROLLBACK TO mutant; RELEASE mutant")
        .unwrap();
    result
}

fn texts(db: &Connection, query: &str) -> Vec<String> {
    let mut statement = db.prepare(query).unwrap();
    let found = statement.query_map([], |row| row.get(0)).unwrap();
    found.map(Result::unwrap).collect()
}

/// Every row of `query`, as text that keeps the type of every value.
fn rows(db: &Connection, query: &str) -> Vec<String> {
    let mut statement = db.prepare(query).unwrap();
    let width = statement.column_count();
    let found = statement
        .query_map([], |row| {
            let values: Result<Vec<Value>, _> = (0..width).map(|index| row.get(index)).collect();
            Ok(format!("{:?}", values?))
        })
        .unwrap();
    let mut found: Vec<String> = found.map(Result::unwrap).collect();
    found.sort();
    found
}

fn now() -> UtcTimestamp {
    UtcTimestamp::parse_rfc3339("2027-03-01T00:00:00.000Z").unwrap()
}

fn upgrade(location: &DatasetLocation) -> MigrationOutcome {
    let audit = AuditEntry::succeeded(now(), AuditActor::Gui, AuditAction::SchemaMigrate);
    SqliteDatasetFiles.migrate(location, audit).unwrap()
}

/// A store built by the first `steps` migrations and `rows`.
fn older_store(steps: usize, rows: &str) -> (tempfile::TempDir, DatasetLocation) {
    let directory = tempfile::tempdir().unwrap();
    let location = DatasetLocation::new(directory.path());
    let db = Connection::open(location.database()).unwrap();
    for step in &CHAIN_V4[..steps] {
        db.execute_batch(&step.replace("\r\n", "\n")).unwrap();
    }
    db.execute_batch(rows).unwrap();
    (directory, location)
}

// ---------------------------------------------------------------------------
// Upgrade

/// The rows of every table that existed before, as the old version wrote them.
fn legacy_rows(db: &Connection, tables: &[String]) -> Vec<(String, Vec<String>)> {
    tables
        .iter()
        .map(|table| {
            let found = rows(db, &format!("SELECT * FROM {table}"));
            (table.clone(), found)
        })
        .collect()
}

#[test]
fn v3_and_v4_stores_reach_the_current_schema_keeping_every_legacy_row() {
    for (from, fixture) in [(3, V3_ROWS), (4, V4_ROWS)] {
        let (_directory, location) = older_store(from as usize, fixture);
        let db = Connection::open(location.database()).unwrap();
        let tables = texts(&db, "SELECT name FROM sqlite_schema WHERE type = 'table'");
        let before = legacy_rows(&db, &tables);

        assert_eq!(upgrade(&location), MigrationOutcome { from, to: 6 });

        assert_eq!(SUPPORTED_SCHEMA, 6);
        assert_eq!(schema_fingerprint(&db).unwrap(), SCHEMA_FINGERPRINT);
        let audited = "SELECT count(*) || '' FROM audit_event WHERE action = 'schema.migrate'";
        assert_eq!(texts(&db, audited), ["1"], "from {from}");
        // Rows are only added: the new series, the ledger steps and one audit row.
        for ((table, old), (_, new)) in before.iter().zip(legacy_rows(&db, &tables)) {
            if [
                "audit_event",
                "code_series",
                "schema_migration",
                "sqlite_sequence",
            ]
            .contains(&table.as_str())
                || (from == 3 && table == "client")
                || (from == 3 && table == "job")
            {
                continue;
            }
            assert_eq!(&new, old, "from {from}: {table}");
        }
        let series = "SELECT series || ' ' || prefix || ' ' || next_value FROM code_series
            WHERE series IN ('batch', 'credit_note', 'refund') ORDER BY series";
        assert_eq!(
            texts(&db, series),
            ["batch BT 1", "credit_note CN 1", "refund RF 1"]
        );
        for table in FIN_TABLES {
            assert_eq!(
                rows(&db, &format!("SELECT * FROM {table}")),
                [""; 0],
                "{table}"
            );
        }
    }
}

#[test]
fn a_fresh_store_is_current_with_the_pinned_fingerprint() {
    let directory = tempfile::tempdir().unwrap();
    let location = DatasetLocation::new(directory.path());
    let info = NewDatasetInfo {
        lineage_id: RecordId::from_bytes([7; 16]),
        synthetic: true,
        created_at: now(),
        created_by_version: "9.9.9".into(),
        actor: AuditActor::Cli,
    };
    SqliteDatasetFiles.create(&location, info).unwrap();

    let db = Connection::open(location.database()).unwrap();
    assert_eq!(
        texts(&db, "SELECT user_version || '' FROM pragma_user_version"),
        ["6"]
    );
    assert_eq!(schema_fingerprint(&db).unwrap(), SCHEMA_FINGERPRINT);
    let tables = texts(
        &db,
        "SELECT name FROM sqlite_schema WHERE type = 'table' AND name LIKE 'fin~_%' ESCAPE '~'
            ORDER BY name",
    );
    assert_eq!(tables, FIN_TABLES);
}

// ---------------------------------------------------------------------------
// Triggers

const VOID_FACTS: [(&str, &str); 3] = [
    ("voided_on", "'2027-03-02'"),
    ("voided_at", "@now"),
    ("void_reason", "'synthetic'"),
];

fn allocate(db: &Connection, code: &str, series: &str) {
    run(
        db,
        &format!(
            "INSERT INTO code_allocation(code, series, allocated_at, audit_seq)
            VALUES ('{code}', '{series}', @now, 1)"
        ),
    );
}

fn number(db: &Connection, tag: &str, kind: &str, value: u32) {
    run(
        db,
        &format!(
            "INSERT INTO fin_document_number(id, document_kind, number, origin, sequence_id,
            period_key, value, allocated_at, audit_seq)
            VALUES (@{tag}, '{kind}', 'N{value}', 'issued', @5e, '-', {value}, @now, 1)"
        ),
    );
}

fn draft_invoice(db: &Connection, tag: &str, code: &str) {
    allocate(db, code, "invoice");
    run(
        db,
        &format!(
            "INSERT INTO fin_invoice(id, code, client_id, status, currency, created_at)
            VALUES (@{tag}, '{code}', @client, 'draft', 'EUR', @now)"
        ),
    );
}

fn line(db: &Connection, tag: &str, invoice: &str, position: u32, job: u32) {
    run(
        db,
        &format!(
        "INSERT INTO fin_invoice_line(id, invoice_id, position, job_id, job_code, description,
            quantity, price_source, amount_minor)
            VALUES (@{tag}, @{invoice}, {position}, @j{job}, 'JB', 'Synthetic', '1', 'manual', 100)"
    ),
    );
}

fn component(db: &Connection, tag: &str, owner: &str, parent: &str, source: &str) {
    run(db, &format!(
        "INSERT INTO fin_component(id, {owner}, position, kind, label, percent, taxable,
            source_component_id) VALUES (@{tag}, @{parent}, 1, 'tax', 'Synthetic', '10', 0, {source})"
    ));
}

fn reserve(db: &Connection, job: u32, invoice: &str, line: &str) {
    run(
        db,
        &format!(
            "INSERT INTO fin_job_billing(job_id, invoice_id, line_id, since)
            VALUES (@j{job}, @{invoice}, @{line}, @now)"
        ),
    );
}

const ISSUE: &str = "status = 'issued', issue_on = '2027-03-01', issued_at = @now,
    total_minor = 100, base_total_minor = 100, calc_policy = 'fin-calc/1'";
const VOID: &str =
    "status = 'void', voided_on = '2027-03-02', voided_at = @now, void_reason = 'synthetic'";

fn issue_invoice(db: &Connection, invoice: &str, number_id: &str) {
    run(
        db,
        &format!(
            "UPDATE fin_invoice SET {ISSUE}, number_id = @{number_id}, due_on = '2027-03-31'
            WHERE id = @{invoice}"
        ),
    );
}

fn draft_credit(db: &Connection, tag: &str, code: &str, invoice: &str) {
    allocate(db, code, "credit_note");
    run(db, &format!(
        "INSERT INTO fin_credit_note(id, code, invoice_id, client_id, status, scope, currency,
            created_at) VALUES (@{tag}, '{code}', @{invoice}, @client, 'draft', 'lines', 'EUR', @now)"
    ));
}

fn credit_line(db: &Connection, tag: &str, credit: &str, invoice_line: &str) {
    run(
        db,
        &format!(
            "INSERT INTO fin_credit_note_line(id, credit_note_id, invoice_line_id, amount_minor)
            VALUES (@{tag}, @{credit}, @{invoice_line}, 10)"
        ),
    );
}

fn issue_credit(db: &Connection, credit: &str, number_id: &str, sequence: u32) {
    run(
        db,
        &format!(
            "UPDATE fin_credit_note SET {ISSUE}, number_id = @{number_id}, reduction_minor = 100,
            refundable_minor = 0, credit_seq = {sequence} WHERE id = @{credit}"
        ),
    );
}

fn cash(db: &Connection, table: &str, tag: &str, code: &str, series: &str, date: &str) {
    allocate(db, code, series);
    run(
        db,
        &format!(
            "INSERT INTO {table}(id, code, client_id, currency, scale, completeness, gross_minor,
            base_currency, base_scale, fx_snapshot_id, {date}, created_at)
            VALUES (@{tag}, '{code}', @client, 'USD', 2, 'complete', 100, 'EUR', 2, @5a,
            '2027-03-01', @now)"
        ),
    );
}

fn seed_invoices(db: &Connection) {
    draft_invoice(db, "1b", "IV-900001");
    line(db, "11", "1b", 1, 1);
    line(db, "12", "1b", 2, 2);
    component(db, "c1", "invoice_id", "1b", "NULL");
    reserve(db, 1, "1b", "11");
    number(db, "91", "invoice", 1);
    issue_invoice(db, "1b", "91");

    draft_invoice(db, "1c", "IV-900002");
    line(db, "13", "1c", 1, 3);
    reserve(db, 3, "1c", "13");
    number(db, "92", "invoice", 2);
    issue_invoice(db, "1c", "92");
    run(db, &format!("UPDATE fin_invoice SET {VOID} WHERE id = @1c"));
    run(db, "DELETE FROM fin_job_billing WHERE job_id = @j3");

    draft_invoice(db, "1a", "IV-900003");
    line(db, "14", "1a", 1, 4);
    reserve(db, 4, "1a", "14");
    component(db, "c2", "invoice_id", "1a", "NULL");
    run(
        db,
        "UPDATE fin_invoice_line SET amount_minor = 101 WHERE invoice_id = @1a",
    );
    run(
        db,
        "UPDATE fin_component SET percent = '11' WHERE invoice_id = @1a",
    );

    draft_invoice(db, "1d", "IV-900004");
    line(db, "15", "1d", 1, 5);
    reserve(db, 5, "1d", "15");
    component(db, "c3", "invoice_id", "1d", "NULL");
    for table in ["fin_job_billing", "fin_component", "fin_invoice_line"] {
        run(db, &format!("DELETE FROM {table} WHERE invoice_id = @1d"));
    }
    run(db, "DELETE FROM fin_invoice WHERE id = @1d");
}

fn seed_credits(db: &Connection) {
    draft_credit(db, "2b", "CN-900001", "1b");
    credit_line(db, "21", "2b", "11");
    component(db, "c4", "credit_note_id", "2b", "@c1");
    number(db, "93", "credit_note", 3);
    issue_credit(db, "2b", "93", 1);

    draft_credit(db, "2c", "CN-900002", "1b");
    number(db, "94", "credit_note", 4);
    issue_credit(db, "2c", "94", 2);
    run(
        db,
        &format!("UPDATE fin_credit_note SET {VOID} WHERE id = @2c"),
    );

    draft_credit(db, "2a", "CN-900003", "1b");
    credit_line(db, "22", "2a", "12");
    component(db, "c5", "credit_note_id", "2a", "NULL");
}

fn settlement(db: &Connection, tag: &str, kind: &str) {
    run(
        db,
        &format!(
        "INSERT INTO fin_settlement(id, kind, client_id, effective_on, base_currency,
            difference_kind, policy, created_at, audit_seq)
            VALUES (@{tag}, '{kind}', @client, '2027-03-01', 'EUR', 'none', 'fin-alloc/1', @now, 1)"
    ),
    );
}

fn leg(db: &Connection, tag: &str, settlement: &str, role: &str, column: &str, owner: &str) {
    run(
        db,
        &format!(
            "INSERT INTO fin_settlement_leg(id, settlement_id, role, {column}, seq, currency,
            amount_minor) VALUES (@{tag}, @{settlement}, '{role}', @{owner}, 1, 'EUR', 10)"
        ),
    );
}

fn bank_fee(db: &Connection, tag: &str, column: &str) {
    run(
        db,
        &format!(
            "INSERT INTO fin_bank_fee(id, {column}, currency, scale, amount_minor, base_currency,
            base_minor, fee_on, created_at)
            VALUES (@{tag}, @70, 'USD', 2, 1, 'EUR', 1, '2027-03-01', @now)"
        ),
    );
}

fn cash_reversal(db: &Connection, tag: &str, column: &str) {
    run(
        db,
        &format!(
        "INSERT INTO fin_cash_reversal(id, {column}, reason, effective_on, created_at, audit_seq)
            VALUES (@{tag}, @70, 'synthetic', '2027-03-02', @now, 1)"
    ),
    );
}

fn seed_cash(db: &Connection) {
    cash(
        db,
        "fin_payment",
        "70",
        "PM-900001",
        "payment",
        "received_on",
    );
    cash(db, "fin_refund", "70", "RF-900001", "refund", "paid_on");
    for table in ["fin_payment", "fin_refund"] {
        run(
            db,
            &format!("UPDATE {table} SET ledger_seq = 1, revision = 1, notes = 'x'"),
        );
    }
    bank_fee(db, "fe", "payment_id");
    bank_fee(db, "f2", "refund_id");
    cash_reversal(db, "ca", "refund_id");
    cash_reversal(db, "cb", "payment_id");
    settlement(db, "5d", "payment_allocation");
    settlement(db, "5c", "refund_allocation");
    leg(db, "1e", "5d", "target", "invoice_id", "1b");
    leg(db, "1f", "5d", "source", "payment_id", "70");
    leg(db, "2e", "5c", "target", "credit_note_id", "2b");
    leg(db, "2f", "5c", "source", "refund_id", "70");
    run(
        db,
        "INSERT INTO fin_reversal(id, settlement_id, cause, reason, effective_on, created_at,
            audit_seq) VALUES (@4e, @5d, 'reversal', 'synthetic', '2027-03-02', @now, 1)",
    );
    run(
        db,
        "INSERT INTO fin_share_adjustment(id, leg_id, reversal_id, base_delta_minor, effective_on,
            created_at, audit_seq) VALUES (@5f, @1e, @4e, 1, '2027-03-02', @now, 1)",
    );
}

fn batch_run(db: &Connection, tag: &str, code: &str) {
    allocate(db, code, "batch");
    run(
        db,
        &format!(
            "INSERT INTO fin_batch_run(id, code, kind, actor, status, item_count, plan_token,
            created_at) VALUES (@{tag}, '{code}', 'payments', 'cli', 'running', 1,
            printf('%064d', 0), @now)"
        ),
    );
}

/// Valid application paths only: every statement here must pass the triggers.
fn seed(db: &Connection) {
    run(db,
        "INSERT INTO fin_numbering_sequence(id, document_kind, prefix, suffix, min_digits,
            reset_period, created_at) VALUES (@5e, 'invoice', '', '', 1, 'never', @now);
        INSERT INTO fin_numbering_counter(sequence_id, period_key, next_value)
            VALUES (@5e, '-', 10);
        INSERT INTO fin_exchange_rate(id, currency, base_currency, rate, rate_on, created_at)
            VALUES (@ee, 'USD', 'EUR', '0.9', '2027-03-01', @now);
        INSERT INTO fin_rate_snapshot(id, currency, base_currency, rate, direction, rate_on,
            source, catalogue_rate_id, created_at)
            VALUES (@5a, 'USD', 'EUR', '0.9', 'base_per_unit', '2027-03-01', 'catalogue', @ee, @now)");
    seed_invoices(db);
    seed_credits(db);
    seed_cash(db);
    batch_run(db, "ba", "BT-900001");
    run(
        db,
        "INSERT INTO fin_batch_item(run_id, position, status, request)
            VALUES (@ba, 1, 'pending', '{}');
        UPDATE fin_batch_run SET status = 'finished', finished_at = @now;
        UPDATE fin_batch_item SET status = 'applied';
        UPDATE fin_exchange_rate SET superseded_at = @now, revision = 1;
        UPDATE fin_numbering_counter SET next_value = 11;
        INSERT INTO fin_exchange_rate(id, currency, base_currency, rate, rate_on, created_at)
            VALUES (@ef, 'USD', 'EUR', '0.8', '2027-03-01', @now)",
    );
}

type Case = (String, String);

fn case(cases: &mut Vec<Case>, trigger: impl Into<String>, sql: impl AsRef<str>) {
    cases.push((trigger.into(), x(sql.as_ref())));
}

fn document_cases(cases: &mut Vec<Case>) {
    for (table, issued, void, draft, spare) in [
        ("fin_invoice", "1b", "1c", "1a", "IV-900009"),
        ("fin_credit_note", "2b", "2c", "2a", "CN-900009"),
    ] {
        let mut add = |name: &str, sql: String| case(cases, format!("{table}_{name}"), sql);
        add(
            "frozen",
            format!("UPDATE {table} SET total_minor = 1 WHERE id = @{issued}"),
        );
        add(
            "void_final",
            format!("UPDATE {table} SET status = 'void' WHERE id = @{void}"),
        );
        add(
            "status_forward",
            format!("UPDATE {table} SET status = 'draft' WHERE id = @{issued}"),
        );
        add(
            "issue_complete",
            format!("UPDATE {table} SET status = 'issued' WHERE id = @{draft}"),
        );
        add(
            "void_fields",
            format!("UPDATE {table} SET void_reason = 'x' WHERE id = @{issued}"),
        );
        let (extra, values) = if table == "fin_invoice" {
            ("client_id, currency", "@client, 'EUR'")
        } else {
            (
                "invoice_id, client_id, scope, currency",
                "@1b, @client, 'lines', 'EUR'",
            )
        };
        add(
            "born_draft",
            format!(
                "INSERT INTO {table}(id, code, status, created_at, {extra})
                VALUES (@99, '{spare}', 'issued', @now, {values})"
            ),
        );
        add("kept", format!("DELETE FROM {table} WHERE id = @{issued}"));
        for (missing, _) in VOID_FACTS {
            let given: String = VOID_FACTS
                .iter()
                .filter(|(name, _)| *name != missing)
                .map(|(name, value)| format!(", {name} = {value}"))
                .collect();
            add(
                "void_complete",
                format!("UPDATE {table} SET status = 'void'{given} WHERE id = @{issued}"),
            );
        }
        add(
            "void_complete",
            format!("UPDATE {table} SET status = 'void' WHERE id = @{issued}"),
        );
    }
}

fn child_cases(cases: &mut Vec<Case>) {
    case(
        cases,
        "fin_invoice_line_frozen",
        "UPDATE fin_invoice_line SET amount_minor = 2 WHERE id = @11",
    );
    case(
        cases,
        "fin_invoice_line_kept",
        "DELETE FROM fin_invoice_line WHERE id = @11",
    );
    case(
        cases,
        "fin_invoice_line_late",
        "INSERT INTO fin_invoice_line(id, invoice_id, position, job_id, job_code, description,
            quantity, price_source, amount_minor)
            VALUES (@98, @1b, 9, @j5, 'JB', 'x', '1', 'manual', 1)",
    );
    case(
        cases,
        "fin_credit_note_line_frozen",
        "UPDATE fin_credit_note_line SET amount_minor = 2 WHERE id = @21",
    );
    case(
        cases,
        "fin_credit_note_line_kept",
        "DELETE FROM fin_credit_note_line WHERE id = @21",
    );
    case(
        cases,
        "fin_credit_note_line_late",
        "INSERT INTO fin_credit_note_line(id, credit_note_id, invoice_line_id, amount_minor)
            VALUES (@97, @2b, @12, 1)",
    );
    for (tag, column, owner) in [("c1", "invoice_id", "1b"), ("c4", "credit_note_id", "2b")] {
        case(
            cases,
            "fin_component_frozen",
            format!("UPDATE fin_component SET label = 'x' WHERE id = @{tag}"),
        );
        case(
            cases,
            "fin_component_kept",
            format!("DELETE FROM fin_component WHERE id = @{tag}"),
        );
        case(
            cases,
            "fin_component_late",
            format!(
                "INSERT INTO fin_component(id, {column}, position, kind, label, percent, taxable)
                VALUES (@96, @{owner}, 9, 'tax', 'x', '1', 0)"
            ),
        );
    }
    case(
        cases,
        "fin_job_billing_late",
        "INSERT INTO fin_job_billing(job_id, invoice_id, line_id, since) VALUES (@j2, @1b, @12, @now)",
    );
    case(
        cases,
        "fin_job_billing_kept",
        "DELETE FROM fin_job_billing WHERE job_id = @j1",
    );
    case(
        cases,
        "fin_job_billing_frozen",
        "UPDATE fin_job_billing SET since = 'x' WHERE job_id = @j4",
    );
}

fn posted_cases(cases: &mut Vec<Case>) {
    case(
        cases,
        "fin_payment_frozen",
        "UPDATE fin_payment SET gross_minor = 1",
    );
    case(cases, "fin_payment_kept", "DELETE FROM fin_payment");
    case(
        cases,
        "fin_refund_frozen",
        "UPDATE fin_refund SET paid_on = '2027-04-01'",
    );
    case(cases, "fin_refund_kept", "DELETE FROM fin_refund");
    case(
        cases,
        "fin_exchange_rate_frozen",
        "UPDATE fin_exchange_rate SET rate = '1'",
    );
    case(
        cases,
        "fin_exchange_rate_kept",
        "DELETE FROM fin_exchange_rate",
    );
    for table in [
        "rate_snapshot",
        "document_number",
        "bank_fee",
        "cash_reversal",
        "settlement",
        "settlement_leg",
        "reversal",
        "share_adjustment",
    ] {
        case(
            cases,
            format!("fin_{table}_frozen"),
            format!("UPDATE fin_{table} SET id = id"),
        );
        case(
            cases,
            format!("fin_{table}_kept"),
            format!("DELETE FROM fin_{table}"),
        );
    }
    case(cases, "fin_batch_run_kept", "DELETE FROM fin_batch_run");
}

/// Updates that would re-parent a row.
fn move_cases(cases: &mut Vec<Case>) {
    for parent in ["1b", "1c"] {
        case(
            cases,
            "fin_invoice_line_frozen",
            format!(
                "UPDATE fin_invoice_line SET invoice_id = @{parent}, position = 9 WHERE id = @14"
            ),
        );
        case(
            cases,
            "fin_component_frozen",
            format!("UPDATE fin_component SET invoice_id = @{parent} WHERE id = @c2"),
        );
    }
    for parent in ["2b", "2c"] {
        case(
            cases,
            "fin_credit_note_line_frozen",
            format!("UPDATE fin_credit_note_line SET credit_note_id = @{parent} WHERE id = @22"),
        );
        case(
            cases,
            "fin_component_frozen",
            format!("UPDATE fin_component SET credit_note_id = @{parent} WHERE id = @c5"),
        );
        case(
            cases,
            "fin_component_frozen",
            format!(
                "UPDATE fin_component SET invoice_id = NULL, credit_note_id = @{parent} WHERE id = @c2"
            ),
        );
    }
    case(
        cases,
        "fin_batch_item_parent",
        "UPDATE fin_batch_item SET run_id = @bb",
    );
    case(
        cases,
        "fin_numbering_counter_parent",
        "UPDATE fin_numbering_counter SET sequence_id = @5f",
    );
    case(
        cases,
        "fin_credit_note_identity",
        "UPDATE fin_credit_note SET invoice_id = @1c WHERE id = @2a",
    );
}

/// UPDATE OR REPLACE: a row takes a key of a posted row, which would delete it.
fn take_over_cases(cases: &mut Vec<Case>) {
    for (short, mover, target) in [
        ("invoice", "1a", "1b"),
        ("credit_note", "2a", "2b"),
        ("invoice_line", "14", "11"),
        ("credit_note_line", "22", "21"),
        ("component", "c2", "c1"),
        ("payment", "71", "70"),
        ("refund", "71", "70"),
        ("exchange_rate", "ee", "ef"),
        ("batch_run", "bb", "ba"),
    ] {
        let table = format!("fin_{short}");
        let mut columns = vec!["id", "rowid"];
        // Payment and refund codes are already frozen.
        if ["invoice", "credit_note", "batch_run"].contains(&short) {
            columns.push("code");
        }
        if ["invoice", "credit_note"].contains(&short) {
            columns.push("number_id");
        }
        for column in columns {
            case(
                cases,
                format!("{table}_identity"),
                format!(
                    "UPDATE OR REPLACE {table} SET {column} = (SELECT {column} FROM {table}
                    WHERE id = @{target}) WHERE id = @{mover}"
                ),
            );
        }
    }
    case(
        cases,
        "fin_credit_note_identity",
        "UPDATE OR REPLACE fin_credit_note SET credit_seq = 1 WHERE id = @2a",
    );
    case(
        cases,
        "fin_exchange_rate_identity",
        "UPDATE OR REPLACE fin_exchange_rate SET superseded_at = NULL WHERE id = @ee",
    );
}

/// The posted rows an INSERT OR REPLACE tries to overwrite, by table.
const POSTED_ROWS: [(&str, &str); 18] = [
    ("invoice", "1b"),
    ("invoice_line", "11"),
    ("credit_note", "2b"),
    ("credit_note_line", "21"),
    ("component", "c1"),
    ("job_billing", ""),
    ("payment", "70"),
    ("refund", "70"),
    ("exchange_rate", "ef"),
    ("rate_snapshot", "5a"),
    ("document_number", "91"),
    ("bank_fee", "fe f2"),
    ("cash_reversal", "ca cb"),
    ("settlement", "5d"),
    ("settlement_leg", "1e 1f 2e 2f"),
    ("reversal", "4e"),
    ("share_adjustment", "5f"),
    ("batch_run", "ba"),
];

/// The column a child row hangs from, and a draft it may hang from.
fn draft_parent(table: &str) -> Option<(&'static str, &'static str)> {
    match table {
        "fin_invoice_line" | "fin_component" | "fin_job_billing" => Some(("invoice_id", "1a")),
        "fin_credit_note_line" => Some(("credit_note_id", "2a")),
        _ => None,
    }
}

fn unique_keys(db: &Connection, table: &str) -> Vec<Vec<String>> {
    let mut keys = vec![vec!["rowid".to_owned()]];
    let indexes = texts(
        db,
        &format!("SELECT name FROM pragma_index_list('{table}') WHERE \"unique\""),
    );
    for index in indexes {
        keys.push(texts(
            db,
            &format!("SELECT name FROM pragma_index_info('{index}')"),
        ));
    }
    keys
}

/// INSERT OR REPLACE of a draft-side row that collides with a posted row on
/// `key` only.
fn replacement(db: &Connection, short: &str, tags: &str, key: &[String]) -> (String, Vec<Value>) {
    let table = format!("fin_{short}");
    let filter = if short == "job_billing" {
        x("job_id = @j1")
    } else {
        let ids: Vec<String> = tags.split(' ').map(|tag| x(&format!("@{tag}"))).collect();
        let present: String = key
            .iter()
            .filter(|column| *column != "rowid")
            .map(|column| format!(" AND {column} IS NOT NULL"))
            .collect();
        format!("id IN ({}){present}", ids.join(","))
    };
    let mut statement = db
        .prepare(&format!(
            "SELECT rowid AS rowid, * FROM {table} WHERE {filter} LIMIT 1"
        ))
        .unwrap();
    let names: Vec<String> = statement.column_names().map(str::to_owned).collect();
    let mut row: Vec<(String, Value)> = statement
        .query_row([], |row| {
            names
                .iter()
                .enumerate()
                .map(|(index, name)| Ok((name.clone(), row.get(index)?)))
                .collect()
        })
        .unwrap();
    let keyed: BTreeSet<String> = unique_keys(db, &table).concat().into_iter().collect();
    row.retain(|(name, _)| name != "rowid" || key.contains(name));
    for (name, value) in &mut row {
        let changed = keyed.contains(name) && !key.contains(name);
        match value {
            Value::Integer(_) if changed => *value = Value::Integer(999),
            Value::Text(_) if changed => {
                let tag = format!("fff{}", &name[..name.len().min(4)]);
                *value = Value::Text(format!("{tag:0<32}"));
            }
            _ => {}
        }
        if let Some((column, draft)) = draft_parent(&table)
            && name == column
            && !key.contains(name)
            && *value != Value::Null
        {
            *value = Value::Text(format!("{draft:0<32}"));
        }
        if name == "status" && ["invoice", "credit_note"].contains(&short) {
            *value = Value::Text("draft".to_owned());
        }
    }
    let (columns, values): (Vec<String>, Vec<Value>) = row.into_iter().unzip();
    let marks = vec!["?"; values.len()].join(",");
    let sql = format!(
        "INSERT OR REPLACE INTO {table}({}) VALUES ({marks})",
        columns.join(",")
    );
    (sql, values)
}

/// A second payment, refund and batch run, a second draft, for the cases above.
fn second_rows(db: &Connection) {
    cash(
        db,
        "fin_payment",
        "71",
        "PM-900002",
        "payment",
        "received_on",
    );
    cash(db, "fin_refund", "71", "RF-900002", "refund", "paid_on");
    batch_run(db, "bb", "BT-900002");
    draft_invoice(db, "1e", "IV-900005");
}

/// A schema-4 store with the fixture rows, upgraded by migration 0005 alone.
fn migrated_memory() -> Connection {
    let db = Connection::open_in_memory().unwrap();
    for step in CHAIN_V4 {
        db.execute_batch(&step.replace("\r\n", "\n")).unwrap();
    }
    db.execute_batch(V4_ROWS).unwrap();
    db.execute_batch(&format!("BEGIN;\n{FINANCE}\nCOMMIT;"))
        .unwrap();
    db
}

fn triggers(db: &Connection) -> Vec<(String, String)> {
    let mut statement = db
        .prepare("SELECT name, sql FROM sqlite_schema WHERE type = 'trigger' ORDER BY name")
        .unwrap();
    let found = statement
        .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))
        .unwrap();
    found.map(Result::unwrap).collect()
}

#[test]
fn every_trigger_fires_and_is_the_one_that_aborts() {
    let db = migrated_memory();
    db.execute_batch("PRAGMA foreign_keys = ON; BEGIN").unwrap();
    seed(&db);
    assert_eq!(rows(&db, "PRAGMA foreign_key_check"), [""; 0]);
    allocate(&db, "IV-900009", "invoice");
    allocate(&db, "CN-900009", "credit_note");
    second_rows(&db);

    let mut cases = Vec::new();
    document_cases(&mut cases);
    child_cases(&mut cases);
    posted_cases(&mut cases);
    move_cases(&mut cases);
    take_over_cases(&mut cases);
    let mut bound: Vec<(String, String, Vec<Value>)> = cases
        .into_iter()
        .map(|(trigger, sql)| (trigger, sql, Vec::new()))
        .collect();
    for (short, tags) in POSTED_ROWS {
        let key = [if short == "job_billing" {
            "job_id"
        } else {
            "id"
        }
        .to_owned()];
        let (sql, args) = replacement(&db, short, tags, &key);
        bound.push((format!("fin_{short}_no_replace"), sql, args));
    }

    let declared: BTreeSet<String> = triggers(&db).into_iter().map(|(name, _)| name).collect();
    let covered: BTreeSet<String> = bound.iter().map(|(trigger, ..)| trigger.clone()).collect();
    assert_eq!(covered, declared);
    assert_eq!(declared.len(), 80);
    for (trigger, sql, args) in &bound {
        assert_eq!(outcome(&db, sql, args), posted(), "{trigger}: {sql}");
        assert_ne!(
            without(&db, trigger, sql, args),
            posted(),
            "{trigger}: {sql}"
        );
    }
}

#[test]
fn draft_edits_and_the_counter_upsert_pass_the_triggers() {
    let db = migrated_memory();
    db.execute_batch("PRAGMA foreign_keys = ON; BEGIN").unwrap();
    seed(&db);
    draft_invoice(&db, "1e", "IV-900005");
    for sql in [
        "UPDATE fin_invoice_line SET invoice_id = @1e, position = 9 WHERE id = @14",
        "UPDATE fin_component SET invoice_id = @1e WHERE id = @c2",
        "UPDATE fin_invoice SET notes = 'x', revision = 1 WHERE id = @1a",
        "INSERT INTO fin_numbering_counter(sequence_id, period_key, next_value) VALUES (@5e, '-', 1)
            ON CONFLICT(sequence_id, period_key) DO UPDATE SET next_value = next_value + 1",
    ] {
        assert_eq!(outcome(&db, &x(sql), &[]), None, "{sql}");
    }
}

/// Every unique key of every posted table, with foreign keys off so that only
/// the triggers protect.
#[test]
fn no_unique_key_lets_replace_overwrite_a_posted_row() {
    let db = migrated_memory();
    db.execute_batch("PRAGMA foreign_keys = OFF; BEGIN")
        .unwrap();
    seed(&db);
    for (short, tags) in POSTED_ROWS {
        let table = format!("fin_{short}");
        let mut proven = false;
        for key in unique_keys(&db, &table) {
            let (sql, args) = replacement(&db, short, tags, &key);
            assert_eq!(outcome(&db, &sql, &args), posted(), "{table} on {key:?}");
            proven |= without(&db, &format!("{table}_no_replace"), &sql, &args).is_none();
        }
        assert!(
            proven,
            "{table}: without the guard a posted row is overwritten"
        );
    }
}

/// The subqueries of every `EXISTS (...)` in `sql`, with row values as parameters.
fn guard_queries(sql: &str) -> Vec<String> {
    sql.match_indices("EXISTS (")
        .map(|(start, opening)| {
            let body = &sql[start + opening.len()..];
            let mut depth = 1;
            let end = body
                .char_indices()
                .find(|&(_, c)| {
                    depth += i32::from(c == '(') - i32::from(c == ')');
                    depth == 0
                })
                .map(|(end, _)| end)
                .unwrap();
            let mut query = body[..end].to_owned();
            for prefix in ["NEW.", "OLD."] {
                while let Some(at) = query.find(prefix) {
                    let name = &query[at + prefix.len()..];
                    let length = name
                        .find(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
                        .unwrap_or(name.len());
                    query.replace_range(at..at + prefix.len() + length, "?");
                }
            }
            query
        })
        .collect()
}

/// Guards run on every insert, so none of their lookups may scan a table.
#[test]
fn no_replace_guard_scans_a_table() {
    let db = migrated_memory();
    let guards = triggers(&db)
        .into_iter()
        .filter(|(name, _)| name.ends_with("_no_replace") || name.ends_with("_identity"));
    for (name, sql) in guards {
        for query in guard_queries(&sql) {
            let mut statement = db.prepare(&format!("EXPLAIN QUERY PLAN {query}")).unwrap();
            let nulls = vec![Value::Null; statement.parameter_count()];
            let plan: Vec<String> = statement
                .query_map(params_from_iter(nulls), |row| row.get(3))
                .unwrap()
                .map(Result::unwrap)
                .collect();
            assert!(
                !plan.iter().any(|step| step.starts_with("SCAN")),
                "{name}: {plan:?}"
            );
        }
    }
}

// ---------------------------------------------------------------------------
// Recovery queries

/// Gives every money column of every finance row an amount. The triggers are
/// put back as they were, so the store keeps its pinned fingerprint.
fn fill_money(db: &Connection) {
    let saved = triggers(db);
    for (name, _) in &saved {
        db.execute_batch(&format!("DROP TRIGGER {name}")).unwrap();
    }
    db.execute_batch("PRAGMA ignore_check_constraints = ON")
        .unwrap();
    let mut amount = 1;
    for table in FIN_TABLES {
        let money = texts(
            db,
            &format!(
                "SELECT name FROM pragma_table_info('{table}') WHERE name LIKE '%~_minor' ESCAPE '~'"
            ),
        );
        for column in money {
            db.execute_batch(&format!(
                "UPDATE {table} SET {column} = {amount} * 1000 + rowid"
            ))
            .unwrap();
            amount += 1;
        }
    }
    // Only an issued document has a base currency: every amount needs one here.
    run(db, "UPDATE fin_invoice SET base_currency = 'EUR'");
    run(db, "UPDATE fin_credit_note SET base_currency = 'EUR'");
    // A second currency shows that the sums are grouped.
    run(
        db,
        "UPDATE fin_invoice SET currency = 'USD', base_currency = 'EUR' WHERE id = @1c",
    );
    for (_, sql) in saved {
        db.execute_batch(&sql).unwrap();
    }
}

/// The lines the recovery guide's commands print: one statement per line of the file.
fn recovery_report(db: &Connection) -> Vec<String> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join(RECOVERY_QUERIES);
    let script = fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    let mut report = Vec::new();
    for line in script
        .lines()
        .filter(|l| !l.is_empty() && !l.starts_with("--"))
    {
        // The guide puts each statement inside double quotes of a shell.
        assert!(!line.contains(['"', '$', '`', '\\']), "{line}");
        let mut statement = db.prepare(line).unwrap();
        let width = statement.column_count();
        let mut found = statement.query([]).unwrap();
        while let Some(row) = found.next().unwrap() {
            let fields: Vec<String> = (0..width)
                .map(|index| match row.get(index).unwrap() {
                    Value::Text(text) => text,
                    Value::Integer(number) => number.to_string(),
                    other => panic!("{line}: {other:?}"),
                })
                .collect();
            report.push(fields.join("|"));
        }
    }
    report.sort();
    report
}

#[test]
fn the_recovery_queries_return_the_counts_and_sums_of_the_manifest() {
    let (directory, location) = older_store(4, V4_ROWS);
    upgrade(&location);
    let db = Connection::open(location.database()).unwrap();
    db.execute_batch("PRAGMA foreign_keys = ON").unwrap();
    seed(&db);
    fill_money(&db);
    let snapshot = directory.path().join("snapshot.sqlite");
    SqliteDatasetFiles.snapshot(&location, &snapshot).unwrap();
    let out = directory.path().join("out");
    fs::create_dir(&out).unwrap();

    let summary = SqliteDatasetFiles
        .export(&snapshot, &out, SUPPORTED_SCHEMA)
        .unwrap()
        .summary;

    let counts = serde_json::to_value(summary.counts).unwrap();
    let mut expected: Vec<String> = FIN_TABLES
        .iter()
        .map(|table| format!("{table}|{}", counts[table].as_str().expect(table)))
        .collect();
    let totals = serde_json::to_value(&summary.totals).unwrap();
    let text = |entry: &serde_json::Value, key: &str| entry[key].as_str().unwrap().to_owned();
    let finance = totals.as_array().unwrap().iter();
    let finance: Vec<_> = finance
        .filter(|entry| text(entry, "column").starts_with("fin_"))
        .collect();
    let columns: BTreeSet<String> = finance.iter().map(|entry| text(entry, "column")).collect();
    assert_eq!(columns.len(), 32, "{columns:?}");
    expected.extend(finance.iter().map(|entry| {
        ["column", "currency", "sum_minor"]
            .map(|key| text(entry, key))
            .join("|")
    }));
    expected.sort();
    assert_eq!(recovery_report(&db), expected);
    assert_eq!(counts["fin_invoice"], "3");
    assert_eq!(counts["fin_settlement_leg"], "4");
}
