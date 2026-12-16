//! Compiles the request and produces what its operation asks for.

use typst::foundations::{Datetime, Duration, Smart};
use typst::layout::{Page, PagedDocument};
use typst_pdf::{PdfOptions, PdfStandards, Timestamp};
use wl_documents::font;
use wl_documents::framing::sha256_hex;
use wl_documents::protocol::{
    Denial, FailureClass, FileKind, LimitKind, MAX_RASTER_BYTES, Operation, PROTOCOL_VERSION,
    PageHeader, PdfStandard, RenderRequest, RenderResponse, ResponseOutcome, Severity,
    WorkerLimits, pixels_per_pt_thousandths,
};

use crate::report;
use crate::world::RequestWorld;

/// Kept in step with the exact `typst` pin of the workspace.
const COMPILER: &str = "typst 0.14.2";
/// The last second of the year 9999.
const MAX_TIMESTAMP: i64 = 253_402_300_799;
/// How every WebAssembly module starts.
const WASM_MAGIC: &[u8] = b"\0asm";

type Answer = (ResponseOutcome, Vec<Vec<u8>>);

pub fn answer(request: RenderRequest, blobs: Vec<Vec<u8>>) -> (RenderResponse, Vec<Vec<u8>>) {
    let max_diagnostics = usize::from(request.limits.max_diagnostics);
    let mut response = RenderResponse {
        protocol: PROTOCOL_VERSION,
        request_id: request.request_id.clone(),
        compiler: COMPILER.to_owned(),
        // Stands for "no fonts loaded" if the world cannot be built.
        fonts_sha256: sha256_hex(b""),
        outcome: ResponseOutcome::Checked { page_count: 0 },
        warnings: Vec::new(),
    };
    let refused = webassembly(&request, &blobs).or_else(|| fonts(&request, &blobs));
    let (outcome, output) = match refused {
        Some(refused) => refused,
        None => match RequestWorld::new(&request, blobs) {
            Ok(world) => {
                response.fonts_sha256 = world.fonts_sha256().to_owned();
                run(&world, &request, &mut response)
            }
            Err(reason) => failed(FailureClass::InvalidRequest, reason),
        },
    };
    response.outcome = outcome;
    response.warnings.truncate(max_diagnostics);
    if let ResponseOutcome::Failed { diagnostics, .. } = &mut response.outcome {
        diagnostics.truncate(max_diagnostics);
    }
    (response, output)
}

/// Refuses a request that carries WebAssembly, under whatever name.
fn webassembly(request: &RenderRequest, blobs: &[Vec<u8>]) -> Option<Answer> {
    let (file, _) = request
        .files
        .iter()
        .zip(blobs)
        .find(|(_, blob)| blob.starts_with(WASM_MAGIC))?;
    let mut refusal = report::plain(Severity::Error, "denied: wasm");
    refusal.path = Some(file.path.clone());
    let outcome = ResponseOutcome::Failed {
        class: FailureClass::Denied(Denial::Wasm),
        diagnostics: vec![refusal],
    };
    Some((outcome, Vec::new()))
}

/// Refuses a request that carries a font, by the kind it declares, by its name
/// or by its content: documents use the compiler's own fonts (AD-09). The wire
/// has no class for it, so it is an unusable request.
fn fonts(request: &RenderRequest, blobs: &[Vec<u8>]) -> Option<Answer> {
    let (file, _) = request.files.iter().zip(blobs).find(|(file, blob)| {
        file.kind == FileKind::Font || font::is_font(file.path.as_str(), blob)
    })?;
    let mut refusal = report::plain(Severity::Error, "denied: font");
    refusal.path = Some(file.path.clone());
    let outcome = ResponseOutcome::Failed {
        class: FailureClass::InvalidRequest,
        diagnostics: vec![refusal],
    };
    Some((outcome, Vec::new()))
}

/// Compiles, records the warnings and performs the operation.
fn run(world: &RequestWorld, request: &RenderRequest, response: &mut RenderResponse) -> Answer {
    let compiled = typst::compile::<PagedDocument>(world);
    response.warnings = compiled
        .warnings
        .iter()
        .map(|warning| report::diagnostic(world, warning))
        .collect();
    let document = match compiled.output {
        Ok(document) => document,
        Err(errors) => return rejected(world, &errors),
    };
    // Glyph warnings go first, so the cap never hides them.
    response
        .warnings
        .splice(0..0, report::missing_glyphs(&document));
    let page_count = u32::try_from(document.pages.len()).unwrap_or(u32::MAX);
    if page_count > request.limits.max_pages {
        return over_limit(LimitKind::Pages, "the document has too many pages");
    }
    match &request.operation {
        Operation::Check => (ResponseOutcome::Checked { page_count }, Vec::new()),
        Operation::Pdf {
            standard,
            ident,
            timestamp_unix,
        } => export_pdf(
            world,
            &document,
            *standard,
            ident,
            *timestamp_unix,
            request.limits,
        ),
        Operation::Raster {
            first_page,
            last_page,
            pixels_per_pt,
        } => rasterise(&document, (*first_page, *last_page), pixels_per_pt),
    }
}

fn export_pdf(
    world: &RequestWorld,
    document: &PagedDocument,
    standard: PdfStandard,
    ident: &str,
    timestamp_unix: i64,
    limits: WorkerLimits,
) -> Answer {
    let Some(timestamp) = utc(timestamp_unix) else {
        return failed(FailureClass::InvalidRequest, "invalid timestamp");
    };
    let standards = match standard {
        PdfStandard::A2u => PdfStandards::new(&[typst_pdf::PdfStandard::A_2u]),
        PdfStandard::Plain => Ok(PdfStandards::default()),
    };
    let Ok(standards) = standards else {
        return failed(FailureClass::Compile, "the PDF standard is not available");
    };
    let options = PdfOptions {
        ident: Smart::Custom(ident),
        timestamp: Some(timestamp),
        standards,
        ..PdfOptions::default()
    };
    match typst_pdf::pdf(document, &options) {
        Ok(pdf) if pdf.len() as u64 > limits.max_output_bytes => {
            over_limit(LimitKind::Output, "the PDF is too large")
        }
        Ok(pdf) => {
            let outcome = ResponseOutcome::Pdf {
                page_count: u32::try_from(document.pages.len()).unwrap_or(u32::MAX),
                sha256: sha256_hex(&pdf),
            };
            (outcome, vec![pdf])
        }
        Err(errors) => rejected(world, &errors),
    }
}

fn utc(timestamp_unix: i64) -> Option<Timestamp> {
    if !(0..=MAX_TIMESTAMP).contains(&timestamp_unix) {
        return None;
    }
    let epoch = Datetime::from_ymd_hms(1970, 1, 1, 0, 0, 0)?;
    let since_epoch = Duration::construct(timestamp_unix, 0, 0, 0, 0);
    Some(Timestamp::new_utc(epoch + since_epoch))
}

/// The pages of the range that exist, as RGBA8 images.
fn rasterise(document: &PagedDocument, range: (u32, u32), pixels_per_pt: &str) -> Answer {
    let Some(thousandths) = pixels_per_pt_thousandths(pixels_per_pt) else {
        return failed(FailureClass::InvalidRequest, "invalid pixels per point");
    };
    let scale = thousandths as f32 / 1000.0;
    let wanted: Vec<(u32, &Page)> = (1..)
        .zip(&document.pages)
        .filter(|(index, _)| (range.0..=range.1).contains(index))
        .collect();
    // Checked before drawing: an oversized image must never be allocated.
    let bytes = wanted.iter().fold(0_u64, |total, (_, page)| {
        total.saturating_add(raster_bytes(page, scale))
    });
    if bytes > MAX_RASTER_BYTES {
        return over_limit(LimitKind::Output, "the page images are too large");
    }
    let mut pages = Vec::new();
    let mut images = Vec::new();
    for (index, page) in wanted {
        let image = typst_render::render(page, scale);
        pages.push(PageHeader {
            index,
            width: image.width(),
            height: image.height(),
        });
        images.push(image.data().to_vec());
    }
    let page_count = u32::try_from(document.pages.len()).unwrap_or(u32::MAX);
    (ResponseOutcome::Raster { page_count, pages }, images)
}

/// The size of the image `typst_render::render` makes of the page.
fn raster_bytes(page: &Page, scale: f32) -> u64 {
    let size = page.frame.size();
    let pixels = |points: f64| u64::from((scale * points as f32).round().max(1.0) as u32);
    pixels(size.x.to_pt())
        .saturating_mul(pixels(size.y.to_pt()))
        .saturating_mul(4)
}

fn over_limit(limit: LimitKind, reason: &str) -> Answer {
    failed(FailureClass::Limit(limit), reason)
}

fn rejected(world: &RequestWorld, errors: &[typst::diag::SourceDiagnostic]) -> Answer {
    let outcome = ResponseOutcome::Failed {
        class: report::failure_class(errors),
        diagnostics: errors
            .iter()
            .map(|error| report::diagnostic(world, error))
            .collect(),
    };
    (outcome, Vec::new())
}

fn failed(class: FailureClass, reason: &str) -> Answer {
    let outcome = ResponseOutcome::Failed {
        class,
        diagnostics: vec![report::plain(Severity::Error, reason)],
    };
    (outcome, Vec::new())
}
