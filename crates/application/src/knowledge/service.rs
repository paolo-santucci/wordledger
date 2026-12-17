//! The knowledgebase service (FR-69..FR-71): articles are Markdown files under
//! `Knowledgebase/` of the Business root, kept through the managed-file port.
//!
//! The service owns what makes a save valid: the folded-title rule among
//! siblings, the refusal of a cycle, the revision check and, above all, the
//! external-edit check. A save compares the file on disk with the hash stored at
//! the last save; if they differ, nothing is written and both texts are returned
//! so the owner can choose. One audit row commits with each write.
//!
//! A save writes the file and then the row. If the row is refused after the file
//! was written (a revision race between the check and the write), the next save
//! reports an external edit rather than losing text: the disk is never
//! overwritten without its hash being known.

use wl_backend_api::{
    ArticleBlock, ArticleId, ArticleSummary, ArticleView, BackendError, Consequence,
    ConsequenceCode, DeleteOutcome, Execution, FileEntryId, MAX_ARTICLE_BODY_BYTES, OperationId,
    Outcome, Page, PageRequest, Plan, PlanToken, PlannedRecord, RecordKind, Result, RuleViolation,
    SaveArticle,
};
use wl_domain::files::RelPath;
use wl_domain::{Clock, IdSource};

use super::{
    ArticleFiles, ArticleRecord, ArticleStore, MarkdownParser, StoredArticle, WriteOutcome,
};
use crate::views::fold_name;
use crate::{AuditAction, AuditActor, AuditEntry, AuditSubject, Fingerprinter};

const FOLDER: &str = "Knowledgebase";
/// A subtree larger than this is refused rather than walked.
const MAX_SUBTREE: usize = 10_000;

/// A save that was not made because the file changed on disk.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExternalEdit {
    pub id: ArticleId,
    /// The file as it is on disk; `None` if it is gone.
    pub disk_text: Option<String>,
    /// The text the caller tried to save.
    pub app_text: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SaveOutcome {
    Saved(ArticleView),
    /// `KB_EXTERNAL_EDIT`: the file on disk is untouched.
    ExternalEdit(ExternalEdit),
}

impl SaveOutcome {
    /// The article, or the contract error for an adapter that cannot show both
    /// versions.
    pub fn into_result(self) -> Result<ArticleView> {
        match self {
            Self::Saved(view) => Ok(view),
            Self::ExternalEdit(_) => Err(BackendError::KbExternalEdit),
        }
    }
}

pub struct KnowledgeService<'a, F: Fingerprinter> {
    pub store: &'a dyn ArticleStore,
    pub files: &'a dyn ArticleFiles,
    pub parser: &'a dyn MarkdownParser,
    pub fingerprinter: &'a F,
    pub clock: &'a dyn Clock,
    pub ids: &'a dyn IdSource,
    pub actor: AuditActor,
}

impl<F: Fingerprinter> KnowledgeService<'_, F> {
    pub fn list(
        &self,
        parent: Option<ArticleId>,
        page: &PageRequest,
    ) -> Result<Page<ArticleSummary>> {
        let children = self.store.children(parent, page)?;
        let mut rows = Vec::with_capacity(children.rows.len());
        for stored in &children.rows {
            rows.push(ArticleSummary {
                id: stored.id,
                revision: stored.revision,
                parent: stored.record.parent,
                title: stored.record.title.clone(),
                external_edit: self.edited_on_disk(stored)?,
            });
        }
        Ok(Page {
            rows,
            next: children.next,
            total: children.total,
        })
    }

    /// The article as it is on disk now, parsed; `external_edit` says whether
    /// that differs from the last save.
    pub fn get(&self, id: ArticleId) -> Result<ArticleView> {
        let stored = self.store.get(id)?;
        let source = decode(self.files.read(&stored.record.file)?)?;
        let external_edit = self.edited_on_disk(&stored)?;
        self.view(&stored, source, external_edit)
    }

    pub fn save(&self, request: &SaveArticle) -> Result<SaveOutcome> {
        request.validate()?;
        if let Some(parent) = request.parent {
            self.store.get(parent)?;
        }
        match (request.id, request.expected_revision) {
            (None, None) => self.create(request).map(SaveOutcome::Saved),
            (Some(id), Some(revision)) => self.update(request, id, revision),
            _ => Err(BackendError::InvalidValue),
        }
    }

    /// Registers an existing file entry as an attachment of the article.
    pub fn attach(
        &self,
        id: ArticleId,
        file: FileEntryId,
        expected_revision: i64,
    ) -> Result<ArticleView> {
        let audit = self.audit(OperationId::KbAttach, id);
        self.store.attach(id, expected_revision, file, audit)?;
        self.get(id)
    }

    /// Deleting an article removes every article below it, so it is a plan the
    /// owner confirms with its token. The files go to the trash after the rows
    /// are gone; a trash that is unavailable leaves the files where they are.
    pub fn delete(
        &self,
        id: ArticleId,
        expected_revision: i64,
        execution: Execution,
    ) -> Result<Outcome<DeleteOutcome>> {
        let subtree = self.subtree(id, expected_revision)?;
        let plan = self.delete_plan(id, expected_revision, &subtree)?;
        match execution {
            Execution::Unconfirmed => Err(BackendError::ConfirmationRequired),
            Execution::DryRun => Ok(Outcome::Planned(plan)),
            Execution::Confirm(token) => {
                token.validate()?;
                if token != plan.token {
                    return Err(BackendError::PlanStale);
                }
                self.apply_delete(id, expected_revision)
            }
            Execution::Owner(_) => self.apply_delete(id, expected_revision),
        }
    }

    fn create(&self, request: &SaveArticle) -> Result<ArticleView> {
        let title_fold = fold_name(&request.title);
        self.refuse_taken(request.parent, &title_fold, None)?;
        let id = ArticleId(self.ids.next_id());
        let file = article_path(id)?;
        let sha256 = match self.files.write(&file, request.body.as_bytes(), None)? {
            WriteOutcome::Written { sha256 } => sha256,
            WriteOutcome::Changed { .. } => return Err(BackendError::Conflict),
        };
        let record = ArticleRecord {
            parent: request.parent,
            title: request.title.trim().to_owned(),
            title_fold,
            file: file.clone(),
            content_sha256: sha256,
        };
        let audit = self.audit(OperationId::KbSave, id);
        match self.store.insert(id, &record, audit) {
            Ok(stored) => self.view(&stored, request.body.clone(), false),
            Err(error) => {
                // The row was refused: the new file belongs to nothing. A trash
                // that is unavailable leaves it, which loses no text.
                let _ = self.files.trash(&file);
                Err(error)
            }
        }
    }

    fn update(
        &self,
        request: &SaveArticle,
        id: ArticleId,
        expected_revision: i64,
    ) -> Result<SaveOutcome> {
        let current = self.store.get(id)?;
        if current.revision != expected_revision {
            return Err(BackendError::Conflict);
        }
        self.refuse_cycle(id, request.parent)?;
        let title_fold = fold_name(&request.title);
        self.refuse_taken(request.parent, &title_fold, Some(id))?;
        if self.edited_on_disk(&current)? {
            return self
                .external_edit(&current, request)
                .map(SaveOutcome::ExternalEdit);
        }
        let known = &current.record.content_sha256;
        let sha256 =
            match self
                .files
                .write(&current.record.file, request.body.as_bytes(), Some(known))?
            {
                WriteOutcome::Written { sha256 } => sha256,
                WriteOutcome::Changed { .. } => {
                    return self
                        .external_edit(&current, request)
                        .map(SaveOutcome::ExternalEdit);
                }
            };
        let record = ArticleRecord {
            parent: request.parent,
            title: request.title.trim().to_owned(),
            title_fold,
            file: current.record.file.clone(),
            content_sha256: sha256,
        };
        let audit = self.audit(OperationId::KbSave, id);
        let stored = self.store.replace(id, expected_revision, &record, audit)?;
        self.view(&stored, request.body.clone(), false)
            .map(SaveOutcome::Saved)
    }

    fn external_edit(
        &self,
        current: &StoredArticle,
        request: &SaveArticle,
    ) -> Result<ExternalEdit> {
        let disk_text = match self.files.read(&current.record.file) {
            Ok(bytes) => Some(String::from_utf8_lossy(&bytes).into_owned()),
            Err(BackendError::FileMissing) => None,
            Err(other) => return Err(other),
        };
        Ok(ExternalEdit {
            id: current.id,
            disk_text,
            app_text: request.body.clone(),
        })
    }

    /// The file's hash is not the one stored; a missing file counts as changed.
    fn edited_on_disk(&self, stored: &StoredArticle) -> Result<bool> {
        let on_disk = self.files.hash(&stored.record.file)?;
        Ok(on_disk.as_deref() != Some(stored.record.content_sha256.as_str()))
    }

    fn refuse_taken(
        &self,
        parent: Option<ArticleId>,
        title_fold: &str,
        own: Option<ArticleId>,
    ) -> Result<()> {
        match self.store.sibling(parent, title_fold)? {
            Some(other) if Some(other) != own => Err(BackendError::KbTitleTaken),
            _ => Ok(()),
        }
    }

    /// An article cannot sit under itself or under anything below it.
    fn refuse_cycle(&self, id: ArticleId, parent: Option<ArticleId>) -> Result<()> {
        let Some(parent) = parent else {
            return Ok(());
        };
        if parent == id || self.store.ancestors(parent)?.contains(&id) {
            return Err(BackendError::Rule(RuleViolation::HierarchyCycle));
        }
        Ok(())
    }

    fn view(
        &self,
        stored: &StoredArticle,
        source: String,
        external_edit: bool,
    ) -> Result<ArticleView> {
        let blocks: Vec<ArticleBlock> = self.parser.parse(&source)?;
        Ok(ArticleView {
            id: stored.id,
            revision: stored.revision,
            parent: stored.record.parent,
            title: stored.record.title.clone(),
            source,
            blocks,
            attachments: stored.attachments.clone(),
            external_edit,
        })
    }

    /// The article and every article below it, the named one first.
    fn subtree(&self, id: ArticleId, expected_revision: i64) -> Result<Vec<StoredArticle>> {
        let root = self.store.get(id)?;
        if root.revision != expected_revision {
            return Err(BackendError::Conflict);
        }
        let mut found = vec![root];
        let mut next = 0;
        while let Some(parent) = found.get(next).map(|article| article.id) {
            next += 1;
            let mut page = PageRequest::default();
            loop {
                let children = self.store.children(Some(parent), &page)?;
                found.extend(children.rows);
                if found.len() > MAX_SUBTREE {
                    return Err(BackendError::InvalidValue);
                }
                match children.next {
                    Some(cursor) => page.cursor = Some(cursor),
                    None => break,
                }
            }
        }
        Ok(found)
    }

    fn delete_plan(
        &self,
        id: ArticleId,
        expected_revision: i64,
        subtree: &[StoredArticle],
    ) -> Result<Plan> {
        let affected: Vec<PlannedRecord> = subtree
            .iter()
            .map(|article| PlannedRecord {
                kind: RecordKind::Article,
                id: article.id.0,
                code: None,
                revision: article.revision,
            })
            .collect();
        let count = u32::try_from(affected.len()).unwrap_or(u32::MAX);
        let revisions: Vec<_> = affected.iter().map(|row| (row.id, row.revision)).collect();
        let token =
            self.fingerprinter
                .of(&(OperationId::KbDelete, id.0, expected_revision, revisions))?;
        Ok(Plan {
            operation: OperationId::KbDelete,
            affected,
            consequences: vec![Consequence {
                code: ConsequenceCode::FilesTrashed,
                count,
            }],
            financial: None,
            provisional: Vec::new(),
            token: PlanToken(token),
        })
    }

    fn apply_delete(
        &self,
        id: ArticleId,
        expected_revision: i64,
    ) -> Result<Outcome<DeleteOutcome>> {
        let audit = self.audit(OperationId::KbDelete, id);
        let removed = self.store.delete_subtree(id, expected_revision, audit)?;
        for article in &removed {
            // The rows are gone; a file the trash would not take stays on disk.
            let _ = self.files.trash(&article.record.file);
        }
        Ok(Outcome::Applied(DeleteOutcome {
            id,
            removed: u32::try_from(removed.len()).unwrap_or(u32::MAX),
        }))
    }

    fn audit(&self, operation: OperationId, id: ArticleId) -> AuditEntry {
        AuditEntry {
            subject: Some(AuditSubject {
                kind: RecordKind::Article.code(),
                id: id.0,
            }),
            ..AuditEntry::succeeded(
                self.clock.now(),
                self.actor,
                AuditAction::Business(operation),
            )
        }
    }
}

/// `Knowledgebase/<id>.md`: named by identity, so a title change moves no file
/// and two titles never collide on disk.
fn article_path(id: ArticleId) -> Result<RelPath> {
    RelPath::parse(&format!("{FOLDER}/{}.md", id.0)).map_err(|_| BackendError::InvalidValue)
}

fn decode(bytes: Vec<u8>) -> Result<String> {
    if bytes.len() > MAX_ARTICLE_BODY_BYTES {
        return Err(BackendError::InvalidValue);
    }
    String::from_utf8(bytes).map_err(|_| BackendError::InvalidValue)
}
