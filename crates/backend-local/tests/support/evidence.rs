//! What the M5 evidence tests share: a synthetic desk that can issue, the
//! records it issues, external PDF tools and gates that hold a run at a chosen
//! point. It uses the `m5`, `issuing` and `fake_validator` modules of the test
//! binary that declares it.

// Each test binary uses what it needs of this, so each allows dead code.

use std::{
    env, fs,
    io::Write,
    path::{Path, PathBuf},
    process::Command,
    sync::mpsc,
    thread,
    time::{Duration, Instant},
};

use wl_backend_api::{
    ArchiveChoice, CancelToken, CivilDate, CivilDateTime, ComponentInput, DocumentBackend,
    DocumentQuery, DocumentSettingsAdmin, Execution, FinanceBackend, InvoiceDetail, IssueInvoice,
    IssuerInput, ItemPricing, Key, Language, NewInvoiceDraft, NewJob, Outcome, Patch, PricingMode,
    RateChoice, RateInput, Result, WorkBackend,
};
use wl_backend_local::GuiBackend;

use crate::fake_validator::Fake;
use crate::{issuing, m5};

/// The day every synthetic invoice is issued, in the past of any run.
pub const ISSUE_ON: &str = "2026-01-10";

const LOGO: &str = concat!(
    r##"<svg xmlns="http://www.w3.org/2000/svg" width="12" height="12">"##,
    r##"<rect width="12" height="12" fill="#1f4e79"/></svg>"##
);

pub fn day(text: &str) -> CivilDate {
    CivilDate::parse(text).unwrap()
}

/// The profile of this child, which the external backends find too.
pub fn profile() -> String {
    env::var(wl_platform::DEVELOPMENT_PROFILE_ENV).expect("a test profile")
}

/// A dataset with a saved issuer and logo, a Business root and the worker.
pub struct Desk {
    pub gui: GuiBackend,
    pub work: PathBuf,
    pub root: PathBuf,
}

impl Desk {
    pub fn open(work: &Path) -> Self {
        let gui = m5::created(&profile());
        issuing::build_worker();
        let logo = work.join("logo.svg");
        fs::write(&logo, LOGO).unwrap();
        let issuer = IssuerInput {
            legal_name: "Synthetic Studio".into(),
            address: "1 Test Street".into(),
            country: Some("IT".into()),
            vat_id: None,
            tax_code: None,
            email: None,
            phone: None,
            payment_details: None,
            logo: Patch::Set(m5::chosen(&logo)),
        };
        let revision = gui.issuer_get().unwrap().revision;
        gui.issuer_save(revision, &issuer).unwrap();
        let root = m5::business_root(&gui, work);
        Self {
            gui,
            work: work.to_owned(),
            root,
        }
    }

    /// Configures a stand-in validator. It is *not* veraPDF.
    pub fn fake_validator(&self) -> Fake {
        let directory = m5::folder(&self.work, "validator");
        let fake = Fake::compile(&directory, "passed");
        let path = m5::chosen(&fake.executable);
        self.gui.validator_set(Some(path)).unwrap();
        fake
    }

    pub fn dataset(&self) -> PathBuf {
        m5::dataset_directory(&profile())
    }

    pub fn blob(&self, sha256: &str) -> PathBuf {
        self.dataset().join("files").join(&sha256[..2]).join(sha256)
    }

    /// One value or column of the dataset, read by an independent SQLite.
    pub fn query(&self, sql: &str) -> Vec<String> {
        let database = self.dataset().join("business.sqlite");
        let output = Command::new("sqlite3")
            .arg("-readonly")
            .args([database.as_os_str(), sql.as_ref()])
            .output()
            .expect("sqlite3");
        assert!(output.status.success(), "query failed: {output:?}");
        let text = String::from_utf8(output.stdout).unwrap();
        text.lines().map(str::to_owned).collect()
    }

    pub fn journal_stages(&self) -> Vec<String> {
        self.query("SELECT stage FROM doc_issue_journal ORDER BY attempt, stage")
    }

    pub fn documents(&self) -> usize {
        let query = DocumentQuery::default();
        self.gui.document_list(&query).unwrap().rows.len()
    }

    /// The PDF files under the Business root.
    pub fn working_copies(&self) -> Vec<PathBuf> {
        let mut found = Vec::new();
        let mut pending = vec![self.root.clone()];
        while let Some(directory) = pending.pop() {
            for entry in fs::read_dir(directory).unwrap() {
                let path = entry.unwrap().path();
                if path.is_dir() {
                    pending.push(path);
                } else if path.extension().is_some_and(|found| found == "pdf") {
                    found.push(path);
                }
            }
        }
        found
    }

    /// A draft invoice of one completed flat-rate job per amount.
    pub fn draft(
        &self,
        client: &str,
        currency: &str,
        amounts: &[&str],
        components: Vec<ComponentInput>,
    ) -> InvoiceDetail {
        let gui = &self.gui;
        let client = wl_backend_api::ClientId(m5::client(gui, client).id);
        let completed = CivilDateTime::parse("2025-12-15T09:00").unwrap();
        let jobs = amounts
            .iter()
            .enumerate()
            .map(|(index, amount)| {
                let job = NewJob {
                    client,
                    project: None,
                    contact: None,
                    name: format!("Synthetic job {}", index + 1),
                    client_reference: None,
                    po_number: None,
                    service_group: None,
                    service: None,
                    currency: Some(currency.into()),
                    pricing: ItemPricing {
                        mode: PricingMode::Flat,
                        unit: None,
                        quantity: None,
                        conversion: None,
                        rate: RateChoice::Manual((*amount).into()),
                    },
                    assigned_at: None,
                    deadline_at: None,
                    work_notes: None,
                    instructions: None,
                    special_statuses: Vec::new(),
                };
                let job = gui.create_job(&job, None).unwrap();
                gui.complete_job(job.id, job.revision, completed).unwrap();
                job.id
            })
            .collect();
        let draft = NewInvoiceDraft {
            client,
            currency: currency.into(),
            jobs,
            components,
            notes: None,
            due_on: None,
        };
        gui.create_invoice_draft(&draft, None).unwrap()
    }
}

/// An issue request; `rate` is set for a draft in a foreign currency.
pub fn request(format: ArchiveChoice, language: Language, rate: Option<&str>) -> IssueInvoice {
    let mut request = IssueInvoice {
        document: Default::default(),
        issue_on: day(ISSUE_ON),
        due_on: None,
        rate: rate.map(|rate| RateInput {
            rate: rate.into(),
            rate_on: day(ISSUE_ON),
            catalogue_rate: None,
        }),
    };
    request.document.format = format;
    request.document.language = Some(language);
    request
}

pub fn issue(
    backend: &impl FinanceBackend,
    draft: &InvoiceDetail,
    request: &IssueInvoice,
    key: Key<'_>,
    execution: Execution,
) -> Result<Outcome<InvoiceDetail>> {
    let cancel = CancelToken::default();
    backend.issue_invoice(draft.id, draft.revision, request, key, execution, &cancel)
}

/// The token of a fresh plan.
pub fn planned(
    backend: &impl FinanceBackend,
    draft: &InvoiceDetail,
    request: &IssueInvoice,
) -> wl_backend_api::PlanToken {
    match issue(backend, draft, request, None, Execution::DryRun) {
        Ok(Outcome::Planned(plan)) => plan.token,
        other => panic!("no plan: {other:?}"),
    }
}

/// Plans, then confirms what the plan showed.
pub fn issued(
    backend: &impl FinanceBackend,
    draft: &InvoiceDetail,
    request: &IssueInvoice,
) -> InvoiceDetail {
    let token = planned(backend, draft, request);
    match issue(backend, draft, request, None, Execution::Confirm(token)) {
        Ok(Outcome::Applied(value)) => value,
        other => panic!("not issued: {other:?}"),
    }
}

// External tools. A missing one fails the test unless its opt-out is set; the
// opt-out is for local runs only and is reported as NOT VERIFIED.

/// Whether `program` can be run.
pub fn tool(program: &str, version: &str, opt_out: &str) -> bool {
    let found = Command::new(program)
        .arg(version)
        .output()
        .is_ok_and(|output| output.status.success());
    let allowed = env::var(opt_out).is_ok_and(|value| value == "1");
    assert!(
        !(allowed && env::var_os("CI").is_some()),
        "{opt_out} must not be set in CI"
    );
    if !found {
        assert!(allowed, "{program} is missing and {opt_out} is not set");
        // The real stderr, which libtest does not capture.
        let notice = format!("NOT VERIFIED: {program} is missing\n");
        std::io::stderr().write_all(notice.as_bytes()).unwrap();
    }
    found
}

pub fn poppler() -> bool {
    ["pdftotext", "pdffonts"]
        .iter()
        .all(|program| tool(program, "-v", "WL_ALLOW_MISSING_POPPLER"))
}

fn run_on(program: &str, arguments: &[&str], pdf: &[u8], trailing: &[&str]) -> String {
    let mut file = tempfile::NamedTempFile::new().unwrap();
    file.write_all(pdf).unwrap();
    let output = Command::new(program)
        .args(arguments)
        .arg(file.path())
        .args(trailing)
        .output()
        .unwrap();
    assert!(output.status.success(), "{program} failed: {output:?}");
    String::from_utf8(output.stdout).unwrap()
}

pub fn pdf_text(pdf: &[u8]) -> String {
    run_on("pdftotext", &["-layout"], pdf, &["-"])
}

/// The rows of `pdffonts`, without its two header lines.
pub fn pdf_fonts(pdf: &[u8]) -> Vec<String> {
    let listed = run_on("pdffonts", &[], pdf, &[]);
    listed.lines().skip(2).map(str::to_owned).collect()
}

pub fn unzip(bytes: &[u8], directory: &Path) {
    let archive = directory.with_extension("zip");
    fs::write(&archive, bytes).unwrap();
    fs::create_dir_all(directory).unwrap();
    let status = Command::new("unzip")
        .arg("-q")
        .arg(&archive)
        .arg("-d")
        .arg(directory)
        .status()
        .unwrap();
    assert!(status.success(), "unzip failed");
}

// Gates.

pub fn wait_for(what: &str, mut reached: impl FnMut() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(60);
    while !reached() {
        assert!(Instant::now() < deadline, "not reached: {what}");
        thread::sleep(Duration::from_millis(10));
    }
}

/// How many runs of a gated stand-in wait at the gate.
pub fn waiting(fake: &Fake) -> usize {
    let directory = fake.executable.parent().unwrap();
    fs::read_dir(directory)
        .unwrap()
        .filter(|entry| {
            let name = entry.as_ref().unwrap().file_name();
            name.to_string_lossy().contains(".reached-")
        })
        .count()
}

pub fn release(fake: &Fake) {
    fs::write(fake.executable.with_extension("release"), "").unwrap();
}

/// A blob swapped for a named pipe: whoever reads it waits there.
pub struct Held {
    path: PathBuf,
    bytes: Vec<u8>,
    reader: mpsc::Receiver<fs::File>,
    writer: Option<fs::File>,
}

impl Held {
    pub fn swap(path: PathBuf) -> Self {
        let bytes = fs::read(&path).unwrap();
        fs::remove_file(&path).unwrap();
        let status = Command::new("mkfifo").arg(&path).status().unwrap();
        assert!(status.success(), "mkfifo failed");
        let (arrived, reader) = mpsc::channel();
        let pipe = path.clone();
        // Opening for writing returns once a reader has opened.
        thread::spawn(move || {
            let writer = fs::OpenOptions::new().write(true).open(pipe).unwrap();
            let _ = arrived.send(writer);
        });
        Self {
            path,
            bytes,
            reader,
            writer: None,
        }
    }

    pub fn wait_for_reader(&mut self) {
        let writer = self.reader.recv_timeout(Duration::from_secs(60));
        self.writer = Some(writer.expect("nothing read the held blob"));
    }

    /// Puts the stored file back, then lets the waiting reader have the bytes.
    /// Later reads find the file again.
    pub fn answer(mut self) {
        let mut writer = self.writer.take().expect("a waiting reader");
        self.put_back();
        writer.write_all(&self.bytes).unwrap();
    }

    /// Puts the stored file back once nothing is reading.
    pub fn restore(mut self) {
        self.writer = None;
        self.put_back();
    }

    fn put_back(&self) {
        fs::remove_file(&self.path).unwrap();
        fs::write(&self.path, &self.bytes).unwrap();
    }
}
