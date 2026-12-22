//! The window shell of a ready dataset: module navigation (C04), the route
//! stack and the V43 guard of unsaved changes.

mod guard;
pub mod keys;
#[cfg(test)]
mod keys_matrix_tests;
#[cfg(test)]
mod keys_scan_tests;
#[cfg(test)]
mod keys_tests;
mod navigation;
mod records;
mod routes;
mod search_box;
#[cfg(test)]
mod shell_tests;
// The help dialog's acceptance sits with the help module; its file is listed
// among the files of the shortcut acceptance task and declared from here.
#[cfg(test)]
#[path = "../help/help_matrix_tests.rs"]
mod help_matrix_tests;
mod strip;

use eframe::egui;
use wl_backend_api::Language;

pub use guard::{Guard, Leave};
pub use routes::{Route, Routes};

use crate::features::handoff::Handoff;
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
    /// What the route of a `Leave::Start` receives once it is arrived at.
    pending: Option<(Route, Handoff)>,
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
        // Another way out asked over a start takes its place, and asks about
        // all that it would lose.
        let replaces_start = !matches!(leave, Leave::Start(_)) && self.pending.take().is_some();
        if !self.guard.is_open() || replaces_start {
            self.guarded = lost_by(&mut self.features, leave, self.routes.current());
        }
        self.guard.request(leave, !self.guarded.is_empty())
    }

    /// Holds what goes with a start, and gives the leave that carries it. While
    /// V43 is open the leave is refused, and what was held stays.
    pub fn hold(&mut self, route: Route, handoff: Handoff) -> Leave {
        if !self.guard.is_open() {
            self.pending = Some((route, handoff));
        }
        Leave::Start(route)
    }

    /// Gives the held hand-off to its module, once, when nothing is being asked.
    pub fn deliver(&mut self) {
        if self.guard.is_open() {
            return;
        }
        if let Some((route, handoff)) = self.pending.take()
            && let Some(feature) = self.features.get(route)
        {
            feature.receive(handoff);
        }
    }

    /// Ctrl+N, Ctrl+F and Esc, after the page of the current module is drawn.
    /// Returns the leave that a new record asks for.
    pub fn shortcuts(&mut self, ui: &egui::Ui, popup_was_open: bool) -> Option<Leave> {
        let route = self.routes.current();
        let feature = self.features.get(route)?;
        page_shortcuts(ui, feature, popup_was_open).then(|| self.hold(route, Handoff::New))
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
        let leave = self.guard.show(ctx, &mut subject, &mut cx);
        // Keep editing, or a save that failed: the start is forgotten.
        if leave.is_none() && !self.guard.is_open() {
            self.pending = None;
        }
        leave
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
            Leave::Start(route) => self.open_for_start(route),
            Leave::Close | Leave::Retry | Leave::Restore => {}
        }
    }

    /// A single open form makes way for what starts; open records stay.
    fn open_for_start(&mut self, route: Route) {
        self.routes.go(route);
        if let Some(feature) = self.features.get(route)
            && feature.records().is_none()
        {
            feature.close_editor();
        }
    }

    fn close_record(&mut self, route: Route, draft: DraftId) {
        if let Some(host) = self.features.get(route).and_then(|module| module.records()) {
            host.close_record(draft);
        }
    }

    /// Ctrl+Tab and Ctrl+Shift+Tab: shows the next or previous open record of
    /// the current module, wrapping round. Every draft stays where it is.
    fn cycle_records(&mut self, ui: &egui::Ui) {
        let previous = keys::take(ui, keys::Shortcut::PreviousRecord);
        let next = !previous && keys::take(ui, keys::Shortcut::NextRecord);
        if !(previous || next) {
            return;
        }
        let Some(host) = self
            .features
            .get(self.routes.current())
            .and_then(|m| m.records())
        else {
            return;
        };
        let summaries = host.summaries();
        let count = summaries.len();
        let Some(at) = summaries.iter().position(|summary| summary.active) else {
            return;
        };
        if count < 2 {
            return;
        }
        let to = if next {
            (at + 1) % count
        } else {
            (at + count - 1) % count
        };
        host.show_record(summaries[to].id);
        // egui moves the focus on any Tab; it belongs to no widget of the record
        // that was left, and must not land in a field of the one now shown.
        ui.memory_mut(|memory| {
            memory.move_focus(egui::FocusDirection::None);
            if let Some(id) = memory.focused() {
                memory.surrender_focus(id);
            }
        });
        ui.ctx().request_repaint();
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
        let back = keys::take(ui, keys::Shortcut::Back);
        let close = keys::take(ui, keys::Shortcut::CloseRecord);
        self.cycle_records(ui);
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
        let requested = cx.requested();
        let handoff = cx.take_handoff();
        if strip.is_none()
            && let (Some(Leave::Start(route)), Some(handoff)) = (requested, handoff)
        {
            return Some(self.hold(route, handoff));
        }
        strip.or(requested)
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

/// The unsaved changes a leave would lose. A start loses nothing of a module
/// that keeps records, which opens one more; staying on its route, it loses
/// nothing of the other modules either.
fn lost_by(
    modules: &mut impl records::Modules,
    leave: Leave,
    current: Route,
) -> Vec<records::Guarded> {
    let Leave::Start(target) = leave else {
        return records::dirty(modules, leave);
    };
    let keeps_records = modules
        .module(target)
        .is_some_and(|module| module.records().is_some());
    let mut lost = records::dirty(modules, Leave::To(target));
    lost.retain(|item| {
        if item.route == target {
            !keeps_records
        } else {
            target != current
        }
    });
    lost
}

/// The shortcuts that act on a module's page. Each key is consumed only when
/// the module has a use for it, so none is taken for another meaning. Returns
/// whether a new record is asked for. `popup_was_open` is what was open before
/// the page was drawn: it had the Esc.
fn page_shortcuts(ui: &egui::Ui, feature: &mut dyn Feature, popup_was_open: bool) -> bool {
    if feature.can_start_new() && keys::take(ui, keys::Shortcut::New) {
        return true;
    }
    if let Some(field) = feature.local_search()
        && keys::take(ui, keys::Shortcut::LocalSearch)
    {
        ui.memory_mut(|memory| memory.request_focus(field));
        ui.ctx().request_repaint();
    }
    if !popup_was_open && keys::take(ui, keys::Shortcut::Escape) && feature.escape() {
        ui.ctx().request_repaint();
    }
    false
}
