//! Reads of the template library. Every change of a template is made in the
//! graphical interface (AD-18).

use wl_backend_api::{
    ClientId, DocumentType, Language, RecordId, TemplateBackend, TemplateId, TemplateQuery,
};

use crate::args::{Paging, Target, language, record_id};
use crate::exit::Failure;
use crate::output::Reply;

subcommands!(Templates {
    List(List) => TemplateList,
    Get(Target) => TemplateGet,
    /// The template a document type and client would use today.
    Resolve(Resolve) => TemplateResolve,
    /// The variables a template of a document type can read.
    Variables(Variables) => TemplateVariables,
});

#[derive(Debug, clap::Args)]
pub struct List {
    #[command(flatten)]
    page: Paging,
}

#[derive(Debug, clap::Args)]
pub struct Variables {
    /// Such as invoice or credit_note.
    #[arg(value_name = "TYPE", value_parser = document_type)]
    doc_type: DocumentType,
}

#[derive(Debug, clap::Args)]
pub struct Resolve {
    /// Such as invoice or credit_note.
    #[arg(long = "type", value_name = "TYPE", value_parser = document_type)]
    doc_type: DocumentType,
    /// The client whose default applies first.
    #[arg(long, value_name = "ID", value_parser = record_id)]
    client: Option<RecordId>,
    /// it or en; it when absent.
    #[arg(long, value_parser = language)]
    language: Option<Language>,
}

fn document_type(text: &str) -> Result<DocumentType, serde_json::Error> {
    serde_json::from_value(text.into())
}

pub fn run<B: TemplateBackend>(backend: &B, action: Templates) -> Result<Reply, Failure> {
    match action {
        Templates::List(list) => {
            let query = TemplateQuery {
                doc_type: None,
                page: list.page.request(),
            };
            Reply::of(&backend.template_list(&query)?)
        }
        Templates::Get(target) => Reply::of(&backend.template_get(TemplateId(target.id))?),
        Templates::Resolve(resolve) => {
            let client = resolve.client.map(ClientId);
            let language = resolve.language.unwrap_or_default();
            Reply::of(&backend.template_resolve(resolve.doc_type, client, language)?)
        }
        Templates::Variables(variables) => {
            Reply::of(&backend.template_variables(variables.doc_type)?)
        }
    }
}
