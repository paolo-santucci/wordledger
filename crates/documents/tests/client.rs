//! Client behaviour against a fake worker built from this test binary.
//!
//! The client spawns its worker with no arguments and a cleared environment, so
//! the fake is a copy of this executable that picks its behaviour from its own
//! file name. That needs no compiler at test time and also works under Wine;
//! the target therefore runs without the libtest harness.

mod support;

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use support::request;
use wl_documents::client::{ClientError, RenderClient, RenderLimits, RenderOutput};
use wl_documents::framing::{read_request, sha256_hex, write_response};
use wl_documents::protocol::{Operation, PROTOCOL_VERSION, RenderResponse, ResponseOutcome};

const FAKE_PREFIX: &str = "fake-";
const TESTS: &[(&str, fn())] = &[
    (
        "fr_tpl_02_client_returns_the_checked_response",
        returns_the_response,
    ),
    ("fr_tpl_02_client_deadline_and_cancel", deadline_and_cancel),
    (
        "fr_tpl_02_client_maps_worker_failures",
        maps_worker_failures,
    ),
    ("fr_tpl_02_client_bounds_both_sides", bounds_both_sides),
];

fn main() -> ExitCode {
    let executable = std::env::current_exe().expect("locate the test executable");
    let stem = executable.file_stem().and_then(|stem| stem.to_str());
    if let Some(behaviour) = stem.and_then(|stem| stem.strip_prefix(FAKE_PREFIX)) {
        return fake_worker(behaviour);
    }
    run_tests()
}

/// The subset of the libtest command line that cargo and the checkers use.
fn run_tests() -> ExitCode {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let listing = arguments.iter().any(|argument| argument == "--list");
    let ignored_only = arguments.iter().any(|argument| argument == "--ignored");
    let exact = arguments.iter().any(|argument| argument == "--exact");
    let filters: Vec<&String> = arguments.iter().filter(|a| !a.starts_with('-')).collect();
    let selected = |name: &str| {
        !ignored_only
            && (filters.is_empty()
                || filters.iter().any(|filter| {
                    if exact {
                        name == filter.as_str()
                    } else {
                        name.contains(filter.as_str())
                    }
                }))
    };
    for (name, test) in TESTS.iter().filter(|(name, _)| selected(name)) {
        if listing {
            println!("{name}: test");
        } else {
            test();
            println!("test {name} ... ok");
        }
    }
    ExitCode::SUCCESS
}

fn fake_worker(behaviour: &str) -> ExitCode {
    if behaviour == "sleep" {
        thread::sleep(Duration::from_secs(30));
        return ExitCode::SUCCESS;
    }
    let (request, _) = read_request(&mut std::io::stdin().lock()).expect("fake reads the request");
    let mut stdout = std::io::stdout().lock();
    let mut response = RenderResponse {
        protocol: PROTOCOL_VERSION,
        request_id: request.request_id,
        compiler: "fake".to_owned(),
        fonts_sha256: sha256_hex(b"fonts"),
        outcome: ResponseOutcome::Checked { page_count: 1 },
        warnings: Vec::new(),
    };
    match behaviour {
        "memory" => {
            eprint!("WL-LIMIT memory");
            return ExitCode::from(134);
        }
        "crash" => return ExitCode::from(7),
        "garbage" => stdout.write_all(b"not a frame").expect("write"),
        "chatty" => eprint!("{}", "x".repeat(70 * 1024)),
        "flood" => {
            // The client stops reading at its bound, so later writes may fail.
            for _ in 0..1024 {
                if stdout.write_all(&[0; 64 * 1024]).is_err() {
                    break;
                }
            }
        }
        "other-id" => response.request_id = "other".to_owned(),
        "other-kind" => {
            response.outcome = ResponseOutcome::Pdf {
                page_count: 1,
                sha256: sha256_hex(b"pdf"),
            }
        }
        _ => {}
    }
    if !matches!(behaviour, "garbage" | "flood") {
        let blobs: &[&[u8]] = if behaviour == "other-kind" {
            &[b"pdf"]
        } else {
            &[]
        };
        write_response(&mut stdout, &response, blobs).expect("fake writes the response");
    }
    ExitCode::SUCCESS
}

struct Fake {
    _directory: tempfile::TempDir,
    program: PathBuf,
}

impl Fake {
    fn new(behaviour: &str) -> Self {
        let directory = tempfile::tempdir().expect("temporary directory");
        let executable = std::env::current_exe().expect("locate the test executable");
        let mut name = format!("{FAKE_PREFIX}{behaviour}");
        if let Some(extension) = executable.extension().and_then(|e| e.to_str()) {
            name = format!("{name}.{extension}");
        }
        let program = directory.path().join(name);
        std::fs::copy(&executable, &program).expect("copy the fake worker");
        Self {
            _directory: directory,
            program,
        }
    }

    fn client(&self, limits: RenderLimits) -> RenderClient {
        RenderClient::with_limits(&self.program, limits)
    }
}

fn check(client: &RenderClient, cancelled: &dyn Fn() -> bool) -> Result<RenderOutput, ClientError> {
    let (request, blobs) = request(Operation::Check);
    let blobs: Vec<Arc<[u8]>> = blobs.into_iter().map(Arc::from).collect();
    client.render(&request, &blobs, cancelled)
}

fn run_fake(behaviour: &str) -> Result<RenderOutput, ClientError> {
    check(
        &Fake::new(behaviour).client(RenderLimits::default()),
        &|| false,
    )
}

fn returns_the_response() {
    let output = run_fake("ok").expect("the fake answers");
    assert_eq!(
        output.response.outcome,
        ResponseOutcome::Checked { page_count: 1 }
    );
    assert!(output.blobs.is_empty());
}

fn deadline_and_cancel() {
    let sleeper = Fake::new("sleep");
    let limits = RenderLimits {
        deadline: Duration::from_millis(200),
        ..RenderLimits::default()
    };
    // `render` returns only after the child has been waited for.
    let started = Instant::now();
    let outcome = check(&sleeper.client(limits), &|| false);
    assert!(matches!(outcome, Err(ClientError::Timeout)), "{outcome:?}");
    assert!(started.elapsed() < Duration::from_secs(5));

    let cancelled = AtomicBool::new(false);
    let client = sleeper.client(RenderLimits::default());
    thread::scope(|scope| {
        let canceller = scope.spawn(|| {
            thread::sleep(Duration::from_millis(200));
            cancelled.store(true, Ordering::SeqCst);
            Instant::now()
        });
        let outcome = check(&client, &|| cancelled.load(Ordering::SeqCst));
        assert!(
            matches!(outcome, Err(ClientError::Cancelled)),
            "{outcome:?}"
        );
        let requested = canceller.join().expect("canceller finishes");
        assert!(requested.elapsed() < Duration::from_secs(1));
    });
}

fn maps_worker_failures() {
    assert!(matches!(run_fake("memory"), Err(ClientError::MemoryLimit)));
    assert!(matches!(
        run_fake("crash"),
        Err(ClientError::Crashed { code: Some(7) })
    ));
    for behaviour in ["garbage", "other-id", "other-kind"] {
        let outcome = run_fake(behaviour);
        assert!(
            matches!(outcome, Err(ClientError::Protocol(_))),
            "{behaviour}: {outcome:?}"
        );
    }
    let missing = RenderClient::new(Path::new("/definitely/missing/worker"));
    let error = check(&missing, &|| false).expect_err("no worker");
    assert!(matches!(error, ClientError::Spawn(_)));
    assert!(!error.to_string().contains("missing/worker"), "{error}");
}

fn bounds_both_sides() {
    // A missing program proves that neither request is ever spawned.
    let missing = Path::new("/definitely/missing/worker");
    let limits = RenderLimits {
        request: 16,
        ..RenderLimits::default()
    };
    let oversize = check(&RenderClient::with_limits(missing, limits), &|| false);
    assert!(
        matches!(oversize, Err(ClientError::Request(_))),
        "{oversize:?}"
    );
    let cancelled = check(&RenderClient::new(missing), &|| true);
    assert!(
        matches!(cancelled, Err(ClientError::Cancelled)),
        "{cancelled:?}"
    );

    let chatty = run_fake("chatty");
    assert!(
        matches!(chatty, Err(ClientError::TooLarge(_))),
        "{chatty:?}"
    );

    let small = RenderLimits {
        pdf: 1024,
        raster: 1024,
        ..RenderLimits::default()
    };
    let flood = check(&Fake::new("flood").client(small), &|| false);
    assert!(matches!(flood, Err(ClientError::TooLarge(_))), "{flood:?}");
}
