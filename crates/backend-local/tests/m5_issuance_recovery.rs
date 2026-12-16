//! Staged issuance under interruption and concurrency (FR-32, FR-33, EC-10,
//! EC-11, EC-13): a child process is killed at each boundary of AD-12, and two
//! processes compete for one number. The stand-in validator is not veraPDF.
//! The later boundaries are held with a named pipe in place of a stored blob.
#![cfg(unix)]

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
    env, fs,
    path::Path,
    process::{Child, Command},
};

use evidence::{Desk, Held, issue, pdf_text, planned, poppler, profile, request, wait_for};
use fake_validator::Fake;
use m5::isolated;
use wl_backend_api::{
    ArchiveChoice, BackendError, CancelToken, DocumentBackend, Execution, FinanceBackend,
    IdempotencyKey, InvoiceDetail, InvoiceDraftPatch, InvoiceId, Language, Outcome, Patch,
    PlanToken, RecordId,
};
use wl_backend_local::GuiBackend;

/// `draft id|revision|token|key|result file|worker or empty`.
const JOB: &str = "WL_M5_ISSUE_JOB";

/// The process that is killed or that competes. It does nothing when the suite
/// runs it.
#[test]
fn m5_issuing_process() {
    let Ok(job) = env::var(JOB) else {
        return;
    };
    let fields: Vec<&str> = job.split('|').collect();
    let [id, revision, token, key, result, worker] = fields[..] else {
        panic!("malformed job");
    };
    let mut gui = GuiBackend::open_profile(&profile()).unwrap();
    if !worker.is_empty() {
        gui = gui.with_render_worker(worker.into());
    }
    let outcome = gui.issue_invoice(
        InvoiceId(RecordId::parse(id).unwrap()),
        revision.parse().unwrap(),
        &request(ArchiveChoice::PdfA2u, Language::En, None),
        Some(&IdempotencyKey(key.into())),
        Execution::Confirm(PlanToken(token.into())),
        &CancelToken::default(),
    );
    let report = match outcome {
        Ok(Outcome::Applied(invoice)) => invoice.number.expect("a number"),
        other => format!("refused: {other:?}"),
    };
    fs::write(result, report).unwrap();
}

/// A spawned issuing process, killed when dropped.
struct Issuing(Child);

impl Drop for Issuing {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

impl Issuing {
    fn spawn(
        draft: &InvoiceDetail,
        token: &PlanToken,
        key: &str,
        result: &Path,
        worker: &str,
    ) -> Self {
        let job = format!(
            "{}|{}|{}|{key}|{}|{worker}",
            draft.id.0,
            draft.revision,
            token.0,
            result.display()
        );
        let child = Command::new(env::current_exe().unwrap())
            .args(["--exact", "m5_issuing_process", "--nocapture"])
            .env(JOB, job)
            .spawn()
            .unwrap();
        Self(child)
    }

    fn kill(mut self) {
        let ended = self.0.try_wait().unwrap();
        assert!(ended.is_none(), "it ended before the kill: {ended:?}");
        self.0.kill().unwrap();
        assert!(!self.0.wait().unwrap().success());
    }

    fn finish(mut self) {
        assert!(self.0.wait().unwrap().success());
    }
}

/// The boundaries of AD-12 that the process is killed after.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kill {
    /// Step 1: the journal is prepared and the worker is rendering.
    Prepared,
    /// The render: the validator has the PDF, no blob of it is stored.
    Rendered,
    /// Step 2: the journal is rendered and the commit is under way.
    Recorded,
    /// Step 3: the issue is committed and the copy is not yet published.
    Committed,
}

const KEY: &str = "synthetic-kill";

/// Issues `draft` in another process and kills it at `at`.
fn kill_an_issue(desk: &Desk, draft: &InvoiceDetail, token: &PlanToken, at: Kill) {
    let gate = desk.fake_validator();
    let result = desk.work.join("result");
    let worker = (at == Kill::Prepared).then(|| {
        let directory = m5::folder(&desk.work, "worker");
        Fake::compile(&directory, "gate")
    });
    if at != Kill::Prepared {
        gate.set("gate");
    }
    let program = worker
        .as_ref()
        .map_or(String::new(), |fake| fake.executable.display().to_string());
    let process = Issuing::spawn(draft, token, KEY, &result, &program);
    let held_at = worker.as_ref().unwrap_or(&gate);
    wait_for("the gate", || evidence::waiting(held_at) == 1);
    match at {
        Kill::Prepared => {
            assert_eq!(desk.journal_stages(), ["prepared"]);
            process.kill();
            evidence::release(held_at);
        }
        Kill::Rendered => {
            assert_eq!(desk.journal_stages(), ["prepared"]);
            process.kill();
            evidence::release(held_at);
        }
        Kill::Recorded | Kill::Committed => {
            let logo = desk.query("SELECT logo_sha256 FROM doc_issuer").remove(0);
            // The commit reads the logo again, inside its transaction.
            let mut logo = Held::swap(desk.blob(&logo));
            evidence::release(&gate);
            logo.wait_for_reader();
            assert_eq!(desk.journal_stages(), ["rendered"]);
            if at == Kill::Recorded {
                process.kill();
                logo.restore();
            } else {
                let pdf = desk
                    .query("SELECT pdf_sha256 FROM doc_issue_journal")
                    .remove(0);
                // The copy reads the stored PDF after the commit.
                let mut pdf = Held::swap(desk.blob(&pdf));
                logo.answer();
                pdf.wait_for_reader();
                assert_eq!(desk.journal_stages(), ["committed"]);
                assert!(desk.working_copies().is_empty());
                process.kill();
                pdf.restore();
            }
        }
    }
    gate.set("passed");
    assert!(!result.exists(), "the killed process answered");
}

/// Kills an issue at `at`, restarts, retries with the same key and expects one
/// number, one original with a readable PDF and one working copy.
fn one_issue_survives(desk: &Desk, at: Kill) {
    let draft = desk.draft("Synthetic", "EUR", &["12.50"], Vec::new());
    let shown = request(ArchiveChoice::PdfA2u, Language::En, None);
    desk.fake_validator();
    let token = planned(&desk.gui, &draft, &shown);

    kill_an_issue(desk, &draft, &token, at);
    // What a start of the GUI does with what was left.
    let gui = GuiBackend::open_profile(&profile()).unwrap();

    let invoice = gui.invoice(draft.id).unwrap();
    if at == Kill::Committed {
        assert!(invoice.number.is_some(), "the commit was lost");
        assert_eq!(desk.journal_stages(), ["published"]);
        assert_eq!(desk.working_copies().len(), 1);
    } else {
        assert_eq!(invoice.number, None, "{at:?}");
        assert_eq!(invoice.revision, draft.revision, "{at:?}");
        assert_eq!(desk.documents(), 0, "{at:?}");
        assert_eq!(desk.journal_stages(), ["abandoned"], "{at:?}");
        assert!(desk.working_copies().is_empty(), "{at:?}");
    }
    let key = IdempotencyKey(KEY.into());
    let retry = || {
        issue(
            &gui,
            &draft,
            &shown,
            Some(&key),
            Execution::Confirm(token.clone()),
        )
    };
    let Ok(Outcome::Applied(first)) = retry() else {
        panic!("{at:?}: the retry did not issue");
    };
    let Ok(Outcome::Applied(again)) = retry() else {
        panic!("{at:?}: the second retry did not answer");
    };

    let number = first.number.expect("a number");
    assert_eq!(again.number.as_deref(), Some(number.as_str()), "{at:?}");
    assert_eq!(desk.documents(), 1, "{at:?}");
    assert_eq!(desk.query("SELECT count(*) FROM doc_facts"), ["1"]);
    let stages = desk.journal_stages();
    let published = stages.iter().filter(|stage| *stage == "published").count();
    assert_eq!(published, 1, "{at:?}: {stages:?}");
    assert!(
        stages
            .iter()
            .all(|stage| stage == "published" || stage == "abandoned"),
        "{at:?}: {stages:?}"
    );
    let original = first.original.expect("an original").rendition.id;
    let pdf = gui.document_export_pdf(original).unwrap().bytes;
    let copies = desk.working_copies();
    assert_eq!(copies.len(), 1, "{at:?}: {copies:?}");
    assert_eq!(fs::read(&copies[0]).unwrap(), pdf, "{at:?}");
    if poppler() {
        assert!(pdf_text(&pdf).contains(&number), "{at:?}");
    }
}

macro_rules! killed {
    ($name:ident, $at:expr) => {
        #[test]
        fn $name() {
            isolated(stringify!($name), |work| {
                one_issue_survives(&Desk::open(work), $at);
            });
        }
    };
}

killed!(
    fr_tpl_15_killed_after_the_journal_is_prepared,
    Kill::Prepared
);
killed!(fr_tpl_15_killed_after_the_render, Kill::Rendered);
killed!(
    fr_tpl_15_killed_after_the_render_is_recorded,
    Kill::Recorded
);
killed!(
    fr_tpl_15_killed_before_the_copy_is_published,
    Kill::Committed
);

#[test]
fn fr_tpl_15_two_processes_on_one_sequence_print_their_own_numbers() {
    isolated(
        "fr_tpl_15_two_processes_on_one_sequence_print_their_own_numbers",
        |work| {
            let desk = Desk::open(work);
            let gate = desk.fake_validator();
            let shown = request(ArchiveChoice::PdfA2u, Language::En, None);
            let drafts =
                ["First", "Second"].map(|client| desk.draft(client, "EUR", &["12.50"], Vec::new()));
            let tokens = drafts
                .each_ref()
                .map(|draft| planned(&desk.gui, draft, &shown));
            gate.set("gate");
            let results = ["first", "second"].map(|name| work.join(name));
            let processes = [0, 1].map(|one| {
                let key = format!("synthetic-race-{one}");
                Issuing::spawn(&drafts[one], &tokens[one], &key, &results[one], "")
            });
            // Both have rendered the same provisional number.
            wait_for("both renders", || evidence::waiting(&gate) == 2);

            evidence::release(&gate);
            processes.into_iter().for_each(Issuing::finish);

            let numbers = results.map(|path| fs::read_to_string(path).unwrap());
            assert!(!numbers[0].starts_with("refused"), "{}", numbers[0]);
            assert!(!numbers[1].starts_with("refused"), "{}", numbers[1]);
            assert_ne!(numbers[0], numbers[1]);
            assert_eq!(desk.documents(), 2);
            assert_eq!(desk.working_copies().len(), 2);
            if !poppler() {
                return;
            }
            for (draft, number) in drafts.iter().zip(&numbers) {
                let invoice = desk.gui.invoice(draft.id).unwrap();
                assert_eq!(invoice.number.as_ref(), Some(number));
                let original = desk.query(&format!(
                    "SELECT id FROM doc_rendition WHERE record_id = '{}'",
                    draft.id.0.to_string().replace('-', "")
                ));
                let id = RecordId::parse(&original[0]).unwrap();
                let id = wl_backend_api::RenditionId(id);
                let pdf = desk.gui.document_export_pdf(id).unwrap().bytes;
                let other = numbers.iter().find(|other| *other != number).unwrap();
                let text = pdf_text(&pdf);
                assert!(text.contains(number.as_str()), "{number}");
                assert!(!text.contains(other.as_str()), "{number}");
            }
        },
    );
}

#[test]
fn fr_tpl_15_a_draft_edited_mid_render_publishes_nothing() {
    isolated(
        "fr_tpl_15_a_draft_edited_mid_render_publishes_nothing",
        |work| {
            let desk = Desk::open(work);
            let gate = desk.fake_validator();
            let shown = request(ArchiveChoice::PdfA2u, Language::En, None);
            let draft = desk.draft("Synthetic", "EUR", &["12.50"], Vec::new());
            let token = planned(&desk.gui, &draft, &shown);
            gate.set("gate");
            let result = work.join("result");
            let process = Issuing::spawn(&draft, &token, "synthetic-edit", &result, "");
            wait_for("the render", || evidence::waiting(&gate) == 1);

            let patch = InvoiceDraftPatch {
                add_jobs: Vec::new(),
                remove_jobs: Vec::new(),
                components: None,
                notes: Patch::Set("Changed while rendering".into()),
                due_on: Patch::Keep,
            };
            desk.gui
                .update_invoice_draft(draft.id, draft.revision, &patch)
                .unwrap();
            evidence::release(&gate);
            process.finish();

            let answer = fs::read_to_string(result).unwrap();
            let stale = format!("refused: Err({:?})", BackendError::PlanStale);
            assert_eq!(answer, stale);
            assert_eq!(desk.gui.invoice(draft.id).unwrap().number, None);
            assert_eq!(desk.documents(), 0);
            assert!(desk.working_copies().is_empty());
            assert_eq!(desk.journal_stages(), ["abandoned"]);
        },
    );
}
