//! Migration 0004 and the lists that must name every table and column it adds
//! (FR-02, FR-07, FR-08, FR-21, FR-40). Synthetic data only.

use std::collections::{BTreeMap, BTreeSet};

use rusqlite::{Connection, types::Value};
use wl_application::{AuditActor, DatasetFiles, DatasetLocation, NewDatasetInfo};
use wl_domain::{RecordId, UtcTimestamp};

use crate::{SqliteDatasetFiles, dictionary, records};

/// Tables whose rows no record count describes.
const UNCOUNTED: [&str; 7] = [
    "blob",
    "business_setting",
    "code_allocation",
    "code_series",
    "dataset_info",
    "demo",
    "schema_migration",
];

/// Unit prices are not amounts: they are never added up.
const UNIT_PRICES: [&str; 2] = ["invoice_line.unit_price_minor", "job.unit_price_minor"];

/// Text columns named like a code that hold no closed set of codes of the data.
const NOT_CODED: [&str; 40] = [
    "audit_event.detail_code",
    "audit_event.subject_kind",
    "client.tax_code",
    "code_allocation.series",
    "code_series.series",
    "file.owner_kind",
    "fin_batch_item.request",
    "fin_batch_item.result_ids",
    "fin_document_number.period_key",
    "fin_invoice.client_tax_code",
    "fin_invoice_line.job_code",
    "fin_numbering_counter.period_key",
    "idempotency_record.result_ids",
    "idempotency_record.operation",
    "service.service_type",
    // Record kinds and operations of schema 6.
    "doc_facts.record_kind",
    "doc_issue_journal.error_code",
    "doc_issue_journal.operation",
    "doc_issue_journal.record_kind",
    "doc_issuer.tax_code",
    "doc_rendition.record_kind",
    "fs_entry.owner_kind",
    "fs_record_folder.owner_kind",
    // Closed sets that the schema itself refuses to leave.
    "fs_entry.mode",
    "fs_folder_template.kind",
    "fs_incident.subject_kind",
    "fs_operation.kind",
    "fs_record_folder.mode",
    "tpl_legacy_source.kind",
    // Schema 7: closed sets that the schema itself refuses to leave, record
    // kinds and the reason codes of one run.
    "act_proposal.kind",
    "act_proposal.source",
    "act_proposal_target.record_kind",
    "cal_reminder.subject_kind",
    "imp_row.reason_code",
    "imp_row.record_kind",
    "mig_id_map.target_kind",
    "mig_skipped.reason_code",
    "time_entry.source",
    "time_interval.end_kind",
    "ui_saved_view.kind",
];

fn current_store() -> (tempfile::TempDir, Connection) {
    let directory = tempfile::tempdir().unwrap();
    let location = DatasetLocation::new(directory.path());
    let info = NewDatasetInfo {
        lineage_id: RecordId::from_bytes([7; 16]),
        synthetic: true,
        created_at: UtcTimestamp::parse_rfc3339("2026-12-12T10:00:00.000Z").unwrap(),
        created_by_version: "9.9.9".into(),
        actor: AuditActor::Cli,
    };
    SqliteDatasetFiles.create(&location, info).unwrap();
    let database = Connection::open(location.database()).unwrap();
    (directory, database)
}

fn texts(database: &Connection, query: &str) -> Vec<String> {
    let mut statement = database.prepare(query).unwrap();
    let found = statement.query_map([], |row| row.get(0)).unwrap();
    found.map(Result::unwrap).collect()
}

fn tables(database: &Connection) -> Vec<String> {
    texts(
        database,
        "SELECT name FROM sqlite_schema
            WHERE type = 'table' AND name NOT LIKE 'sqlite~_%' ESCAPE '~' ORDER BY name",
    )
}

/// Every column as `table.column`.
fn columns(database: &Connection) -> Vec<String> {
    tables(database)
        .iter()
        .flat_map(|table| {
            texts(
                database,
                &format!("SELECT '{table}.' || name FROM pragma_table_info('{table}')"),
            )
        })
        .collect()
}

#[test]
fn a_new_store_has_the_current_schema_and_the_business_defaults() {
    let (_directory, database) = current_store();

    assert_eq!(
        texts(
            &database,
            "SELECT user_version || '' FROM pragma_user_version"
        ),
        ["7"]
    );
    assert_eq!(
        texts(
            &database,
            "SELECT workflow_mode || ' ' || default_currency || ' ' || revision
                FROM business_setting"
        ),
        ["mixed EUR 0"]
    );
    assert_eq!(
        texts(
            &database,
            "SELECT series || ' ' || prefix || ' ' || next_value FROM code_series
                WHERE series IN ('project', 'quote') ORDER BY series"
        ),
        ["project PJ 1", "quote QT 1"]
    );
    assert_eq!(
        texts(
            &database,
            "SELECT series || ' ' || prefix || ' ' || next_value FROM code_series
                WHERE series IN ('batch', 'credit_note', 'refund') ORDER BY series"
        ),
        ["batch BT 1", "credit_note CN 1", "refund RF 1"]
    );
}

/// Inserts `rows` rows, distinct in every column that must be.
fn fill(database: &Connection, table: &str, rows: usize) {
    let mut statement = database
        .prepare("SELECT name, type FROM pragma_table_info(?1) ORDER BY cid")
        .unwrap();
    let described: Vec<(String, String)> = statement
        .query_map([table], |row| Ok((row.get(0)?, row.get(1)?)))
        .unwrap()
        .map(Result::unwrap)
        .collect();
    database
        .execute(&format!("DELETE FROM {table}"), [])
        .unwrap();
    let marks = vec!["?"; described.len()].join(",");
    for row in 0..rows {
        let values = described
            .iter()
            .map(|(name, kind)| match (&kind[..], &name[..]) {
                ("INTEGER", _) => Value::Integer(row as i64 + 1),
                (_, "sha256" | "payload_sha256") => Value::Text(format!("{row:064x}")),
                _ => Value::Text(format!("{row:032x}")),
            });
        database
            .execute(
                &format!("INSERT INTO {table} VALUES ({marks})"),
                rusqlite::params_from_iter(values),
            )
            .unwrap_or_else(|error| panic!("{table}: {error}"));
    }
}

#[test]
fn every_table_is_counted_or_exempt_and_every_money_column_is_totalled() {
    let (_directory, database) = current_store();
    database
        .execute_batch("PRAGMA foreign_keys=OFF; PRAGMA ignore_check_constraints=ON;")
        .unwrap();
    // The rows below are not valid records: the immutability rules would refuse them.
    for trigger in texts(
        &database,
        "SELECT name FROM sqlite_schema WHERE type = 'trigger'",
    ) {
        database
            .execute_batch(&format!("DROP TRIGGER {trigger}"))
            .unwrap();
    }
    let counted: Vec<String> = tables(&database)
        .into_iter()
        .filter(|table| !UNCOUNTED.contains(&table.as_str()))
        .collect();
    // A different number of rows per table shows a count wired to another one.
    for (index, table) in counted.iter().enumerate() {
        fill(&database, table, index + 1);
    }

    let summary = records::summary(&database).unwrap();

    let found: BTreeMap<String, String> =
        serde_json::from_value(serde_json::to_value(summary.counts).unwrap()).unwrap();
    // Audit events are counted too; their rows were replaced above.
    let expected: BTreeMap<String, String> = counted
        .iter()
        .enumerate()
        .map(|(index, table)| (table.clone(), (index + 1).to_string()))
        .collect();
    assert_eq!(found, expected);

    let money: BTreeSet<String> = columns(&database)
        .into_iter()
        .filter(|column| column.ends_with("_minor") && !UNIT_PRICES.contains(&column.as_str()))
        .collect();
    let totals = serde_json::to_value(&summary.totals).unwrap();
    let totalled: BTreeSet<String> = totals
        .as_array()
        .unwrap()
        .iter()
        .map(|entry| entry["column"].as_str().unwrap().to_owned())
        .collect();
    let listed: BTreeSet<String> = records::totalled_columns().map(str::to_owned).collect();
    assert_eq!(listed, money);
    assert!(totalled.is_subset(&money), "{totalled:?}");
}

#[test]
fn every_code_column_is_checked_for_unknown_values() {
    let (_directory, database) = current_store();
    let named_like_a_code = |column: &String| {
        let name = column.split_once('.').map_or("", |(_, name)| name);
        [
            "kind", "status", "currency", "code", "mode", "scope", "period", "source", "target",
        ]
        .iter()
        .any(|word| name == *word || name.ends_with(&format!("_{word}")))
            || [
                "series",
                "colour",
                "applies_to",
                "locale",
                "operation",
                "result_ids",
                "service_type",
            ]
            .contains(&name)
    };
    // Codes of migration 0005 whose names do not say so.
    let is_finance_code = |column: &String| {
        column.split_once('.').is_some_and(|(table, name)| {
            table.starts_with("fin_")
                && [
                    "actor",
                    "cause",
                    "completeness",
                    "direction",
                    "origin",
                    "role",
                ]
                .contains(&name)
        })
    };
    let expected: BTreeSet<String> = columns(&database)
        .into_iter()
        .filter(|column| named_like_a_code(column) || is_finance_code(column))
        .filter(|column| !NOT_CODED.contains(&column.as_str()))
        // A human code identifies its record.
        .filter(|column| !column.ends_with(".code"))
        .collect();

    let checked: BTreeSet<String> = records::coded_columns().map(str::to_owned).collect();

    assert_eq!(checked, expected);
}

#[test]
fn every_table_and_column_is_described_in_italian_and_english_since_its_schema() {
    let (_directory, database) = current_store();
    let dictionary = serde_json::to_value(dictionary::document(&database, 7).unwrap()).unwrap();
    let described = dictionary["tables"].as_array().unwrap();
    assert_eq!(described.len(), tables(&database).len());
    for table in described {
        let entries = table["columns"].as_array().unwrap().iter().chain([table]);
        for entry in entries {
            for language in ["it", "en"] {
                let text = entry["meaning"][language].as_str().unwrap_or_default();
                assert!(!text.is_empty(), "{entry}");
            }
        }
    }
    let older: usize = dictionary::tables_at(3).count();
    assert_eq!(older, 13);
    assert!(!dictionary::has_column(3, "client.kind"));
    assert!(dictionary::has_column(4, "client.kind"));
    assert_eq!(dictionary::tables_at(4).count(), 31);
    assert_eq!(dictionary::tables_at(5).count(), 52);
    assert!(!dictionary::has_column(4, "fin_invoice.status"));
    assert!(dictionary::has_column(5, "fin_invoice.status"));
    assert_eq!(dictionary::tables_at(6).count(), 69);
    assert_eq!(dictionary::tables_at(7).count(), 87);
    assert!(!dictionary::has_column(5, "doc_rendition.role"));
    assert!(dictionary::has_column(6, "doc_rendition.role"));
    assert!(!dictionary::has_column(6, "act_proposal.kind"));
    assert!(dictionary::has_column(7, "act_proposal.kind"));
}

#[test]
fn a_second_primary_or_active_row_for_one_key_is_refused_by_the_store() {
    let (_directory, database) = current_store();
    database.execute_batch("PRAGMA foreign_keys=OFF").unwrap();
    let id = |digit: u8| digit.to_string().repeat(32);
    let channel = |row: u8, contact: &str| {
        format!(
            "INSERT INTO party_channel(id, client_id, contact_id, kind, value, is_primary, position)
                VALUES ('{}', 'c', {contact}, 'email', 'a@b.example', 1, {row})",
            id(row)
        )
    };
    let price = |row: u8, client: &str| {
        format!(
            "INSERT INTO price(id, client_id, service_id, unit_id, currency, unit_price, created_at)
                VALUES ('{}', {client}, 's', 'u', 'EUR', '1', 'now')",
            id(row)
        )
    };
    let ratio = |row: u8| {
        format!(
            "INSERT INTO unit_ratio(id, from_unit_id, to_unit_id, ratio, created_at)
                VALUES ('{}', 'a', 'b', '250', 'now')",
            id(row)
        )
    };
    let job = |row: u8| {
        format!(
            "INSERT INTO job(id, code, client_id, title, status, currency, quantity,
                    unit_price_minor, amount_minor, created_at, origin_quote_item_id)
                VALUES ('{}', 'JB-{row}', 'c', 't', 'open', 'EUR', '1', 0, 0, 'now', 'item')",
            id(row)
        )
    };
    for (first, second) in [
        (channel(1, "NULL"), channel(2, "NULL")),
        (channel(3, "'k'"), channel(4, "'k'")),
        (price(1, "NULL"), price(2, "NULL")),
        (price(3, "'c'"), price(4, "'c'")),
        (ratio(1), ratio(2)),
        (job(1), job(2)),
    ] {
        database.execute_batch(&first).unwrap();
        let refused = database.execute_batch(&second).unwrap_err().to_string();
        assert!(
            refused.contains("UNIQUE constraint failed"),
            "{second}: {refused}"
        );
    }
    // Archived rows free their key.
    database
        .execute_batch(
            "UPDATE price SET archived_at = 'now'; UPDATE unit_ratio SET archived_at = 'now'",
        )
        .unwrap();
    database.execute_batch(&price(2, "NULL")).unwrap();
    database.execute_batch(&ratio(2)).unwrap();
}
