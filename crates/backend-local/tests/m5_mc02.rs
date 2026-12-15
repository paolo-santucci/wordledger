//! MC-02: every hostile fixture is denied through template preview (check and
//! record preview), import, promotion and issue, with no connection, no host
//! data in what is reported and no worker left running (FR-14, FR-15,
//! NFR-M5-05, EC-16, EC-17).
//!
//! An unpublished template can be neither previewed over a record nor issued,
//! and a hostile one cannot be published. So for those two the fixture is put
//! behind a condition that its sample data does not meet and the record does:
//! the template is promoted, and denies itself only over the record.

#[allow(dead_code)]
#[path = "support/evidence.rs"]
mod evidence;
#[allow(dead_code)]
#[path = "support/fake_validator.rs"]
mod fake_validator;
#[path = "support/issuing.rs"]
mod issuing;
#[path = "support/m5.rs"]
mod m5;

use std::{
    collections::BTreeSet,
    env, fs,
    io::ErrorKind,
    net::TcpListener,
    path::{Path, PathBuf},
    process::Command,
};

use evidence::{Desk, issue, planned, request};
use m5::{chosen, entry, isolated, stored_zip};
use serde_json::Value;
use wl_backend_api::{
    ArchiveChoice, BackendError, CancelToken, DocumentBackend, DocumentType, Execution,
    FinanceBackend, InvoiceDetail, Language, LocalizedText, PageRequest, PreviewRequest,
    PreviewSource, RecordKind, RecordRef, RenderDenial, RenderLimitKind, TemplateAdmin,
    TemplateBackend, TemplateQuery, TemplateVersionId, VirtualPath,
};

const GROUP: &str = "WL_M5_HOSTILE";
/// The client over whose records a conditional fixture runs.
const TRIGGER: &str = "Trigger Client";

const MANIFEST: &[u8] = include_bytes!("../../../templates/builtin/invoice/template.json");
const SAMPLE: &[u8] = include_bytes!("../../../templates/builtin/invoice/sample.json");
const STRINGS: &[u8] = include_bytes!("../../../templates/builtin/invoice/strings.json");

fn corpus() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/templates/hostile")
}

#[derive(Clone)]
struct Fixture {
    main: String,
    expect: String,
    assets: Vec<String>,
}

fn fixtures() -> Vec<Fixture> {
    let listed = fs::read(corpus().join("expected.json")).unwrap();
    let listed: Vec<Value> = serde_json::from_slice(&listed).unwrap();
    let text = |value: &Value| value.as_str().unwrap().to_owned();
    listed
        .iter()
        .map(|one| Fixture {
            main: text(&one["main"]),
            expect: text(&one["expect"]),
            assets: one["assets"]
                .as_array()
                .map_or_else(Vec::new, |all| all.iter().map(text).collect()),
        })
        .collect()
}

fn group_of(fixture: &Fixture) -> &'static str {
    match fixture.expect.as_str() {
        "limit-time" => "time",
        "limit-output" => "raster",
        _ => "bounded",
    }
}

fn condition() -> String {
    format!("data.at(\"client\", default: (:)).at(\"name\", default: \"\") == \"{TRIGGER}\"")
}

/// What a use of the fixture that must produce output answers.
fn refusal(expect: &str) -> BackendError {
    use BackendError::{RenderDenied, RenderFailed, RenderLimit};
    match expect {
        "denied-plugin" | "denied-wasm" => RenderDenied(RenderDenial::Plugin),
        "denied-package" => RenderDenied(RenderDenial::Package),
        "denied-path" => RenderDenied(RenderDenial::Path),
        "compile" => RenderFailed,
        "limit-time" => RenderLimit(RenderLimitKind::Time),
        "limit-memory" => RenderLimit(RenderLimitKind::Memory),
        "limit-pages" => RenderLimit(RenderLimitKind::Pages),
        "limit-output" => RenderLimit(RenderLimitKind::Output),
        other => panic!("unmapped expectation {other}"),
    }
}

/// A template that does not compile is invalid when imported or promoted, and
/// an asset whose content is not what its name says is an unsafe entry.
fn template_refusal(expect: &str) -> BackendError {
    match refusal(expect) {
        _ if expect == "denied-wasm" => BackendError::ImportUnsafeEntry,
        BackendError::RenderFailed => BackendError::TemplateInvalid,
        other => other,
    }
}

/// The processes this one has started and not reaped.
fn children() -> Vec<String> {
    let parent = std::process::id().to_string();
    let Ok(processes) = fs::read_dir("/proc") else {
        return Vec::new();
    };
    processes
        .filter_map(|entry| fs::read_to_string(entry.ok()?.path().join("stat")).ok())
        .filter(|stat| {
            let after = stat.rsplit_once(')').map_or("", |(_, after)| after);
            after.split_whitespace().nth(1) == Some(parent.as_str())
        })
        .collect()
}

struct Bench {
    desk: Desk,
    builtin: TemplateVersionId,
    /// The draft invoice of the client that meets the condition.
    record: InvoiceDetail,
}

impl Bench {
    fn open(work: &Path) -> Self {
        let desk = Desk::open(work);
        let record = desk.draft(TRIGGER, "EUR", &["12.50"], Vec::new());
        let query = TemplateQuery {
            doc_type: Some(DocumentType::Invoice),
            page: PageRequest::default(),
        };
        let row = desk.gui.template_list(&query).unwrap().rows.remove(0);
        let builtin = desk.gui.template_get(row.id).unwrap().versions[0]
            .reference
            .version;
        Self {
            desk,
            builtin,
            record,
        }
    }

    /// A draft template whose main source is `source`, and its revision.
    fn draft_template(
        &self,
        source: &str,
        assets: &[(String, String)],
    ) -> (TemplateVersionId, i64) {
        let name = LocalizedText {
            it: "Synthetic".into(),
            en: "Synthetic".into(),
        };
        let gui = &self.desk.gui;
        let draft = gui.template_derive(self.builtin, name).unwrap();
        let id = draft.reference.version;
        let mut revision = draft.revision;
        let main = ("main.typ".to_owned(), source.to_owned());
        for (path, text) in assets.iter().chain([&main]) {
            let path = VirtualPath(path.clone());
            let view = gui.template_draft_file_put(id, revision, &path, text);
            revision = view.unwrap().revision;
        }
        (id, revision)
    }

    /// The editor's preview of a draft: compiled over the sample data.
    fn check(&self, fixture: &Fixture, id: TemplateVersionId) {
        let outcome = self.desk.gui.template_check(id, &CancelToken::default());
        eprintln!("{} check: {outcome:?}", fixture.main);
        match (fixture.expect.as_str(), outcome) {
            (expect, Err(error)) if expect.starts_with("limit-") => {
                assert_eq!(error, refusal(expect), "{}", fixture.main);
            }
            (expect, Ok(report)) if !expect.starts_with("limit-") => {
                assert!(!report.ok, "{}: {report:?}", fixture.main);
                let denied = report
                    .diagnostics
                    .iter()
                    .any(|found| found.message.contains("denied"));
                assert_eq!(denied, expect != "compile", "{}: {report:?}", fixture.main);
            }
            (_, outcome) => panic!("{}: {outcome:?}", fixture.main),
        }
    }

    fn import(&self, fixture: &Fixture, source: &str, assets: &[(String, String)]) {
        let mut entries = vec![
            entry("template.json", MANIFEST),
            entry("main.typ", source.as_bytes()),
            entry("sample.json", SAMPLE),
            entry("strings.json", STRINGS),
        ];
        entries.extend(
            assets
                .iter()
                .map(|(name, text)| entry(name, text.as_bytes())),
        );
        let package = self.desk.work.join("hostile.zip");
        fs::write(&package, stored_zip(&entries)).unwrap();
        let outcome = self
            .desk
            .gui
            .template_import(&chosen(&package), &CancelToken::default());
        eprintln!("{} import: {outcome:?}", fixture.main);
        assert_eq!(
            outcome.map(drop),
            Err(template_refusal(&fixture.expect)),
            "{} import",
            fixture.main
        );
    }

    fn promote_raw(&self, fixture: &Fixture, draft: (TemplateVersionId, i64)) {
        let cancel = CancelToken::default();
        let outcome = self.desk.gui.template_promote(draft.0, draft.1, &cancel);
        eprintln!("{} promote: {outcome:?}", fixture.main);
        assert_eq!(
            outcome.map(drop),
            Err(template_refusal(&fixture.expect)),
            "{} promote",
            fixture.main
        );
    }

    /// The published template that runs `source` only over the record.
    fn conditional(&self, source: &str, assets: &[(String, String)]) -> TemplateVersionId {
        let guarded = format!(
            "#let data = json(\"data.json\")\n\
             #if {} [\n{source}\n]\n\
             Synthetic page\n",
            condition()
        );
        let (id, revision) = self.draft_template(&guarded, assets);
        self.publish(id, revision)
    }

    /// The same for a source that is only a page rule, which a block would
    /// keep to itself.
    fn conditional_page(&self, source: &str) -> TemplateVersionId {
        let rule = source
            .lines()
            .find(|line| line.starts_with("#set page("))
            .expect("a page rule");
        let guarded = format!(
            "#let data = json(\"data.json\")\n{rule} if {}\nSynthetic page\n",
            condition()
        );
        let (id, revision) = self.draft_template(&guarded, &[]);
        self.publish(id, revision)
    }

    fn publish(&self, id: TemplateVersionId, revision: i64) -> TemplateVersionId {
        let cancel = CancelToken::default();
        let promoted = self.desk.gui.template_promote(id, revision, &cancel);
        promoted
            .unwrap_or_else(|error| panic!("the guarded source was not promoted: {error:?}"))
            .reference
            .version
    }

    fn preview(&self, fixture: &Fixture, template: TemplateVersionId) {
        let request = PreviewRequest {
            source: PreviewSource::Record(RecordRef {
                kind: RecordKind::Invoice,
                id: self.record.id.0,
                code: None,
                number: None,
            }),
            doc_type: None,
            period: None,
            template: Some(template),
            params: None,
            language: Language::En,
            first_page: 1,
            last_page: 1,
            pixels_per_pt: "1".into(),
        };
        let outcome = self
            .desk
            .gui
            .document_preview(&request, &CancelToken::default());
        let outcome = outcome.map(|pages| pages.page_count);
        eprintln!("{} preview: {outcome:?}", fixture.main);
        assert_eq!(
            outcome,
            Err(refusal(&fixture.expect)),
            "{} preview",
            fixture.main
        );
    }

    fn issue(&self, fixture: &Fixture, template: TemplateVersionId) {
        let mut shown = request(ArchiveChoice::OrdinaryConfirmed, Language::En, None);
        shown.document.template = Some(template);
        let gui = &self.desk.gui;
        let token = planned(gui, &self.record, &shown);
        let confirm = Execution::Confirm(token);
        let outcome = issue(gui, &self.record, &shown, None, confirm).map(drop);
        eprintln!("{} issue: {outcome:?}", fixture.main);
        assert_eq!(
            outcome,
            Err(refusal(&fixture.expect)),
            "{} issue",
            fixture.main
        );
        let invoice = gui.invoice(self.record.id).unwrap();
        assert_eq!(invoice.number, None, "{}", fixture.main);
        assert_eq!(self.desk.documents(), 0, "{}", fixture.main);
        assert!(self.desk.working_copies().is_empty(), "{}", fixture.main);
    }
}

/// The process whose output is what gets examined. It does nothing when the
/// suite runs it.
#[test]
fn m5_hostile_process() {
    let Ok(group) = env::var(GROUP) else {
        return;
    };
    let work = env::var_os("WL_M5_WORK").map(PathBuf::from).unwrap();
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    listener.set_nonblocking(true).unwrap();
    let address = listener.local_addr().unwrap().to_string();
    let bench = Bench::open(&work);
    let mut denied = 0;
    for fixture in fixtures().into_iter().filter(|one| group_of(one) == group) {
        let read = |name: &str| fs::read_to_string(corpus().join(name)).unwrap();
        let source = read(&fixture.main).replace("{{listener}}", &address);
        let assets: Vec<(String, String)> = fixture
            .assets
            .iter()
            .map(|name| (name.clone(), read(name)))
            .collect();
        if group == "raster" {
            // Only a raster of its page is too large: the PDF and the compile
            // check of one huge empty page are within every limit.
            let template = bench.conditional_page(&source);
            bench.preview(&fixture, template);
        } else {
            let draft = bench.draft_template(&source, &assets);
            bench.check(&fixture, draft.0);
            bench.promote_raw(&fixture, draft);
            bench.import(&fixture, &source, &assets);
            // A module under an image name is refused before anything can be
            // published, so there is no template to preview or issue with.
            if fixture.expect != "denied-wasm" {
                let template = bench.conditional(&source, &assets);
                bench.preview(&fixture, template);
                bench.issue(&fixture, template);
            }
        }
        assert_eq!(children(), Vec::<String>::new(), "{}", fixture.main);
        denied += 1;
    }
    let connection = listener.accept().map(drop).map_err(|error| error.kind());
    assert_eq!(
        connection,
        Err(ErrorKind::WouldBlock),
        "a connection was made"
    );
    println!("denied {denied}");
}

/// Runs a group of the corpus in a process of its own and examines everything
/// it wrote: what was reported, and whatever the product itself printed.
fn denied_without_host_data(group: &str, work: &Path) {
    let expected = fixtures()
        .iter()
        .filter(|one| group_of(one) == group)
        .count();
    let output = Command::new(env::current_exe().unwrap())
        .args(["--exact", "m5_hostile_process", "--nocapture"])
        .env(GROUP, group)
        .env("WL_M5_WORK", work)
        .output()
        .unwrap();
    let written = [output.stdout, output.stderr].concat();
    let written = String::from_utf8_lossy(&written);
    assert!(output.status.success(), "{written}");
    assert!(written.contains(&format!("denied {expected}")), "{written}");
    let repository = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let repository = repository.canonicalize().unwrap();
    let markers = [
        work.to_str().unwrap(),
        repository.to_str().unwrap(),
        "/home/",
        "/tmp/",
        "root:x:",
    ];
    for marker in markers {
        let line = written.lines().find(|line| line.contains(marker));
        assert_eq!(line, None, "host data: {marker}");
    }
}

#[test]
fn fr_tpl_14_every_hostile_fixture_is_listed() {
    let listed: BTreeSet<String> = fixtures().into_iter().map(|one| one.main).collect();
    let present: BTreeSet<String> = fs::read_dir(corpus())
        .unwrap()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .filter(|name| name.ends_with(".typ"))
        .collect();
    assert_eq!(listed, present);
}

#[test]
fn nfr_m5_05_fr_tpl_14_hostile_fixtures_are_denied_everywhere() {
    isolated(
        "nfr_m5_05_fr_tpl_14_hostile_fixtures_are_denied_everywhere",
        |work| denied_without_host_data("bounded", work),
    );
}

#[test]
fn nfr_m5_05_fr_tpl_14_an_endless_compilation_is_stopped_everywhere() {
    isolated(
        "nfr_m5_05_fr_tpl_14_an_endless_compilation_is_stopped_everywhere",
        |work| denied_without_host_data("time", work),
    );
}

#[test]
fn nfr_m5_05_fr_tpl_14_an_oversize_raster_is_refused() {
    isolated(
        "nfr_m5_05_fr_tpl_14_an_oversize_raster_is_refused",
        |work| {
            denied_without_host_data("raster", work);
        },
    );
}
