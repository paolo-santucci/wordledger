//! Reads of the template library. Every change of a template is made in the
//! graphical interface (AD-18).

use wl_backend_api::{DocumentType, TemplateBackend, TemplateQuery};

use crate::args::Paging;
use crate::exit::Failure;
use crate::output::Reply;

subcommands!(Templates {
    List(List) => TemplateList,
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
        Templates::Variables(variables) => {
            Reply::of(&backend.template_variables(variables.doc_type)?)
        }
    }
}
