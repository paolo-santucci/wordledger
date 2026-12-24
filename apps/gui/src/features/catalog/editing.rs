//! The draft, confirmation and save of one record, shared by the catalog and
//! the price views. A write that needs the owner's confirmation is sent only
//! from the C51 dialog; a conflict is compared (C53) and never forced.

use std::fmt::Debug;

use eframe::egui;
use wl_backend_api::{BackendError, FieldError, FieldId, FieldReason, Language, RecordId};

use crate::features::Context;
use crate::forms::draft::Draft;
use crate::i18n::Catalog;
use crate::messages::Failure;
use crate::widgets::button::ActionRole;
use crate::widgets::conflict::{self, Difference, Resolution};
use crate::widgets::dialog::{self, Confirmation};
use crate::widgets::form::{self, Commit, Field};
use crate::widgets::state;
use crate::worker::{RequestTag, Tags};

/// The record an edit or an archive is about, at the revision last read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Target {
    pub id: RecordId,
    pub revision: i64,
}

/// What one editor types.
pub trait Form: Clone + PartialEq {
    type Write: Clone + Debug;

    /// The request for a new record, or for `target`.
    fn write(
        &self,
        target: Option<Target>,
        language: Language,
    ) -> Result<Self::Write, Vec<FieldError>>;

    /// Whether the write is one the owner confirms first.
    fn confirms(write: &Self::Write) -> bool;

    /// The entries, to compare with a record changed elsewhere.
    fn entries(&self) -> Vec<(FieldId, String)>;

    fn take(&mut self, current: &Self, field: FieldId);
}

pub fn refused(field: FieldId, reason: FieldReason) -> FieldError {
    FieldError { field, reason }
}

pub struct Open<F: Form> {
    pub target: Option<Target>,
    pub draft: Draft<F>,
    /// The record as it is now, after a conflict.
    pub current: Option<(Target, F)>,
    /// The first field, or the first refused one, takes the focus once.
    focus: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Finished {
    Stale,
    Done,
    /// The record changed elsewhere: the owner loads it to compare.
    Conflict(Target),
    Failed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EditIntent {
    Save,
    Cancel,
    Confirm(bool),
    Resolve(Resolution),
}

pub struct Editing<F: Form> {
    pub open: Option<Open<F>>,
    review: Option<F::Write>,
    focus_review: bool,
    pending: Option<RequestTag>,
    pub failure: Option<Failure>,
}

impl<F: Form> Default for Editing<F> {
    fn default() -> Self {
        Self {
            open: None,
            review: None,
            focus_review: false,
            pending: None,
            failure: None,
        }
    }
}

/// A write to send with its tag.
pub type Send<F> = Option<(RequestTag, <F as Form>::Write)>;

impl<F: Form> Editing<F> {
    pub fn start(&mut self, target: Option<Target>, form: F) {
        self.failure = None;
        self.open = Some(Open {
            target,
            draft: Draft::new(form),
            current: None,
            focus: true,
        });
    }

    pub fn is_dirty(&self) -> bool {
        self.open.as_ref().is_some_and(|open| open.draft.is_dirty())
    }

    pub fn is_saving(&self) -> bool {
        self.pending.is_some()
    }

    /// A write waits for its confirmation.
    pub fn is_reviewing(&self) -> bool {
        self.review.is_some()
    }

    pub fn save(&mut self, language: Language, tags: &mut Tags, view: &'static str) -> Send<F> {
        if self.is_saving() || self.review.is_some() {
            return None;
        }
        let open = self.open.as_mut()?;
        match open.draft.value().write(open.target, language) {
            Ok(write) if F::confirms(&write) => {
                self.ask(write);
                None
            }
            Ok(write) => Some(self.send(write, tags, view)),
            Err(errors) => {
                open.draft.submit::<()>(|_| Err(errors));
                open.focus = true;
                None
            }
        }
    }

    /// Opens C51 for a write.
    pub fn ask(&mut self, write: F::Write) {
        if !self.is_saving() {
            self.review = Some(write);
            self.focus_review = true;
        }
    }

    pub fn decide(&mut self, accept: bool, tags: &mut Tags, view: &'static str) -> Send<F> {
        let write = self.review.take()?;
        accept.then(|| self.send(write, tags, view))
    }

    fn send(
        &mut self,
        write: F::Write,
        tags: &mut Tags,
        view: &'static str,
    ) -> (RequestTag, F::Write) {
        if let Some(open) = &mut self.open {
            open.draft.submit(|_| Ok(()));
        }
        let tag = tags.next(view);
        self.pending = Some(tag);
        self.failure = None;
        (tag, write)
    }

    /// Applies the answer of the write that carried `tag`.
    pub fn finished(&mut self, tag: RequestTag, result: Result<(), Failure>) -> Finished {
        if self.pending != Some(tag) {
            return Finished::Stale;
        }
        self.pending = None;
        let Err(failure) = result else {
            self.open = None;
            return Finished::Done;
        };
        self.failure = Some(failure);
        let Some(open) = &mut self.open else {
            return Finished::Failed;
        };
        let error = match failure {
            Failure::Backend(error) => error,
            Failure::BackendUnavailable => BackendError::Storage,
        };
        open.draft.save_failed(error);
        open.focus = true;
        match open.target {
            Some(target) if error == BackendError::Conflict => Finished::Conflict(target),
            _ => Finished::Failed,
        }
    }

    /// The record the conflict is about, as read again.
    /// A record read for an editor that was closed since is dropped.
    pub fn compare(&mut self, target: Target, current: F) {
        let about = |open: &Open<F>| open.target.is_some_and(|own| own.id == target.id);
        if let Some(open) = self.open.as_mut().filter(|open| about(open)) {
            open.current = Some((target, current));
        }
    }

    pub fn differences(&self) -> Vec<(FieldId, String, String)> {
        let Some(open) = &self.open else {
            return Vec::new();
        };
        let Some((_, current)) = &open.current else {
            return Vec::new();
        };
        let typed = open.draft.value().entries().into_iter();
        typed
            .zip(current.entries())
            .filter(|((_, mine), (_, theirs))| mine != theirs)
            .map(|((field, mine), (_, theirs))| (field, mine, theirs))
            .collect()
    }

    pub fn resolve(&mut self, resolution: Resolution) {
        let differences = self.differences();
        let Some(open) = &mut self.open else {
            return;
        };
        let Some((target, current)) = open.current.clone() else {
            return;
        };
        match resolution {
            Resolution::TakeCurrent(index) => {
                if let Some((field, _, _)) = differences.get(index) {
                    open.draft.value_mut().take(&current, *field);
                }
                return;
            }
            Resolution::KeepDraft => {
                let typed = open.draft.value().clone();
                open.draft = Draft::new(current);
                *open.draft.value_mut() = typed;
            }
            Resolution::Reload => open.draft = Draft::new(current),
        }
        open.target = Some(target);
        open.current = None;
        self.failure = None;
    }

    pub fn discard(&mut self) {
        if let Some(open) = &mut self.open {
            open.draft.discard();
        }
        self.review = None;
        self.failure = None;
    }

    pub fn close(&mut self) {
        self.open = None;
        self.review = None;
        self.failure = None;
    }

    /// A new epoch: the drafts stay, a save in flight counts as failed.
    pub fn invalidate(&mut self) {
        self.review = None;
        if let Some(tag) = self.pending {
            self.finished(tag, Err(Failure::BackendUnavailable));
        }
    }

    /// Whether the focus has to move to a field, asked once per refusal.
    pub fn take_focus(&mut self) -> bool {
        let open = self.open.as_mut();
        open.is_some_and(|open| std::mem::take(&mut open.focus))
    }

    /// The failure text and the comparison with the record changed elsewhere
    /// (C53): they scroll with the fields. Returns the owner's resolution.
    pub fn messages(
        &self,
        ui: &mut egui::Ui,
        shown: impl Fn(FieldId, String) -> String,
        texts: &'static Catalog,
    ) -> Option<EditIntent> {
        let open = self.open.as_ref()?;
        if let Some(failure) = self.failure {
            let color = ui.visuals().error_fg_color;
            ui.colored_label(color, format!("⚠ {}", failure.message(texts)));
            if let Some(detail) = failure.detail(texts) {
                ui.label(detail);
            }
        }
        let mut intent = None;
        if open.current.is_some() {
            let differences: Vec<_> = self
                .differences()
                .into_iter()
                .map(|(field, mine, theirs)| {
                    let name = format!("field.{}", field.code());
                    Difference::new(texts.tr(&name), shown(field, mine), shown(field, theirs))
                })
                .collect();
            intent = conflict::show(ui, &differences, texts).map(EditIntent::Resolve);
        }
        intent
    }

    /// The commit bar (C31): Save, also Ctrl+S, and Cancel.
    pub fn bar(&self, ui: &mut egui::Ui, texts: &'static Catalog) -> Option<EditIntent> {
        self.open.as_ref()?;
        let commit = form::commit_bar(ui, self.is_dirty(), self.is_saving(), texts);
        commit.map(|commit| match commit {
            Commit::Save => EditIntent::Save,
            Commit::Cancel => EditIntent::Cancel,
        })
    }

    /// The C51 dialog of the write under review, described by the caller. The
    /// accept button has the role of that write: destructive when it ends,
    /// removes or overwrites something (FR-28).
    pub fn confirmation(
        &mut self,
        ctx: &egui::Context,
        describe: impl FnOnce(&F::Write) -> (String, String, String),
        role: impl FnOnce(&F::Write) -> ActionRole,
        texts: &'static Catalog,
    ) -> Option<EditIntent> {
        let write = self.review.as_ref()?;
        let (title, consequence, accept) = describe(write);
        let dialog = Confirmation {
            id: "record-write",
            title: &title,
            consequences: &[&consequence],
            accept: &accept,
            role: role(write),
        };
        let chosen = dialog::show(ctx, &dialog, &mut self.focus_review, texts);
        chosen.map(EditIntent::Confirm)
    }

    /// The part of `intent` that needs nothing of the owning view. Returns the
    /// write to send, if the intent leads to one.
    pub fn act(&mut self, intent: EditIntent, cx: &mut Context, view: &'static str) -> Send<F> {
        match intent {
            EditIntent::Save => return self.save(cx.language, cx.tags, view),
            EditIntent::Confirm(accept) => return self.decide(accept, cx.tags, view),
            EditIntent::Cancel => cx.leave_editor(),
            EditIntent::Resolve(resolution) => self.resolve(resolution),
        }
        None
    }

    pub fn show_failure(&self, ui: &mut egui::Ui, texts: &'static Catalog) {
        if let Some(failure) = self.failure.filter(|_| self.open.is_none()) {
            // The list is reloaded after it, so there is nothing to retry here.
            state::error(ui, failure, texts);
        }
    }
}

/// C18, a finite choice among named records.
pub fn choice<Id: Copy + PartialEq>(
    ui: &mut egui::Ui,
    field: Field,
    chosen: &mut Option<Id>,
    options: &[(Id, &str)],
    texts: &'static Catalog,
) {
    let label = if field.required {
        texts.tr_args("shell.field.required", &[("label", field.label)])
    } else {
        field.label.to_owned()
    };
    let caption = form::caption(ui, &label);
    let selected = options.iter().find(|(id, _)| Some(*id) == *chosen);
    let none = texts.tr("catalog.choice.none");
    let response = egui::ComboBox::from_id_salt(field.label)
        .selected_text(selected.map_or(none, |(_, name)| name))
        .show_ui(ui, |ui| {
            if !field.required && ui.selectable_label(chosen.is_none(), none).clicked() {
                *chosen = None;
            }
            for (id, name) in options {
                if ui.selectable_label(*chosen == Some(*id), *name).clicked() {
                    *chosen = Some(*id);
                }
            }
        })
        .response
        .labelled_by(caption.id);
    if field.focus {
        response.request_focus();
    }
    if let Some(reason) = field.error {
        form::validation(ui, reason, texts);
    }
}
