//! The knowledgebase. Articles are files under the Business root, which the
//! owner sets before the first one is saved.

use wl_backend_api::{ArticleId, ArticleView, KnowledgeBackend, SaveArticle};

use super::*;

fn unknown_article() -> ArticleId {
    ArticleId(RecordId::from_bytes([0xee; 16]))
}

fn new_article(title: String) -> SaveArticle {
    SaveArticle {
        id: None,
        expected_revision: None,
        parent: None,
        title,
        body: "# Synthetic\n".into(),
    }
}

/// A saved article of the owner, under the Business root.
fn article(world: &World) -> ArticleView {
    world.business_root();
    let request = new_article(world.name());
    world
        .gui
        .save_article(&request)
        .expect("the owner saves an article")
}

pub(super) fn knowledge(op: OperationId, world: &World) -> Sample {
    use OperationId as Op;
    match op {
        Op::KbList => {
            world.business_root();
            let (page, error) = page_of_none();
            both(
                external(|b| b.list_articles(None, &PageRequest::default()).map(drop)),
                external(move |b| b.list_articles(None, &page).map(drop)),
                error,
            )
        }
        Op::KbGet => {
            let id = article(world).id;
            both(
                external(move |b| b.get_article(id).map(drop)),
                external(|b| b.get_article(unknown_article()).map(drop)),
                BackendError::NotFound,
            )
        }
        Op::KbSave => {
            world.business_root();
            let valid = new_article(world.name());
            let untitled = new_article(String::new());
            both(
                external(move |b| b.save_article(&valid).map(drop)),
                external(move |b| b.save_article(&untitled).map(drop)),
                missing(FieldId::KbTitle),
            )
        }
        Op::KbDelete => {
            // The article the success removes is gone for the refusal, which
            // therefore names another one.
            let gone = article(world);
            let kept = article(world);
            both(
                external(move |b| confirmed(|ex| b.delete_article(gone.id, gone.revision, ex))),
                external(move |b| {
                    b.delete_article(kept.id, kept.revision + NEVER_READ, Execution::DryRun)
                        .map(drop)
                }),
                BackendError::Conflict,
            )
        }
        _ => unreachable!("{op:?} is not a knowledgebase operation"),
    }
}
