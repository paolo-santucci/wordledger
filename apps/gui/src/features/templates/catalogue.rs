//! The Templates tab of V28: the catalogue, bounded and paged, with its filter,
//! its empty and error states and the actions on the selected template.
// <!-- CANON GAP: V28 lists Language and Modified columns and a "New template"
// action; a listed template carries neither, and no operation creates a template
// from nothing (one is derived, imported or mapped from a legacy file). -->

use eframe::egui;
use wl_backend_api::{
    DocumentType, Language, PageRequest, TemplateId, TemplateQuery, TemplateRow, TemplateVersionRef,
};

use super::defaults::Defaults;
use super::labels;
use super::worker::{Reply, Request};
use crate::features::Context;
use crate::i18n::Catalog;
use crate::messages::Failure;
use crate::widgets::grid::{self, Column, GridEvent, Row};
use crate::widgets::paged::PagedList;
use crate::widgets::state::{self, PanelAction};
use crate::worker::{Command, RequestTag};

pub const LIST: &str = "templates_list";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Intent {
    Import,
    /// Opens the versions of a template.
    Open(TemplateId),
    /// Stages the latest published version as the global default.
    SetDefault(DocumentType, TemplateVersionRef),
}

#[derive(Default)]
pub struct Catalogue {
    list: PagedList<TemplateRow>,
    /// The filter as chosen, and as last asked for.
    filter: Option<DocumentType>,
    asked: Option<DocumentType>,
    selected: Option<usize>,
}

impl Catalogue {
    pub fn rows(&self) -> &[TemplateRow] {
        self.list.rows()
    }

    pub fn invalidate(&mut self) {
        self.list.invalidate();
        self.selected = None;
    }

    /// Sends the first page, when it is missing.
    pub fn load(&mut self, cx: &mut Context) {
        if !self.list.needs_load() {
            return;
        }
        let tag = self.list.refresh(cx.tags, LIST, self.asked.is_some());
        let query = TemplateQuery {
            doc_type: self.asked,
            page: PageRequest::default(),
        };
        cx.send(Command::Templates(tag, Request::List(query)));
    }

    fn more(&mut self, cx: &mut Context) {
        if let Some((tag, cursor)) = self.list.more(cx.tags, LIST) {
            let page = PageRequest {
                limit: None,
                cursor: Some(cursor),
            };
            let query = TemplateQuery {
                doc_type: self.asked,
                page,
            };
            cx.send(Command::Templates(tag, Request::List(query)));
        }
    }

    pub fn apply(&mut self, tag: RequestTag, result: Result<Reply, Failure>) {
        let result = result.and_then(|reply| match reply {
            Reply::Templates(page) => Ok(page),
            _ => Err(Failure::BackendUnavailable),
        });
        self.list.accept(tag, result);
    }

    fn selected_row(&self) -> Option<&TemplateRow> {
        self.list.rows().get(self.selected?)
    }

    pub fn show(
        &mut self,
        ui: &mut egui::Ui,
        defaults: &Defaults,
        language: Language,
        cx: &mut Context,
    ) -> Option<Intent> {
        let texts = cx.texts;
        let mut intent = None;
        ui.horizontal(|ui| {
            if ui.button(texts.tr("templates.action.import")).clicked() {
                intent = Some(Intent::Import);
            }
            self.filter_combo(ui, texts);
        });
        if self.filter != self.asked {
            self.asked = self.filter;
            self.invalidate();
        }
        if let Some(panel) = self.list.panel() {
            let create = texts.tr("templates.action.import");
            match state::show(ui, panel, Some(create), texts) {
                Some(PanelAction::Create) => intent = Some(Intent::Import),
                Some(PanelAction::Retry) => self.invalidate(),
                None => {}
            }
            return intent;
        }
        if let Some(failure) = self.list.failure() {
            state::error(ui, failure, texts);
        }
        self.grid(ui, defaults, language, cx);
        self.actions(ui, texts).or(intent)
    }

    fn filter_combo(&mut self, ui: &mut egui::Ui, texts: &'static Catalog) {
        let all = texts.tr("templates.filter.all");
        let shown = self
            .filter
            .map_or(all, |doc_type| texts.tr(labels::doc_type(doc_type)));
        let label = ui.label(texts.tr("templates.filter.label"));
        let combo = egui::ComboBox::from_id_salt("templates-filter")
            .selected_text(shown)
            .show_ui(ui, |ui| {
                ui.selectable_value(&mut self.filter, None, all);
                for doc_type in DocumentType::ALL {
                    let name = texts.tr(labels::doc_type(doc_type));
                    ui.selectable_value(&mut self.filter, Some(doc_type), name);
                }
            });
        combo.response.labelled_by(label.id);
    }

    fn grid(
        &mut self,
        ui: &mut egui::Ui,
        defaults: &Defaults,
        language: Language,
        cx: &mut Context,
    ) {
        let texts = cx.texts;
        let columns = [
            Column::text(texts.tr("templates.column.template"), 240.0),
            Column::text(texts.tr("templates.column.type"), 160.0),
            Column::text(texts.tr("templates.column.origin"), 130.0),
            Column::text(texts.tr("templates.column.version"), 100.0),
            Column::text(texts.tr("templates.column.validation"), 200.0),
            Column::text(texts.tr("templates.column.default"), 160.0),
        ];
        let rows = self.list.rows();
        let row = |index: usize| {
            let row = &rows[index];
            let version = row.latest_published.map_or_else(
                || "-".to_owned(),
                |latest| labels::version_no(latest.version_no),
            );
            let stored = match (row.latest_published, row.registered) {
                (None, _) => texts.tr("templates.status.unpublished"),
                (Some(_), false) => texts.tr("templates.status.not_stored"),
                (Some(_), true) => texts.tr("templates.status.published"),
            };
            let marker = if defaults.is_default(row.id) {
                texts.tr("templates.history.default")
            } else {
                ""
            };
            Row::new([
                labels::localized(&row.name, language).to_owned(),
                texts.tr(labels::doc_type(row.doc_type)).to_owned(),
                texts.tr(labels::origin(row.origin)).to_owned(),
                version,
                stored.to_owned(),
                marker.to_owned(),
            ])
        };
        let count = rows.len();
        let event = grid::show(
            ui,
            "templates-catalogue",
            &columns,
            count,
            self.selected,
            self.list.has_more(),
            row,
            texts,
        );
        match event {
            Some(GridEvent::Select(index) | GridEvent::Open(index)) => self.selected = Some(index),
            Some(GridEvent::More) => self.more(cx),
            None => {}
        }
    }

    fn actions(&self, ui: &mut egui::Ui, texts: &'static Catalog) -> Option<Intent> {
        let row = self.selected_row();
        let mut intent = None;
        ui.horizontal(|ui| {
            let versions = egui::Button::new(texts.tr("templates.action.versions"));
            if ui.add_enabled(row.is_some(), versions).clicked() {
                intent = row.map(|row| Intent::Open(row.id));
            }
            let pinned = row.and_then(|row| Some((row.doc_type, row.latest_published?)));
            let set = egui::Button::new(texts.tr("templates.action.set_default"));
            if ui.add_enabled(pinned.is_some(), set).clicked() {
                intent = pinned.map(|(doc_type, latest)| Intent::SetDefault(doc_type, latest));
            }
        });
        intent
    }
}
