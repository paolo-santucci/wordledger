//! `kb`: knowledgebase articles. Resolving an external edit and attaching a
//! file are the owner's, in the graphical interface; deleting needs the plan.

use wl_backend_api::{ArticleId, KnowledgeBackend, RecordId, SaveArticle};

use crate::args::{ConfirmedRevised, InputFile, Paging, Target, record_id};
use crate::exit::Failure;
use crate::output::Reply;

#[derive(Debug, clap::Args)]
pub struct Kb {
    #[command(subcommand)]
    action: Articles,
}

subcommands!(Articles {
    /// The articles below one article, or at the top of the tree.
    List(List) => KbList,
    Get(Target) => KbGet,
    /// Create an article, or change one: its id and revision go together.
    Save(InputFile) => KbSave,
    /// An article and every article below it.
    Delete(ConfirmedRevised) => KbDelete,
});

#[derive(Debug, clap::Args)]
pub struct List {
    #[arg(long, value_name = "ID", value_parser = record_id)]
    parent: Option<RecordId>,
    #[command(flatten)]
    page: Paging,
}

pub fn run<B: KnowledgeBackend>(backend: &B, kb: Kb) -> Result<Reply, Failure> {
    match kb.action {
        Articles::List(list) => {
            let parent = list.parent.map(ArticleId);
            Reply::of(&backend.list_articles(parent, &list.page.request())?)
        }
        Articles::Get(target) => Reply::of(&backend.get_article(ArticleId(target.id))?),
        Articles::Save(input) => {
            let request: SaveArticle = input.load(|bytes| serde_json::from_slice(bytes))?;
            Reply::of(&backend.save_article(&request)?)
        }
        Articles::Delete(delete) => {
            let record = delete.record;
            let id = ArticleId(record.target.id);
            let execution = delete.confirmation.execution();
            Reply::of(&backend.delete_article(id, record.expected_revision, execution)?)
        }
    }
}
