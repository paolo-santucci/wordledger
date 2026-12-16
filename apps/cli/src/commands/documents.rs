//! Issued documents: reads, regeneration and the binary exports, which go to
//! stdout only (AD-18). No option takes a host path.

use wl_backend_api::{
    CancelToken, DocumentBackend, DocumentQuery, IdempotencyKey, PdfFormat, RecordId, RecordKind,
    RecordRef, Regenerate, RenditionId, SaveWhat, TemplateVersionId,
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
