//! The Templates tab of V28: the catalogue, bounded and paged, with its filter,
//! its empty and error states and the actions on the selected template.
// <!-- CANON GAP: V42 words the empty filtered list "No matching records"; no
// catalog has it, so the shared no-match state is drawn with the Clear filters
// text of the invoices catalog. -->
// <!-- CANON GAP: V28 lists Language and Modified columns and a "New template"
// action; a listed template carries neither, and no operation creates a template
// from nothing (one is derived, imported or mapped from a legacy file). -->

use eframe::egui;
use wl_backend_api::{
    ColumnId, DocumentType, Language, PageRequest, TemplateId, TemplateQuery, TemplateRow,
    TemplateVersionRef,
};

use super::defaults::Defaults;
use super::labels;
use super::lists::{self, Spec};
use super::worker::{Reply, Request};
use crate::features::Context;
use crate::i18n::Catalog;
use crate::messages::Failure;
use crate::widgets::grid::core::{GridCore, SelectionMode};
use crate::widgets::grid::core_view::{self, CoreAction, CoreSpec};
use crate::widgets::grid::view::{Cell, GridRows};
use crate::widgets::metrics::{CONTROL_HEIGHT, SECTION_GAP};
use crate::widgets::paged::PagedList;
use crate::widgets::state::{self, Panel, PanelAction};
use crate::worker::{Command, RequestTag};

pub const LIST: &str = "templates_list";
const SALT: &str = "templates-catalogue";
const COLUMNS: [Spec; 6] = [
    ("template", "templates.column.template", 200),
    ("type", "templates.column.type", 120),
    ("origin", "templates.column.origin", 90),
    ("version", "templates.column.version", 70),
    ("validation", "templates.column.validation", 160),
    ("default", "templates.column.default", 110),
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Intent {
    Import,
    /// Opens the versions of a template.
    Open(TemplateId),
    /// Stages the latest published version as the global default.
    SetDefault(DocumentType, TemplateVersionRef),
}

pub struct Catalogue {
    list: PagedList<TemplateRow>,
    /// The filter as chosen, and as last asked for.
    pub(super) filter: Option<DocumentType>,
    asked: Option<DocumentType>,
    pub(super) core: GridCore<TemplateId>,
    /// A following page is on its way.
    loading_more: bool,
}

impl Default for Catalogue {
    fn default() -> Self {
        Self {
            list: PagedList::default(),
            filter: None,
            asked: None,
            core: lists::core(&COLUMNS, SelectionMode::Single),
            loading_more: false,
        }
    }
}

/// The loaded templates as the grid reads them.
struct Rows<'a> {
    rows: &'a [TemplateRow],
    defaults: &'a Defaults,
    language: Language,
    texts: &'static Catalog,
}

impl GridRows<TemplateId> for Rows<'_> {
    fn len(&self) -> usize {
        self.rows.len()
    }

    fn id(&self, index: usize) -> TemplateId {
        self.rows[index].id
    }

    fn cell(&self, index: usize, column: &ColumnId) -> Cell {
        let (row, texts) = (&self.rows[index], self.texts);
        Cell::text(match column.as_str() {
            "template" => labels::localized(&row.name, self.language).to_owned(),
            "type" => texts.tr(labels::doc_type(row.doc_type)).to_owned(),
            "origin" => texts.tr(labels::origin(row.origin)).to_owned(),
            "version" => row.latest_published.map_or_else(
                || "-".to_owned(),
                |latest| labels::version_no(latest.version_no),
            ),
            "validation" => texts
                .tr(match (row.latest_published, row.registered) {
                    (None, _) => "templates.status.unpublished",
                    (Some(_), false) => "templates.status.not_stored",
                    (Some(_), true) => "templates.status.published",
                })
                .to_owned(),
            _ if self.defaults.is_default(row.id) => {
                texts.tr("templates.history.default").to_owned()
            }
            _ => String::new(),
        })
    }
}

impl Catalogue {
    pub fn rows(&self) -> &[TemplateRow] {
        self.list.rows()
    }

    /// Drops the pages. The selection waits for them to be read again.
    pub fn invalidate(&mut self) {
        self.list.invalidate();
        self.core.load_pending();
        self.loading_more = false;
    }

    /// The page shows the list again, at the row the reader left.
    pub fn returning(&mut self) {
        self.core.reveal_cursor_on_return();
    }

    /// Sends the first page, when it is missing.
    pub fn load(&mut self, cx: &mut Context) {
        if !self.list.needs_load() {
            return;
        }
        self.loading_more = false;
        let tag = self.list.refresh(cx.tags, LIST, self.asked.is_some());
        let query = TemplateQuery {
            doc_type: self.asked,
            page: PageRequest::default(),
        };
        cx.send(Command::Templates(tag, Request::List(query)));
    }

    fn more(&mut self, cx: &mut Context) {
        if let Some((tag, cursor)) = self.list.more(cx.tags, LIST) {
            self.loading_more = true;
            self.core.load_pending();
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
        let arrived = result.is_ok();
        if !self.list.accept(tag, result) {
            return;
        }
        self.loading_more = false;
        if arrived {
            let ids: Vec<TemplateId> = self.list.rows().iter().map(|row| row.id).collect();
            self.core.loaded(&ids, self.list.total());
        } else {
            self.core.load_failed();
        }
    }

    fn selected_row(&self) -> Option<&TemplateRow> {
        let id = self.core.selection().ids().next()?;
        self.list.rows().iter().find(|row| row.id == *id)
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
            return self.panel(ui, panel, texts).or(intent);
        }
        if let Some(failure) = self.list.failure()
            && state::error(ui, failure, texts) == Some(PanelAction::Retry)
        {
            self.more(cx);
        }
        // The actions stay below the grid, in sight.
        let height = ui.available_height() - CONTROL_HEIGHT - SECTION_GAP;
        let room = egui::vec2(ui.available_width(), height.max(0.0));
        ui.allocate_ui(room, |ui| self.grid(ui, defaults, language, cx));
        self.actions(ui, texts).or(intent)
    }

    fn panel(
        &mut self,
        ui: &mut egui::Ui,
        panel: Panel,
        texts: &'static Catalog,
    ) -> Option<Intent> {
        let create = texts.tr("templates.action.import");
        let action = state::show(ui, panel, Some(create), texts);
        if panel == Panel::NoMatches {
            let clear = ui.vertical_centered(|ui| ui.button(texts.tr("invoices.filter.clear")));
            if clear.inner.clicked() {
                self.filter = None;
            }
        }
        match action {
            Some(PanelAction::Create) => return Some(Intent::Import),
            Some(PanelAction::Retry) => self.invalidate(),
            None => {}
        }
        None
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
        let columns = lists::infos(&COLUMNS, texts);
        let rows = Rows {
            rows: self.list.rows(),
            defaults,
            language,
            texts,
        };
        let spec = CoreSpec {
            id_salt: SALT,
            columns: &columns,
            label: texts.tr("templates.title"),
            has_more: self.list.has_more(),
            loading: self.loading_more,
            texts,
        };
        for action in core_view::show(ui, &mut self.core, &rows, &spec) {
            match action {
                // Enter and a double click select, as a click does.
                CoreAction::Open(id) => {
                    let _ = self.core.select(id);
                }
                CoreAction::More => self.more(cx),
                CoreAction::Selected(_) => {}
            }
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
