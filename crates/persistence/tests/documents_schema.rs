//! Schema 6 by direct SQL: what the documents, templates and files tables refuse
//! whatever the application does (FR-10, FR-31, FR-32, EC-37).

use rusqlite::Connection;
use wl_application::{AuditActor, DatasetFiles, DatasetLocation, NewDatasetInfo};
use wl_domain::{RecordId, UtcTimestamp};
use wl_persistence::SqliteDatasetFiles;

/// A new store, with foreign keys on, holding one valid row of each protected kind.
struct Store {
    _directory: tempfile::TempDir,
    db: Connection,
}

/// Replaces `#n` by the id `n`, `$n` by the digest `n` and `@now` by a time.
fn x(sql: &str) -> String {
    let mut text = sql.replace("@now", "'2027-03-01T10:00:00.000Z'");
    for n in (1..=40).rev() {
        text = text.replace(&format!("#{n}"), &format!("'{n:032x}'"));
        text = text.replace(&format!("${n}"), &format!("'{n:064x}'"));
    }
    text
}

impl Store {
    fn new() -> Self {
        let directory = tempfile::tempdir().unwrap();
        let location = DatasetLocation::new(directory.path());
        let info = NewDatasetInfo {
            lineage_id: RecordId::from_bytes([7; 16]),
            synthetic: true,
            created_at: UtcTimestamp::parse_rfc3339("2027-03-01T10:00:00.000Z").unwrap(),
            created_by_version: "9.9.9".into(),
            actor: AuditActor::Cli,
        };
        SqliteDatasetFiles.create(&location, info).unwrap();
        let db = Connection::open(location.database()).unwrap();
        db.execute_batch("PRAGMA foreign_keys=ON;").unwrap();
        let store = Self {
            _directory: directory,
            db,
        };
        store.seed();
        store
    }

    fn run(&self, sql: &str) {
        self.db
            .execute_batch(&x(sql))
            .unwrap_or_else(|error| panic!("{sql}: {error}"));
    }

    fn text(&self, sql: &str) -> String {
        self.db.query_row(&x(sql), [], |row| row.get(0)).unwrap()
    }

    /// Every statement fails and the database is as it was.
    fn refuses(&self, statements: &[&str]) {
        for sql in statements {
            let before = self.db.total_changes();
            let outcome = self.db.execute_batch(&x(sql));
            assert!(outcome.is_err(), "accepted: {sql}");
            assert_eq!(self.db.total_changes(), before, "{sql}");
        }
    }

    fn seed(&self) {
        for n in 1..=9 {
            self.run(&format!("INSERT INTO blob VALUES (${n}, {n}, @now)"));
        }
        // Built-in template #1 with its published version #2 (files first, then
        // the row), and derived template #19 with the draft #3.
        self.run(
            "INSERT INTO tpl_template VALUES (#1, 'invoice-standard', 'invoice', 'builtin',
                'Fattura', 'Invoice', NULL, @now, 0);
             BEGIN;
             INSERT INTO tpl_version_file VALUES (#2, 'main.typ', 'source', $1, 1);
             INSERT INTO tpl_version VALUES (#2, #1, 1, 'published', 1, 'it,en', NULL, @now, @now, 0);
             COMMIT;
             INSERT INTO tpl_template VALUES (#19, 'invoice-mine', 'invoice', 'derived',
                'Mia', 'Mine', #2, @now, 0);
             INSERT INTO tpl_version VALUES (#3, #19, 1, 'draft', 1, 'it,en', #2, NULL, @now, 0);
             INSERT INTO tpl_version_file VALUES (#3, 'main.typ', 'source', $1, 1);",
        );
        // The unpublished original of invoice #10, with its journal row #4.
        self.run(
            "INSERT INTO doc_issue_journal VALUES (#4, 'key-1', $9, 'invoice.issue', 'invoice',
                #10, 'prepared', 1, '2027/0001', '{}', NULL, NULL, NULL, NULL, NULL, @now, @now)",
        );
        self.run(
            "INSERT INTO doc_facts VALUES (#5, 'invoice', #10, 'invoice', 1, 'it', $2, 0, 0, @now)",
        );
        self.run(&rendition(
            6, "invoice", 10, "original", 2, "pdfa_2u", "default", "passed",
        ));
        // A protected working copy #8 with its captured version.
        self.run(
            "INSERT INTO file VALUES (#7, $3, 3, 'application/pdf', 'a.pdf', 'invoice', #10, @now);
             INSERT INTO fs_entry VALUES (#8, 'invoice', #10, 'managed', 'C/a.pdf', 'c/a.pdf', NULL,
                #7, 'present', 0, 1, #6, 3, 1, @now, 0);
             INSERT INTO fs_entry_version VALUES (#7, #8, @now);",
        );
    }
}

#[allow(clippy::too_many_arguments)]
fn rendition(
    id: u8,
    kind: &str,
    record: u8,
    role: &str,
    version: u8,
    format: &str,
    choice: &str,
    validation: &str,
) -> String {
    format!(
        "INSERT INTO doc_rendition VALUES (#{id}, '{kind}', #{record}, '{kind}', '{role}', NULL, $4,
            #{version}, 'it', '{format}', '{choice}', $5, $6, 1, 'typst 0.14.2', $8,
            '{validation}', NULL, NULL, NULL, NULL, '[]', NULL, @now)"
    )
}

#[test]
fn fr_tpl_12_triggers_refuse_by_sql() {
    let store = Store::new();

    // Blobs are never rewritten or removed.
    store.refuses(&[
        "UPDATE blob SET byte_len = 99 WHERE sha256 = $7",
        "DELETE FROM blob WHERE sha256 = $7",
        "INSERT OR REPLACE INTO blob VALUES ($7, 99, @now)",
    ]);
    // Frozen facts and renditions are insert-only.
    store.refuses(&[
        "UPDATE doc_facts SET language = 'en'",
        "DELETE FROM doc_facts",
        "INSERT OR REPLACE INTO doc_facts VALUES (#20, 'invoice', #10, 'invoice', 1, 'en', $2, 0, 0, @now)",
        "UPDATE doc_rendition SET page_count = 2",
        "DELETE FROM doc_rendition",
    ]);
    // Published versions and their files are immutable, and used ones stay.
    store.refuses(&[
        "UPDATE tpl_version SET state = 'draft' WHERE id = #2",
        "UPDATE tpl_version SET schema_major = 2 WHERE id = #2",
        "DELETE FROM tpl_version WHERE id = #2",
        "INSERT OR REPLACE INTO tpl_version VALUES (#2, #1, 1, 'draft', 1, 'it', NULL, NULL, @now, 0)",
        "INSERT INTO tpl_version_file VALUES (#2, 'extra.typ', 'source', $1, 1)",
        "UPDATE tpl_version_file SET sha256 = $2 WHERE version_id = #2",
        "UPDATE tpl_version_file SET version_id = #2, path = 'b.typ' WHERE version_id = #3",
        "DELETE FROM tpl_version_file WHERE version_id = #2",
        "INSERT OR REPLACE INTO tpl_version_file VALUES (#2, 'main.typ', 'source', $2, 2)",
        // A built-in version is born published.
        "INSERT INTO tpl_version VALUES (#21, #1, 3, 'draft', 1, 'it', NULL, NULL, @now, 0)",
    ]);
    // A protected entry keeps its path, version and rendition.
    store.refuses(&[
        "DELETE FROM fs_entry WHERE id = #8",
        "UPDATE fs_entry SET rel_path = 'C/b.pdf' WHERE id = #8",
        "UPDATE fs_entry SET fold_key = 'c/b.pdf' WHERE id = #8",
        "UPDATE fs_entry SET file_id = NULL WHERE id = #8",
        "UPDATE fs_entry SET protected = 0 WHERE id = #8",
        "UPDATE fs_entry SET rendition_id = NULL WHERE id = #8",
        "UPDATE fs_entry SET state = 'removed' WHERE id = #8",
        "INSERT OR REPLACE INTO fs_entry VALUES (#22, 'invoice', #10, 'managed', 'C/a.pdf',
            'c/a.pdf', NULL, NULL, 'present', 0, 0, NULL, NULL, NULL, @now, 0)",
        "UPDATE fs_entry_version SET entry_id = #8",
        "DELETE FROM fs_entry_version",
        "DELETE FROM file WHERE id = #7",
        // Only a linked entry asks for its content in backups.
        "INSERT INTO fs_entry VALUES (#23, 'job', #11, 'managed', 'b', 'b', NULL, NULL, 'present',
            1, 0, NULL, NULL, NULL, @now, 0)",
    ]);
    store.run("UPDATE fs_entry SET state = 'incident', revision = 1 WHERE id = #8");

    // One original per record, and none unvalidated unless confirmed.
    store.refuses(&[
        &rendition(
            24, "invoice", 10, "original", 2, "pdfa_2u", "default", "passed",
        ),
        &rendition(
            24,
            "invoice",
            12,
            "original",
            2,
            "pdf",
            "default",
            "not_requested",
        ),
        &rendition(
            24,
            "credit_note",
            12,
            "original",
            2,
            "pdf",
            "default",
            "failed",
        ),
        &rendition(
            24,
            "invoice",
            12,
            "regeneration",
            2,
            "pdfa_2u",
            "default",
            "unavailable",
        ),
        // A draft version renders nothing that is kept.
        &rendition(
            24, "invoice", 12, "original", 3, "pdfa_2u", "default", "passed",
        ),
    ]);
    store.run(&rendition(
        24,
        "invoice",
        12,
        "original",
        2,
        "pdf",
        "ordinary_confirmed",
        "failed",
    ));
    store.run(&rendition(
        25,
        "invoice",
        10,
        "regeneration",
        2,
        "pdf",
        "default",
        "not_requested",
    ));
}

#[test]
fn fr_tpl_12_a_draft_can_be_edited_published_or_deleted() {
    let store = Store::new();

    store.run(
        "UPDATE tpl_version_file SET sha256 = $2 WHERE version_id = #3;
         UPDATE tpl_version SET state = 'published', published_at = @now WHERE id = #3",
    );
    store.refuses(&["DELETE FROM tpl_version_file WHERE version_id = #3"]);

    store.run(
        "INSERT INTO tpl_version VALUES (#26, #19, 2, 'draft', 1, 'it', NULL, NULL, @now, 0);
         INSERT INTO tpl_version_file VALUES (#26, 'main.typ', 'source', $1, 1);
         DELETE FROM tpl_version_file WHERE version_id = #26;
         DELETE FROM tpl_version WHERE id = #26",
    );
    store.refuses(&[
        "INSERT INTO tpl_version VALUES (#27, #19, 3, 'retired', 1, 'it', NULL, NULL, @now, 0)",
    ]);
}

#[test]
fn fr_tpl_15_a_journal_stage_only_moves_forward() {
    let store = Store::new();
    let stage = "SELECT stage || ' ' || attempt FROM doc_issue_journal WHERE id = #4";

    // One live row per key.
    store.refuses(&[
        "INSERT INTO doc_issue_journal SELECT #30, idempotency_key, request_sha256, operation,
            record_kind, record_id, stage, attempt, provisional_number, facts_json, NULL, NULL,
            NULL, NULL, NULL, created_at, updated_at FROM doc_issue_journal",
        "UPDATE doc_issue_journal SET stage = 'committed'",
        "UPDATE doc_issue_journal SET stage = 'published'",
    ]);
    store.run("UPDATE doc_issue_journal SET stage = 'rendered'");
    // Back to prepared only for another attempt.
    store.refuses(&["UPDATE doc_issue_journal SET stage = 'prepared'"]);
    store.run("UPDATE doc_issue_journal SET stage = 'prepared', attempt = 2");
    store.run("UPDATE doc_issue_journal SET stage = 'rendered'");
    store.run("UPDATE doc_issue_journal SET stage = 'committed'");
    store.refuses(&[
        "UPDATE doc_issue_journal SET stage = 'rendered'",
        "UPDATE doc_issue_journal SET stage = 'prepared', attempt = 3",
    ]);
    store.run("UPDATE doc_issue_journal SET stage = 'published'");
    store.refuses(&[
        "UPDATE doc_issue_journal SET stage = 'failed'",
        "UPDATE doc_issue_journal SET error_code = 'X'",
        "INSERT OR REPLACE INTO doc_issue_journal SELECT * FROM doc_issue_journal",
    ]);
    assert_eq!(store.text(stage), "published 2");

    // A terminal row is never reused; the key takes a new row.
    for (id, end) in [(31, "failed"), (32, "abandoned")] {
        store.run(&format!(
            "INSERT INTO doc_issue_journal VALUES (#{id}, 'key-2', $9, 'invoice.issue', 'invoice',
                #13, 'prepared', 1, 'N', '{{}}', NULL, NULL, NULL, NULL, NULL, @now, @now);
             UPDATE doc_issue_journal SET stage = '{end}' WHERE id = #{id}"
        ));
        store.refuses(&[&format!(
            "UPDATE doc_issue_journal SET stage = 'prepared' WHERE id = #{id}"
        )]);
    }
}

#[test]
fn fr_file_07_a_finished_operation_keeps_no_absolute_path() {
    let store = Store::new();
    store.run(
        "INSERT INTO fs_operation VALUES (#33, 'relocate', 'planned', '{}', 'key-3', @now, @now);
         INSERT INTO fs_operation_step VALUES (#33, 1, 'copy', 'a', 'b', NULL, 'pending', @now)",
    );

    store.refuses(&["UPDATE fs_operation SET state = 'done' WHERE id = #33"]);

    store.run("UPDATE fs_operation SET state = 'done', params = NULL WHERE id = #33");
}
