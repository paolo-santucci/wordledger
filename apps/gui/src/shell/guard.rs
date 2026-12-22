//! The V43 guard: a dirty form is left only after the owner keeps editing,
//! discards or saves. It follows the C51 confirmation: Keep editing has the
//! focus, is first in Tab order and rightmost, Escape keeps editing and Enter
//! never discards or saves.

use eframe::egui;

use super::Route;
use crate::features::{Context, Feature};
use crate::forms::records::DraftId;
use crate::i18n::Catalog;
use crate::widgets::button::{self, ActionRole};
use crate::widgets::metrics::FIELD_GAP;
use crate::widgets::palette::{SECTION, styled};

/// What would take the owner away from a form.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Leave {
    To(Route),
    Back,
    /// Out of the editor, staying in its module.
    Editor,
    /// The window.
    Close,
    /// Opening the profile again.
    Retry,
    Restore,
    /// Out of one open record (Ctrl+W, or its close button), staying in the
    /// window.
    Record(Route, DraftId),
    /// Into a route, or staying on it, to start what the shell holds for it.
    Start(Route),
}

/// What the V43 dialog is about: one form, one record, or several.
pub trait Subject {
    /// The records the question names; none for a form that is not a record.
    fn names(&mut self) -> Vec<String> {
        Vec::new()
    }
    fn is_dirty(&mut self) -> bool;
    fn is_saving(&mut self) -> bool;
    fn save(&mut self, cx: &mut Context);
    fn discard(&mut self);
}

impl<F: Feature + ?Sized> Subject for F {
    fn is_dirty(&mut self) -> bool {
        Feature::is_dirty(self)
    }
    fn is_saving(&mut self) -> bool {
        Feature::is_saving(self)
    }
    fn save(&mut self, cx: &mut Context) {
        Feature::save(self, cx);
    }
    fn discard(&mut self) {
        Feature::discard(self);
    }
}

struct Question {
    leave: Leave,
    focus_keep: bool,
    /// Save was chosen; its answer decides.
    saving: bool,
}

enum Answer {
    Keep,
    Discard,
    Save,
}

#[derive(Default)]
pub struct Guard {
    question: Option<Question>,
}

impl Guard {
    pub fn is_open(&self) -> bool {
        self.question.is_some()
    }

    /// Returns `leave` when nothing is unsaved, else asks. A later leave
    /// replaces the one being asked about, except a start, which is refused.
    pub fn request(&mut self, leave: Leave, dirty: bool) -> Option<Leave> {
        if !dirty {
            return Some(leave);
        }
        match &mut self.question {
            Some(_) if matches!(leave, Leave::Start(_)) => {}
            Some(question) => question.leave = leave,
            None => {
                self.question = Some(Question {
                    leave,
                    focus_keep: true,
                    saving: false,
                });
            }
        }
        None
    }

    /// The leave that may now happen. A save leaves only when it succeeded; a
    /// failed one closes the dialog over the draft and its errors.
    pub fn show(
        &mut self,
        ctx: &egui::Context,
        editor: &mut dyn Subject,
        cx: &mut Context,
    ) -> Option<Leave> {
        let question = self.question.as_mut()?;
        let leave = question.leave;
        if question.saving && !editor.is_saving() {
            self.question = None;
            return (!editor.is_dirty()).then_some(leave);
        }
        question.saving |= editor.is_saving();
        let focus = std::mem::take(&mut question.focus_keep);
        let names = editor.names();
        let answer = ask(ctx, &names, question.saving, focus, cx.texts);
        if focus {
            ctx.request_repaint();
        }
        match answer? {
            Answer::Keep => {
                self.question = None;
                None
            }
            Answer::Discard => {
                self.question = None;
                editor.discard();
                Some(leave)
            }
            Answer::Save => {
                question.saving = true;
                editor.save(cx);
                ctx.request_repaint();
                None
            }
        }
    }
}

/// The V43 sentence: it names the record, or each of them, when it has a name.
fn say_what_is_lost(ui: &mut egui::Ui, names: &[String], texts: &'static Catalog) {
    match names {
        [] => {
            ui.label(texts.tr("shell.unsaved.body"));
        }
        [one] => {
            ui.label(texts.tr_args("shell.unsaved.body_record", &[("record", one)]));
        }
        many => {
            ui.label(texts.tr("shell.unsaved.body_many"));
            for name in many {
                ui.label(format!("• {name}"));
            }
        }
    }
}

/// Added from the right, so the row reads Save, Discard, Keep editing.
fn answers(
    ui: &mut egui::Ui,
    saving: bool,
    focus: bool,
    texts: &'static Catalog,
) -> Option<Answer> {
    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
        let keep = ui.button(texts.tr("shell.unsaved.keep"));
        if focus {
            keep.request_focus();
        }
        let mut answer = |role, key| button::add(ui, role, !saving, texts.tr(key)).clicked();
        let discard = answer(ActionRole::Destructive, "shell.unsaved.discard");
        let save = answer(ActionRole::Primary, "shell.unsaved.save");
        let by_enter = ui.input(|input| input.key_pressed(egui::Key::Enter));
        if keep.clicked() {
            Some(Answer::Keep)
        } else if by_enter {
            None
        } else if discard {
            Some(Answer::Discard)
        } else {
            save.then_some(Answer::Save)
        }
    })
    .inner
}

fn ask(
    ctx: &egui::Context,
    names: &[String],
    saving: bool,
    focus: bool,
    texts: &'static Catalog,
) -> Option<Answer> {
    let modal = egui::Modal::new(egui::Id::new("unsaved-changes")).show(ctx, |ui| {
        ui.label(styled(ui, texts.tr("shell.unsaved.title"), SECTION));
        say_what_is_lost(ui, names, texts);
        if saving {
            ui.label(texts.tr("shell.commit.saving"));
        }
        ui.add_space(FIELD_GAP);
        answers(ui, saving, focus, texts)
    });
    let dismissed = modal.should_close().then_some(Answer::Keep);
    modal.inner.or(dismissed)
}
