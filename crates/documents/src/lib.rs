//! Shared contract between WordLegger and the internal document render worker.
//!
//! The worker is a separate executable. This module owns the versioned, bounded
//! request type, the bounded PDF response contract and the subprocess client
//! that enforces sizes and a wall-clock deadline. The worker depends on this
//! crate for the same contract, so the two sides cannot drift apart.
//!
//! This is a compiler-level boundary: the worker's restricted Typst world
//! cannot read arbitrary host files, but the process is not an OS sandbox.
//!
//! Phase 0 supports PDF output only. A CPU raster preview needs `typst-render`
//! and a PNG encoder in the worker dependency graph; those pins are left to the
//! caller so the workspace graph does not change implicitly.

use serde::{Deserialize, Serialize};
use std::fmt;
use std::io::{Read, Write};
use std::path::PathBuf;
use std::process::{Child, Command, ExitStatus, Stdio};
use std::thread;
use std::time::{Duration, Instant};

/// Wire schema version accepted by the current worker.
pub const SCHEMA_VERSION: u32 = 1;
/// Maximum number of Unicode scalar values allowed in a smoke label.
pub const MAX_LABEL_CHARS: usize = 200;
/// Maximum serialized request size accepted by the worker.
pub const MAX_REQUEST_BYTES: usize = 16 * 1024;
/// Maximum PDF response size accepted by the client.
pub const MAX_RESPONSE_BYTES: usize = 16 * 1024 * 1024;
/// Maximum number of stderr bytes retained from a failed worker.
pub const MAX_DIAGNOSTIC_BYTES: usize = 2 * 1024;
/// Maximum number of diagnostic characters surfaced in an error.
const MAX_DIAGNOSTIC_CHARS: usize = 1024;
/// Wall-clock deadline covering spawn, request pipe I/O and rendering.
const REQUEST_TIMEOUT: Duration = Duration::from_secs(60);

/// Process exit codes used by the render worker.
///
/// The client treats any non-zero status as a failure; these values make the
/// failure class explicit for operators and integration tests.
pub mod exit_code {
    /// The request was too large, malformed, or used an incompatible schema.
    pub const INVALID_REQUEST: i32 = 2;
    /// Typst compilation or PDF export failed.
    pub const RENDER_FAILED: i32 = 3;
    /// The generated response could not be written to standard output.
    pub const OUTPUT_FAILED: i32 = 4;
}

/// Smoke-only IPC payload; no file paths, template code or database credentials.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SmokeRequest {
    /// Must equal [`SCHEMA_VERSION`] for the running worker.
    pub schema_version: u32,
    /// Short synthetic label rendered by the smoke template.
    pub label: String,
}

impl SmokeRequest {
    /// Build a request with the current schema version.
    pub fn new(label: impl Into<String>) -> Self {
        Self {
            schema_version: SCHEMA_VERSION,
            label: label.into(),
        }
    }

    /// Validate the version and message bounds before any I/O happens.
    pub fn validate(&self) -> Result<(), DocumentError> {
        if self.schema_version != SCHEMA_VERSION {
            return Err(DocumentError::InvalidRequest("unsupported schema version"));
        }
        if self.label.chars().count() > MAX_LABEL_CHARS {
            return Err(DocumentError::InvalidRequest(
                "label exceeds the character limit",
            ));
        }
        Ok(())
    }
}

/// Serialize and bound a request for the worker's standard input.
pub fn encode_request(request: &SmokeRequest) -> Result<Vec<u8>, DocumentError> {
    request.validate()?;
    let bytes = serde_json::to_vec(request).map_err(DocumentError::Serialize)?;
    if bytes.len() > MAX_REQUEST_BYTES {
        return Err(DocumentError::RequestTooLarge {
            limit: MAX_REQUEST_BYTES,
        });
    }
    Ok(bytes)
}

/// Validate the structural envelope of a worker response.
///
/// This is deliberately a cheap envelope check; page and font markers are
/// asserted by the worker's integration tests. It rejects HTML, empty output
/// and truncated PDFs before they reach persistence or the UI.
pub fn validate_pdf(bytes: &[u8]) -> Result<(), DocumentError> {
    if bytes.len() < 16 {
        return Err(DocumentError::InvalidPdf(
            "response is shorter than a PDF header",
        ));
    }
    if !bytes.starts_with(b"%PDF-") {
        return Err(DocumentError::InvalidPdf("missing %PDF header"));
    }
    let tail = &bytes[bytes.len().saturating_sub(2048)..];
    if !tail.windows(5).any(|window| window == b"%%EOF") {
        return Err(DocumentError::InvalidPdf("missing %%EOF trailer"));
    }
    if !bytes.windows(9).any(|window| window == b"startxref") {
        return Err(DocumentError::InvalidPdf("missing cross-reference table"));
    }
    Ok(())
}

/// Failures produced while validating, running or reading the worker.
#[derive(Debug)]
pub enum DocumentError {
    /// The request failed local validation and was never sent.
    InvalidRequest(&'static str),
    /// The serialized request exceeds [`MAX_REQUEST_BYTES`].
    RequestTooLarge { limit: usize },
    /// The worker produced a response larger than the configured limit.
    ResponseTooLarge { limit: usize },
    /// The worker executable could not be started.
    Spawn(std::io::Error),
    /// Reading from or writing to the worker failed.
    Io(std::io::Error),
    /// The request could not be serialized.
    Serialize(serde_json::Error),
    /// The worker did not finish before the deadline and was killed.
    Timeout(Duration),
    /// The worker exited with a non-zero status.
    WorkerFailed { code: Option<i32>, message: String },
    /// The worker returned bytes that are not an acceptable PDF envelope.
    InvalidPdf(&'static str),
    /// An internal client invariant failed (for example, a missing pipe).
    Internal(&'static str),
}

impl fmt::Display for DocumentError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidRequest(message) => write!(f, "invalid document request: {message}"),
            Self::RequestTooLarge { limit } => {
                write!(f, "document request exceeds {limit} bytes")
            }
            Self::ResponseTooLarge { limit } => {
                write!(f, "document response exceeds {limit} bytes")
            }
            Self::Spawn(error) => write!(f, "could not start the render worker: {error}"),
            Self::Io(error) => write!(f, "render worker input/output failed: {error}"),
            Self::Serialize(error) => {
                write!(f, "could not encode the document request: {error}")
            }
            Self::Timeout(limit) => {
                write!(f, "render worker exceeded its {limit:?} deadline")
            }
            Self::WorkerFailed { code, message } => match code {
                Some(code) => write!(f, "render worker failed with exit code {code}: {message}"),
                None => write!(f, "render worker failed: {message}"),
            },
            Self::InvalidPdf(reason) => {
                write!(f, "render worker returned an invalid PDF: {reason}")
            }
            Self::Internal(message) => write!(f, "render worker client error: {message}"),
        }
    }
}

impl std::error::Error for DocumentError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Spawn(error) | Self::Io(error) => Some(error),
            Self::Serialize(error) => Some(error),
            _ => None,
        }
    }
}

/// Client for the WordLegger render worker executable.
///
/// The client starts a fresh worker per request, sends one bounded JSON
/// request, enforces a deadline and validates the returned PDF envelope.
///
/// The deadline starts before the child is spawned. Request and response pipe
/// I/O run on helper threads so a stalled worker cannot block the caller past
/// the deadline; the child is killed and reaped on expiry.
#[derive(Debug, Clone)]
pub struct RenderWorker {
    program: PathBuf,
}

impl RenderWorker {
    /// Create a client for the given worker executable.
    pub fn new(program: impl Into<PathBuf>) -> Self {
        Self {
            program: program.into(),
        }
    }

    /// Render one smoke document, returning the validated PDF bytes.
    ///
    /// This method blocks on the child process and must not be called from a UI
    /// thread. The Phase 0 worker is one-shot and is not reused between calls.
    pub fn render(&self, request: &SmokeRequest) -> Result<Vec<u8>, DocumentError> {
        let payload = encode_request(request)?;
        let (output, diagnostic, status) = self.run(payload)?;
        if !status.success() {
            return Err(DocumentError::WorkerFailed {
                code: status.code(),
                message: diagnostic_message(&diagnostic),
            });
        }
        if output.len() > MAX_RESPONSE_BYTES {
            return Err(DocumentError::ResponseTooLarge {
                limit: MAX_RESPONSE_BYTES,
            });
        }
        validate_pdf(&output)?;
        Ok(output)
    }

    fn run(&self, payload: Vec<u8>) -> Result<(Vec<u8>, Vec<u8>, ExitStatus), DocumentError> {
        let deadline = Instant::now() + REQUEST_TIMEOUT;
        let mut command = Command::new(&self.program);
        command
            .env_clear()
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        // Windows needs the system root to resolve system DLLs; it is not a
        // business secret, and every other inherited variable is dropped.
        if let Some(system_root) = std::env::var_os("SystemRoot") {
            command.env("SystemRoot", system_root);
        }
        let mut child = command.spawn().map_err(DocumentError::Spawn)?;

        let stdout_pipe = child
            .stdout
            .take()
            .ok_or(DocumentError::Internal("worker stdout pipe is missing"))?;
        let stderr_pipe = child
            .stderr
            .take()
            .ok_or(DocumentError::Internal("worker stderr pipe is missing"))?;
        let stdin = child
            .stdin
            .take()
            .ok_or(DocumentError::Internal("worker stdin pipe is missing"))?;

        let output_reader = thread::spawn(move || read_bounded(stdout_pipe, MAX_RESPONSE_BYTES));
        let error_reader = thread::spawn(move || read_bounded(stderr_pipe, MAX_DIAGNOSTIC_BYTES));
        let writer = thread::spawn(move || write_request(stdin, payload));

        let wait_result = wait_with_deadline(&mut child, deadline);
        let write_result = join_writer(writer);
        let output = join_reader(output_reader);
        let diagnostic = join_reader(error_reader);

        let (status, timed_out) = wait_result?;
        if timed_out {
            return Err(DocumentError::Timeout(REQUEST_TIMEOUT));
        }
        let diagnostic = diagnostic?;
        if !status.success() {
            // Let `render` surface the worker's own diagnostic; a broken-pipe
            // write error would only hide it.
            return Ok((Vec::new(), diagnostic, status));
        }
        let output = output?;
        write_result?;
        Ok((output, diagnostic, status))
    }
}

fn write_request(mut stdin: std::process::ChildStdin, payload: Vec<u8>) -> std::io::Result<()> {
    stdin.write_all(&payload)?;
    stdin.flush()
}

fn read_bounded(mut reader: impl Read, limit: usize) -> std::io::Result<Vec<u8>> {
    let mut buffer = Vec::new();
    reader
        .by_ref()
        .take((limit as u64).saturating_add(1))
        .read_to_end(&mut buffer)?;
    Ok(buffer)
}

fn join_reader(
    handle: thread::JoinHandle<std::io::Result<Vec<u8>>>,
) -> Result<Vec<u8>, DocumentError> {
    let result = handle
        .join()
        .map_err(|_| DocumentError::Internal("worker I/O reader panicked"))?;
    result.map_err(DocumentError::Io)
}

fn join_writer(handle: thread::JoinHandle<std::io::Result<()>>) -> Result<(), DocumentError> {
    let result = handle
        .join()
        .map_err(|_| DocumentError::Internal("worker request writer panicked"))?;
    result.map_err(DocumentError::Io)
}

fn wait_with_deadline(
    child: &mut Child,
    deadline: Instant,
) -> Result<(ExitStatus, bool), DocumentError> {
    loop {
        match child.try_wait() {
            Ok(Some(status)) => return Ok((status, false)),
            Ok(None) => {
                if Instant::now() >= deadline {
                    let _ = child.kill();
                    let status = child.wait().map_err(DocumentError::Io)?;
                    return Ok((status, true));
                }
                thread::sleep(Duration::from_millis(5));
            }
            Err(error) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(DocumentError::Io(error));
            }
        }
    }
}

fn diagnostic_message(bytes: &[u8]) -> String {
    let text = String::from_utf8_lossy(bytes);
    let mut message: String = text.trim().chars().take(MAX_DIAGNOSTIC_CHARS).collect();
    if message.is_empty() {
        message.push_str("worker exited without a diagnostic");
    }
    message
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn request_requires_the_current_schema_version() {
        let request = SmokeRequest {
            schema_version: SCHEMA_VERSION + 1,
            label: "x".to_owned(),
        };
        assert!(matches!(
            request.validate(),
            Err(DocumentError::InvalidRequest(_))
        ));
    }

    #[test]
    fn request_label_is_bounded_by_characters_not_bytes() {
        let accepted = SmokeRequest {
            schema_version: SCHEMA_VERSION,
            label: "é".repeat(MAX_LABEL_CHARS),
        };
        assert!(accepted.validate().is_ok());

        let rejected = SmokeRequest {
            schema_version: SCHEMA_VERSION,
            label: "é".repeat(MAX_LABEL_CHARS + 1),
        };
        assert!(rejected.validate().is_err());
    }

    #[test]
    fn unknown_fields_are_rejected_when_decoding() {
        let json = br#"{"schema_version":1,"label":"x","path":"/etc/passwd"}"#;
        assert!(serde_json::from_slice::<SmokeRequest>(json).is_err());
    }

    #[test]
    fn pdf_envelope_is_checked() {
        let pdf = b"%PDF-1.7\n1 0 obj\n<< /Type /Catalog >>\nendobj\nxref\n0 1\n0000000000 65535 f \ntrailer\n<<>>\nstartxref\n9\n%%EOF\n";
        assert!(validate_pdf(pdf).is_ok());
        assert!(validate_pdf(b"not a pdf").is_err());
        assert!(validate_pdf(b"%PDF-1.7 without a trailer").is_err());
    }

    #[test]
    fn invalid_requests_are_rejected_before_spawning() {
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
}
