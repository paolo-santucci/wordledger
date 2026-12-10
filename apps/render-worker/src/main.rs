//! Internal, headless Typst smoke worker.
//!
//! Reads one bounded, versioned JSON request from standard input and writes a
//! regular PDF to standard output. The compiler world is virtual: the only
//! readable sources are the embedded smoke template and a JSON snapshot built
//! from the validated request. Fonts come from the pinned `typst-assets`
//! bundle, never from the host.

use std::io::{Read, Write};
use std::process::ExitCode;

use typst::{
    Library, LibraryExt, World,
    diag::{FileError, FileResult, SourceDiagnostic},
    foundations::{Bytes, Datetime},
    layout::PagedDocument,
    syntax::{FileId, Source, VirtualPath},
    text::{Font, FontBook},
    utils::LazyHash,
};
use wl_documents::{MAX_REQUEST_BYTES, SCHEMA_VERSION, SmokeRequest, validate_pdf};

/// Embedded, read-only smoke template.
const MAIN_SOURCE: &str = include_str!("../../../templates/smoke/main.typ");
/// Virtual path of the embedded template.
const MAIN_PATH: &str = "main.typ";
/// Virtual path of the request snapshot exposed to the template.
const DATA_PATH: &str = "data.json";

const EXIT_INVALID_REQUEST: u8 = wl_documents::exit_code::INVALID_REQUEST as u8;
const EXIT_RENDER_FAILED: u8 = wl_documents::exit_code::RENDER_FAILED as u8;
const EXIT_OUTPUT_FAILED: u8 = wl_documents::exit_code::OUTPUT_FAILED as u8;

/// Compiler world backed only by in-memory virtual files.
struct MemoryWorld {
    library: LazyHash<Library>,
    book: LazyHash<FontBook>,
    fonts: Vec<Font>,
    main: Source,
    data: Bytes,
    data_id: FileId,
}

impl MemoryWorld {
    fn new(request_json: Vec<u8>) -> Self {
        let fonts: Vec<Font> = typst_assets::fonts()
            .flat_map(|bytes| Font::iter(Bytes::new(bytes)))
            .collect();
        let book = FontBook::from_fonts(&fonts);
        let main = Source::new(
            FileId::new(None, VirtualPath::new(MAIN_PATH)),
            MAIN_SOURCE.to_owned(),
        );
        Self {
            library: LazyHash::new(Library::default()),
            book: LazyHash::new(book),
            fonts,
            main,
            data: Bytes::new(request_json),
            data_id: FileId::new(None, VirtualPath::new(DATA_PATH)),
        }
    }
}

impl World for MemoryWorld {
    fn library(&self) -> &LazyHash<Library> {
        &self.library
    }

    fn book(&self) -> &LazyHash<FontBook> {
        &self.book
    }

    fn main(&self) -> FileId {
        self.main.id()
    }

    fn source(&self, id: FileId) -> FileResult<Source> {
        if id == self.main.id() {
            Ok(self.main.clone())
        } else {
            Err(FileError::AccessDenied)
        }
    }

    fn file(&self, id: FileId) -> FileResult<Bytes> {
        if id == self.main.id() {
            Ok(Bytes::from_string(self.main.text().to_owned()))
        } else if id == self.data_id {
            Ok(self.data.clone())
        } else {
            Err(FileError::AccessDenied)
        }
    }

    fn font(&self, index: usize) -> Option<Font> {
        self.fonts.get(index).cloned()
    }

    fn today(&self, _offset: Option<i64>) -> Option<Datetime> {
        // Snapshot-controlled time; the smoke template must not depend on the
        // host clock.
        None
    }
}

fn render(request: &SmokeRequest) -> Result<Vec<u8>, String> {
    request
        .validate()
        .map_err(|error| format!("invalid request: {error}"))?;
    let data =
        serde_json::to_vec(request).map_err(|_| "could not encode the request".to_owned())?;
    let world = MemoryWorld::new(data);
    let compiled = typst::compile::<PagedDocument>(&world);
    let document = compiled
        .output
        .map_err(|errors| format_errors("typst compilation failed", &errors))?;
    let options = typst_pdf::PdfOptions::default();
    let pdf = typst_pdf::pdf(&document, &options)
        .map_err(|errors| format_errors("typst PDF export failed", &errors))?;
    validate_pdf(&pdf).map_err(|error| format!("exporter produced an invalid PDF: {error}"))?;
    Ok(pdf)
}

fn format_errors(context: &str, errors: &[SourceDiagnostic]) -> String {
    let mut message = String::from(context);
    if let Some(first) = errors.first() {
        message.push_str(": ");
        message.extend(first.message.as_str().chars().take(256));
    }
    message
}

fn run() -> Result<Vec<u8>, (u8, String)> {
    let mut input = Vec::new();
    std::io::stdin()
        .lock()
        .take(MAX_REQUEST_BYTES as u64 + 1)
        .read_to_end(&mut input)
        .map_err(|_| {
            (
                EXIT_INVALID_REQUEST,
                "could not read the request from standard input".to_owned(),
            )
        })?;
    if input.len() > MAX_REQUEST_BYTES {
        return Err((
            EXIT_INVALID_REQUEST,
            format!("request exceeds the {MAX_REQUEST_BYTES}-byte limit"),
        ));
    }
    let request: SmokeRequest = serde_json::from_slice(&input).map_err(|_| {
        (
            EXIT_INVALID_REQUEST,
            "request is not valid smoke-request JSON".to_owned(),
        )
    })?;
    if request.schema_version != SCHEMA_VERSION {
        return Err((
            EXIT_INVALID_REQUEST,
            format!("unsupported schema version: {}", request.schema_version),
        ));
    }
    request
        .validate()
        .map_err(|error| (EXIT_INVALID_REQUEST, error.to_string()))?;
    render(&request).map_err(|message| (EXIT_RENDER_FAILED, message))
}

fn main() -> ExitCode {
    match run() {
        Ok(pdf) => {
            let mut stdout = std::io::stdout().lock();
            match stdout.write_all(&pdf).and_then(|()| stdout.flush()) {
                Ok(()) => ExitCode::SUCCESS,
                Err(_) => ExitCode::from(EXIT_OUTPUT_FAILED),
            }
        }
        Err((code, message)) => {
            let _ = writeln!(std::io::stderr(), "{message}");
            ExitCode::from(code)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Mutex, MutexGuard};

    /// Typst compilation is memory-heavy; keep unit tests predictable.
    static TEST_SLOT: Mutex<()> = Mutex::new(());

    fn slot() -> MutexGuard<'static, ()> {
        TEST_SLOT
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    fn sample() -> SmokeRequest {
        SmokeRequest::new("Synthetic document")
    }

    fn collect_text(frame: &typst::layout::Frame, out: &mut String) {
        for (_, item) in frame.items() {
            match item {
                typst::layout::FrameItem::Group(group) => collect_text(&group.frame, out),
                typst::layout::FrameItem::Text(run) => out.push_str(run.text.as_str()),
                _ => {}
            }
        }
    }

    #[test]
    fn compiled_content_contains_the_request_label() {
        let _slot = slot();
        let request = SmokeRequest::new("Synthetic content marker");
        let world = MemoryWorld::new(serde_json::to_vec(&request).expect("request encodes"));
        let document = typst::compile::<PagedDocument>(&world)
            .output
            .expect("smoke document must compile");
        assert_eq!(document.pages.len(), 1, "smoke template should be one page");

        let mut text = String::new();
        for page in &document.pages {
            collect_text(&page.frame, &mut text);
        }
        assert!(
            text.contains("Synthetic content marker"),
            "label missing from compiled page text: {text}"
        );
        assert!(
            text.contains("Technical document preview"),
            "preview notice missing from compiled page text: {text}"
        );
    }

    #[test]
    fn renders_a_wellformed_pdf_with_bundled_fonts() {
        let _slot = slot();
        let world = MemoryWorld::new(b"{}".to_vec());
        assert!(!world.fonts.is_empty(), "bundled fonts were not loaded");

        let pdf = render(&sample()).expect("smoke document must render");
        assert!(pdf.starts_with(b"%PDF-"));
        assert!(pdf.windows(5).any(|window| window == b"%%EOF"));
        assert!(pdf.windows(9).any(|window| window == b"startxref"));
        assert!(
            pdf.len() > 1024,
            "suspiciously small PDF: {} bytes",
            pdf.len()
        );
    }

    #[test]
    fn denies_files_outside_the_virtual_bundle() {
        let _slot = slot();
        let world = MemoryWorld::new(b"{}".to_vec());

        let relative = FileId::new(None, VirtualPath::new("secret.txt"));
        assert!(matches!(world.file(relative), Err(FileError::AccessDenied)));
        assert!(matches!(
            world.source(relative),
            Err(FileError::AccessDenied)
        ));

        let absolute = FileId::new(None, VirtualPath::new("/etc/passwd"));
        assert!(matches!(world.file(absolute), Err(FileError::AccessDenied)));
        assert!(matches!(
            world.source(absolute),
            Err(FileError::AccessDenied)
        ));

        assert!(world.file(world.main.id()).is_ok());
        assert!(world.source(world.main.id()).is_ok());
        assert!(world.file(world.data_id).is_ok());
    }

    #[test]
    fn rejects_incompatible_requests() {
        let _slot = slot();
        let too_long = SmokeRequest {
            schema_version: SCHEMA_VERSION,
            label: "x".repeat(201),
        };
        assert!(render(&too_long).is_err());

        let wrong_version = SmokeRequest {
            schema_version: SCHEMA_VERSION + 1,
            label: "x".to_owned(),
        };
        assert!(render(&wrong_version).is_err());
    }

    #[test]
    fn label_changes_the_document_bytes() {
        let _slot = slot();
        let alpha = render(&SmokeRequest::new("Alpha")).expect("alpha document must render");
        let beta = render(&SmokeRequest::new("Beta")).expect("beta document must render");
        assert_ne!(alpha, beta);
    }
}
