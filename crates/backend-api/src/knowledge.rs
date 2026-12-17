//! The knowledgebase: Markdown articles kept as managed files (FR-69..FR-71).
//!
//! An article is a file under the managed folder of the Business root; the
//! backend parses its Markdown into [ArticleBlock]s so no adapter renders raw
//! text. Resolving an external edit and attaching a file are the graphical
//! interface's alone ([KnowledgeAdmin]); the command line and MCP read, save
//! and, for the command line, delete.

use serde::{Deserialize, Serialize};
use wl_domain::RecordId;

use crate::{
    BackendError, Execution, FieldError, FieldId, FieldReason, Fields, FileEntryId, Outcome, Page,
    PageRequest, Result, UserChosenPath,
};

/// Longest article title, in characters.
pub const MAX_ARTICLE_TITLE_CHARS: usize = 200;
/// Largest article body, in bytes: 1 MiB.
pub const MAX_ARTICLE_BODY_BYTES: usize = 1 << 20;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct ArticleId(pub RecordId);

/// Text inside a block. Nothing here is opened or run by the reader.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Inline {
    Text(String),
    Strong(String),
    Emphasis(String),
    Code(String),
    /// The target is shown and never opened automatically.
    Link {
        text: String,
        target: String,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ArticleBlock {
    Heading {
        level: u8,
        text: String,
    },
    Paragraph(Vec<Inline>),
    List {
        ordered: bool,
        items: Vec<Vec<Inline>>,
    },
    Code {
        text: String,
    },
    Quote(Vec<Inline>),
    Rule,
}

/// One row of the article tree.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ArticleSummary {
    pub id: ArticleId,
    pub revision: i64,
    pub parent: Option<ArticleId>,
    pub title: String,
    /// The file changed on disk since the last save.
    pub external_edit: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ArticleView {
    pub id: ArticleId,
    pub revision: i64,
    pub parent: Option<ArticleId>,
    pub title: String,
    /// The Markdown as stored.
    pub source: String,
    pub blocks: Vec<ArticleBlock>,
    /// Metadata only: the files themselves are read through the file registry.
    pub attachments: Vec<FileEntryId>,
    pub external_edit: bool,
}

/// Create an article, or change one: `id` and `expected_revision` go together.
/// `parent` is where the article sits; `None` is the top of the tree.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SaveArticle {
    #[serde(default)]
    pub id: Option<ArticleId>,
    #[serde(default)]
    pub expected_revision: Option<i64>,
    #[serde(default)]
    pub parent: Option<ArticleId>,
    pub title: String,
    pub body: String,
}

impl SaveArticle {
    /// The checks that need no stored record: the title is 1..=200 characters
    /// once trimmed and the body is at most 1 MiB. Whether the title is taken
    /// and whether the parent is a cycle are the service's.
    pub fn validate(&self) -> Result<()> {
        if self.id.is_some() != self.expected_revision.is_some() {
            return Err(BackendError::InvalidValue);
        }
        let refused = |field, reason| Err(BackendError::Validation(FieldError { field, reason }));
        if self.title.trim().is_empty() {
            return refused(FieldId::KbTitle, FieldReason::Required);
        }
        if self.title.chars().count() > MAX_ARTICLE_TITLE_CHARS {
            return refused(FieldId::KbTitle, FieldReason::TooLong);
        }
        if self.body.len() > MAX_ARTICLE_BODY_BYTES {
            return refused(FieldId::KbBody, FieldReason::TooLong);
        }
        Ok(())
    }
}

impl Fields for SaveArticle {
    fn fields(&self) -> Vec<FieldId> {
        crate::reported(
            &[FieldId::KbTitle, FieldId::KbBody],
            &[(self.parent.is_some(), FieldId::KbParent)],
        )
    }
}

/// What a confirmed deletion removed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct DeleteOutcome {
    pub id: ArticleId,
    /// Articles removed, the one named and every article below it.
    pub removed: u32,
}

/// Which version of an externally edited article stays.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Keep {
    /// The file on disk; the app's text is dropped.
    Disk,
    /// The app's text; the file is rewritten.
    App,
}

/// `OperationId::KbList`, `KbGet`, `KbSave` and `KbDelete`.
pub trait KnowledgeBackend {
    /// The children of `parent`, or the top of the tree.
    fn list_articles(
        &self,
        parent: Option<ArticleId>,
        page: &PageRequest,
    ) -> Result<Page<ArticleSummary>>;
    fn get_article(&self, id: ArticleId) -> Result<ArticleView>;
    /// `KB_EXTERNAL_EDIT` when the file on disk is not the one last saved:
    /// the file is never overwritten. `KB_TITLE_TAKEN` for a sibling with the
    /// same folded title.
    fn save_article(&self, req: &SaveArticle) -> Result<ArticleView>;
    /// `Execution::DryRun` returns the plan; `Confirm` deletes.
    fn delete_article(
        &self,
        id: ArticleId,
        expected_revision: i64,
        execution: Execution,
    ) -> Result<Outcome<DeleteOutcome>>;
}

/// The knowledgebase operations only the graphical interface performs.
pub trait KnowledgeAdmin {
    /// `OperationId::KbResolveConflict`
    fn resolve_conflict(
        &self,
        id: ArticleId,
        keep: Keep,
        expected_revision: i64,
    ) -> Result<ArticleView>;
    /// `OperationId::KbAttach`: registers the chosen file as an attachment.
    fn attach(
        &self,
        id: ArticleId,
        file: &UserChosenPath,
        expected_revision: i64,
    ) -> Result<ArticleView>;
}
