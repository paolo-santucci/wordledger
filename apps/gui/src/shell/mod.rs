//! The window shell of a ready dataset: module navigation (C04), the route
//! stack and the V43 guard of unsaved changes.

mod guard;
mod navigation;
mod records;
mod routes;
mod search_box;
#[cfg(test)]
mod shell_tests;
mod strip;

use eframe::egui;
use wl_backend_api::Language;

pub use guard::{Guard, Leave};
pub use routes::{Route, Routes};

use crate::features::{Context, Feature, Features};
use crate::forms::records::DraftId;
use crate::i18n::Catalog;
use crate::worker::Command;

/// The space above and below the line under the header bar (C03, C05).
const HEADER_GAP: f32 = 8.0;
pub use crate::worker::Tags;

#[derive(Default)]
pub struct Shell {
    pub routes: Routes,
    pub features: Features,
    pub tags: Tags,
    guard: Guard,
    /// The records, or the forms, the guard is asking about.
    guarded: Vec<records::Guarded>,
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
            self.guarded = records::dirty(&mut self.features, leave);
        }
        self.guard.request(leave, !self.guarded.is_empty())
    }

    /// Whether a modal dialog of the shell is waiting; it is drawn after the
    /// page, so the page asks first (FR-30).
    pub fn modal_open(&self) -> bool {
        self.guard.is_open()
    }

    /// Draws the V43 dialog, if open, and returns what may now happen.
    pub fn show_guard(
        &mut self,
        ctx: &egui::Context,
        language: Language,
        commands: &mut Vec<Command>,
    ) -> Option<Leave> {
        if self.guarded.is_empty() {
            return None;
        }
        let mut subject = records::Dirty::new(&mut self.features, &self.guarded);
        let mut cx = Context::new(language, &mut self.tags, commands);
        self.guard.show(ctx, &mut subject, &mut cx)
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
            Leave::Record(route, draft) => self.close_record(route, draft),
            Leave::Close | Leave::Retry | Leave::Restore => {}
        }
    }

    fn close_record(&mut self, route: Route, draft: DraftId) {
        if let Some(host) = self.features.get(route).and_then(|module| module.records()) {
            host.close_record(draft);
        }
    }

    /// The record shown by the current module, which Ctrl+W closes.
    fn active_record(&mut self) -> Option<Leave> {
        let route = self.routes.current();
        let host = self.features.get(route)?.records()?;
        let active = host
            .summaries()
            .into_iter()
            .find(|summary| summary.active)?;
        Some(Leave::Record(route, active.id))
    }

    /// The module navigation, and Alt+Left back through the route stack.
    pub fn navigation(&mut self, ui: &mut egui::Ui, texts: &'static Catalog) -> Option<Leave> {
        let back =
            ui.input_mut(|input| input.consume_key(egui::Modifiers::ALT, egui::Key::ArrowLeft));
        let close = ui.input_mut(|input| input.consume_key(egui::Modifiers::COMMAND, egui::Key::W));
        let chosen = navigation::show(ui, self.routes.current(), &mut self.drawer_open, texts);
        let record = if close { self.active_record() } else { None };
        chosen
            .map(Leave::To)
            .or(back.then_some(Leave::Back))
            .or(record)
    }

    /// C03 header bar: the title of the current module on the left and the
    /// global search on the right, above every page.
    pub fn header(&mut self, ui: &mut egui::Ui, language: Language, commands: &mut Vec<Command>) {
        let texts = crate::i18n::catalog(language);
        let title = texts.tr(self.routes.current().title());
        ui.horizontal(|ui| {
            ui.heading(title);
            crate::widgets::align::right(ui, "header-search", |ui| {
                self.search_box(ui, language, commands);
            });
        });
        ui.add_space(HEADER_GAP);
        ui.separator();
        ui.add_space(HEADER_GAP);
    }

    /// Draws the current feature and returns where it asks to go.
    pub fn feature(
        &mut self,
        ui: &mut egui::Ui,
        language: Language,
        commands: &mut Vec<Command>,
    ) -> Option<Leave> {
        let strip = self.strip(ui, language);
        let feature: &mut dyn Feature = self.features.get(self.routes.current())?;
        let mut cx = Context::new(language, &mut self.tags, commands);
        feature.show(ui, &mut cx);
        strip.or(cx.requested())
    }

    /// The C66 strip, when more than one record is open. Choosing a record
    /// shows it without asking: every draft stays where it is.
    fn strip(&mut self, ui: &mut egui::Ui, language: Language) -> Option<Leave> {
        let entries = records::open(&mut self.features);
        let texts = crate::i18n::catalog(language);
        match strip::show(ui, &entries, self.routes.current(), texts)? {
            strip::Action::Close(route, draft) => Some(Leave::Record(route, draft)),
            strip::Action::Show(route, draft) => {
                self.routes.go(route);
                if let Some(host) = self.features.get(route).and_then(|module| module.records()) {
                    host.show_record(draft);
                }
                None
            }
        }
    }
}
