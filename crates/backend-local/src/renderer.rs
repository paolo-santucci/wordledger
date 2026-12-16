//! The render port over the internal worker, one process per job (AD-08).

use std::path::{Path, PathBuf};

use wl_application::documents::{
    RenderFailure, RenderFileKind, RenderJob, RenderOperation, RenderOutcome, RenderOutput,
    RenderPort,
};
use wl_backend_api::{
    BackendError, CancelToken, PdfFormat, RasterPage, RenderDenial, RenderDiagnostic,
    RenderLimitKind, Result, Severity,
};
use wl_documents::VirtualPath;
use wl_documents::client::{ClientError, RenderClient};
use wl_documents::font;
use wl_documents::protocol::{
    self, Denial, Diagnostic, FailureClass, FileEntry, FileKind, LimitKind, Operation, PdfStandard,
    RenderRequest, ResponseOutcome,
};
use wl_domain::IdSource;
use wl_persistence::sha256_hex;
use wl_platform::RandomIdSource;

const WORKER: &str = "wordlegger-render-worker";

/// The worker shipped next to this executable.
pub(crate) fn installed_worker() -> PathBuf {
    let name = format!("{WORKER}{}", std::env::consts::EXE_SUFFIX);
    let Some(directory) = std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(PathBuf::from))
    else {
        // No relative fallback: a search path must not choose the program.
        return PathBuf::new();
    };
    let beside = directory.join(&name);
    if cfg!(debug_assertions)
        && !beside.is_file()
        && let Some(profile) = cargo_profile(&directory)
    {
        return profile.join(&name);
    }
    beside
}

/// The Cargo profile directory above a test executable: `<profile>/deps`, or
/// `<profile>/build/<package>/<hash>/out` in the newer layout.
fn cargo_profile(directory: &Path) -> Option<&Path> {
    if directory.ends_with("deps") {
        return directory.parent();
    }
    let build = directory.ancestors().nth(3)?;
    (directory.ends_with("out") && build.ends_with("build")).then(|| build.parent())?
}

pub(crate) struct WorkerRenderer {
    client: RenderClient,
}

impl WorkerRenderer {
    pub(crate) fn new(program: PathBuf) -> Self {
        Self {
            client: RenderClient::new(program),
        }
    }
}

impl RenderPort for WorkerRenderer {
    fn render(&self, job: &RenderJob, cancel: &CancelToken) -> Result<RenderOutput> {
        let request = request(job)?;
        let blobs: Vec<&[u8]> = job.files.iter().map(|file| &file.bytes[..]).collect();
        let cancelled = || cancel.is_cancelled();
        match self.client.render(&request, &blobs, &cancelled) {
            Ok(output) => answer(output.response, output.blobs),
            Err(ClientError::Cancelled) => Err(BackendError::Cancelled),
            Err(ClientError::Timeout) => Ok(exceeded(RenderLimitKind::Time)),
            Err(ClientError::MemoryLimit) => Ok(exceeded(RenderLimitKind::Memory)),
            Err(ClientError::TooLarge(_)) => Ok(exceeded(RenderLimitKind::Output)),
            Err(_) => Err(BackendError::RenderFailed),
        }
    }
}

fn virtual_path(path: &wl_backend_api::VirtualPath) -> Result<VirtualPath> {
    VirtualPath::new(path.0.clone()).map_err(|_| BackendError::RenderFailed)
}

/// A document uses the compiler's own fonts (AD-09): a job that carries a font,
/// by name or by content, is an unsafe entry and never reaches a worker.
fn refuse_fonts(job: &RenderJob) -> Result<()> {
    let carries_font = job
        .files
        .iter()
        .any(|file| font::is_font(&file.path.0, &file.bytes));
    if carries_font {
        return Err(BackendError::ImportUnsafeEntry);
    }
    Ok(())
}

fn request(job: &RenderJob) -> Result<RenderRequest> {
    refuse_fonts(job)?;
    let files = job
        .files
        .iter()
        .map(|file| {
            Ok(FileEntry {
                path: virtual_path(&file.path)?,
                kind: match file.kind {
                    RenderFileKind::Source => FileKind::Source,
                    RenderFileKind::Data => FileKind::Data,
                    RenderFileKind::Asset => FileKind::Asset,
                },
                len: file.bytes.len() as u64,
                sha256: sha256_hex(&file.bytes),
            })
        })
        .collect::<Result<_>>()?;
    Ok(RenderRequest {
        protocol: protocol::PROTOCOL_VERSION,
        request_id: RandomIdSource.next_id().to_string(),
        operation: operation(&job.operation),
        main: virtual_path(&job.main)?,
        files,
        today: job.today.to_string(),
        limits: protocol::WorkerLimits {
            memory_bytes: job.limits.memory_bytes,
            max_pages: job.limits.max_pages,
            max_output_bytes: job.limits.max_output_bytes,
            max_diagnostics: job.limits.max_diagnostics,
        },
    })
}

fn operation(operation: &RenderOperation) -> Operation {
    match operation {
        RenderOperation::Pdf {
            format,
            ident,
            timestamp,
        } => Operation::Pdf {
            standard: match format {
                PdfFormat::PdfA2u => PdfStandard::A2u,
                PdfFormat::Pdf => PdfStandard::Plain,
            },
            ident: ident.clone(),
            timestamp_unix: timestamp.unix_millis().div_euclid(1000),
        },
        RenderOperation::Raster {
            first_page,
            last_page,
            pixels_per_pt,
        } => Operation::Raster {
            first_page: *first_page,
            last_page: *last_page,
            pixels_per_pt: pixels_per_pt.clone(),
        },
        RenderOperation::Check => Operation::Check,
    }
}

fn answer(response: protocol::RenderResponse, blobs: Vec<Vec<u8>>) -> Result<RenderOutput> {
    let mut blobs = blobs.into_iter();
    let outcome = match response.outcome {
        ResponseOutcome::Pdf { page_count, .. } => RenderOutcome::Pdf {
            page_count,
            bytes: blobs.next().ok_or(BackendError::RenderFailed)?,
        },
        ResponseOutcome::Raster { page_count, pages } => RenderOutcome::Raster {
            page_count,
            pages: pages
                .into_iter()
                .zip(blobs)
                .map(|(page, rgba)| RasterPage {
                    index: page.index,
                    width: page.width,
                    height: page.height,
                    rgba,
                })
                .collect(),
        },
        ResponseOutcome::Checked { page_count } => RenderOutcome::Checked { page_count },
        ResponseOutcome::Failed { class, diagnostics } => RenderOutcome::Failed {
            failure: failure(class),
            diagnostics: diagnostics.into_iter().map(diagnostic).collect(),
        },
    };
    Ok(RenderOutput {
        compiler: response.compiler,
        fonts_sha256: response.fonts_sha256,
        outcome,
        warnings: response.warnings.into_iter().map(diagnostic).collect(),
    })
}

fn failure(class: FailureClass) -> RenderFailure {
    match class {
        FailureClass::Compile => RenderFailure::Compile,
        FailureClass::InvalidRequest => RenderFailure::InvalidRequest,
        FailureClass::Denied(denial) => RenderFailure::Denied(match denial {
            Denial::Plugin | Denial::Wasm => RenderDenial::Plugin,
            Denial::Package => RenderDenial::Package,
            Denial::Path => RenderDenial::Path,
        }),
        FailureClass::Limit(limit) => RenderFailure::Limit(match limit {
            LimitKind::Pages => RenderLimitKind::Pages,
            LimitKind::Output => RenderLimitKind::Output,
            LimitKind::Memory => RenderLimitKind::Memory,
        }),
    }
}

fn diagnostic(found: Diagnostic) -> RenderDiagnostic {
    RenderDiagnostic {
        severity: match found.severity {
            protocol::Severity::Error => Severity::Error,
            protocol::Severity::Warning => Severity::Warning,
        },
        path: found.path.map(|path| path.as_str().to_owned()),
        line: found.line,
        column: found.column,
        message: found.message,
    }
}

/// A limit the parent enforced, as the worker would have reported it. There is
/// no response, so no compiler to name.
fn exceeded(limit: RenderLimitKind) -> RenderOutput {
    RenderOutput {
        compiler: String::new(),
        fonts_sha256: String::new(),
        outcome: RenderOutcome::Failed {
            failure: RenderFailure::Limit(limit),
            diagnostics: Vec::new(),
        },
        warnings: Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use wl_application::documents::{RenderFile, WorkerLimits};
    use wl_domain::CivilDate;

    use super::*;

    fn job_with(path: &str, kind: RenderFileKind, bytes: &[u8]) -> RenderJob {
        let file = |path: &str, kind, bytes: &[u8]| RenderFile {
            path: wl_backend_api::VirtualPath(path.to_owned()),
            kind,
            bytes: Arc::from(bytes),
        };
        RenderJob {
            operation: RenderOperation::Check,
            main: wl_backend_api::VirtualPath("main.typ".to_owned()),
            files: vec![
                file("main.typ", RenderFileKind::Source, b"ok"),
                file(path, kind, bytes),
            ],
            today: CivilDate::new(2026, 12, 15).unwrap(),
            limits: WorkerLimits::default(),
        }
    }

    /// AD-09, FR-13: a request never carries a font, whatever it is called.
    /// The program does not exist, so only a refusal before the spawn gives
    /// this error.
    #[test]
    fn fr_tpl_02_a_job_with_a_font_is_refused_before_a_worker_starts() {
        let renderer = WorkerRenderer::new(PathBuf::from("/nonexistent/worker"));
        let sfnt: &[u8] = b"\0\x01\0\0\0\x01\0\x10\0\0\0\0OS/2\0\0\0\0\0\0\0\x1c\0\0\0\x04";
        let mut woff = b"wOFF".to_vec();
        woff.resize(44, 0);
        woff[13] = 1;
        let cases: [(&str, &[u8]); 4] = [
            ("a.ttf", b"x"),
            ("fonts/B.OTF", b"x"),
            ("logo.png", sfnt),
            ("logo.gif", woff.as_slice()),
        ];
        for (path, bytes) in cases {
            let job = job_with(path, RenderFileKind::Asset, bytes);
            let refused = renderer.render(&job, &CancelToken::default());
            assert_eq!(
                refused.map(drop),
                Err(BackendError::ImportUnsafeEntry),
                "{path}"
            );
        }
        let plain = job_with("logo.png", RenderFileKind::Asset, b"png");
        let spawned = renderer.render(&plain, &CancelToken::default());
        assert_eq!(spawned.map(drop), Err(BackendError::RenderFailed));
    }
}
