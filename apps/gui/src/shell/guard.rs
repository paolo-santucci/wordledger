//! The V43 guard: a dirty form is left only after the owner keeps editing,
//! discards or saves. Keep editing has the focus and Enter never discards.

use eframe::egui;

use super::Route;
use crate::features::{Context, Feature};
use crate::i18n::Catalog;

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
    /// replaces the one being asked about.
    pub fn request(&mut self, leave: Leave, dirty: bool) -> Option<Leave> {
        if !dirty {
            return Some(leave);
        }
        match &mut self.question {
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
        editor: &mut dyn Feature,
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
        let answer = ask(ctx, question.saving, focus, cx.texts);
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

fn ask(ctx: &egui::Context, saving: bool, focus: bool, texts: &'static Catalog) -> Option<Answer> {
    let modal = egui::Modal::new(egui::Id::new("unsaved-changes")).show(ctx, |ui| {
        ui.strong(texts.tr("shell.unsaved.title"));
        ui.label(texts.tr("shell.unsaved.body"));
        if saving {
            ui.label(texts.tr("shell.commit.saving"));
        }
        ui.horizontal(|ui| {
            let keep = ui.button(texts.tr("shell.unsaved.keep"));
            if focus {
                keep.request_focus();
            }
            let discard = egui::Button::new(texts.tr("shell.unsaved.discard"));
            let discard = ui.add_enabled(!saving, discard).clicked();
            let save = egui::Button::new(texts.tr("shell.unsaved.save"));
            let save = ui.add_enabled(!saving, save).clicked();
            let by_enter = ui.input(|input| input.key_pressed(egui::Key::Enter));
            if keep.clicked() {
                Some(Answer::Keep)
            } else if discard && !by_enter {
                Some(Answer::Discard)
            } else {
                save.then_some(Answer::Save)
            }
        })
        .inner
    });
    let dismissed = modal.should_close().then_some(Answer::Keep);
    modal.inner.or(dismissed)
}
