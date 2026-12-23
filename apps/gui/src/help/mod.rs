//! Context help (V93, C56) and the guided creation flows (C54). F1 opens the
//! topic of the current route from a route-to-topic table; a guided flow opens
//! the create forms the modules already have. Composition only: no backend
//! operation is added (AD-42, FR-85, FR-86). The texts live in the `help`
//! catalog fragment.

mod flows;
#[cfg(test)]
mod help_tests;
mod topics;
mod view;

use eframe::egui;
use wl_backend_api::Language;

pub use flows::Flow;
use flows::Step;
use view::{DialogAction, Strip, StripAction};

use crate::i18n;
use crate::shell::keys::{self, Shortcut};
use crate::shell::{Leave, Shell};
use crate::worker::Command;

/// The flow in progress.
struct Guide {
    flow: Flow,
    index: usize,
    /// The form of the step is not open yet.
    entering: bool,
    /// The module was asked for; a guard dialog may hold the answer back.
    asked: bool,
}

impl Guide {
    fn step(&self) -> Step {
        self.flow.steps()[self.index]
    }

    fn at(flow: Flow, index: usize) -> Self {
        Self {
            flow,
            index,
            entering: true,
            asked: false,
        }
    }
}

#[derive(Default)]
pub struct Help {
    open: bool,
    /// Close takes the focus on the frame that opens the dialog.
    focus: bool,
    guide: Option<Guide>,
}

impl Help {
    #[cfg(test)]
    pub fn is_open(&self) -> bool {
        self.open
    }

    pub fn open(&mut self) {
        self.open = true;
        self.focus = true;
    }

    /// Starts a guided flow; the dialog gives way to the form.
    pub fn start(&mut self, flow: Flow) {
        self.open = false;
        self.guide = Some(Guide::at(flow, 0));
    }

    /// The step the running flow shows.
    #[cfg(test)]
    fn step(&self) -> Option<Step> {
        self.guide.as_ref().map(Guide::step)
    }

    /// Moves to the next step when the one shown is done. Returns whether it
    /// did.
    pub fn advance(&mut self, shell: &mut Shell) -> bool {
        let Some(guide) = self.guide.as_mut() else {
            return false;
        };
        let last = guide.index + 1 >= guide.flow.steps().len();
        if last || guide.entering || !guide.step().is_done(&shell.features) {
            return false;
        }
        *guide = Guide::at(guide.flow, guide.index + 1);
        true
    }

    /// Opens the form of the step, after going to its module through the guard
    /// of unsaved changes.
    pub fn enter(&mut self, shell: &mut Shell, language: Language, commands: &mut Vec<Command>) {
        let Some(guide) = self.guide.as_mut().filter(|guide| guide.entering) else {
            return;
        };
        let step = guide.step();
        if shell.routes.current() != step.route() {
            if guide.asked {
                return;
            }
            guide.asked = true;
            match shell.leave(Leave::To(step.route())) {
                Some(leave) => shell.arrive(leave),
                None => return,
            }
        }
        let mut cx = crate::features::Context::new(language, &mut shell.tags, commands);
        step.open(&mut shell.features, &mut cx);
        guide.entering = false;
    }

    /// One pass of the window: F1, the dialog and the strip of a flow.
    pub fn pass(
        &mut self,
        ctx: &egui::Context,
        language: Language,
        shell: &mut Shell,
        commands: &mut Vec<Command>,
    ) {
        let texts = i18n::catalog(language);
        if keys::take_in_window(ctx, Shortcut::Help) {
            self.open();
        }
        if self.open {
            let focus = std::mem::take(&mut self.focus);
            let topic = topics::topic(shell.routes.current());
            match view::dialog(ctx, topic, focus, texts) {
                Some(DialogAction::Close) => self.open = false,
                Some(DialogAction::Start(flow)) => self.start(flow),
                None => {}
            }
            ctx.request_repaint();
        }
        self.enter(shell, language, commands);
        self.show_strip(ctx, shell, texts);
    }

    fn show_strip(
        &mut self,
        ctx: &egui::Context,
        shell: &mut Shell,
        texts: &'static i18n::Catalog,
    ) {
        let Some(guide) = self.guide.as_ref() else {
            return;
        };
        let steps = guide.flow.steps();
        let shown = Strip {
            flow: guide.flow,
            step: guide.step().label(),
            number: guide.index + 1,
            total: steps.len(),
            has_next: guide.index + 1 < steps.len(),
            can_next: !guide.entering && guide.step().is_done(&shell.features),
        };
        match view::strip(ctx, &shown, texts) {
            Some(StripAction::Next) => {
                self.advance(shell);
            }
            Some(StripAction::End) => self.guide = None,
            None => {}
        }
        ctx.request_repaint();
    }
}
