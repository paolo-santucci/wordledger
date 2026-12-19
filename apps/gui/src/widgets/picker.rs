//! The C19 searchable entity picker. Its owner loads the choices; a stale
//! reply is rejected by the list, and Cancel leaves the field as it was.

use eframe::egui;

use super::metrics::{PICKER_HEIGHT, PICKER_WIDTH, ROW_HEIGHT};
use super::paged::PagedList;
use super::scroll;
use super::state::{self, PanelAction};
use crate::i18n::Catalog;

pub struct Choice<Id> {
    pub id: Id,
    pub name: String,
    /// What tells two equal names apart, such as the code.
    pub detail: String,
}

pub struct Picker<Id> {
    open: bool,
    focus_search: bool,
    pub search: String,
    pub choices: PagedList<Choice<Id>>,
}

impl<Id> Default for Picker<Id> {
    fn default() -> Self {
        Self {
            open: false,
            focus_search: false,
            search: String::new(),
            choices: PagedList::default(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PickerEvent<Id> {
    /// Load the first page for `search`: the text changed or Retry was chosen.
    Search,
    More,
    Create,
    Chosen(Id),
}

impl<Id: Copy> Picker<Id> {
    /// The owner then loads the first page.
    pub fn open(&mut self) {
        *self = Self::default();
        self.open = true;
        self.focus_search = true;
    }

    pub fn show(
        &mut self,
        ctx: &egui::Context,
        title: &str,
        create: Option<&str>,
        texts: &'static Catalog,
    ) -> Option<PickerEvent<Id>> {
        if !self.open {
            return None;
        }
        let modal = egui::Modal::new(egui::Id::new("entity-picker")).show(ctx, |ui| {
            ui.set_width(PICKER_WIDTH.min(ui.ctx().content_rect().width() * 0.9));
            ui.strong(title);
            let searched = self.search_field(ui, texts);
            let chosen = self.list(ui, create, texts);
            let cancel = ui.button(texts.tr("policy.confirm.cancel")).clicked();
            (chosen.or(searched), cancel)
        });
        let close = modal.should_close();
        let (event, cancel) = modal.inner;
        self.open = !(cancel || close || matches!(event, Some(PickerEvent::Chosen(_))));
        event
    }

    fn search_field(
        &mut self,
        ui: &mut egui::Ui,
        texts: &'static Catalog,
    ) -> Option<PickerEvent<Id>> {
        let label = ui.label(texts.tr("shell.picker.search"));
        let search = ui.add(crate::widgets::form::line(&mut self.search));
        let search = search.labelled_by(label.id);
        if std::mem::take(&mut self.focus_search) {
            search.request_focus();
        }
        search.changed().then_some(PickerEvent::Search)
    }

    fn list(
        &self,
        ui: &mut egui::Ui,
        create: Option<&str>,
        texts: &'static Catalog,
    ) -> Option<PickerEvent<Id>> {
        if let Some(panel) = self.choices.panel() {
            return state::show(ui, panel, create, texts).map(|action| match action {
                PanelAction::Create => PickerEvent::Create,
                PanelAction::Retry => PickerEvent::Search,
            });
        }
        let mut event = None;
        let rows = self.choices.rows();
        let shown = egui::ScrollArea::vertical()
            .scroll_source(scroll::SOURCE)
            .max_height(PICKER_HEIGHT / 2.0)
            .show_rows(ui, ROW_HEIGHT, rows.len(), |ui, visible| {
                for choice in &rows[visible] {
                    let text = format!("{} · {}", choice.name, choice.detail);
                    let button = egui::Button::selectable(false, text)
                        .min_size(egui::vec2(ui.available_width(), ROW_HEIGHT));
                    let response = ui.add(button);
                    if response.gained_focus() {
                        response.scroll_to_me(None);
                    }
                    if response.clicked() {
                        event = Some(PickerEvent::Chosen(choice.id));
                    }
                }
            });
        scroll::unfocusable(ui, shown.id);
        if let Some(failure) = self.choices.failure() {
            let retry = state::error(ui, failure, texts);
            event = retry.map(|_| PickerEvent::More).or(event);
        }
        if self.choices.has_more() && ui.button(texts.tr("shell.grid.more")).clicked() {
            event = Some(PickerEvent::More);
        }
        event
    }
}
