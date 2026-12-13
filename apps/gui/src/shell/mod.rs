//! The window shell of a ready dataset: module navigation (C04), the route
//! stack and the V43 guard of unsaved changes.

mod guard;
mod navigation;
mod routes;
#[cfg(test)]
mod shell_tests;

use eframe::egui;
use wl_backend_api::Language;

pub use guard::{Guard, Leave};
pub use routes::{Route, Routes};

use crate::features::{Context, Feature, Features};
use crate::i18n::Catalog;
use crate::worker::Command;
pub use crate::worker::Tags;

#[derive(Default)]
pub struct Shell {
    pub routes: Routes,
    pub features: Features,
    pub tags: Tags,
    guard: Guard,
    /// The module whose form the guard is asking about.
    guarded: Option<Route>,
    drawer_open: bool,
}

impl Shell {
    /// Returns `leave` when it may happen at once. A dirty form holds it back
    /// until the V43 dialog is answered.
    pub fn leave(&mut self, leave: Leave) -> Option<Leave> {
        let goes_nowhere = match leave {
            Leave::To(route) => route == self.routes.current(),
            Leave::Back => !self.routes.can_go_back(),
            _ => false,
        };
        if goes_nowhere {
            return None;
        }
        if !self.guard.is_open() {
            self.guarded = self.features.dirty();
        }
        self.guard.request(leave, self.guarded.is_some())
    }

    /// Draws the V43 dialog, if open, and returns what may now happen.
    pub fn show_guard(
        &mut self,
        ctx: &egui::Context,
        language: Language,
        commands: &mut Vec<Command>,
    ) -> Option<Leave> {
        let editor = self.features.get(self.guarded?)?;
        let mut cx = Context::new(language, &mut self.tags, commands);
        self.guard.show(ctx, editor, &mut cx)
    }

    /// Changes the route, or closes the editor, once a leave may happen.
    pub fn arrive(&mut self, leave: Leave) {
        match leave {
            Leave::To(route) => self.routes.go(route),
            Leave::Back => self.routes.back(),
            Leave::Editor => {
                if let Some(feature) = self.features.get(self.routes.current()) {
                    feature.close_editor();
                }
            }
            Leave::Close | Leave::Retry | Leave::Restore => {}
        }
    }

    /// The module navigation, and Alt+Left back through the route stack.
    pub fn navigation(&mut self, ui: &mut egui::Ui, texts: &'static Catalog) -> Option<Leave> {
        let back =
            ui.input_mut(|input| input.consume_key(egui::Modifiers::ALT, egui::Key::ArrowLeft));
        let chosen = navigation::show(ui, self.routes.current(), &mut self.drawer_open, texts);
        chosen.map(Leave::To).or(back.then_some(Leave::Back))
    }

    /// Draws the current feature and returns where it asks to go.
    pub fn feature(
        &mut self,
        ui: &mut egui::Ui,
        language: Language,
        commands: &mut Vec<Command>,
    ) -> Option<Leave> {
        let feature: &mut dyn Feature = self.features.get(self.routes.current())?;
        let mut cx = Context::new(language, &mut self.tags, commands);
        feature.show(ui, &mut cx);
        cx.requested()
    }
}
