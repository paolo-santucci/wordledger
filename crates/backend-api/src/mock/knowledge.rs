//! The knowledgebase operations of the mock. The mock keeps no article: a
//! method checks the shared contract (a known article, its revision, the page)
//! and answers what a test queued, else `UNSUPPORTED`.

use super::*;

impl KnowledgeBackend for MockBackend {
    fn list_articles(
        &self,
        parent: Option<ArticleId>,
        page: &PageRequest,
    ) -> Result<Page<ArticleSummary>> {
        self.scripted_page("list_articles", page, &(parent, page))
    }

    fn save_article(&self, req: &SaveArticle) -> Result<ArticleView> {
        req.validate()?;
        if let (Some(id), Some(revision)) = (req.id, req.expected_revision) {
            self.at_revision(id.0, revision)?;
        }
        self.scripted("save_article", &(req,))
    }

    by_id! {
        fn get_article(id: ArticleId) -> ArticleView;
    }

    by_revision! {
        fn delete_article(id: ArticleId, expected_revision: i64, execution: Execution) -> Outcome<DeleteOutcome>;
    }
}

impl KnowledgeAdmin for MockBackend {
    fn resolve_conflict(
        &self,
        id: ArticleId,
        keep: Keep,
        expected_revision: i64,
    ) -> Result<ArticleView> {
        self.at_revision(id.0, expected_revision)?;
        self.scripted("resolve_conflict", &(id, keep, expected_revision))
    }

    fn attach(
        &self,
        id: ArticleId,
        file: &UserChosenPath,
        expected_revision: i64,
    ) -> Result<ArticleView> {
        self.at_revision(id.0, expected_revision)?;
        self.scripted("attach", &(id, file, expected_revision))
    }
}
