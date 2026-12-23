//! The M5 non-functional evidence: a restrictive policy change is not delayed by
//! a render and nothing is published after it (NFR-M5-07), the same inputs print
//! the same document (NFR-M5-08), and, measured in release only, how long a ten
//! page invoice takes (NFR-M5-02). The stand-in validator is not veraPDF.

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
    path::PathBuf,
    process::Command,
    sync::{Arc, mpsc},
    thread,
    time::{Duration, Instant},
};

use evidence::{Desk, issue, issued, pdf_text, planned, poppler, request, wait_for};
use m5::isolated;
use wl_backend_api::{
    AccessMode, ArchiveChoice, BackendError, CancelToken, DocumentBackend, Execution,
    ExternalInterface, FinanceBackend, IdempotencyKey, Language, PolicyAdmin, PreviewRequest,
    PreviewSource, RecordKind, RecordRef, Regenerate, RenditionId,
};
use wl_backend_local::{GuiBackend, LocalBackend};

const ACKNOWLEDGEMENT: Duration = Duration::from_secs(3);

fn set_cli(gui: &GuiBackend, mode: AccessMode) {
    let revision = gui.policy(ExternalInterface::Cli).unwrap().revision;
    gui.set_policy(ExternalInterface::Cli, mode, revision, true)
        .unwrap();
}

fn regeneration() -> Regenerate {
    Regenerate {
        template: None,
        language: Some(Language::En),
        format: None,
    }
}

/// What a command line caller asks for while the policy changes.
#[derive(Clone, Copy)]
enum Publishing {
    Issue,
    Regeneration,
}

/// Restricts the command line while its render is held, and returns how long the
/// change took to be acknowledged.
fn restrict_mid_render(desk: &Desk, what: Publishing, to: AccessMode) -> Duration {
    let gate = desk.fake_validator();
    let shown = request(ArchiveChoice::PdfA2u, Language::En, None);
    let original = desk.draft("Issued before", "EUR", &["1.00"], Vec::new());
    let original = issued(&desk.gui, &original, &shown);
    let original = original.original.expect("an original").rendition.id;
    let draft = desk.draft("Synthetic", "EUR", &["12.50"], Vec::new());
    set_cli(&desk.gui, AccessMode::ReadWrite);
    let token = planned(&LocalBackend::cli().unwrap(), &draft, &shown);
    let before = (desk.documents(), desk.working_copies().len());
    gate.set("gate");

    let held = draft.clone();
    let (answered, answer) = mpsc::channel();
    let caller = thread::spawn(move || {
        let cli = LocalBackend::cli().unwrap();
        let outcome = match what {
            Publishing::Issue => {
                issue(&cli, &held, &shown, None, Execution::Confirm(token)).map(drop)
            }
            Publishing::Regeneration => {
                let key = IdempotencyKey("synthetic-revoked".into());
                let cancel = CancelToken::default();
                cli.document_regenerate(original, &regeneration(), &key, &cancel)
                    .map(drop)
            }
        };
        answered.send(outcome).unwrap();
    });
    wait_for("the render", || evidence::waiting(&gate) == 1);
    let started = Instant::now();
    set_cli(&desk.gui, to);
    let acknowledged = started.elapsed();
    assert!(answer.try_recv().is_err(), "the render had already ended");
    evidence::release(&gate);
    let outcome = answer.recv_timeout(Duration::from_secs(60)).unwrap();
    caller.join().unwrap();

    assert_eq!(outcome, Err(BackendError::AccessDenied));
    assert_eq!((desk.documents(), desk.working_copies().len()), before);
    assert_eq!(desk.gui.invoice(draft.id).unwrap().number, None);
    acknowledged
}

macro_rules! restricted {
    ($name:ident, $what:expr, $to:expr) => {
        #[test]
        fn $name() {
            isolated(stringify!($name), |work| {
                let acknowledged = restrict_mid_render(&Desk::open(work), $what, $to);
                eprintln!("{}: acknowledged in {acknowledged:?}", stringify!($name));
                assert!(acknowledged <= ACKNOWLEDGEMENT, "{acknowledged:?}");
            });
        }
    };
}

restricted!(
    nfr_m5_07_disabling_mid_issue_publishes_nothing,
    Publishing::Issue,
    AccessMode::Disabled
);
restricted!(
    nfr_m5_07_read_only_mid_issue_publishes_nothing,
    Publishing::Issue,
    AccessMode::ReadOnly
);
restricted!(
    nfr_m5_07_disabling_mid_regeneration_publishes_nothing,
    Publishing::Regeneration,
    AccessMode::Disabled
);
restricted!(
    nfr_m5_07_read_only_mid_regeneration_publishes_nothing,
    Publishing::Regeneration,
    AccessMode::ReadOnly
);

#[test]
fn nfr_m5_08_the_same_inputs_print_the_same_document() {
    isolated(
        "nfr_m5_08_the_same_inputs_print_the_same_document",
        |work| {
            let desk = Desk::open(work);
            desk.fake_validator();
            let draft = desk.draft("Synthetic", "EUR", &["12.50"; 40], Vec::new());
            let shown = request(ArchiveChoice::PdfA2u, Language::En, None);
            let invoice = issued(&desk.gui, &draft, &shown);
            let original = invoice.original.expect("an original").rendition.id;

            let rendered = ["synthetic-one", "synthetic-two"].map(|key| {
                let key = IdempotencyKey(key.into());
                let cancel = CancelToken::default();
                let view = desk
                    .gui
                    .document_regenerate(original, &regeneration(), &key, &cancel)
                    .unwrap();
                let snapshot = desk.query(&format!(
                    "SELECT snapshot_sha256 FROM doc_rendition WHERE id = '{}'",
                    view.id.0.to_string().replace('-', "")
                ));
                (view, snapshot)
            });

            let [(first, first_data), (second, second_data)] = rendered;
            let stored = desk.gui.document_get(original).unwrap();
            assert!(stored.page_count > 1, "one page proves little");
            assert_eq!(first_data.len(), 1);
            assert_eq!(first_data, second_data);
            for view in [&first, &second] {
                assert_eq!(view.page_count, stored.page_count);
                assert_eq!(view.compiler, stored.compiler);
                assert_eq!(view.fonts_sha256, stored.fonts_sha256);
            }
            if !poppler() {
                return;
            }
            let text = |id: RenditionId| pdf_text(&desk.gui.document_export_pdf(id).unwrap().bytes);
            let expected = text(original);
            assert_eq!(text(first.id), expected);
            assert_eq!(text(second.id), expected);
        },
    );
}

/// The worker built with optimizations, beside the release test executable.
fn release_worker() -> PathBuf {
    let status = Command::new(env!("CARGO"))
        .args(["build", "--quiet", "--locked", "--release"])
        .args(["-p", "wordledger-render-worker"])
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .status()
        .unwrap();
    assert!(status.success(), "the render worker does not build");
    let test = env::current_exe().unwrap();
    let directory = test.ancestors().find(|path| path.ends_with("release"));
    let worker = directory.expect("a release test executable").join(format!(
        "wordledger-render-worker{}",
        env::consts::EXE_SUFFIX
    ));
    assert!(fs::metadata(&worker).is_ok(), "{}", worker.display());
    worker
}

/// The 95th percentile by the nearest rank, and the slowest.
fn p95(mut samples: Vec<Duration>) -> (Duration, Duration) {
    samples.sort();
    let rank = (samples.len() * 95).div_ceil(100);
    (samples[rank - 1], samples[samples.len() - 1])
}

fn timed(count: usize, mut run: impl FnMut(usize)) -> Vec<Duration> {
    (0..count)
        .map(|one| {
            let started = Instant::now();
            run(one);
            started.elapsed()
        })
        .collect()
}

#[test]
#[ignore = "measurement: run with --release -- --ignored --nocapture"]
fn nfr_m5_02_a_ten_page_invoice_previews_and_renders_in_time() {
    isolated(
        "nfr_m5_02_a_ten_page_invoice_previews_and_renders_in_time",
        |work| {
            if cfg!(debug_assertions) {
                panic!("measure a release build");
            }
            let worker = release_worker();
            let mut desk = Desk::open(work);
            desk.fake_validator();
            let profile = evidence::profile();
            desk.gui = GuiBackend::open_profile(&profile)
                .unwrap()
                .with_render_worker(worker);
            let jobs = env::var("WL_M5_JOBS").map_or(370, |jobs| jobs.parse().unwrap());
            let amounts = Arc::new(vec!["12.50"; jobs]);
            let draft = desk.draft("Synthetic", "EUR", &amounts, Vec::new());
            let preview = PreviewRequest {
                source: PreviewSource::Record(RecordRef {
                    kind: RecordKind::Invoice,
                    id: draft.id.0,
                    code: None,
                    number: None,
                }),
                doc_type: None,
                period: None,
                template: None,
                params: None,
                language: Language::En,
                first_page: 1,
                last_page: 1,
                pixels_per_pt: "2".into(),
            };
            let cancel = CancelToken::default();
            let first_page = timed(20, |_| {
                desk.gui.document_preview(&preview, &cancel).unwrap();
            });
            let shown = request(ArchiveChoice::PdfA2u, Language::En, None);
            let token = planned(&desk.gui, &draft, &shown);
            let started = Instant::now();
            let confirm = Execution::Confirm(token);
            issue(&desk.gui, &draft, &shown, None, confirm).unwrap();
            let issued_in = started.elapsed();
            let original = desk.query("SELECT id FROM doc_rendition").remove(0);
            let original = wl_backend_api::RecordId::parse(&original).unwrap();
            let original = RenditionId(original);
            let pages = desk.gui.document_get(original).unwrap().page_count;
            let final_pdf = timed(20, |one| {
                let key = IdempotencyKey(format!("synthetic-measure-{one}"));
                desk.gui
                    .document_regenerate(original, &regeneration(), &key, &cancel)
                    .unwrap();
            });

            let (preview_p95, preview_max) = p95(first_page);
            let (final_p95, final_max) = p95(final_pdf);
            eprintln!(
                "NFR-M5-02: {pages} pages, {jobs} lines, 20 samples each\n\
                 preview first page p95 {preview_p95:?} max {preview_max:?}\n\
                 final PDF (regeneration) p95 {final_p95:?} max {final_max:?}\n\
                 one confirmed issue {issued_in:?}"
            );
            assert!(pages >= 10, "{pages} pages");
            assert!(preview_p95 <= Duration::from_secs(3), "{preview_p95:?}");
            assert!(final_p95 <= Duration::from_secs(5), "{final_p95:?}");
        },
    );
}
