//! Schema 7 by direct SQL: what the M6 tables refuse whatever the application
//! does (NFR-M6-09, NFR-M6-12; FR-08, FR-25, FR-66). The migration is not in the
//! runner's chain yet, so the chain 0001..0007 is applied here by hand.

use rusqlite::Connection;
use wl_domain::proposal::STATE_NAMES;

const CHAIN: [&str; 7] = [
    include_str!("../migrations/0001_demo.sql"),
    include_str!("../migrations/0002_ledger_identity.sql"),
    include_str!("../migrations/0003_core_audit.sql"),
    include_str!("../migrations/0004_business_core.sql"),
    include_str!("../migrations/0005_finance.sql"),
    include_str!("../migrations/0006_documents.sql"),
    include_str!("../migrations/0007_m6.sql"),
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

/// The 14 allowlisted target operations of AD-25 / OQ-26.
const ALLOWLIST: [&str; 14] = [
    "invoice.issue",
    "credit_note.issue",
    "payment.record",
    "refund.record",
    "payment.allocate",
    "refund.allocate",
    "adjustment.record",
    "price.update",
    "price.copy_to_client",
    "batch.invoice_commit",
    "batch.payment_commit",
    "client.archive",
    "project.cancel",
    "job.cancel",
];

const NOW: &str = "'2027-03-01T10:00:00.000Z'";

fn id(n: u32) -> String {
    format!("'{n:032x}'")
}

fn digest(n: u32) -> String {
    format!("'{n:064x}'")
}

/// An in-memory store at schema 6 or 7, foreign keys off unless asked for.
fn store(upto: usize, foreign_keys: bool) -> Connection {
    let db = Connection::open_in_memory().unwrap();
    for sql in &CHAIN[..upto] {
        db.execute_batch(sql).unwrap();
    }
    let switch = if foreign_keys { "ON" } else { "OFF" };
    db.execute_batch(&format!("PRAGMA foreign_keys={switch};"))
        .unwrap();
    db
}

fn schema_rows(db: &Connection) -> Vec<String> {
    let mut statement = db
        .prepare(
            "SELECT type || '|' || name || '|' || tbl_name || '|' || coalesce(sql, '')
             FROM sqlite_schema WHERE name NOT LIKE 'sqlite_%' ORDER BY type, name",
        )
        .unwrap();
    statement
        .query_map([], |row| row.get(0))
        .unwrap()
        .map(Result::unwrap)
        .collect()
}

fn count(db: &Connection, sql: &str) -> i64 {
    db.query_row(sql, [], |row| row.get(0)).unwrap()
}

fn proposal_sql(n: u32, kind: &str, state: &str) -> String {
    format!(
        "INSERT INTO act_proposal(id, kind, payload, payload_sha256, plan, plan_sha256, source,
           source_policy_revision, origin_instance, idempotency_key, state, created_at, expires_at)
         VALUES ({}, '{kind}', '{{}}', {}, '{{}}', {}, 'mcp', 1, 'instance', 'key-{n}',
           '{state}', {NOW}, '2027-03-02T10:00:00.000Z')",
        id(n),
        digest(n),
        digest(n + 100),
    )
}

fn proposal(db: &Connection, n: u32, state: &str) {
    db.execute_batch(&proposal_sql(n, "payment.record", state))
        .unwrap();
}

fn refuses(db: &Connection, statements: &[String]) {
    for sql in statements {
        let before = db.total_changes();
        assert!(db.execute_batch(sql).is_err(), "accepted: {sql}");
        assert_eq!(db.total_changes(), before, "changed rows: {sql}");
    }
}

fn move_to(db: &Connection, n: u32, state: &str) -> rusqlite::Result<()> {
    db.execute_batch(&format!(
        "UPDATE act_proposal SET state = '{state}' WHERE id = {}",
        id(n)
    ))
}

#[test]
fn m6_ddl_all_eighteen_tables_exist_and_are_strict() {
    let db = store(7, false);
    for table in M6_TABLES {
        let strict: i64 = db
            .query_row(
                "SELECT strict FROM pragma_table_list WHERE name = ?1 AND type = 'table'",
                [table],
                |row| row.get(0),
            )
            .unwrap_or_else(|error| panic!("{table}: {error}"));
        assert_eq!(strict, 1, "{table} is not STRICT");
        assert_eq!(count(&db, &format!("SELECT count(*) FROM {table}")), 0);
    }
}

#[test]
fn m6_ddl_adds_no_money_column_and_alters_no_existing_object() {
    let before = schema_rows(&store(6, false));
    let after = schema_rows(&store(7, false));
    for row in &before {
        assert!(after.contains(row), "an existing object changed: {row}");
    }
    let added: Vec<&String> = after.iter().filter(|row| !before.contains(row)).collect();
    assert!(!added.is_empty());
    assert!(added.iter().all(|row| !row.contains("_minor")));
}

#[test]
fn m6_ddl_replaying_the_chain_gives_the_same_schema() {
    assert_eq!(schema_rows(&store(7, false)), schema_rows(&store(7, true)));
}

#[test]
fn m6_ddl_ids_are_32_characters_and_foreign_keys_hold() {
    let db = store(7, true);
    assert!(
        db.execute_batch(&format!(
            "INSERT INTO time_session(id, job_id, state, created_at) VALUES ('short', {}, 'running', {NOW})",
            id(1)
        ))
        .is_err()
    );
    assert!(
        db.execute_batch(&format!(
            "INSERT INTO time_session(id, job_id, state, created_at) VALUES ({}, {}, 'running', {NOW})",
            id(1),
            id(2)
        ))
        .is_err(),
        "a session of a missing job"
    );
}

#[test]
fn m6_ddl_proposal_kind_is_the_allowlist() {
    let db = store(7, false);
    for (n, kind) in ALLOWLIST.iter().enumerate() {
        db.execute_batch(&proposal_sql(n as u32 + 1, kind, "prepared"))
            .unwrap_or_else(|error| panic!("{kind}: {error}"));
    }
    refuses(
        &db,
        &[
            proposal_sql(50, "vat.report", "prepared"),
            proposal_sql(51, "invoice.void", "prepared"),
        ],
    );
}

#[test]
fn m6_ddl_proposal_state_check_equals_state_names() {
    let db = store(7, false);
    let sql: String = db
        .query_row(
            "SELECT sql FROM sqlite_schema WHERE name = 'act_proposal'",
            [],
            |row| row.get(0),
        )
        .unwrap();
    let start = sql.find("CHECK(state IN (").expect("state check") + "CHECK(state IN (".len();
    let list = &sql[start..start + sql[start..].find(')').unwrap()];
    let listed: Vec<&str> = list
        .split(',')
        .map(|n| n.trim().trim_matches('\''))
        .collect();
    assert_eq!(listed, STATE_NAMES);
    for (n, name) in STATE_NAMES.iter().enumerate() {
        proposal(&db, n as u32 + 1, name);
    }
    refuses(&db, &[proposal_sql(60, "payment.record", "approving")]);
}

#[test]
fn m6_ddl_proposal_columns_are_immutable() {
    let db = store(7, false);
    proposal(&db, 1, "prepared");
    let columns = [
        "kind = 'job.cancel'",
        "payload = '{\"a\":1}'",
        "payload_sha256 = ''",
        "plan = '{\"a\":1}'",
        "plan_sha256 = ''",
        "source = 'cli'",
        "source_policy_revision = 2",
        "origin_instance = 'other'",
        "created_at = '2027-03-01T10:00:01.000Z'",
        "expires_at = '2027-03-09T10:00:00.000Z'",
        "idempotency_key = 'other'",
        "id = 'ffffffffffffffffffffffffffffffff'",
    ];
    let updates: Vec<String> = columns
        .iter()
        .map(|set| format!("UPDATE act_proposal SET {set} WHERE id = {}", id(1)))
        .collect();
    refuses(&db, &updates);
    refuses(
        &db,
        &[format!("DELETE FROM act_proposal WHERE id = {}", id(1))],
    );
    db.execute_batch(&format!(
        "UPDATE act_proposal SET note = 'seen', revision = 1 WHERE id = {}",
        id(1)
    ))
    .unwrap();
}

#[test]
fn m6_ddl_proposal_transitions_follow_the_table() {
    let db = store(7, false);
    let allowed = [
        ("prepared", "approved"),
        ("prepared", "rejected"),
        ("prepared", "stale"),
        ("prepared", "expired"),
        ("approved", "executed"),
        ("approved", "stale"),
        ("approved", "expired"),
    ];
    let mut n = 0;
    for from in STATE_NAMES {
        for to in STATE_NAMES {
            n += 1;
            proposal(&db, n, "prepared");
            if matches!(from, "approved" | "executed") {
                move_to(&db, n, "approved").unwrap();
            }
            if !matches!(from, "prepared" | "approved") {
                move_to(&db, n, from).unwrap();
            }
            let result = move_to(&db, n, to);
            let permitted = allowed.contains(&(from, to)) || (from == to && from == "approved");
            let kept = from == to && from == "prepared";
            assert_eq!(
                result.is_ok(),
                permitted || kept,
                "{from} -> {to} must be {}",
                permitted || kept
            );
        }
    }
}

#[test]
fn m6_ddl_closed_proposals_never_change() {
    let db = store(7, false);
    for (n, closed) in ["rejected", "executed", "stale", "expired"]
        .iter()
        .enumerate()
    {
        let n = n as u32 + 1;
        proposal(&db, n, "prepared");
        if *closed == "executed" {
            move_to(&db, n, "approved").unwrap();
        }
        move_to(&db, n, closed).unwrap();
        refuses(
            &db,
            &[
                format!("UPDATE act_proposal SET note = 'x' WHERE id = {}", id(n)),
                format!(
                    "UPDATE act_proposal SET last_failure = 'x' WHERE id = {}",
                    id(n)
                ),
            ],
        );
    }
}

#[test]
fn m6_ddl_proposal_targets_are_insert_only() {
    let db = store(7, false);
    proposal(&db, 1, "prepared");
    db.execute_batch(&format!(
        "INSERT INTO act_proposal_target(proposal_id, seq, record_kind, record_id, expected_revision)
         VALUES ({}, 0, 'invoice', {}, 3)",
        id(1),
        id(9)
    ))
    .unwrap();
    refuses(
        &db,
        &[
            "UPDATE act_proposal_target SET expected_revision = 4".into(),
            "DELETE FROM act_proposal_target".into(),
        ],
    );
}

#[test]
fn m6_ddl_one_active_time_session() {
    let db = store(7, false);
    let session = |n: u32, state: &str| {
        db.execute_batch(&format!(
            "INSERT INTO time_session(id, job_id, state, created_at) VALUES ({}, {}, '{state}', {NOW})",
            id(n),
            id(99)
        ))
    };
    session(1, "running").unwrap();
    session(2, "stopped").unwrap();
    session(3, "stopped").unwrap();
    assert!(session(4, "paused").is_err());
    assert!(session(5, "recovery").is_err());
    db.execute_batch(&format!(
        "UPDATE time_session SET state = 'paused' WHERE id = {}",
        id(1)
    ))
    .unwrap();
    db.execute_batch(&format!(
        "UPDATE time_session SET state = 'stopped' WHERE id = {}",
        id(1)
    ))
    .unwrap();
    session(6, "running").unwrap();
}

#[test]
fn m6_ddl_time_intervals_end_after_they_start() {
    let db = store(7, false);
    let interval = |seq: u32, start: &str, end: &str, kind: &str| {
        db.execute_batch(&format!(
            "INSERT INTO time_interval(session_id, seq, started_at, ended_at, end_kind)
             VALUES ({}, {seq}, '{start}', {end}, {kind})",
            id(1)
        ))
    };
    interval(0, "2027-03-01T10:00:00.000Z", "NULL", "NULL").unwrap();
    interval(
        1,
        "2027-03-01T10:00:00.000Z",
        "'2027-03-01T10:00:00.000Z'",
        "'pause'",
    )
    .unwrap();
    assert!(
        interval(
            2,
            "2027-03-01T10:00:01.000Z",
            "'2027-03-01T10:00:00.000Z'",
            "'stop'"
        )
        .is_err()
    );
    assert!(
        interval(
            3,
            "2027-03-01T10:00:00.000Z",
            "'2027-03-01T10:00:00.000Z'",
            "'idle'"
        )
        .is_err()
    );
}

#[test]
fn m6_ddl_time_entries_hold_whole_non_negative_seconds_and_corrections_stay() {
    let db = store(7, false);
    let entry = |seconds: i64| {
        db.execute_batch(&format!(
            "INSERT INTO time_entry(id, job_id, seconds, started_on, source, created_at)
             VALUES ({}, {}, {seconds}, '2027-03-01', 'manual', {NOW})",
            id(seconds.unsigned_abs() as u32 + 1000),
            id(99)
        ))
    };
    entry(0).unwrap();
    entry(3600).unwrap();
    assert!(entry(-1).is_err());
    db.execute_batch(&format!(
        "INSERT INTO time_entry_correction(id, entry_id, old_seconds, new_seconds, reason, corrected_at)
         VALUES ({}, {}, 3600, 3000, 'rounding', {NOW})",
        id(1),
        id(4600)
    ))
    .unwrap();
    refuses(
        &db,
        &[
            "UPDATE time_entry_correction SET new_seconds = 1".into(),
            "DELETE FROM time_entry_correction".into(),
        ],
    );
}

#[test]
fn m6_ddl_mig_signoff_is_insert_only() {
    let db = store(7, false);
    db.execute_batch(&format!(
        "INSERT INTO mig_signoff(run_id, report_sha256, decision, signed_at)
         VALUES ({}, {}, 'accepted', {NOW})",
        id(1),
        digest(1)
    ))
    .unwrap();
    refuses(
        &db,
        &[
            "UPDATE mig_signoff SET decision = 'rejected'".into(),
            "DELETE FROM mig_signoff".into(),
            format!(
                "INSERT INTO mig_signoff(run_id, report_sha256, decision, signed_at)
                 VALUES ({}, {}, 'maybe', {NOW})",
                id(2),
                digest(2)
            ),
        ],
    );
}

#[test]
fn m6_ddl_import_rows_hold_no_cell_value() {
    let db = store(7, false);
    let mut statement = db
        .prepare("SELECT name FROM pragma_table_info('imp_row')")
        .unwrap();
    let columns: Vec<String> = statement
        .query_map([], |row| row.get(0))
        .unwrap()
        .map(Result::unwrap)
        .collect();
    assert_eq!(
        columns,
        [
            "run_id",
            "row_no",
            "outcome",
            "record_kind",
            "record_id",
            "reason_code"
        ]
    );
    let sql: String = db
        .query_row(
            "SELECT sql FROM sqlite_schema WHERE name = 'imp_row'",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert!(!sql.contains("BLOB") && !sql.contains("JSON"));
}

#[test]
fn m6_ddl_saved_views_and_articles_are_unique_by_folded_name() {
    let db = store(7, false);
    let view = |n: u32, name: &str| {
        db.execute_batch(&format!(
            "INSERT INTO ui_saved_view(id, module, kind, name, name_fold, definition, definition_version, created_at)
             VALUES ({}, 'jobs', 'filter', '{name}', lower('{name}'), '{{}}', 1, {NOW})",
            id(n)
        ))
    };
    view(1, "Open").unwrap();
    assert!(view(2, "OPEN").is_err());
    let article = |n: u32, parent: &str, title: &str| {
        db.execute_batch(&format!(
            "INSERT INTO kb_article(id, parent_id, title, title_fold, sort_order, fs_entry_id, content_sha256, created_at)
             VALUES ({}, {parent}, '{title}', lower('{title}'), 0, {}, {}, {NOW})",
            id(n),
            id(n + 500),
            digest(n)
        ))
    };
    article(1, "NULL", "Guide").unwrap();
    assert!(
        article(2, "NULL", "GUIDE").is_err(),
        "two root articles with one name"
    );
    article(3, &id(1), "Guide").unwrap();
    assert!(article(4, &id(1), "GUIDE").is_err());
}

#[test]
fn m6_ddl_every_state_and_enum_list_refuses_an_unknown_value() {
    let db = store(7, false);
    refuses(
        &db,
        &[
            format!(
                "INSERT INTO cal_reminder(id, subject_kind, subject_id, due_at, state, created_at) VALUES ({}, 'job', {}, {NOW}, 'snoozed', {NOW})",
                id(1),
                id(2)
            ),
            format!(
                "INSERT INTO imp_run(id, scenario, format, source_sha256, mapping, mapping_sha256, idempotency_key, state, rows_total, rows_done, created_at, updated_at) VALUES ({}, 'invoices', 'csv', {}, '{{}}', {}, 'k', 'running', 0, 0, {NOW}, {NOW})",
                id(1),
                digest(1),
                digest(2)
            ),
            format!(
                "INSERT INTO mig_run(id, source_set_sha256, mapping_version, mapping_sha256, tool_version, state, created_at, updated_at) VALUES ({}, {}, 'v1', {}, '1', 'done', {NOW}, {NOW})",
                id(1),
                digest(1),
                digest(2)
            ),
        ],
    );
}
