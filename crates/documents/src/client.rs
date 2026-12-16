//! One-shot worker subprocess per request, bounded in time and size.

use std::fmt;
use std::io::{self, Read, Write};
use std::path::PathBuf;
use std::process::{Child, ChildStdin, Command, ExitStatus, Stdio};
use std::thread::{self, ScopedJoinHandle};
use std::time::{Duration, Instant};

use crate::framing::{ResponseBounds, read_response, write_request};
use crate::protocol::{
    MAX_HEADER_BYTES, MAX_PDF_BYTES, MAX_RASTER_BYTES, MAX_RASTER_PAGES, MAX_REQUEST_BYTES,
    Operation, ProtocolError, RenderRequest, RenderResponse, ResponseOutcome, ensure,
};

/// Written to stderr by the worker when its allocator refuses a request.
pub const MEMORY_MARKER: &str = "WL-LIMIT memory";
const POLL_INTERVAL: Duration = Duration::from_millis(5);

/// The parent's side of the limits. Tests inject smaller values.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RenderLimits {
    /// Wall clock from before the spawn until the worker exits.
    pub deadline: Duration,
    /// Size of the whole request frame.
    pub request: u64,
    pub pdf: u64,
    pub raster: u64,
    /// Size of the worker's stderr.
    pub diagnostics: usize,
}

impl Default for RenderLimits {
    fn default() -> Self {
        Self {
            deadline: Duration::from_secs(30),
            request: MAX_REQUEST_BYTES,
            pdf: MAX_PDF_BYTES,
            raster: MAX_RASTER_BYTES,
            diagnostics: 64 * 1024,
        }
    }
}

#[derive(Debug)]
pub struct RenderOutput {
    pub response: RenderResponse,
    /// The PDF, or one RGBA8 image per raster page.
    pub blobs: Vec<Vec<u8>>,
}

/// Why no response is available. No variant carries a host path or a payload.
#[derive(Debug)]
pub enum ClientError {
    /// The request is invalid or too large; no worker was started.
    Request(ProtocolError),
    Spawn(io::Error),
    Io(io::Error),
    /// The deadline passed; the worker was killed.
    Timeout,
    /// The caller cancelled; the worker was killed if it had started.
    Cancelled,
    /// The worker's allocator refused to grow further.
    MemoryLimit,
    Crashed {
        code: Option<i32>,
    },
    Protocol(ProtocolError),
    /// The response or the diagnostics exceed their bound.
    TooLarge(&'static str),
}

/// Runs the worker executable, one process per request.
///
/// [`RenderClient::render`] blocks, so it must not be called from a UI thread.
#[derive(Debug, Clone)]
pub struct RenderClient {
    program: PathBuf,
    limits: RenderLimits,
}

/// What the finished worker left on its pipes. `None` means over the bound.
struct Finished {
    status: ExitStatus,
    written: io::Result<()>,
    stdout: Option<Vec<u8>>,
    stderr: Option<Vec<u8>>,
}

impl RenderClient {
    pub fn new(program: impl Into<PathBuf>) -> Self {
        Self::with_limits(program, RenderLimits::default())
    }

    pub fn with_limits(program: impl Into<PathBuf>, limits: RenderLimits) -> Self {
        Self {
            program: program.into(),
            limits,
        }
    }

    /// Renders one request. `cancelled` is polled every 5 ms while the worker
    /// runs. The worker is always waited for before this returns.
    pub fn render<B: AsRef<[u8]>>(
        &self,
        request: &RenderRequest,
        blobs: &[B],
        cancelled: &dyn Fn() -> bool,
    ) -> Result<RenderOutput, ClientError> {
        let frame = self.encode(request, blobs)?;
        if cancelled() {
            return Err(ClientError::Cancelled);
        }
        let finished = self.run(&frame, cancelled)?;
        let (response, blobs) = self.decode(finished)?;
        check_answers(request, &response).map_err(ClientError::Protocol)?;
        Ok(RenderOutput { response, blobs })
    }

    fn encode<B: AsRef<[u8]>>(
        &self,
        request: &RenderRequest,
        blobs: &[B],
    ) -> Result<Vec<u8>, ClientError> {
        let mut frame = Vec::new();
        write_request(&mut frame, request, blobs).map_err(ClientError::Request)?;
        if frame.len() as u64 > self.limits.request {
            let reason = ProtocolError::TooLarge("request is too large");
            return Err(ClientError::Request(reason));
        }
        Ok(frame)
    }

    fn command(&self) -> Command {
        let mut command = Command::new(&self.program);
        command
            .env_clear()
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        // Windows needs the system root to resolve system DLLs.
        if let Some(system_root) = std::env::var_os("SystemRoot") {
            command.env("SystemRoot", system_root);
        }
        command
    }

    fn run(&self, frame: &[u8], cancelled: &dyn Fn() -> bool) -> Result<Finished, ClientError> {
        let started = Instant::now();
        let mut child = self.command().spawn().map_err(ClientError::Spawn)?;
        let (Some(stdin), Some(stdout), Some(stderr)) =
            (child.stdin.take(), child.stdout.take(), child.stderr.take())
        else {
            reap(&mut child);
            return Err(ClientError::Io(io::Error::other("worker pipe is missing")));
        };
        let stdout_bound = self.stdout_bound();
        let stderr_bound = self.limits.diagnostics as u64;
        thread::scope(|scope| {
            let writer = scope.spawn(move || write_frame(stdin, frame));
            let stdout = scope.spawn(move || read_bounded(stdout, stdout_bound));
            let stderr = scope.spawn(move || read_bounded(stderr, stderr_bound));
            let status = self.supervise(&mut child, started, cancelled)?;
            Ok(Finished {
                status,
                written: join(writer)?,
                stdout: join(stdout)?.map_err(ClientError::Io)?,
                stderr: join(stderr)?.map_err(ClientError::Io)?,
            })
        })
    }

    fn supervise(
        &self,
        child: &mut Child,
        started: Instant,
        cancelled: &dyn Fn() -> bool,
    ) -> Result<ExitStatus, ClientError> {
        loop {
            let stop = match child.try_wait() {
                Ok(Some(status)) => return Ok(status),
                Ok(None) if cancelled() => ClientError::Cancelled,
                Ok(None) if started.elapsed() >= self.limits.deadline => ClientError::Timeout,
                Ok(None) => {
                    thread::sleep(POLL_INTERVAL);
                    continue;
                }
                Err(error) => ClientError::Io(error),
            };
            reap(child);
            return Err(stop);
        }
    }

    /// Magic, header length, header, one length per blob and the blobs.
    fn stdout_bound(&self) -> u64 {
        let framing = 8 + MAX_HEADER_BYTES as u64 + 8 * u64::from(MAX_RASTER_PAGES);
        framing.saturating_add(self.limits.pdf.max(self.limits.raster))
    }

    fn decode(&self, finished: Finished) -> Result<(RenderResponse, Vec<Vec<u8>>), ClientError> {
        let succeeded = finished.status.success();
        if !succeeded && finished.stderr.as_deref().is_some_and(has_memory_marker) {
            return Err(ClientError::MemoryLimit);
        }
        if finished.stderr.is_none() {
            return Err(ClientError::TooLarge("diagnostics are too large"));
        }
        let Some(stdout) = finished.stdout else {
            return Err(ClientError::TooLarge("response is too large"));
        };
        if !succeeded {
            // A broken request pipe would only hide the worker's own failure.
            return Err(ClientError::Crashed {
                code: finished.status.code(),
            });
        }
        finished.written.map_err(ClientError::Io)?;
        let bounds = ResponseBounds {
            pdf: self.limits.pdf,
            raster: self.limits.raster,
        };
        read_response(&mut stdout.as_slice(), &bounds).map_err(|error| match error {
            ProtocolError::TooLarge(reason) => ClientError::TooLarge(reason),
            malformed => ClientError::Protocol(malformed),
        })
    }
}

/// The response must be for this request and of the kind it asked for.
fn check_answers(request: &RenderRequest, response: &RenderResponse) -> Result<(), ProtocolError> {
    ensure(
        response.request_id == request.request_id,
        "wrong request id",
    )?;
    let matches = match (&request.operation, &response.outcome) {
        (_, ResponseOutcome::Failed { .. })
        | (Operation::Pdf { .. }, ResponseOutcome::Pdf { .. })
        | (Operation::Check, ResponseOutcome::Checked { .. }) => true,
        (
            Operation::Raster {
                first_page,
                last_page,
                ..
            },
            ResponseOutcome::Raster { pages, .. },
        ) => pages
            .iter()
            .all(|page| (*first_page..=*last_page).contains(&page.index)),
        _ => false,
    };
    ensure(matches, "response does not match the operation")
}

fn has_memory_marker(stderr: &[u8]) -> bool {
    stderr
        .windows(MEMORY_MARKER.len())
        .any(|window| window == MEMORY_MARKER.as_bytes())
}

/// Failures to kill or wait mean the child is already gone.
fn reap(child: &mut Child) {
    let _ = child.kill();
    let _ = child.wait();
}

fn write_frame(mut stdin: ChildStdin, frame: &[u8]) -> io::Result<()> {
    stdin.write_all(frame)?;
    stdin.flush()
}

/// `None` when the stream is longer than `bound`. Dropping the pipe then makes
/// further writes of the worker fail instead of blocking it.
fn read_bounded(reader: impl Read, bound: u64) -> io::Result<Option<Vec<u8>>> {
    let mut bytes = Vec::new();
    reader
        .take(bound.saturating_add(1))
        .read_to_end(&mut bytes)?;
    Ok((bytes.len() as u64 <= bound).then_some(bytes))
}

fn join<T>(handle: ScopedJoinHandle<'_, T>) -> Result<T, ClientError> {
    handle
        .join()
        .map_err(|_| ClientError::Io(io::Error::other("worker pipe thread panicked")))
}

impl fmt::Display for ClientError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Request(error) => write!(formatter, "invalid render request: {error}"),
            Self::Spawn(error) => {
                write!(
                    formatter,
                    "could not start the render worker: {}",
                    error.kind()
                )
            }
            Self::Io(error) => {
                write!(
                    formatter,
                    "render worker input/output failed: {}",
                    error.kind()
                )
            }
            Self::Timeout => formatter.write_str("render worker exceeded its deadline"),
            Self::Cancelled => formatter.write_str("rendering was cancelled"),
            Self::MemoryLimit => formatter.write_str("render worker exceeded its memory limit"),
            Self::Crashed { code: Some(code) } => {
                write!(formatter, "render worker failed with exit code {code}")
            }
            Self::Crashed { code: None } => formatter.write_str("render worker was terminated"),
            Self::Protocol(error) => write!(formatter, "invalid render response: {error}"),
            Self::TooLarge(reason) => write!(formatter, "render worker output: {reason}"),
        }
    }
}

impl std::error::Error for ClientError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Request(error) | Self::Protocol(error) => Some(error),
            Self::Spawn(error) | Self::Io(error) => Some(error),
            _ => None,
        }
    }
}
