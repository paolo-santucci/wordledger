//! Integration tests for the real worker process through the shared client.
//!
//! These tests exercise the executable boundary, not just library functions:
//! request framing, version rejection, malformed and oversized input, and the
//! PDF envelope. Text content is asserted against the compiled page runs in the
//! worker's unit tests; PDF-level text extraction would require Poppler or a
//! PDF parsing dependency and is intentionally not part of this suite.

use std::io::Write;
use std::process::{Command, Output, Stdio};
use std::sync::{Mutex, MutexGuard};

use wl_documents::{
    DocumentError, MAX_REQUEST_BYTES, RenderWorker, SCHEMA_VERSION, SmokeRequest, exit_code,
};

#[path = "../../../tests/support/executable.rs"]
mod executable;

/// Cargo provides the built worker path to integration tests of its package.
const WORKER_ENV: &str = env!("CARGO_BIN_EXE_wordlegger-render-worker");

/// Resolve the worker even when a PE test runs inside Wine.
fn worker_binary() -> std::path::PathBuf {
    executable::built_executable(WORKER_ENV)
}

/// Typst worker processes are memory-heavy; serialize spawning so the test
/// suite stays predictable on small CI runners.
static WORKER_SLOT: Mutex<()> = Mutex::new(());

fn worker_slot() -> MutexGuard<'static, ()> {
    WORKER_SLOT
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

fn request(label: &str) -> SmokeRequest {
    SmokeRequest::new(label)
}

fn run_raw(input: &[u8]) -> Output {
    let _slot = worker_slot();
    let mut child = Command::new(worker_binary())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("worker binary must start");
    // The request is small enough for the pipe buffer; ignore a broken pipe so
    // the assertions can still observe the worker's exit status and stderr.
    if let Some(mut stdin) = child.stdin.take() {
        let _ = stdin.write_all(input);
    }
    child.wait_with_output().expect("worker must exit")
}

#[test]
fn renders_through_the_shared_client() {
    let _slot = worker_slot();
    let pdf = RenderWorker::new(worker_binary())
        .render(&request("Synthetic invoice preview"))
        .expect("valid request must render");

    assert!(pdf.starts_with(b"%PDF-"));
    assert!(
        pdf.len() > 1024,
        "suspiciously small PDF: {} bytes",
        pdf.len()
    );
    assert!(pdf.windows(5).any(|window| window == b"%%EOF"));
    assert!(pdf.windows(9).any(|window| window == b"startxref"));
}

#[test]
fn label_changes_the_rendered_document() {
    let _slot = worker_slot();
    let worker = RenderWorker::new(worker_binary());
    let alpha = worker.render(&request("Alpha")).expect("alpha must render");
    let beta = worker.render(&request("Beta")).expect("beta must render");
    assert_ne!(alpha, beta);
}

#[test]
fn malformed_json_is_rejected_without_a_pdf() {
    let output = run_raw(b"{not json");
    assert_eq!(output.status.code(), Some(exit_code::INVALID_REQUEST));
    assert!(output.stdout.is_empty());
    assert!(!output.stderr.is_empty());
}

#[test]
fn incompatible_schema_version_is_rejected() {
    let output = run_raw(br#"{"schema_version":2,"label":"x"}"#);
    assert_eq!(output.status.code(), Some(exit_code::INVALID_REQUEST));
    assert!(output.stdout.is_empty());
}

#[test]
fn unknown_fields_are_rejected() {
    let output = run_raw(br#"{"schema_version":1,"label":"x","path":"/etc/passwd"}"#);
    assert_eq!(output.status.code(), Some(exit_code::INVALID_REQUEST));
    assert!(output.stdout.is_empty());
}

#[test]
fn oversized_request_is_rejected() {
    let input = vec![b'{'; MAX_REQUEST_BYTES + 1];
    let output = run_raw(&input);
    assert_eq!(output.status.code(), Some(exit_code::INVALID_REQUEST));
    assert!(output.stdout.is_empty());
    assert!(
        String::from_utf8_lossy(&output.stderr).contains("limit"),
        "expected a size-limit diagnostic, got: {}",
        String::from_utf8_lossy(&output.stderr)
    );
}

#[test]
fn client_rejects_invalid_requests_before_spawning() {
    let worker = RenderWorker::new("/definitely/missing/wordlegger-render-worker");
    let request = SmokeRequest {
        schema_version: SCHEMA_VERSION + 1,
        label: "x".to_owned(),
    };
    assert!(matches!(
        worker.render(&request),
        Err(DocumentError::InvalidRequest(_))
    ));
}
