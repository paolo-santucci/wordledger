//! The archive of an issued document (V123): its renditions, the provenance of
//! the one chosen, and what was done with it. The document is never changed
//! here: a regeneration is another rendition.

use std::path::PathBuf;

use wl_backend_api::{
    DesktopAction, DesktopOutcome, IdempotencyKey, IssuedDocument, Language, RecordRef,
    RenditionId, RenditionRole, RenditionRow, RenditionView, SaveWhat,
};

use super::ArchiveStep;
use super::stages::{Evidence, Issued};
use super::worker::{Bundle, Reply, Request};
use crate::features::Context;
use crate::forms::key::new_key;
use crate::messages::Failure;
use crate::widgets::paged::Remote;
use crate::worker::{Command, RequestTag};

const LIST: &str = "documents_list";
const RENDITION: &str = "documents_rendition";
pub const ACTION: &str = "documents_action";

/// What the owner did with the rendition, as the backend answered.
pub enum Done {
    Opened(DesktopOutcome),
    Saved {
        what: SaveWhat,
        bundle: Option<Bundle>,
    },
    Regenerated,
}

/// What was last asked of a rendition, so that a failure can be tried again.
#[derive(Debug, Clone, Copy)]
enum Attempt {
    Open(DesktopAction),
    Save(SaveWhat),
    Regenerate,
}

pub struct Archive {
    pub record: RecordRef,
    /// What the record said of its original, to tell the result of the issue.
    pub issued: Option<IssuedDocument>,
    pub list: Remote<Vec<RenditionRow>>,
    pub selected: Option<RenditionId>,
    pub view: Remote<RenditionView>,
    pending: Option<RequestTag>,
    pub done: Option<Result<Done, Failure>>,
    /// The path typed for an export. A native chooser is not offered yet.
    pub target: String,
    /// An export was asked for before a path was typed.
    pub target_missing: bool,
    /// A regeneration keeps its key until it succeeds.
    regeneration: Option<(RenditionId, Language, IdempotencyKey)>,
    /// The step still to take once the original is read.
    step: Option<ArchiveStep>,
    attempted: Option<Attempt>,
    /// The export path takes the focus when it is next drawn.
    pub focus_target: bool,
}

impl Archive {
    pub fn new(record: RecordRef, issued: Option<IssuedDocument>, then: ArchiveStep) -> Self {
        Self {
            // Without an original there is nothing a step could act on.
            step: issued.is_some().then_some(then),
            attempted: None,
            focus_target: false,
            record,
            issued,
            list: Remote::default(),
            selected: None,
            view: Remote::default(),
            pending: None,
            done: None,
            target: String::new(),
            target_missing: false,
            regeneration: None,
        }
    }

    pub fn is_busy(&self) -> bool {
        self.pending.is_some()
    }

    /// Asks for what the view has not loaded.
    pub fn load(&mut self, cx: &mut Context) {
        if self.list.needs_load() {
            let tag = self.list.begin(cx.tags, LIST);
            cx.send(Command::Documents(
                tag,
                Request::Renditions(self.record.clone()),
            ));
        }
        if self.selected.is_none() {
            self.selected = self.preferred();
        }
        if let Some(id) = self.selected
            && self.view.needs_load()
        {
            let tag = self.view.begin(cx.tags, RENDITION);
            cx.send(Command::Documents(tag, Request::Rendition(id)));
        }
        self.take_step(cx);
    }

    /// Takes the step asked for, once, when the original has been read.
    fn take_step(&mut self, cx: &mut Context) {
        let (Some(step), Some(issued), Some(view)) = (self.step, &self.issued, self.view.value())
        else {
            return;
        };
        if view.id != issued.rendition.id {
            return;
        }
        self.step = None;
        match step {
            ArchiveStep::Show => {}
            ArchiveStep::Open => self.open(DesktopAction::Open, cx),
            ArchiveStep::Export => self.focus_target = true,
        }
    }

    /// The original, which is what the record issued, else the first listed.
    fn preferred(&self) -> Option<RenditionId> {
        let rows = self.list.value()?;
        let original = rows.iter().find(|row| row.role == RenditionRole::Original);
        original.or(rows.first()).map(|row| row.id)
    }

    pub fn select(&mut self, id: RenditionId) {
        if self.selected != Some(id) {
            self.selected = Some(id);
            self.view.invalidate();
            self.done = None;
            // Another rendition was chosen: the step was for the original.
            self.step = None;
        }
    }

    pub fn apply(&mut self, tag: RequestTag, result: Result<Reply, Failure>) {
        match tag.view {
            LIST => {
                let rows = result.and_then(|reply| match reply {
                    Reply::Renditions(page) => Ok(page.rows),
                    _ => Err(Failure::BackendUnavailable),
                });
                self.list.accept(tag, rows);
            }
            RENDITION => {
                let view = result.and_then(|reply| match reply {
                    Reply::Rendition(view) => Ok(*view),
                    _ => Err(Failure::BackendUnavailable),
                });
                self.view.accept(tag, view);
            }
            ACTION if self.pending == Some(tag) => {
                self.pending = None;
                self.done = Some(self.finished(result));
            }
            _ => {}
        }
    }

    fn finished(&mut self, result: Result<Reply, Failure>) -> Result<Done, Failure> {
        match result? {
            Reply::Opened(outcome) => Ok(Done::Opened(outcome)),
            Reply::Saved { what, bundle } => Ok(Done::Saved { what, bundle }),
            Reply::Regenerated(_) => {
                // The new rendition is listed; the one chosen stays.
                self.regeneration = None;
                self.list.invalidate();
                Ok(Done::Regenerated)
            }
            _ => Err(Failure::BackendUnavailable),
        }
    }

    fn act(&mut self, request: Request, cx: &mut Context) {
        if self.pending.is_some() {
            return;
        }
        let tag = cx.tags.next(ACTION);
        self.pending = Some(tag);
        self.done = None;
        cx.send(Command::Documents(tag, request));
    }

    pub fn open(&mut self, action: DesktopAction, cx: &mut Context) {
        if let Some(id) = self.selected {
            self.attempted = Some(Attempt::Open(action));
            self.act(Request::Open(id, action), cx);
        }
    }

    /// Writes to the path typed. An empty one asks for nothing.
    pub fn save(&mut self, what: SaveWhat, cx: &mut Context) {
        let target = self.target.trim();
        self.target_missing = target.is_empty();
        let Some(id) = self.selected.filter(|_| !target.is_empty()) else {
            return;
        };
        let target = PathBuf::from(target);
        self.attempted = Some(Attempt::Save(what));
        self.act(Request::Save { id, what, target }, cx);
    }

    pub fn regenerate(&mut self, cx: &mut Context) {
        let (Some(id), Some(view)) = (self.selected, self.view.value()) else {
            return;
        };
        let language = match view.language {
            Language::It => Language::En,
            Language::En => Language::It,
        };
        let kept = self.regeneration.take();
        let kept = kept.filter(|(of, to, _)| (*of, *to) == (id, language));
        let (_, _, key) = kept.unwrap_or_else(|| (id, language, new_key()));
        self.regeneration = Some((id, language, key.clone()));
        self.attempted = Some(Attempt::Regenerate);
        self.act(Request::Regenerate { id, language, key }, cx);
    }

    /// Repeats the action that failed; a regeneration keeps its key.
    pub fn retry_action(&mut self, cx: &mut Context) {
        match self.attempted {
            Some(Attempt::Open(action)) => self.open(action, cx),
            Some(Attempt::Save(what)) => self.save(what, cx),
            Some(Attempt::Regenerate) => self.regenerate(cx),
            None => {}
        }
    }

    /// The result of the issue as the backend left it: the stored rendition is
    /// the evidence, so nothing is told before it is read.
    pub fn evidence(&self) -> Option<Evidence> {
        let issued = self.issued.as_ref()?;
        let view = match (self.view.value(), self.view.failure()) {
            (Some(view), _) if view.id == issued.rendition.id => Ok(view.clone()),
            (_, Some(failure)) if self.selected == Some(issued.rendition.id) => Err(failure),
            _ => return None,
        };
        Some(Evidence::Issued(Box::new(Issued {
            number: self.record.number.clone(),
            document: issued.clone(),
            rendition: view,
        })))
    }

    pub fn invalidate(&mut self) {
        self.list.invalidate();
        self.view.invalidate();
        self.pending = None;
        self.done = None;
    }
}
