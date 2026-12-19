//! The derived search index over a real dataset (FR-61..FR-64, AD-36).
//! Synthetic data only.

use std::fs;
use std::path::Path;

use rusqlite::{Connection, params};
use wl_application::search::{ArticleText, IndexState, SearchIndex, SearchService};
use wl_application::{AuditActor, DatasetFiles, DatasetLocation, NewDatasetInfo};
use wl_backend_api::{BackendError, CancelToken, Result, SearchKind, SearchQuery, SearchText};
use wl_domain::{RecordId, UtcTimestamp};

use super::query::match_expression;
use super::{SqliteSearchIndex, SqliteSearchSource};
use crate::SqliteDatasetFiles;

const ALL: [SearchKind; 7] = [
    SearchKind::Client,
    SearchKind::Project,
    SearchKind::Job,
    SearchKind::Quote,
    SearchKind::Invoice,
    SearchKind::Note,
    SearchKind::Article,
];

fn rid(n: u8) -> String {
    RecordId::from_bytes([n; 16]).to_string()
}

struct Article;

impl ArticleText for Article {
    fn plain_text(&self, sha: &str) -> Result<Option<String>> {
        Ok((sha == "a".repeat(64)).then(|| "Tariffe orarie per la traduzione tecnica".to_owned()))
    }
}

struct World {
    directory: tempfile::TempDir,
    database: Connection,
    index: SqliteSearchIndex,
    source: SqliteSearchSource,
    audit: i64,
}

impl World {
    fn new() -> Self {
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
        // Rows of other families (blobs, file entries) are not seeded.
        database
            .execute_batch("PRAGMA foreign_keys = OFF;")
            .unwrap();
        let index = SqliteSearchIndex::for_dataset(&location);
        let source = SqliteSearchSource::new(location.database(), Some(Box::new(Article)));
        Self {
            directory,
            database,
            index,
            source,
            audit: 0,
        }
    }

    fn service(&self) -> SearchService<'_> {
        SearchService::new(&self.index, &self.source)
    }

    fn rebuild(&self) {
        self.service().rebuild(&CancelToken::default()).unwrap();
    }

    fn find(&self, text: &str) -> Vec<(SearchKind, String)> {
        self.find_with(text, false)
    }

    fn find_with(&self, text: &str, include_archived: bool) -> Vec<(SearchKind, String)> {
        let query = SearchQuery {
            text: SearchText::new(text).unwrap(),
            kinds: vec![],
            include_archived,
            limit: None,
        };
        let results = self.service().search(&query, &ALL).unwrap();
        results
            .hits
            .into_iter()
            .map(|hit| (hit.kind, hit.title))
            .collect()
    }

    fn code(&self, series: &str, code: &str) {
        self.database
            .execute(
                "INSERT INTO code_allocation(code, series, allocated_at, audit_seq)
                 VALUES (?1, ?2, '2026-12-12T10:00:00.000Z', 0)",
                params![code, series],
            )
            .unwrap();
    }

    fn audit(&mut self, kind: &str, id: &str) {
        self.audit += 1;
        self.database
            .execute(
                "INSERT INTO audit_event(occurred_at, actor, category, action, subject_kind,
                    subject_id, outcome) VALUES ('2026-12-12T10:00:00.000Z', 'cli', 'business',
                    'test.write', ?1, ?2, 'succeeded')",
                params![kind, id],
            )
            .unwrap();
    }

    fn client(&mut self, n: u8, code: &str, name: &str, notes: Option<&str>, archived: bool) {
        self.code("client", code);
        self.database
            .execute(
                "INSERT INTO client(id, code, display_name, default_currency, created_at, notes,
                    archived_at) VALUES (?1, ?2, ?3, 'EUR', '2026-12-12T10:00:00.000Z', ?4, ?5)",
                params![
                    rid(n),
                    code,
                    name,
                    notes,
                    archived.then_some("2026-12-13T10:00:00.000Z")
                ],
            )
            .unwrap();
        self.audit("client", &rid(n));
    }

    fn history(&mut self, n: u8, client: u8, text: &str) {
        self.database
            .execute(
                "INSERT INTO client_history(id, client_id, kind, occurred_on, text, created_at)
                 VALUES (?1, ?2, 'note', '2026-12-12', ?3, '2026-12-12T10:00:00.000Z')",
                params![rid(n), rid(client), text],
            )
            .unwrap();
        self.audit("history_entry", &rid(n));
    }

    fn project(&mut self, n: u8, client: u8, code: &str, name: &str) {
        self.code("project", code);
        self.database
            .execute(
                "INSERT INTO project(id, code, client_id, name, description, status, created_at)
                 VALUES (?1, ?2, ?3, ?4, 'Portale web', 'active', '2026-12-12T10:00:00.000Z')",
                params![rid(n), code, rid(client), name],
            )
            .unwrap();
        self.audit("project", &rid(n));
    }

    fn job(&mut self, n: u8, client: u8, code: &str, title: &str, notes: &str, instructions: &str) {
        self.code("job", code);
        self.database
            .execute(
                "INSERT INTO job(id, code, client_id, title, status, currency, quantity,
                    unit_price_minor, amount_minor, created_at, work_notes, instructions)
                 VALUES (?1, ?2, ?3, ?4, 'open', 'EUR', '1', 0, 0, '2026-12-12T10:00:00.000Z',
                    ?5, ?6)",
                params![rid(n), code, rid(client), title, notes, instructions],
            )
            .unwrap();
        self.audit("job", &rid(n));
    }

    fn quote(&mut self, n: u8, client: u8, code: &str, title: &str) {
        self.code("quote", code);
        self.database
            .execute(
                "INSERT INTO quote(id, code, client_id, title, currency, status, total_minor,
                    created_at) VALUES (?1, ?2, ?3, ?4, 'EUR', 'draft', 0,
                    '2026-12-12T10:00:00.000Z')",
                params![rid(n), code, rid(client), title],
            )
            .unwrap();
        self.audit("quote", &rid(n));
    }

    fn invoice(&mut self, n: u8, client: u8, code: &str, number: Option<&str>) {
        self.code("invoice", code);
        let number_id = number.map(|_| rid(n + 100));
        if let (Some(number), Some(id)) = (number, &number_id) {
            self.database
                .execute(
                    "INSERT INTO fin_document_number(id, document_kind, number, origin,
                        allocated_at, audit_seq) VALUES (?1, 'invoice', ?2, 'issued',
                        '2026-12-12T10:00:00.000Z', 0)",
                    params![id, number],
                )
                .unwrap();
        }
        self.database
            .execute(
                "INSERT INTO fin_invoice(id, code, client_id, status, currency, notes, number_id,
                    created_at) VALUES (?1, ?2, ?3, ?4, 'EUR', 'Saldo trimestrale', ?5,
                    '2026-12-12T10:00:00.000Z')",
                params![rid(n), code, rid(client), "draft", number_id],
            )
            .unwrap();
        if number.is_some() {
            self.database
                .execute(
                    "UPDATE fin_invoice SET status = 'issued', issue_on = '2026-12-12',
                        issued_at = '2026-12-12T10:00:00.000Z', due_on = '2026-12-31',
                        total_minor = 100, base_total_minor = 100, calc_policy = 'test'
                     WHERE id = ?1",
                    [rid(n)],
                )
                .unwrap();
        }
        self.audit("invoice", &rid(n));
    }

    fn article(&mut self, n: u8, title: &str) {
        self.database
            .execute(
                "INSERT INTO kb_article(id, parent_id, title, title_fold, sort_order, fs_entry_id,
                    content_sha256, created_at) VALUES (?1, NULL, ?2, lower(?2), 0, ?3, ?4,
                    '2026-12-12T10:00:00.000Z')",
                params![rid(n), title, rid(n + 50), "a".repeat(64)],
            )
            .unwrap();
        self.audit("article", &rid(n));
    }

    fn index_path(&self) -> std::path::PathBuf {
        self.directory.path().join("derived").join("search.sqlite")
    }
}

fn seeded() -> World {
    let mut world = World::new();
    world.client(
        1,
        "CL0001",
        "Acme Srl",
        Some("Preferisce comunicazioni via PEC"),
        false,
    );
    world.client(2, "CL0002", "Vecchia Ditta", Some("Cliente storico"), true);
    world.history(21, 1, "Telefonata sul preventivo del portale");
    world.project(3, 1, "PR0001", "Rifacimento sito");
    world.job(
        4,
        1,
        "JB0001",
        "Traduzione manuale",
        "bozza consegnata",
        "usare glossario interno",
    );
    world.quote(5, 1, "QT0001", "Preventivo portale");
    world.invoice(6, 1, "IV0001", Some("FT-2026-0001"));
    world.article(7, "Listino");
    world
}

#[test]
fn match_expression_quotes_every_term_and_marks_it_a_prefix() {
    let text = SearchText::new(r#"a" OR "b"#).unwrap();
    assert_eq!(
        match_expression(&text).as_deref(),
        Some(r#""a"""* AND "OR"* AND """b"*"#)
    );
    for dropped in ["\"", "*", "- ( )", "''' ^"] {
        let only_syntax = SearchText::new(dropped).unwrap();
        assert_eq!(match_expression(&only_syntax), None, "{dropped}");
    }
}

/// Random strings over the characters that mean something to FTS5 or SQL never
/// make the query fail, and each is one bound parameter.
#[test]
fn fr_other_01_term_builder_never_yields_an_fts_error() {
    let connection = Connection::open_in_memory().unwrap();
    connection
        .execute_batch(
            "CREATE VIRTUAL TABLE t USING fts5(title, tokenize='unicode61 remove_diacritics 2');
             INSERT INTO t(title) VALUES ('a b c'), ('near x'), ('col x');",
        )
        .unwrap();
    let alphabet: Vec<char> = "ab\"'*()-:^+,;%_\\ ORNEAD\u{e8}\u{0}\t".chars().collect();
    let mut state: u64 = 0x2545_f491_4f6c_dd1d;
    for _ in 0..3000 {
        let length = 1 + next(&mut state) as usize % 40;
        let raw: String = (0..length)
            .map(|_| alphabet[next(&mut state) as usize % alphabet.len()])
            .collect();
        let Ok(text) = SearchText::new(&raw) else {
            continue;
        };
        let Some(expression) = match_expression(&text) else {
            continue;
        };
        let found: rusqlite::Result<i64> = connection.query_row(
            "SELECT count(*) FROM t WHERE t MATCH ?1",
            [&expression],
            |row| row.get(0),
        );
        assert!(found.is_ok(), "{raw:?} -> {expression}: {found:?}");
    }
}

fn next(state: &mut u64) -> u64 {
    *state ^= *state << 13;
    *state ^= *state >> 7;
    *state ^= *state << 17;
    *state >> 11
}

fn dataset_rows(world: &World) -> Vec<String> {
    [
        "client",
        "job",
        "project",
        "quote",
        "fin_invoice",
        "client_history",
        "audit_event",
    ]
    .iter()
    .map(|table| {
        let sql = format!("SELECT count(*) FROM {table}");
        let count: i64 = world
            .database
            .query_row(&sql, [], |row| row.get(0))
            .unwrap();
        format!("{table}={count}")
    })
    .collect()
}

#[test]
fn fr_other_01_fts_injection() {
    let world = seeded();
    world.rebuild();
    let before = dataset_rows(&world);
    for hostile in [
        "\"",
        "a\" OR \"b",
        "NEAR(a b)",
        "*",
        "col:x",
        "a AND",
        "title:acme",
        "-acme",
        "^acme",
        "(",
        "acme OR",
        "'; DROP TABLE client; --",
        "acme%",
        "ac_me",
        "\"acme\"*",
        "{title}: acme",
    ] {
        let text = SearchText::new(hostile).unwrap();
        let query = SearchQuery {
            text,
            kinds: vec![],
            include_archived: true,
            limit: None,
        };
        let outcome = world.service().search(&query, &ALL);
        assert!(outcome.is_ok(), "{hostile:?}: {outcome:?}");
    }
    assert_eq!(dataset_rows(&world), before);
    // The operators are literal text: nothing here names a record.
    assert!(world.find("NEAR(a b)").is_empty());
    assert!(world.find("title:acme").is_empty());
}

#[test]
fn fr_other_01_rebuild() {
    let world = seeded();
    let query = SearchQuery {
        text: SearchText::new("portale").unwrap(),
        kinds: vec![],
        include_archived: false,
        limit: None,
    };
    // No index file: the search waits for a rebuild.
    assert!(!world.index_path().exists());
    assert!(matches!(
        world.service().search(&query, &ALL),
        Err(BackendError::SearchIndexRebuilding)
    ));
    assert!(world.service().needs_rebuild().unwrap());

    world.rebuild();
    let first = world.service().search(&query, &ALL).unwrap();
    assert!(first.hits.len() >= 3);

    // Delete the file: same wait, same hits afterwards.
    fs::remove_file(world.index_path()).unwrap();
    assert!(world.service().needs_rebuild().unwrap());
    world.rebuild();
    assert_eq!(world.service().search(&query, &ALL).unwrap(), first);

    // An index of another dataset instance is rebuilt.
    let other = Connection::open(world.index_path()).unwrap();
    other
        .execute("UPDATE meta SET dataset_instance = 'another'", [])
        .unwrap();
    drop(other);
    assert!(world.service().needs_rebuild().unwrap());
    world.rebuild();
    assert_eq!(world.service().search(&query, &ALL).unwrap(), first);
}

#[test]
fn a_damaged_index_file_is_rebuilt() {
    let world = seeded();
    fs::create_dir_all(world.index_path().parent().unwrap()).unwrap();
    fs::write(
        world.index_path(),
        b"this is not a database, it is long enough to look like one",
    )
    .unwrap();
    assert!(matches!(world.index.state().unwrap(), IndexState::Missing));
    let text = SearchText::new("acme").unwrap();
    assert!(matches!(
        world.index.query(&text, &[], false, 10),
        Err(BackendError::SearchIndexRebuilding)
    ));
    world.rebuild();
    assert!(!world.find("acme").is_empty());
}

#[test]
fn an_unfinished_rebuild_is_not_searched() {
    let world = seeded();
    let cancel = CancelToken::default();
    cancel.cancel();
    assert!(matches!(
        world.service().rebuild(&cancel),
        Err(BackendError::Cancelled)
    ));
    assert!(matches!(world.index.state().unwrap(), IndexState::Building));
    assert!(world.service().needs_rebuild().unwrap());
}

#[test]
fn fr_other_01_indexed_text() {
    let world = seeded();
    world.rebuild();
    let kinds = |text: &str| -> Vec<SearchKind> {
        world.find(text).into_iter().map(|(kind, _)| kind).collect()
    };
    // Code and name of every structured kind.
    assert_eq!(kinds("CL0001"), [SearchKind::Client]);
    assert_eq!(kinds("acme"), [SearchKind::Client]);
    assert_eq!(kinds("PR0001"), [SearchKind::Project]);
    assert_eq!(kinds("rifacimento"), [SearchKind::Project]);
    assert_eq!(kinds("JB0001"), [SearchKind::Job]);
    assert_eq!(kinds("QT0001"), [SearchKind::Quote]);
    assert_eq!(kinds("IV0001"), [SearchKind::Invoice]);
    assert_eq!(kinds("FT-2026-0001"), [SearchKind::Invoice]);
    // Notes: client notes, history text, job work notes and instructions.
    assert_eq!(kinds("PEC"), [SearchKind::Note]);
    assert_eq!(kinds("telefonata"), [SearchKind::Note]);
    assert_eq!(kinds("bozza"), [SearchKind::Job]);
    assert_eq!(kinds("glossario"), [SearchKind::Job]);
    // A note opens the client it belongs to.
    let hits = world
        .service()
        .search(
            &SearchQuery {
                text: SearchText::new("telefonata").unwrap(),
                kinds: vec![],
                include_archived: false,
                limit: None,
            },
            &ALL,
        )
        .unwrap();
    assert_eq!(hits.hits[0].record.id.to_string(), rid(1));
    // Knowledgebase title and text.
    assert_eq!(kinds("listino"), [SearchKind::Article]);
    assert_eq!(kinds("traduzione tecnica"), [SearchKind::Article]);
    // Case, accents and prefixes.
    assert_eq!(kinds("ACM"), [SearchKind::Client]);
    assert_eq!(kinds("preferisce comunicazioni"), [SearchKind::Note]);
    assert_eq!(kinds("cliente storico").len(), 0);
}

#[test]
fn fr_other_01_archived() {
    let world = seeded();
    world.rebuild();
    assert!(world.find("vecchia").is_empty());
    assert!(world.find("storico").is_empty());
    let with = world.find_with("vecchia", true);
    assert_eq!(
        with,
        [(SearchKind::Client, "CL0002 Vecchia Ditta".to_owned())]
    );
    assert_eq!(world.find_with("storico", true).len(), 1);
}

#[test]
fn fr_other_01_no_attachments() {
    let mut world = seeded();
    let sha = "b".repeat(64);
    let blob = world.directory.path().join("files").join("bb");
    fs::create_dir_all(&blob).unwrap();
    fs::write(blob.join(&sha), "il termine zanzibarico compare solo qui").unwrap();
    world
        .database
        .execute(
            "INSERT INTO file(id, sha256, byte_len, media_type, original_name, owner_kind,
                owner_id, created_at) VALUES (?1, ?2, 40, 'text/plain', 'relazione.txt', 'job',
                ?3, '2026-12-12T10:00:00.000Z')",
            params![rid(60), sha, rid(4)],
        )
        .unwrap();
    world.audit("job", &rid(4));
    world.rebuild();
    assert!(world.find("zanzibarico").is_empty());
    // A change after the build does not index it either.
    world.audit("job", &rid(4));
    assert!(world.find("zanzibarico").is_empty());
}

#[test]
fn fr_other_01_catch_up_after_writes() {
    let mut world = seeded();
    world.rebuild();
    assert!(world.find("nuovissima").is_empty());
    world.client(8, "CL0008", "Nuovissima Spa", None, false);
    world.history(81, 1, "Richiamare entro venerdi");
    world.job(9, 8, "JB0009", "Revisione contratto", "", "");
    assert_eq!(world.find("nuovissima").len(), 1);
    assert_eq!(world.find("venerdi").len(), 1);
    assert_eq!(world.find("revisione").len(), 1);

    // An edit replaces the old text, and a write that names no document moves
    // only the watermark.
    world
        .database
        .execute(
            "UPDATE client SET display_name = 'Rinominata Spa' WHERE id = ?1",
            [rid(8)],
        )
        .unwrap();
    world.audit("client", &rid(8));
    world.audit("demo", &rid(8));
    assert!(world.find("nuovissima").is_empty());
    assert_eq!(world.find("rinominata").len(), 1);
    let IndexState::Present(meta) = world.index.state().unwrap() else {
        panic!("present")
    };
    assert_eq!(meta.audit_watermark, world.source_latest());
}

impl World {
    fn source_latest(&self) -> u64 {
        let latest: i64 = self
            .database
            .query_row("SELECT max(seq) FROM audit_event", [], |row| row.get(0))
            .unwrap();
        latest as u64
    }
}

#[test]
fn a_snippet_is_plain_text_of_bounded_length() {
    let mut world = World::new();
    world.client(
        1,
        "CL0001",
        "Acme",
        Some(&format!(
            "{} segnalazione {}",
            "x ".repeat(400),
            "y ".repeat(400)
        )),
        false,
    );
    world.rebuild();
    let hits = world
        .service()
        .search(
            &SearchQuery {
                text: SearchText::new("segnalazione").unwrap(),
                kinds: vec![],
                include_archived: false,
                limit: None,
            },
            &ALL,
        )
        .unwrap();
    let snippet = &hits.hits[0].snippet;
    assert!(snippet.contains("segnalazione"));
    assert!(snippet.chars().count() <= wl_backend_api::MAX_SNIPPET_CHARS);
    assert!(!snippet.contains('<'));
}

#[test]
fn fr_other_01_the_index_is_outside_backup_and_export() {
    let world = seeded();
    world.rebuild();
    let location = DatasetLocation::new(world.directory.path());
    assert_eq!(
        world.index_path(),
        location.directory().join("derived/search.sqlite")
    );
    assert!(world.index_path().exists());

    // An export takes a documented dataset, so it runs on one with no seeded rows.
    let world = World::new();
    world.rebuild();
    let location = DatasetLocation::new(world.directory.path());
    assert!(world.index_path().exists());
    let target = tempfile::tempdir().unwrap();
    let snapshot_path = target.path().join("snapshot.sqlite");
    SqliteDatasetFiles
        .snapshot(&location, &snapshot_path)
        .unwrap();
    let copy = Connection::open(&snapshot_path).unwrap();
    let tables: i64 = copy
        .query_row(
            "SELECT count(*) FROM sqlite_master WHERE name IN ('search_doc', 'meta')",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(tables, 0);
    let out = target.path().join("export");
    SqliteDatasetFiles
        .export(&snapshot_path, &out, crate::SUPPORTED_SCHEMA)
        .unwrap();
    assert!(
        files_under(target.path())
            .iter()
            .all(|name| !name.contains("search"))
    );
    // No row of the dataset names the index either.
    let referenced: i64 = world
        .database
        .query_row(
            "SELECT count(*) FROM sqlite_master WHERE name LIKE 'search%'",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(referenced, 0);
}

fn files_under(root: &Path) -> Vec<String> {
    let mut found = Vec::new();
    let mut pending = vec![root.to_path_buf()];
    while let Some(directory) = pending.pop() {
        for entry in fs::read_dir(directory).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                pending.push(path);
            } else {
                found.push(path.file_name().unwrap().to_string_lossy().into_owned());
            }
        }
    }
    found
}
