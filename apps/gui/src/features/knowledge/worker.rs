//! The knowledge requests, run on the worker thread. `KnowledgeAdmin`
//! (conflict resolution and attachments) is the owner's side of the records.

use wl_backend_api::{
    ArticleId, ArticleSummary, ArticleView, Execution, Keep, KnowledgeAdmin, KnowledgeBackend,
    Outcome, Plan, SaveArticle, UserChosenPath,
};

use crate::forms::pricing_editor::all_rows;
use crate::messages::Failure;

/// What the views ask for.
#[derive(Debug)]
pub enum Request {
    /// Every child of an article, or the top of the tree.
    Children(Option<ArticleId>),
    /// The article as it is on disk now: after a refused save, the file's text.
    Get(ArticleId),
    Save(SaveArticle),
    /// A dry run, or the confirmation of the plan shown.
    Delete {
        id: ArticleId,
        revision: i64,
        execution: Execution,
    },
    Resolve {
        id: ArticleId,
        keep: Keep,
        revision: i64,
    },
    Attach {
        id: ArticleId,
        file: UserChosenPath,
        revision: i64,
    },
}

/// What the backend answered.
#[derive(Debug)]
pub enum Reply {
    Children(Option<ArticleId>, Vec<ArticleSummary>),
    Article(Box<ArticleView>),
    Planned(Box<Plan>),
    /// The article and every article below it are gone.
    Deleted,
}

/// Whether the request only reads, which sends it to the read lane. A new
/// request that is not named here takes the write lane.
pub fn is_read(request: &Request) -> bool {
    matches!(request, Request::Children(_) | Request::Get(_))
}

pub fn handle(
    backend: &impl KnowledgeBackend,
    owner: &impl KnowledgeAdmin,
    request: Request,
) -> Result<Reply, Failure> {
    let article = |view| Reply::Article(Box::new(view));
    Ok(match request {
        Request::Children(parent) => {
            let rows = all_rows(|page| backend.list_articles(parent, page))?;
            Reply::Children(parent, rows)
        }
        Request::Get(id) => article(backend.get_article(id)?),
        Request::Save(request) => article(backend.save_article(&request)?),
        Request::Delete {
            id,
            revision,
            execution,
        } => match backend.delete_article(id, revision, execution)? {
            Outcome::Planned(plan) => Reply::Planned(Box::new(plan)),
            Outcome::Applied(_) => Reply::Deleted,
        },
        Request::Resolve { id, keep, revision } => {
            article(owner.resolve_conflict(id, keep, revision)?)
        }
        Request::Attach { id, file, revision } => article(owner.attach(id, &file, revision)?),
    })
}
