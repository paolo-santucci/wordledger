//! What the knowledgebase has loaded and the open article is typing. A refused
//! save, even one that found the file changed outside, never drops the typed
//! text: it stays until the owner saves, resolves or discards it.

use std::collections::{HashMap, HashSet};

use wl_backend_api::{
    ArticleBlock, ArticleId, ArticleView, BackendError, Execution, FieldError, FileEntryId, Keep,
    PlanToken, SaveArticle, UserChosenPath,
};

use super::worker::{Reply, Request};
use crate::features::Context;
use crate::messages::Failure;
use crate::worker::{Command, RequestTag};

const LIST: &str = "kb_list";
const GET: &str = "kb_get";
const DISK: &str = "kb_disk";
const SAVE: &str = "kb_save";
const DELETE: &str = "kb_delete";
const RESOLVE: &str = "kb_resolve";
const ATTACH: &str = "kb_attach";

/// The children of one tree level.
enum Level {
    /// Asked, by the request of this number.
    Loading(u64),
    Loaded(Vec<wl_backend_api::ArticleSummary>),
    Failed(Failure),
}

/// The text of the file on disk, as the compare view needs it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Disk {
    /// To be read by the next frame.
    Wanted,
    Reading(u64),
    Text(String),
    Failed(Failure),
}

/// A save found the file changed outside the app (V136).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Conflict {
    pub disk: Disk,
    /// The revision a resolution is made against, once the file is read.
    revision: Option<i64>,
    /// The resolution sent and not answered.
    asked: Option<Keep>,
    /// The app version replaces the file: the owner is asked first.
    pub confirming_app: bool,
    pub focus: bool,
    pub failure: Option<Failure>,
}

impl Conflict {
    fn new() -> Self {
        Self {
            disk: Disk::Wanted,
            revision: None,
            asked: None,
            confirming_app: false,
            focus: false,
            failure: None,
        }
    }

    pub fn is_resolving(&self) -> bool {
        self.asked.is_some()
    }

    /// Keeping the file needs its text and the revision it was read at.
    pub fn can_keep_disk(&self) -> bool {
        matches!(self.disk, Disk::Text(_)) && self.revision.is_some() && !self.is_resolving()
    }

    pub fn can_keep_app(&self) -> bool {
        self.revision.is_some() && !self.is_resolving()
    }
}

/// The plan of a deletion, shown for confirmation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Deleting {
    token: PlanToken,
    /// Articles the deletion removes, the one open and every one below it.
    pub count: usize,
    pub focus: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Tab {
    #[default]
    Edit,
    Preview,
}

/// The request of the open article that is not answered yet.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Busy {
    view: &'static str,
    seq: u64,
}

/// What the backend last said the article holds.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct Saved {
    title: String,
    body: String,
    parent: Option<ArticleId>,
}

/// One article being read or edited: its draft is its own.
pub struct Open {
    pub id: Option<ArticleId>,
    revision: i64,
    pub parent: Option<ArticleId>,
    pub title: String,
    pub body: String,
    saved: Saved,
    pub blocks: Vec<ArticleBlock>,
    pub attachments: Vec<FileEntryId>,
    pub external_edit: bool,
    busy: Option<Busy>,
    /// The article has not been read yet.
    pub reading: bool,
    pub failure: Option<Failure>,
    pub refused: Option<FieldError>,
    pub conflict: Option<Conflict>,
    pub deleting: Option<Deleting>,
    pub attach_path: String,
    pub tab: Tab,
}

impl Open {
    fn blank(id: Option<ArticleId>, parent: Option<ArticleId>) -> Self {
        Self {
            id,
            revision: 0,
            parent,
            title: String::new(),
            body: String::new(),
            saved: Saved {
                parent,
                ..Saved::default()
            },
            blocks: Vec::new(),
            attachments: Vec::new(),
            external_edit: false,
            busy: None,
            reading: false,
            failure: None,
            refused: None,
            conflict: None,
            deleting: None,
            attach_path: String::new(),
            tab: Tab::default(),
        }
    }

    pub fn is_dirty(&self) -> bool {
        !self.reading
            && (self.title != self.saved.title
                || self.body != self.saved.body
                || self.parent != self.saved.parent)
    }

    /// A read of the article failed: there is nothing to edit yet.
    pub fn is_unread(&self) -> bool {
        self.id.is_some() && self.revision == 0
    }

    pub fn is_busy(&self) -> bool {
        self.busy.is_some()
    }

    pub fn is_saving(&self) -> bool {
        self.busy.is_some_and(|busy| busy.view == SAVE)
    }

    /// What the backend holds replaces the draft.
    fn adopt(&mut self, view: ArticleView) {
        self.title.clone_from(&view.title);
        self.body.clone_from(&view.source);
        self.parent = view.parent;
        self.saved = Saved {
            title: view.title.clone(),
            body: view.source.clone(),
            parent: view.parent,
        };
        self.id = Some(view.id);
        self.update(view);
        self.reading = false;
        self.failure = None;
        self.refused = None;
        self.conflict = None;
        self.deleting = None;
    }

    /// The article as stored, beside a draft that is kept as typed.
    fn keep_draft(&mut self, view: ArticleView) {
        self.saved = Saved {
            title: view.title.clone(),
            body: view.source.clone(),
            parent: view.parent,
        };
        self.update(view);
        self.failure = None;
        self.conflict = None;
    }

    fn update(&mut self, view: ArticleView) {
        self.revision = view.revision;
        self.blocks = view.blocks;
        self.attachments = view.attachments;
        self.external_edit = view.external_edit;
    }

    fn discard(&mut self) {
        self.title.clone_from(&self.saved.title);
        self.body.clone_from(&self.saved.body);
        self.parent = self.saved.parent;
        self.failure = None;
        self.refused = None;
        self.conflict = None;
    }
}

/// One row of the tree as drawn.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TreeItem {
    Article {
        id: ArticleId,
        title: String,
        depth: usize,
        expanded: bool,
        external_edit: bool,
        selected: bool,
    },
    Failed {
        depth: usize,
        failure: Failure,
    },
}

#[derive(Debug, Clone, Copy)]
pub enum Intent {
    Open(ArticleId),
    Expand(ArticleId),
    Collapse(ArticleId),
    New,
    Save,
    /// Back to the text last stored.
    Discard,
    Delete,
    DeleteAnswer(bool),
    KeepDisk,
    KeepApp,
    KeepAppAnswer(bool),
    KeepEditing,
    Attach,
    /// Read the open article again.
    Reread,
    ReloadTree,
}

#[derive(Default)]
pub struct Model {
    levels: HashMap<Option<ArticleId>, Level>,
    expanded: HashSet<ArticleId>,
    pub open: Option<Open>,
    /// Another article was asked for while the draft is unsaved.
    pub unsaved: bool,
}

impl Model {
    /// A stale tag must change nothing.
    pub fn apply(&mut self, tag: RequestTag, result: Result<Reply, Failure>) {
        match tag.view {
            LIST => self.apply_level(tag, result),
            DISK => self.apply_disk(tag, result),
            GET | SAVE | DELETE | RESOLVE | ATTACH => self.apply_open(tag, result),
            _ => {}
        }
    }

    fn apply_level(&mut self, tag: RequestTag, result: Result<Reply, Failure>) {
        let asked = self
            .levels
            .iter_mut()
            .find(|(_, level)| matches!(level, Level::Loading(seq) if *seq == tag.seq));
        let Some((parent, level)) = asked else {
            return;
        };
        *level = match result {
            Ok(Reply::Children(answered, rows)) if answered == *parent => Level::Loaded(rows),
            Ok(_) => Level::Failed(Failure::BackendUnavailable),
            Err(failure) => Level::Failed(failure),
        };
    }

    fn apply_disk(&mut self, tag: RequestTag, result: Result<Reply, Failure>) {
        let Some(conflict) = self.open.as_mut().and_then(|open| open.conflict.as_mut()) else {
            return;
        };
        if conflict.disk != Disk::Reading(tag.seq) {
            return;
        }
        match result {
            Ok(Reply::Article(view)) => {
                conflict.revision = Some(view.revision);
                conflict.disk = Disk::Text(view.source);
            }
            Ok(_) => conflict.disk = Disk::Failed(Failure::BackendUnavailable),
            Err(failure) => conflict.disk = Disk::Failed(failure),
        }
    }

    fn apply_open(&mut self, tag: RequestTag, result: Result<Reply, Failure>) {
        let Some(open) = &mut self.open else {
            return;
        };
        if open.busy.is_none_or(|busy| busy.seq != tag.seq) {
            return;
        }
        open.busy = None;
        let removed = matches!(result, Ok(Reply::Deleted));
        let changed = match result {
            Ok(reply) => open.answered(tag.view, reply),
            Err(failure) => {
                open.refused_with(tag.view, failure);
                false
            }
        };
        if removed {
            self.open = None;
        }
        if changed {
            self.levels.clear();
        }
    }

    pub fn is_dirty(&self) -> bool {
        self.open.as_ref().is_some_and(Open::is_dirty)
    }

    pub fn is_saving(&self) -> bool {
        self.open.as_ref().is_some_and(Open::is_saving)
    }

    /// The Business root changed elsewhere: the tree is read again. Drops what
    /// was read; keeps the open article, its draft and every pending write.
    pub fn refresh_tree(&mut self) {
        self.levels.clear();
    }

    pub fn invalidate(&mut self) {
        self.levels.clear();
        if let Some(open) = &mut self.open {
            if open.is_saving() {
                open.failure = Some(Failure::BackendUnavailable);
            }
            open.busy = None;
            if let Some(conflict) = &mut open.conflict
                && matches!(conflict.disk, Disk::Reading(_))
            {
                conflict.disk = Disk::Wanted;
            }
        }
    }

    pub fn close(&mut self) {
        self.open = None;
        self.unsaved = false;
    }

    /// The tree as drawn: the expanded articles show their children.
    pub fn items(&self) -> Vec<TreeItem> {
        let mut items = Vec::new();
        self.walk(None, 0, &mut items);
        items
    }

    fn walk(&self, parent: Option<ArticleId>, depth: usize, items: &mut Vec<TreeItem>) {
        match self.levels.get(&parent) {
            Some(Level::Loaded(rows)) => {
                for row in rows {
                    let expanded = self.expanded.contains(&row.id);
                    items.push(TreeItem::Article {
                        id: row.id,
                        title: row.title.clone(),
                        depth,
                        expanded,
                        external_edit: row.external_edit,
                        selected: self
                            .open
                            .as_ref()
                            .is_some_and(|open| open.id == Some(row.id)),
                    });
                    if expanded {
                        self.walk(Some(row.id), depth + 1, items);
                    }
                }
            }
            Some(Level::Failed(failure)) => items.push(TreeItem::Failed {
                depth,
                failure: *failure,
            }),
            Some(Level::Loading(_)) | None => {}
        }
    }

    /// What the top of the tree is showing instead of rows.
    pub fn top_state(&self) -> TopState {
        match self.levels.get(&None) {
            None | Some(Level::Loading(_)) => TopState::Loading,
            Some(Level::Failed(failure)) => TopState::Failed(*failure),
            Some(Level::Loaded(rows)) if rows.is_empty() => TopState::Empty,
            Some(Level::Loaded(_)) => TopState::Rows,
        }
    }

    /// Every loaded article that the open one can be moved under.
    pub fn parent_choices(&self) -> Vec<(ArticleId, String)> {
        let own = self.open.as_ref().and_then(|open| open.id);
        let mut choices: Vec<_> = self
            .levels
            .values()
            .filter_map(|level| match level {
                Level::Loaded(rows) => Some(rows),
                _ => None,
            })
            .flatten()
            .filter(|row| Some(row.id) != own)
            .map(|row| (row.id, row.title.clone()))
            .collect();
        choices.sort_by(|a, b| {
            a.1.to_lowercase()
                .cmp(&b.1.to_lowercase())
                .then(a.0.cmp(&b.0))
        });
        choices
    }

    /// The title of a loaded article.
    pub fn title_of(&self, id: ArticleId) -> Option<String> {
        self.levels.values().find_map(|level| match level {
            Level::Loaded(rows) => rows
                .iter()
                .find(|row| row.id == id)
                .map(|row| row.title.clone()),
            _ => None,
        })
    }

    /// Sends what the view is missing.
    pub fn load(&mut self, cx: &mut Context) {
        let mut stack = vec![None];
        while let Some(parent) = stack.pop() {
            match self.levels.get(&parent) {
                None => {
                    let tag = cx.tags.next(LIST);
                    self.levels.insert(parent, Level::Loading(tag.seq));
                    cx.send(Command::Knowledge(tag, Request::Children(parent)));
                }
                Some(Level::Loaded(rows)) => {
                    stack.extend(
                        rows.iter()
                            .filter(|row| self.expanded.contains(&row.id))
                            .map(|row| Some(row.id)),
                    );
                }
                Some(Level::Loading(_) | Level::Failed(_)) => {}
            }
        }
        self.read_disk(cx);
    }

    /// The file's text, once a save was refused because it changed.
    fn read_disk(&mut self, cx: &mut Context) {
        let Some(open) = &mut self.open else {
            return;
        };
        let (Some(id), Some(conflict)) = (open.id, &mut open.conflict) else {
            return;
        };
        if conflict.disk == Disk::Wanted {
            let tag = cx.tags.next(DISK);
            conflict.disk = Disk::Reading(tag.seq);
            cx.send(Command::Knowledge(tag, Request::Get(id)));
        }
    }

    pub fn act(&mut self, intent: Intent, cx: &mut Context) {
        self.unsaved = false;
        match intent {
            Intent::Open(id) => self.start(id, cx),
            Intent::Expand(id) => {
                self.expanded.insert(id);
            }
            Intent::Collapse(id) => {
                self.expanded.remove(&id);
            }
            Intent::New => self.fresh(),
            Intent::Save => self.save(cx),
            Intent::Discard => self.discard(),
            Intent::Delete => self.delete(false, cx),
            Intent::DeleteAnswer(accept) => self.delete(accept, cx),
            Intent::KeepDisk => self.resolve(Keep::Disk, cx),
            Intent::KeepApp => {
                if let Some(conflict) = self.open.as_mut().and_then(|open| open.conflict.as_mut()) {
                    conflict.confirming_app = conflict.can_keep_app();
                    conflict.focus = conflict.confirming_app;
                }
            }
            Intent::KeepAppAnswer(accept) => self.keep_app(accept, cx),
            Intent::KeepEditing => {
                if let Some(open) = &mut self.open {
                    open.conflict = None;
                }
            }
            Intent::Attach => self.attach(cx),
            Intent::Reread => self.reread(cx),
            Intent::ReloadTree => self.levels.clear(),
        }
    }

    pub fn save(&mut self, cx: &mut Context) {
        let Some(open) = &mut self.open else {
            return;
        };
        if open.is_busy() || open.reading {
            return;
        }
        let request = SaveArticle {
            id: open.id,
            expected_revision: open.id.map(|_| open.revision),
            parent: open.parent,
            title: open.title.clone(),
            body: open.body.clone(),
        };
        open.failure = None;
        open.refused = None;
        if let Err(error) = request.validate() {
            open.refused_with(SAVE, error.into());
            return;
        }
        let tag = cx.tags.next(SAVE);
        open.busy = Some(Busy {
            view: SAVE,
            seq: tag.seq,
        });
        cx.send(Command::Knowledge(tag, Request::Save(request)));
    }

    fn start(&mut self, id: ArticleId, cx: &mut Context) {
        if self.open.as_ref().is_some_and(|open| open.id == Some(id)) {
            return;
        }
        if self.is_dirty() {
            self.unsaved = true;
            return;
        }
        let mut open = Open::blank(Some(id), None);
        open.title = self.title_of(id).unwrap_or_default();
        open.saved.title.clone_from(&open.title);
        open.reading = true;
        let tag = cx.tags.next(GET);
        open.busy = Some(Busy {
            view: GET,
            seq: tag.seq,
        });
        self.open = Some(open);
        cx.send(Command::Knowledge(tag, Request::Get(id)));
    }

    fn fresh(&mut self) {
        if self.is_dirty() {
            self.unsaved = true;
            return;
        }
        let parent = self.open.as_ref().and_then(|open| open.id);
        if let Some(parent) = parent {
            self.expanded.insert(parent);
        }
        self.open = Some(Open::blank(None, parent));
    }

    fn discard(&mut self) {
        match self.open.as_mut() {
            Some(open) if open.id.is_some() => open.discard(),
            _ => self.open = None,
        }
    }

    /// A dry run first, then the confirmation of the plan shown.
    fn delete(&mut self, accept: bool, cx: &mut Context) {
        let Some(open) = &mut self.open else {
            return;
        };
        let Some(id) = open.id else {
            return;
        };
        if open.is_busy() {
            return;
        }
        let execution = match (open.deleting.take(), accept) {
            (None, _) => Execution::DryRun,
            (Some(plan), true) => Execution::Confirm(plan.token),
            (Some(_), false) => return,
        };
        let tag = cx.tags.next(DELETE);
        open.busy = Some(Busy {
            view: DELETE,
            seq: tag.seq,
        });
        let revision = open.revision;
        cx.send(Command::Knowledge(
            tag,
            Request::Delete {
                id,
                revision,
                execution,
            },
        ));
    }

    fn resolve(&mut self, keep: Keep, cx: &mut Context) {
        let Some(open) = &mut self.open else {
            return;
        };
        let (Some(id), Some(conflict)) = (open.id, &mut open.conflict) else {
            return;
        };
        let allowed = match keep {
            Keep::Disk => conflict.can_keep_disk(),
            Keep::App => conflict.can_keep_app(),
        };
        let (true, Some(revision)) = (allowed, conflict.revision) else {
            return;
        };
        conflict.asked = Some(keep);
        conflict.failure = None;
        conflict.confirming_app = false;
        let tag = cx.tags.next(RESOLVE);
        open.busy = Some(Busy {
            view: RESOLVE,
            seq: tag.seq,
        });
        cx.send(Command::Knowledge(
            tag,
            Request::Resolve { id, keep, revision },
        ));
    }

    fn keep_app(&mut self, accept: bool, cx: &mut Context) {
        if accept {
            self.resolve(Keep::App, cx);
        } else if let Some(conflict) = self.open.as_mut().and_then(|open| open.conflict.as_mut()) {
            conflict.confirming_app = false;
        }
    }

    fn attach(&mut self, cx: &mut Context) {
        let Some(open) = &mut self.open else {
            return;
        };
        let path = open.attach_path.trim();
        let (Some(id), false, false) = (open.id, path.is_empty(), open.is_busy()) else {
            return;
        };
        let file = UserChosenPath::new(path.into());
        let tag = cx.tags.next(ATTACH);
        open.busy = Some(Busy {
            view: ATTACH,
            seq: tag.seq,
        });
        open.failure = None;
        let revision = open.revision;
        cx.send(Command::Knowledge(
            tag,
            Request::Attach { id, file, revision },
        ));
    }

    fn reread(&mut self, cx: &mut Context) {
        let Some(open) = &mut self.open else {
            return;
        };
        let Some(id) = open.id else {
            return;
        };
        if open.is_busy() {
            return;
        }
        open.failure = None;
        open.reading = true;
        let tag = cx.tags.next(GET);
        open.busy = Some(Busy {
            view: GET,
            seq: tag.seq,
        });
        cx.send(Command::Knowledge(tag, Request::Get(id)));
    }
}

/// What the top of the tree holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TopState {
    Loading,
    Failed(Failure),
    Empty,
    Rows,
}

impl Open {
    /// Applies the answer of the request in flight; whether the tree changed.
    fn answered(&mut self, view: &'static str, reply: Reply) -> bool {
        match (view, reply) {
            (GET | SAVE, Reply::Article(article)) => {
                self.adopt(*article);
                view == SAVE
            }
            (RESOLVE, Reply::Article(article)) => {
                let asked = self.conflict.as_ref().and_then(|conflict| conflict.asked);
                match asked {
                    Some(Keep::App) => self.keep_draft(*article),
                    _ => self.adopt(*article),
                }
                true
            }
            (ATTACH, Reply::Article(article)) => {
                self.attach_path.clear();
                self.update(*article);
                self.failure = None;
                true
            }
            (DELETE, Reply::Planned(plan)) => {
                self.deleting = Some(Deleting {
                    token: plan.token,
                    count: plan.affected.len().max(1),
                    focus: true,
                });
                false
            }
            (DELETE, Reply::Deleted) => true,
            _ => {
                self.failure = Some(Failure::BackendUnavailable);
                false
            }
        }
    }

    /// A refusal keeps the draft, and says why.
    fn refused_with(&mut self, view: &'static str, failure: Failure) {
        match (view, failure) {
            (SAVE, Failure::Backend(BackendError::KbExternalEdit)) => {
                self.conflict = Some(Conflict::new());
            }
            (_, Failure::Backend(BackendError::Validation(error))) => {
                self.refused = Some(error);
                self.failure = Some(failure);
            }
            (RESOLVE, _) => {
                if let Some(conflict) = &mut self.conflict {
                    conflict.asked = None;
                    conflict.failure = Some(failure);
                }
            }
            (GET, _) => {
                self.failure = Some(failure);
                self.reading = false;
            }
            _ => self.failure = Some(failure),
        }
    }
}
