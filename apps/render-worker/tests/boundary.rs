//! Protocol v2 against the real worker process.

use std::io::Write;
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::sync::{Mutex, MutexGuard};
use std::time::Duration;
#[cfg(target_os = "linux")]
use std::time::Instant;

use wl_documents::VirtualPath;
use wl_documents::client::{ClientError, RenderClient, RenderLimits, RenderOutput};
use wl_documents::framing::{REQUEST_MAGIC, sha256_hex, write_request};
use wl_documents::protocol::{
    Denial, Diagnostic, FailureClass, FileEntry, FileKind, LimitKind, Operation, PROTOCOL_VERSION,
    PdfStandard, RenderRequest, ResponseOutcome, WorkerLimits,
};

#[path = "../../../tests/support/executable.rs"]
mod executable;

/// Typst workers are memory-heavy; run one at a time.
static WORKER_SLOT: Mutex<()> = Mutex::new(());

fn slot() -> MutexGuard<'static, ()> {
    WORKER_SLOT
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

fn worker_binary() -> std::path::PathBuf {
    executable::built_executable(env!("CARGO_BIN_EXE_wordlegger-render-worker"))
}

struct Job {
    request: RenderRequest,
    blobs: Vec<Vec<u8>>,
}

impl Job {
    fn new(source: &str, operation: Operation) -> Self {
        let request = RenderRequest {
            protocol: PROTOCOL_VERSION,
            request_id: "test-1".to_owned(),
            operation,
            main: path("main.typ"),
            files: Vec::new(),
            today: "2026-12-14".to_owned(),
            limits: WorkerLimits::default(),
        };
        let job = Self {
            request,
            blobs: Vec::new(),
        };
        job.with("main.typ", FileKind::Source, source.as_bytes())
    }

    fn with(mut self, name: &str, kind: FileKind, bytes: &[u8]) -> Self {
        self.request.files.push(FileEntry {
            path: path(name),
            kind,
            len: bytes.len() as u64,
            sha256: sha256_hex(bytes),
        });
        self.blobs.push(bytes.to_vec());
        self
    }

    fn run(&self) -> RenderOutput {
        let _slot = slot();
        RenderClient::new(worker_binary())
            .render(&self.request, &self.blobs, &|| false)
            .expect("the worker must answer")
    }

    fn frame(&self) -> Vec<u8> {
        let mut frame = Vec::new();
        write_request(&mut frame, &self.request, &self.blobs).expect("valid request");
        frame
    }
}

fn path(name: &str) -> VirtualPath {
    VirtualPath::new(name).expect("virtual path")
}

fn pdf(standard: PdfStandard) -> Operation {
    Operation::Pdf {
        standard,
        ident: sha256_hex(b"snapshot"),
        timestamp_unix: 1_797_206_400,
    }
}

fn raster() -> Operation {
    Operation::Raster {
        first_page: 1,
        last_page: 8,
        pixels_per_pt: "0.5".to_owned(),
    }
}

/// The failure class and diagnostics, or a panic if the worker succeeded.
fn failure(job: &Job) -> (FailureClass, Vec<Diagnostic>) {
    match job.run().response.outcome {
        ResponseOutcome::Failed { class, diagnostics } => (class, diagnostics),
        other => panic!("expected a failure, got {other:?}"),
    }
}

fn assert_no_host_data(diagnostics: &[Diagnostic]) {
    for diagnostic in diagnostics {
        let message = &diagnostic.message;
        for marker in [env!("CARGO_MANIFEST_DIR"), "/home/", "/tmp/", "root:x:"] {
            assert!(!message.contains(marker), "host data in: {message}");
        }
    }
}

const TWO_PAGES: &str = "#let data = json(\"data.json\")
#set document(title: data.title)
= #data.title
#pagebreak()
Second page, 漢.";

fn two_pages(operation: Operation) -> Job {
    Job::new(TWO_PAGES, operation).with("data.json", FileKind::Data, br#"{"title":"Sintetico"}"#)
}

#[test]
fn fr_tpl_14_plugin_is_denied() {
    // The smallest WebAssembly module: it must never be loaded.
    let module = "bytes((0, 97, 115, 109, 1, 0, 0, 0))";
    let calls = [
        "#plugin(M)",
        "#std.plugin(M)",
        "#let p = std.plugin\n#p(M)",
        "#let p = plugin\n#p(M)",
        "#import std: plugin\n#plugin(M)",
        "#(dictionary(std).plugin)(M)",
        "#dictionary(std).at(\"plugin\")(M)",
        "#eval(\"plugin\")(M)",
        "#eval(\"plugin(x)\", scope: (x: M))",
        "$ #plugin(M) $",
    ];
    for call in calls {
        let job = Job::new(&call.replace('M', module), Operation::Check);
        let (class, diagnostics) = failure(&job);
        assert_eq!(class, FailureClass::Denied(Denial::Plugin), "{call}");
        assert_no_host_data(&diagnostics);
    }
    // Neither reaches any function: Typst refuses the dictionary method syntax,
    // and the replacement has no `transition` in its scope.
    for call in ["#dictionary(std).plugin(M)", "#plugin.transition"] {
        let job = Job::new(&call.replace('M', module), Operation::Check);
        assert_eq!(failure(&job).0, FailureClass::Compile, "{call}");
    }
}

#[test]
fn fr_tpl_14_world_is_closed() {
    let cases = [
        ("#import \"@preview/cetz:0.3.0\"", Denial::Package),
        ("#import \"@local/x:1.0.0\": y", Denial::Package),
        ("#read(\"/etc/passwd\")", Denial::Path),
        ("#include \"/etc/passwd\"", Denial::Path),
        ("#read(\"../x\")", Denial::Path),
        ("#image(\"../../x.png\")", Denial::Path),
        ("#read(\"C:\\\\x\")", Denial::Path),
        ("#import \"data.json\"", Denial::Path),
    ];
    for (source, denial) in cases {
        let job = Job::new(source, Operation::Check).with("data.json", FileKind::Data, b"{}");
        let (class, diagnostics) = failure(&job);
        assert_eq!(
            class,
            FailureClass::Denied(denial),
            "{source}: {diagnostics:?}"
        );
        assert_no_host_data(&diagnostics);
        assert_eq!(diagnostics[0].path, Some(path("main.typ")), "{source}");
        assert_eq!(diagnostics[0].line, Some(1), "{source}");
    }
}

#[test]
fn fr_tpl_10_outputs_agree() {
    let plain = two_pages(pdf(PdfStandard::Plain)).run();
    let ResponseOutcome::Pdf { page_count, .. } = plain.response.outcome else {
        panic!("expected a PDF, got {:?}", plain.response.outcome);
    };
    assert_eq!(page_count, 2);
    assert!(plain.blobs[0].starts_with(b"%PDF-"));
    assert!(plain.blobs[0].windows(5).any(|window| window == b"%%EOF"));
    assert_eq!(two_pages(pdf(PdfStandard::Plain)).run().blobs, plain.blobs);

    // PDF/A-2u forbids the "not defined" glyph, so it takes other text.
    let latin = TWO_PAGES.replace(", 漢", "");
    let archival_job = Job::new(&latin, pdf(PdfStandard::A2u)).with(
        "data.json",
        FileKind::Data,
        br#"{"title":"Sintetico"}"#,
    );
    let archival = archival_job.run();
    assert!(
        matches!(
            archival.response.outcome,
            ResponseOutcome::Pdf { page_count: 2, .. }
        ),
        "{:?}",
        archival.response.outcome
    );
    assert_eq!(archival_job.run().blobs, archival.blobs);

    let refused = two_pages(pdf(PdfStandard::A2u)).run().response;
    assert!(matches!(
        refused.outcome,
        ResponseOutcome::Failed {
            class: FailureClass::Compile,
            ..
        }
    ));
    assert_eq!(refused.warnings[0].missing_glyph, Some('漢'), "{refused:?}");

    let images = two_pages(raster()).run();
    let ResponseOutcome::Raster { page_count, pages } = images.response.outcome else {
        panic!("expected images, got {:?}", images.response.outcome);
    };
    assert_eq!((page_count, pages.len(), images.blobs.len()), (2, 2, 2));
    for (number, (page, blob)) in pages.iter().zip(&images.blobs).enumerate() {
        assert_eq!(page.index as usize, number + 1);
        assert_eq!(blob.len(), (page.width * page.height * 4) as usize);
    }

    let checked = two_pages(Operation::Check).run();
    assert_eq!(
        checked.response.outcome,
        ResponseOutcome::Checked { page_count: 2 }
    );
    assert_eq!(checked.response.compiler, "typst 0.14.2");
    assert_eq!(checked.response.fonts_sha256, plain.response.fonts_sha256);
    let missing: Vec<_> = checked
        .response
        .warnings
        .iter()
        .filter_map(|warning| warning.missing_glyph)
        .collect();
    assert_eq!(missing, ['漢']);
    assert!(checked.blobs.is_empty());
}

#[test]
fn fr_tpl_10_request_data_and_date_reach_the_document() {
    let titled = |title: &str| {
        let data = format!(r#"{{"title":"{title}"}}"#);
        Job::new(TWO_PAGES, pdf(PdfStandard::Plain))
            .with("data.json", FileKind::Data, data.as_bytes())
            .run()
            .blobs
    };
    assert_ne!(titled("Alpha"), titled("Beta"));

    let dated = Job::new(
        "#assert.eq(datetime.today().display(), \"2026-12-14\")",
        Operation::Check,
    );
    assert_eq!(
        dated.run().response.outcome,
        ResponseOutcome::Checked { page_count: 1 }
    );
}

#[test]
fn fr_tpl_02_unusable_requests_get_a_failed_response() {
    let mut impossible_day = Job::new("ok", Operation::Check);
    impossible_day.request.today = "2026-02-30".to_owned();
    let not_utf8 = Job::new("ok", Operation::Check).with("a.typ", FileKind::Source, &[0xff, 0xfe]);
    for job in [impossible_day, not_utf8] {
        assert_eq!(failure(&job).0, FailureClass::InvalidRequest);
    }
}

#[test]
fn fr_tpl_02_a_request_with_a_font_is_refused() {
    // The header of a font: one table record, then the collection and WOFF forms.
    let sfnt: &[u8] = b"\0\x01\0\0\0\x01\0\x10\0\0\0\0OS/2\0\0\0\0\0\0\0\x1c\0\0\0\x04";
    let otto: &[u8] = b"OTTO\0\x01\0\x10\0\0\0\0OS/2\0\0\0\0\0\0\0\x1c\0\0\0\x04";
    let collection: &[u8] = b"ttcf\0\x01\0\0\0\0\0\x01\0\0\0\x10";
    let mut woff2 = b"wOF2".to_vec();
    woff2.resize(44, 0);
    woff2[13] = 1;
    let cases: [(&str, FileKind, &[u8]); 7] = [
        // The declared kind alone refuses it, whatever the bytes.
        ("a.ttf", FileKind::Font, b"not a font"),
        // The name alone, under any kind.
        ("a.otf", FileKind::Asset, b"x"),
        ("fonts/b.ttc", FileKind::Asset, b"x"),
        // The content alone, under a name of an allowed type.
        ("logo.png", FileKind::Asset, sfnt),
        ("part.typ", FileKind::Source, otto),
        ("logo.jpg", FileKind::Asset, woff2.as_slice()),
        ("logo.gif", FileKind::Asset, collection),
    ];
    for (name, kind, bytes) in cases {
        let job = Job::new("ok", Operation::Check).with(name, kind, bytes);
        let (class, diagnostics) = failure(&job);
        // The worker has no wire class for a font: it is an unusable request.
        assert_eq!(class, FailureClass::InvalidRequest, "{name}");
        assert_eq!(diagnostics[0].message, "denied: font", "{name}");
        assert_eq!(diagnostics[0].path, Some(path(name)), "{name}");
        assert_no_host_data(&diagnostics);
    }
    assert_next_request_succeeds();
}

#[test]
fn fr_tpl_02_text_that_starts_with_a_font_tag_is_not_a_font() {
    for (name, text) in [
        ("notes.txt", &b"true story, written by hand\n"[..]),
        ("names.txt", b"OTTO is a name\n"),
    ] {
        let job = Job::new("ok", Operation::Check).with(name, FileKind::Asset, text);
        let answer = job.run().response.outcome;
        assert_eq!(answer, ResponseOutcome::Checked { page_count: 1 }, "{name}");
    }
}

#[test]
fn fr_tpl_02_the_font_set_is_the_compilers_own() {
    // The identity is the hash of the hashes of the typst-assets fonts, in
    // load order: nothing a request carries can change it.
    let identity: String = typst_assets::fonts().map(sha256_hex).collect();
    let checked = Job::new("ok", Operation::Check).run();
    assert_eq!(
        checked.response.fonts_sha256,
        sha256_hex(identity.as_bytes())
    );
}

fn run_raw(input: &[u8]) -> Output {
    let _slot = slot();
    let mut child = Command::new(worker_binary())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("worker binary must start");
    // The worker may stop reading early; its status is what matters.
    if let Some(mut stdin) = child.stdin.take() {
        let _ = stdin.write_all(input);
    }
    child.wait_with_output().expect("worker must exit")
}

fn assert_unframeable(input: &[u8], reason: &str) {
    let output = run_raw(input);
    assert_eq!(output.status.code(), Some(2), "{reason}");
    assert!(output.stdout.is_empty(), "{reason}");
    let diagnostic = String::from_utf8_lossy(&output.stderr);
    assert!(diagnostic.contains(reason), "{reason}: {diagnostic}");
}

fn with_header(header: &str) -> Vec<u8> {
    let mut frame = REQUEST_MAGIC.to_vec();
    frame.extend((header.len() as u32).to_le_bytes());
    frame.extend(header.as_bytes());
    frame
}

#[test]
fn fr_tpl_02_bad_frames_are_rejected_without_output() {
    let valid = Job::new("ok", Operation::Check);
    let header = serde_json::to_string(&valid.request).expect("header");
    assert_unframeable(b"{not a frame", "wrong magic");
    assert_unframeable(&with_header("{not json"), "invalid header");
    let unknown = header.replacen('{', "{\"path\":\"/etc/passwd\",", 1);
    assert_unframeable(&with_header(&unknown), "invalid header");
    for version in ["1", "3"] {
        let other = header.replace("\"protocol\":2", &format!("\"protocol\":{version}"));
        assert_unframeable(&with_header(&other), "unsupported protocol");
    }
    let mut oversized = REQUEST_MAGIC.to_vec();
    oversized.extend(u32::MAX.to_le_bytes());
    assert_unframeable(&oversized, "header is too large");
    let frame = valid.frame();
    assert_unframeable(&frame[..frame.len() - 1], "protocol error");
}

#[test]
fn fr_tpl_02_client_rejects_invalid_requests_before_spawning() {
    let mut job = Job::new("ok", Operation::Check);
    job.request.protocol = 1;
    let client = RenderClient::new("/definitely/missing/wordlegger-render-worker");
    assert!(matches!(
        client.render(&job.request, &job.blobs, &|| false),
        Err(ClientError::Request(_))
    ));
}

/// Runs the job under a parent deadline, without expecting an answer.
fn run_within(job: &Job, deadline: Duration) -> Result<RenderOutput, ClientError> {
    let _slot = slot();
    let limits = RenderLimits {
        deadline,
        ..RenderLimits::default()
    };
    RenderClient::with_limits(worker_binary(), limits).render(&job.request, &job.blobs, &|| false)
}

fn assert_next_request_succeeds() {
    let answer = Job::new("ok", Operation::Check).run().response.outcome;
    assert_eq!(answer, ResponseOutcome::Checked { page_count: 1 });
}

/// The job must fail with this limit and hand back no bytes at all.
fn assert_over_limit(job: &Job, limit: LimitKind) {
    let output = job.run();
    let outcome = output.response.outcome;
    let ResponseOutcome::Failed { class, diagnostics } = outcome else {
        panic!("expected the {limit:?} limit, got {outcome:?}");
    };
    assert_eq!(class, FailureClass::Limit(limit), "{diagnostics:?}");
    assert!(output.blobs.is_empty(), "{limit:?}");
    assert_no_host_data(&diagnostics);
}

const THREE_PAGES: &str = "a #pagebreak() b #pagebreak() c";

#[test]
fn fr_tpl_14_limits() {
    let endless = Job::new(
        "#for a in range(1000000) { for b in range(1000000) {} }",
        Operation::Check,
    );
    let killed = run_within(&endless, Duration::from_secs(2));
    assert!(matches!(killed, Err(ClientError::Timeout)), "{killed:?}");
    assert_next_request_succeeds();

    for operation in [Operation::Check, pdf(PdfStandard::Plain), raster()] {
        let mut paged = Job::new(THREE_PAGES, operation);
        paged.request.limits.max_pages = 2;
        assert_over_limit(&paged, LimitKind::Pages);
        paged.request.limits.max_pages = 3;
        let outcome = paged.run().response.outcome;
        assert!(
            !matches!(outcome, ResponseOutcome::Failed { .. }),
            "{outcome:?}"
        );
    }

    let mut bulky = Job::new("ok", pdf(PdfStandard::Plain));
    bulky.request.limits.max_output_bytes = 1024;
    assert_over_limit(&bulky, LimitKind::Output);

    // 12000 by 12000 pixels, far over the raster bound of one response.
    let huge = Job::new(
        "#set page(width: 3000pt, height: 3000pt)",
        Operation::Raster {
            first_page: 1,
            last_page: 1,
            pixels_per_pt: "4".to_owned(),
        },
    );
    assert_over_limit(&huge, LimitKind::Output);
    assert_next_request_succeeds();
}

#[test]
fn fr_tpl_14_webassembly_files_are_refused() {
    let module: &[u8] = b"\0asm\x01\0\0\0";
    for (name, kind) in [
        ("logo.png", FileKind::Asset),
        ("part.typ", FileKind::Source),
    ] {
        // Refused even though nothing reads the file.
        let job = Job::new("ok", Operation::Check).with(name, kind, module);
        let (class, diagnostics) = failure(&job);
        assert_eq!(class, FailureClass::Denied(Denial::Wasm), "{name}");
        assert_eq!(diagnostics[0].path, Some(path(name)));
        assert_no_host_data(&diagnostics);
    }
}

struct Hostile {
    main: String,
    assets: Vec<String>,
    expect: String,
}

fn hostile_fixtures() -> Vec<Hostile> {
    let manifest = std::fs::read(hostile_directory().join("expected.json")).expect("manifest");
    let manifest: serde_json::Value = serde_json::from_slice(&manifest).expect("manifest JSON");
    let text = |value: &serde_json::Value| value.as_str().expect("manifest text").to_owned();
    manifest
        .as_array()
        .expect("manifest list")
        .iter()
        .map(|entry| Hostile {
            main: text(&entry["main"]),
            assets: entry["assets"]
                .as_array()
                .into_iter()
                .flatten()
                .map(text)
                .collect(),
            expect: text(&entry["expect"]),
        })
        .collect()
}

fn hostile_directory() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/templates/hostile")
}

/// The fixture as a request. The huge page is only too large as an image.
fn hostile_job(fixture: &Hostile, listener: &str) -> Job {
    let read = |name: &str| std::fs::read(hostile_directory().join(name)).expect("fixture");
    let source = String::from_utf8(read(&fixture.main)).expect("UTF-8 fixture");
    let operation = if fixture.expect == "limit-output" {
        raster()
    } else {
        Operation::Check
    };
    let job = Job::new(&source.replace("{{listener}}", listener), operation);
    fixture.assets.iter().fold(job, |job, name| {
        job.with(name, FileKind::Asset, &read(name))
    })
}

/// What became of the fixture, in the words of the manifest.
fn verdict(job: &Job) -> String {
    // Long enough for every fixture that ends by itself, also in a debug build.
    let output = match run_within(job, Duration::from_secs(10)) {
        Ok(output) => output,
        Err(ClientError::Timeout) => return "limit-time".to_owned(),
        Err(ClientError::MemoryLimit) => return "limit-memory".to_owned(),
        Err(error) => return error.to_string(),
    };
    assert!(output.blobs.is_empty(), "a hostile fixture produced output");
    let ResponseOutcome::Failed { class, diagnostics } = output.response.outcome else {
        return "accepted".to_owned();
    };
    assert_no_host_data(&diagnostics);
    match class {
        FailureClass::Denied(denial) => format!("denied-{denial:?}").to_lowercase(),
        FailureClass::Limit(limit) => format!("limit-{limit:?}").to_lowercase(),
        FailureClass::Compile => "compile".to_owned(),
        FailureClass::InvalidRequest => "invalid-request".to_owned(),
    }
}

/// Every file under the corpus is a listed fixture or an asset of one.
fn assert_corpus_is_listed(fixtures: &[Hostile]) {
    let listed: std::collections::BTreeSet<_> = fixtures
        .iter()
        .flat_map(|fixture| std::iter::once(&fixture.main).chain(&fixture.assets))
        .map(String::as_str)
        .chain(["expected.json"])
        .collect();
    let present: std::collections::BTreeSet<_> = std::fs::read_dir(hostile_directory())
        .expect("corpus directory")
        .map(|entry| entry.expect("corpus entry").file_name())
        .map(|name| name.into_string().expect("UTF-8 name"))
        .collect();
    assert_eq!(
        present.iter().map(String::as_str).collect::<Vec<_>>(),
        listed.into_iter().collect::<Vec<_>>()
    );
}

#[test]
fn fr_tpl_14_hostile_corpus_all_denied() {
    let fixtures = hostile_fixtures();
    assert_corpus_is_listed(&fixtures);
    let listener = TcpListener::bind("127.0.0.1:0").expect("local listener");
    listener.set_nonblocking(true).expect("non-blocking");
    let address = listener.local_addr().expect("address").to_string();

    let wrong: Vec<_> = fixtures
        .iter()
        .filter_map(|fixture| {
            let got = verdict(&hostile_job(fixture, &address));
            (got != fixture.expect).then_some((&fixture.main, got))
        })
        .collect();

    assert_eq!(wrong, [], "fixtures with another outcome than expected");
    let connection = listener.accept().map(|(_, peer)| peer);
    assert!(
        matches!(&connection, Err(error) if error.kind() == std::io::ErrorKind::WouldBlock),
        "{connection:?}"
    );
    assert_next_request_succeeds();
}

#[test]
fn fr_tpl_14_allocation_over_the_limit_aborts_with_the_marker() {
    let mut greedy = Job::new("#let big = \"x\" * 200000000", Operation::Check);
    greedy.request.limits.memory_bytes = 64 * 1024 * 1024;
    let refused = run_within(&greedy, Duration::from_secs(30));
    assert!(
        matches!(refused, Err(ClientError::MemoryLimit)),
        "{refused:?}"
    );
    assert_next_request_succeeds();
}

#[cfg(target_os = "linux")]
#[test]
fn fr_tpl_14_worker_lowers_its_address_space_limit() {
    let _slot = slot();
    let mut child = Command::new(worker_binary())
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .expect("worker binary must start");
    // The worker sets its limit, then blocks on the request.
    let started = Instant::now();
    let line = loop {
        let line = address_space_line(child.id());
        let lowered = line.split_whitespace().nth(3) == Some("2147483648");
        if lowered || started.elapsed() >= Duration::from_secs(10) {
            break line;
        }
        std::thread::sleep(Duration::from_millis(10));
    };
    let _ = child.kill();
    let _ = child.wait();
    assert_eq!(line.split_whitespace().nth(3), Some("2147483648"), "{line}");
}

/// The address-space row of the process limits, or nothing if unreadable.
#[cfg(target_os = "linux")]
fn address_space_line(process: u32) -> String {
    let limits = std::fs::read_to_string(format!("/proc/{process}/limits")).unwrap_or_default();
    limits
        .lines()
        .find(|line| line.starts_with("Max address space"))
        .unwrap_or_default()
        .to_owned()
}

/// A lower inherited limit stands for the backstop under an allocator limit
/// raised above it.
#[cfg(target_os = "linux")]
#[test]
fn fr_tpl_14_backstop_refusal_is_a_memory_limit() {
    let greedy = Job::new("#let big = \"x\" * 900000000", Operation::Check);
    let _slot = slot();
    let mut child = Command::new("sh")
        .args(["-c", "ulimit -v 800000 && exec \"$0\""])
        .arg(worker_binary())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("shell must start");
    child
        .stdin
        .take()
        .expect("stdin")
        .write_all(&greedy.frame())
        .expect("request");
    // The marker is far smaller than a pipe buffer, so waiting cannot block it.
    let started = Instant::now();
    while child.try_wait().expect("worker status").is_none() {
        if started.elapsed() >= Duration::from_secs(30) {
            let _ = child.kill();
            let _ = child.wait();
            panic!("the worker outlived its deadline");
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    let output = child.wait_with_output().expect("worker must exit");
    assert!(!output.status.success());
    let marker = wl_documents::client::MEMORY_MARKER;
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains(marker), "{stderr}");
}
