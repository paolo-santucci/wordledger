//! The global search box (FR-32, C23, V39): a labelled entry that Ctrl+K and
//! Ctrl+Shift+F focus, the results under it, and what a choice does. A hit
//! opens its record, or a truncated result opens the grid of its module with the
//! same text; both ask the V43 guard first, so no draft is lost.

use eframe::egui;
use wl_backend_api::Language;

use super::{Leave, Shell, records};
use crate::features::Context;
use crate::features::search::{self, Ask, ENTRY_LIMIT, open};
use crate::i18n::Catalog;
use crate::widgets::metrics::CONTROL_HEIGHT;
use crate::worker::Command;

const ENTRY_WIDTH: f32 = 280.0;
const POPUP_WIDTH: f32 = 480.0;
const POPUP_HEIGHT: f32 = 360.0;
const POPUP_GAP: f32 = 4.0;

impl Shell {
    /// Draws the entry and, while it is open, the results under it.
    pub(crate) fn search_box(
        &mut self,
        ui: &mut egui::Ui,
        language: Language,
        commands: &mut Vec<Command>,
    ) {
        let texts = crate::i18n::catalog(language);
        let id = egui::Id::new("search-entry");
        if jumped(ui) {
            ui.memory_mut(|memory| memory.request_focus(id));
            self.features.search.reopen();
        }
        let now = ui.input(|input| input.time);
        let entry = entry(ui, &mut self.features.search, id, now, texts);
        let mut cx = Context::new(language, &mut self.tags, commands);
        if let Some(wait) = self.features.search.tick(now, &mut cx) {
            ui.ctx().request_repaint_after(wait);
        }
        self.show_results(ui, &entry, texts);
        if let Some(ask) = self.features.search.take_ask() {
            self.follow(ask, language, commands);
        }
    }

    fn show_results(&mut self, ui: &mut egui::Ui, entry: &egui::Response, texts: &'static Catalog) {
        let search = &mut self.features.search;
        if !search.open || search.text.trim().is_empty() {
            return;
        }
        let corner = entry.rect.left_bottom() + egui::vec2(0.0, POPUP_GAP);
        let area = egui::Area::new(egui::Id::new("search-results"))
            .order(egui::Order::Foreground)
            .fixed_pos(corner)
            .show(ui.ctx(), |ui| {
                egui::Frame::popup(ui.style()).show(ui, |ui| {
                    ui.set_width(POPUP_WIDTH);
                    egui::ScrollArea::vertical()
                        .max_height(POPUP_HEIGHT)
                        .show(ui, |ui| search::view::results(ui, search, texts));
                });
            });
        let pressed = ui.input(|input| input.pointer.any_pressed());
        let away = pressed && !area.response.contains_pointer() && !entry.contains_pointer();
        if away {
            search.close();
        }
    }

    /// Opens what the owner chose, unless a dirty form is asked about first.
    fn follow(&mut self, ask: Ask, language: Language, commands: &mut Vec<Command>) {
        let Some(route) = open::destination(&ask) else {
            return;
        };
        if !self.may_go(route) {
            return;
        }
        let mut cx = Context::new(language, &mut self.tags, commands);
        open::follow(&mut self.features, ask, &mut cx);
        self.features.search.close();
    }

    /// Shows `route` when no unsaved change is in the way. Staying in the module
    /// with a dirty form asks nothing, so the choice is not carried out.
    fn may_go(&mut self, route: super::Route) -> bool {
        if route == self.routes.current() {
            let dirty = records::dirty(&mut self.features, Leave::To(route));
            return !self.guard.is_open() && dirty.is_empty();
        }
        match self.leave(Leave::To(route)) {
            Some(leave) => {
                self.arrive(leave);
                true
            }
            None => false,
        }
    }
}

/// Ctrl+K, or the Ctrl+Shift+F of canon C23. The longer shortcut is read first.
fn jumped(ui: &egui::Ui) -> bool {
    let global = egui::Modifiers::COMMAND | egui::Modifiers::SHIFT;
    ui.input_mut(|input| {
        let by_shift = input.consume_key(global, egui::Key::F);
        let by_k = input.consume_key(egui::Modifiers::COMMAND, egui::Key::K);
        by_shift || by_k
    })
}

/// C23: a persistent label, the entry, and the clear control.
fn entry(
    ui: &mut egui::Ui,
    search: &mut search::Model,
    id: egui::Id,
    now: f64,
    texts: &'static Catalog,
) -> egui::Response {
    ui.horizontal(|ui| {
        let label = ui.label(texts.tr("search.label"));
        let field = egui::TextEdit::singleline(&mut search.text)
            .id(id)
            .char_limit(ENTRY_LIMIT)
            .desired_width(ENTRY_WIDTH)
            .min_size(egui::vec2(ENTRY_WIDTH, CONTROL_HEIGHT));
        let response = ui.add(field).labelled_by(label.id);
        let by_enter =
            response.lost_focus() && ui.input(|input| input.key_pressed(egui::Key::Enter));
        let by_escape =
            response.has_focus() && ui.input(|input| input.key_pressed(egui::Key::Escape));
        if response.changed() {
            search.edit(now);
        }
        if by_enter {
            search.submit();
        }
        if by_escape {
            search.close();
        }
        if !search.text.is_empty() {
            let clear = texts.tr("search.clear");
            let button = ui.button("\u{2715}");
            button.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, clear));
            if button.on_hover_text(clear).clicked() {
                search.clear();
            }
        }
        response
    })
    .inner
}
