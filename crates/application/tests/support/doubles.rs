//! Doubles of the render, validation and content ports, for every application
//! test. Include with `#[path = "support/doubles.rs"] mod doubles;`.

#![allow(dead_code, reason = "each test target uses its own part")]

use std::collections::{BTreeMap, VecDeque};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use wl_application::documents::{
    BlobRef, BlobState, BlobStore, RenderFailure, RenderFile, RenderFileKind, RenderJob,
    RenderOperation, RenderOutcome, RenderOutput, RenderPort, ValidationOutcome, ValidationReport,
    ValidatorPort, WorkerLimits,
};
use wl_backend_api::{
    BackendError, BlobHash, CancelToken, PdfFormat, RasterPage, Result, UnavailableValidator,
    ValidatorState, ValidatorStatus, VirtualPath,
};
use wl_domain::{CivilDate, UtcTimestamp};

/// What the next render does.
#[derive(Debug, Clone)]
pub enum Step {
    /// Succeeds with this many pages, whatever the job asks for.
    Pages(u32),
    Failure(RenderFailure),
    /// Waits, honouring cancellation, then succeeds with one page.
    Delay(Duration),
}

/// Answers jobs from a script, in order, and keeps them.
pub struct ScriptedRenderer {
    steps: Mutex<VecDeque<Step>>,
    jobs: Mutex<Vec<RenderJob>>,
}

impl ScriptedRenderer {
    pub fn new(steps: impl IntoIterator<Item = Step>) -> Self {
        Self {
            steps: Mutex::new(steps.into_iter().collect()),
            jobs: Mutex::new(Vec::new()),
        }
    }

    /// The jobs received so far.
    pub fn jobs(&self) -> Vec<RenderJob> {
        self.jobs.lock().unwrap().clone()
    }
}

impl RenderPort for ScriptedRenderer {
    fn render(&self, job: &RenderJob, cancel: &CancelToken) -> Result<RenderOutput> {
        self.jobs.lock().unwrap().push(job.clone());
        let step = self.steps.lock().unwrap().pop_front();
        let outcome = match step.expect("a scripted step for every render") {
            Step::Pages(pages) => succeeded(&job.operation, pages),
            Step::Failure(failure) => RenderOutcome::Failed {
                failure,
                diagnostics: Vec::new(),
            },
            Step::Delay(delay) => {
                wait(delay, cancel)?;
                succeeded(&job.operation, 1)
            }
        };
        Ok(RenderOutput {
            compiler: "scripted".to_owned(),
            fonts_sha256: fake_sha256(b"fonts"),
            outcome,
            warnings: Vec::new(),
        })
    }
}

fn wait(delay: Duration, cancel: &CancelToken) -> Result<()> {
    let started = Instant::now();
    while !cancel.is_cancelled() {
        if started.elapsed() >= delay {
            return Ok(());
        }
        thread::sleep(Duration::from_millis(1));
    }
    Err(BackendError::Cancelled)
}

fn succeeded(operation: &RenderOperation, page_count: u32) -> RenderOutcome {
    match operation {
        RenderOperation::Pdf { ident, .. } => RenderOutcome::Pdf {
            page_count,
            bytes: format!("%PDF- {ident} {page_count}").into_bytes(),
        },
        RenderOperation::Raster { .. } => RenderOutcome::Raster {
            page_count,
            pages: (1..=page_count).map(blank_page).collect(),
        },
        RenderOperation::Check => RenderOutcome::Checked { page_count },
    }
}

fn blank_page(index: u32) -> RasterPage {
    RasterPage {
        index,
        width: 1,
        height: 1,
        rgba: vec![0; 4],
    }
}

/// A one-page raster job over an empty source.
pub fn job() -> RenderJob {
    let main = VirtualPath("main.typ".to_owned());
    RenderJob {
        operation: RenderOperation::Raster {
            first_page: 1,
            last_page: 8,
            pixels_per_pt: "1".to_owned(),
        },
        main: main.clone(),
        files: vec![RenderFile {
            path: main,
            kind: RenderFileKind::Source,
            bytes: Arc::from(Vec::new()),
        }],
        today: CivilDate::parse("2026-01-02").unwrap(),
        limits: WorkerLimits::default(),
    }
}

/// A PDF job of the given format.
pub fn pdf_job(format: PdfFormat) -> RenderJob {
    RenderJob {
        operation: RenderOperation::Pdf {
            format,
            ident: fake_sha256(b"snapshot"),
            timestamp: UtcTimestamp::from_unix_millis(0).unwrap(),
        },
        ..job()
    }
}

fn report() -> ValidationReport {
    ValidationReport {
        tool: "double".to_owned(),
        version: "1".to_owned(),
        profile: "PDF/A-2U".to_owned(),
        report: b"{}".to_vec(),
    }
}

fn ready() -> ValidatorStatus {
    ValidatorStatus {
        state: ValidatorState::Ready,
        executable_display: Some("double".to_owned()),
        version: Some("1".to_owned()),
    }
}

pub struct PassingValidator;

impl ValidatorPort for PassingValidator {
    fn validate(&self, _: &[u8], _: &CancelToken) -> ValidationOutcome {
        ValidationOutcome::Passed(report())
    }

    fn status(&self) -> ValidatorStatus {
        ready()
    }
}

pub struct FailingValidator;

impl ValidatorPort for FailingValidator {
    fn validate(&self, _: &[u8], _: &CancelToken) -> ValidationOutcome {
        ValidationOutcome::Failed(report())
    }

    fn status(&self) -> ValidatorStatus {
        ready()
    }
}

/// No validator is configured.
pub struct NoValidator;

impl ValidatorPort for NoValidator {
    fn validate(&self, _: &[u8], _: &CancelToken) -> ValidationOutcome {
        ValidationOutcome::Unavailable(UnavailableValidator::NotConfigured)
    }

    fn status(&self) -> ValidatorStatus {
        ValidatorStatus {
            state: ValidatorState::Unavailable(UnavailableValidator::NotConfigured),
            executable_display: None,
            version: None,
        }
    }
}

/// 64 hex digits that depend on the content. It is **not** SHA-256: it only
/// names blobs apart without a hashing dependency.
pub fn fake_sha256(bytes: &[u8]) -> String {
    (0..4u64)
        .map(|lane| {
            let seed = 0xcbf2_9ce4_8422_2325_u64 ^ lane;
            let digest = bytes.iter().fold(seed, |hash, byte| {
                (hash ^ u64::from(*byte)).wrapping_mul(0x0100_0000_01b3)
            });
            format!("{digest:016x}")
        })
        .collect()
}

/// A content store in memory. Every blob counts as stored at `stored_at`.
pub struct MemoryBlobStore {
    pub stored_at: UtcTimestamp,
    blobs: Mutex<BTreeMap<String, Vec<u8>>>,
}

impl Default for MemoryBlobStore {
    fn default() -> Self {
        Self {
            stored_at: UtcTimestamp::from_unix_millis(0).unwrap(),
            blobs: Mutex::default(),
        }
    }
}

impl MemoryBlobStore {
    /// Replaces the content of a blob, as damage on disk would.
    pub fn alter(&self, sha256: &str, bytes: &[u8]) {
        self.blobs
            .lock()
            .unwrap()
            .insert(sha256.to_owned(), bytes.to_vec());
    }

    pub fn len(&self) -> usize {
        self.blobs.lock().unwrap().len()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

impl BlobStore for MemoryBlobStore {
    fn put(&self, bytes: &[u8]) -> Result<BlobRef> {
        let sha256 = fake_sha256(bytes);
        let mut blobs = self.blobs.lock().unwrap();
        let stored = blobs
            .entry(sha256.clone())
            .or_insert_with(|| bytes.to_vec());
        if stored != bytes {
            return Err(integrity(&sha256));
        }
        Ok(BlobRef {
            sha256,
            byte_len: bytes.len() as u64,
        })
    }

    fn get(&self, sha256: &str) -> Result<Vec<u8>> {
        let blobs = self.blobs.lock().unwrap();
        blobs
            .get(sha256)
            .filter(|bytes| fake_sha256(bytes) == sha256)
            .cloned()
            .ok_or_else(|| integrity(sha256))
    }

    fn state(&self, sha256: &str) -> Result<BlobState> {
        Ok(match self.blobs.lock().unwrap().get(sha256) {
            None => BlobState::Missing,
            Some(bytes) if fake_sha256(bytes) == sha256 => BlobState::Present,
            Some(_) => BlobState::Altered,
        })
    }

    fn stored_before(&self, cutoff: UtcTimestamp) -> Result<Vec<BlobRef>> {
        let blobs = self.blobs.lock().unwrap();
        let old = (self.stored_at < cutoff).then(|| blobs.iter());
        Ok(old
            .into_iter()
            .flatten()
            .map(|(sha256, bytes)| BlobRef {
                sha256: sha256.clone(),
                byte_len: bytes.len() as u64,
            })
            .collect())
    }

    fn remove(&self, sha256: &str) -> Result<()> {
        self.blobs.lock().unwrap().remove(sha256);
        Ok(())
    }
}

fn integrity(sha256: &str) -> BackendError {
    BlobHash::from_hex(sha256).map_or(BackendError::InvalidValue, BackendError::BlobIntegrity)
}
