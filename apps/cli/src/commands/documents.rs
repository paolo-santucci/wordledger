//! Issued documents: reads, regeneration and the binary exports, which go to
//! stdout only (AD-18). No option takes a host path.

use wl_backend_api::{
    BackendError, CancelToken, DocumentBackend, DocumentQuery, IdempotencyKey, Language, PdfFormat,
    PreviewPages, PreviewRequest, PreviewSource, RecordId, RecordKind, RecordRef, Regenerate,
    RenditionId, SaveWhat, TemplateVersionId,
};

use crate::args::{Paging, Target, language, record_id};
use crate::commands::Answer;
use crate::exit::Failure;
use crate::output::{Format, Reply};

subcommands!(Documents {
    List(List) => DocumentList,
    Get(Target) => DocumentGet,
    /// Compare the stored bytes with their hashes.
    Verify(Target) => DocumentVerify,
    /// Write the pages as a Netpbm PAM stream to stdout, which must not be a
    /// terminal; with --format json, the page count, sizes and SHA-256 only.
    Preview(Preview) => DocumentPreview,
    /// A further rendition of the frozen facts; the original is kept.
    Regenerate(Again) => DocumentRegenerate,
    /// Write the stored PDF to stdout, which must not be a terminal.
    ExportPdf(Target) => DocumentExportPdf,
    /// Write the source bundle (ZIP) to stdout, which must not be a terminal.
    ExportBundle(Target) => DocumentExportBundle,
});

#[derive(Debug, clap::Args)]
pub struct List {
    /// Only the documents of one record, such as invoice:<id>.
    #[arg(long, value_name = "KIND:ID", value_parser = record)]
    record: Option<RecordRef>,
    #[command(flatten)]
    page: Paging,
}

/// The most pages one backend request renders.
const PAGES_PER_REQUEST: u32 = 8;
/// One pixel per point: 72 dots per inch.
const PIXELS_PER_PT: &str = "1";

#[derive(Debug, clap::Args)]
pub struct Preview {
    #[command(flatten)]
    target: Target,
    /// Only this page, counted from 1; without it, every page.
    #[arg(long, value_name = "N", value_parser = clap::value_parser!(u32).range(1..))]
    page: Option<u32>,
    /// it or en; without it, the language of the document.
    #[arg(long, value_parser = language)]
    language: Option<Language>,
}

/// The pages `preview` asks for, in as many requests as the backend needs.
pub fn preview_pages(
    backend: &dyn DocumentBackend,
    preview: &Preview,
) -> Result<PreviewPages, BackendError> {
    let id = RenditionId(preview.target.id);
    let language = match preview.language {
        Some(language) => language,
        None => backend.document_get(id)?.language,
    };
    let cancel = CancelToken::default();
    let ask = |first_page: u32, last_page: u32| {
        let request = PreviewRequest {
            source: PreviewSource::Rendition(id),
            doc_type: None,
            period: None,
            template: None,
            params: None,
            language,
            first_page,
            last_page,
            pixels_per_pt: PIXELS_PER_PT.to_owned(),
        };
        backend.document_preview(&request, &cancel)
    };
    if let Some(page) = preview.page {
        let shown = ask(page, page)?;
        // The document ends before the page asked for.
        return if shown.pages.is_empty() {
            Err(BackendError::InvalidValue)
        } else {
            Ok(shown)
        };
    }
    let mut all = ask(1, PAGES_PER_REQUEST)?;
    let wanted = usize::try_from(all.page_count).map_err(|_| BackendError::InvalidValue)?;
    while all.pages.len() < wanted {
        let first = u32::try_from(all.pages.len() + 1).map_err(|_| BackendError::InvalidValue)?;
        let more = ask(first, first + PAGES_PER_REQUEST - 1)?;
        // A backend that counts pages it does not return would never end.
        if more.pages.is_empty() {
            return Err(BackendError::RenderFailed);
        }
        all.pages.extend(more.pages);
    }
    Ok(all)
}

#[derive(Debug, clap::Args)]
pub struct Again {
    #[command(flatten)]
    target: Target,
    /// it or en; without it, the language of the original.
    #[arg(long, value_parser = language)]
    language: Option<wl_backend_api::Language>,
    /// The template version to render with.
    #[arg(long, value_name = "ID", value_parser = record_id)]
    template: Option<RecordId>,
    /// pdf or pdfa; without it, the format of the original.
    // The id of the global output option, which this one replaces here: after
    // `regenerate`, `--format` is the format of the archived file.
    #[arg(id = "format", long = "format", value_name = "pdf|pdfa", value_parser = archive_format)]
    format: Option<Format>,
    /// Makes a repeated regeneration return the first result.
    #[arg(long, value_name = "KEY")]
    key: String,
}

impl Again {
    fn request(&self) -> Regenerate {
        Regenerate {
            template: self.template.map(TemplateVersionId),
            language: self.language,
            // An output form given before `regenerate` asks for no format.
            format: match self.format {
                Some(Format::Pdf) => Some(PdfFormat::Pdf),
                Some(Format::Pdfa) => Some(PdfFormat::PdfA2u),
                _ => None,
            },
        }
    }
}

fn archive_format(text: &str) -> Result<Format, String> {
    match text {
        "pdf" => Ok(Format::Pdf),
        "pdfa" => Ok(Format::Pdfa),
        _ => Err("expected pdf or pdfa".to_owned()),
    }
}

/// Reads `<kind>:<id>`.
fn record(text: &str) -> Result<RecordRef, String> {
    let (kind, id) = text.split_once(':').ok_or("expected <kind>:<id>")?;
    let kind: RecordKind =
        serde_json::from_value(kind.into()).map_err(|_| "unknown record kind")?;
    Ok(RecordRef {
        kind,
        id: record_id(id)?,
        code: None,
        number: None,
    })
}

pub fn run<B: DocumentBackend>(backend: &B, action: Documents) -> Result<Answer<'_>, Failure> {
    let reply = match action {
        Documents::List(list) => {
            let query = DocumentQuery {
                record: list.record,
                page: list.page.request(),
                ..DocumentQuery::default()
            };
            Reply::of(&backend.document_list(&query)?)
        }
        Documents::Get(target) => Reply::of(&backend.document_get(RenditionId(target.id))?),
        Documents::Verify(target) => Reply::of(&backend.document_verify(RenditionId(target.id))?),
        Documents::Regenerate(again) => {
            let id = RenditionId(again.target.id);
            let request = again.request();
            let key = IdempotencyKey(again.key);
            let cancel = CancelToken::default();
            Reply::of(&backend.document_regenerate(id, &request, &key, &cancel)?)
        }
        Documents::Preview(preview) => return Ok(Answer::Pages { backend, preview }),
        Documents::ExportPdf(target) => return Ok(export(backend, target.id, SaveWhat::Pdf)),
        Documents::ExportBundle(target) => {
            return Ok(export(backend, target.id, SaveWhat::Bundle));
        }
    };
    reply.map(Answer::Reply)
}

fn export(backend: &dyn DocumentBackend, id: RecordId, what: SaveWhat) -> Answer<'_> {
    Answer::File {
        backend,
        id: RenditionId(id),
        what,
    }
}
