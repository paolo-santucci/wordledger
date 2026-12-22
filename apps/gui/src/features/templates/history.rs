//! V118: the versions of a template. A published or built-in version never
//! changes: it can be customized or cloned into a draft, selected as the default
//! for new documents or exported; only a draft is edited.
// <!-- CANON GAP: V42 and C47 give the version list no text of its own for a
// template without versions; the shared empty state is drawn. -->

use eframe::egui;
use wl_backend_api::{
    ColumnId, Language, TemplateOrigin, TemplateVersionId, TemplateVersionView, TemplateView,
    VersionState,
};

use super::labels;
use super::lists::{self, Spec};
use crate::i18n::Catalog;
use crate::widgets::form;
use crate::widgets::grid::core::{GridCore, SelectionMode};
use crate::widgets::grid::core_view::{self, CoreAction, CoreSpec};
use crate::widgets::grid::view::{Cell, GridRows};
use crate::widgets::metrics::{CONTROL_HEIGHT, SECTION_GAP};
use crate::widgets::state::{self, Panel};

const SALT: &str = "templates-versions";
const COLUMNS: [Spec; 6] = [
    ("version", "templates.column.version", 70),
    ("state", "templates.column.state", 150),
    ("languages", "templates.column.languages", 130),
    ("schema", "templates.column.schema", 70),
    ("documents", "templates.column.documents", 170),
    ("default", "templates.column.default", 110),
];

/// The version list of the open template, keyed by version id.
pub struct Versions {
    core: GridCore<TemplateVersionId>,
    /// The newest version was selected once; after that only the reader selects.
    started: bool,
}

impl Default for Versions {
    fn default() -> Self {
        Self {
            core: lists::core(&COLUMNS, SelectionMode::Single),
            started: false,
        }
    }
}

impl Versions {
    pub fn selected(&self) -> Option<TemplateVersionId> {
        self.core.selection().ids().next().copied()
    }

    /// The versions were read: a selection that is gone is dropped, never moved.
    pub fn loaded(&mut self, view: &TemplateView) {
        let versions = ordered(view);
        let ids: Vec<TemplateVersionId> = versions.iter().map(|v| v.reference.version).collect();
        self.core.loaded(&ids, None);
        if !self.started
            && let Some(newest) = ids.first()
        {
            self.started = true;
            let _ = self.core.select(*newest);
        }
    }

    #[cfg(test)]
    pub fn select(&mut self, version: TemplateVersionId) {
        let _ = self.core.select(version);
    }

    pub fn returning(&mut self) {
        self.core.reveal_cursor_on_return();
    }
}

/// The versions as the grid reads them.
struct Rows<'a> {
    versions: &'a [&'a TemplateVersionView],
    origin: TemplateOrigin,
    default_version: Option<TemplateVersionId>,
    texts: &'static Catalog,
}

impl GridRows<TemplateVersionId> for Rows<'_> {
    fn len(&self) -> usize {
        self.versions.len()
    }

    fn id(&self, index: usize) -> TemplateVersionId {
        self.versions[index].reference.version
    }

    fn cell(&self, index: usize, column: &ColumnId) -> Cell {
        let (version, texts) = (self.versions[index], self.texts);
        Cell::text(match column.as_str() {
            "version" => labels::version_no(version.reference.version_no),
            "state" => texts
                .tr(labels::version_state(version.state, self.origin))
                .to_owned(),
            "languages" => {
                let languages: Vec<&str> = version
                    .languages
                    .iter()
                    .map(|language| texts.tr(labels::language(*language)))
                    .collect();
                languages.join(" / ")
            }
            "schema" => version.schema_major.to_string(),
            "documents" if version.used => texts.tr("templates.history.used").to_owned(),
            "documents" => texts.tr("templates.history.unused").to_owned(),
            _ if self.default_version == Some(version.reference.version) => {
                texts.tr("templates.history.default").to_owned()
            }
            _ => String::new(),
        })
    }
}

/// What may be done with one version.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Actions {
    pub customize: bool,
    pub clone_draft: bool,
    pub edit: bool,
    pub select_default: bool,
    pub export: bool,
}

pub fn actions(version: &TemplateVersionView, _origin: TemplateOrigin) -> Actions {
    let published = version.state == VersionState::Published;
    Actions {
        customize: published,
        clone_draft: published,
        edit: version.state == VersionState::Draft,
        select_default: published,
        export: published,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Intent {
    Customize(TemplateVersionId),
    CloneDraft(TemplateVersionId),
    Edit(TemplateVersionId),
    SelectDefault(TemplateVersionId),
    Export(TemplateVersionId),
    Back,
}

/// The versions, newest first.
pub fn ordered(view: &TemplateView) -> Vec<&TemplateVersionView> {
    let mut versions: Vec<&TemplateVersionView> = view.versions.iter().collect();
    versions.sort_by_key(|version| std::cmp::Reverse(version.reference.version_no));
    versions
}

/// The newest version is selected until the reader picks another.
pub fn show(
    ui: &mut egui::Ui,
    view: &TemplateView,
    list: &mut Versions,
    default_version: Option<TemplateVersionId>,
    language: Language,
    texts: &'static Catalog,
) -> Option<Intent> {
    let mut intent = None;
    if ui.button(texts.tr("templates.history.back")).clicked() {
        intent = Some(Intent::Back);
    }
    ui.heading(labels::localized(&view.row.name, language));
    form::read_only(
        ui,
        texts.tr("templates.column.type"),
        texts.tr(labels::doc_type(view.row.doc_type)),
    );
    if let Some(description) = &view.description {
        ui.label(labels::localized(description, language));
    }
    ui.label(texts.tr("templates.history.immutable"));
    let versions = ordered(view);
    if versions.is_empty() {
        let _ = state::show(ui, Panel::NoData, None, texts);
        return intent;
    }
    let rows = Rows {
        versions: &versions,
        origin: view.row.origin,
        default_version,
        texts,
    };
    // The actions on the selected version stay below the grid, in sight.
    let height = ui.available_height() - (CONTROL_HEIGHT + SECTION_GAP) * 2.0;
    let room = egui::vec2(ui.available_width(), height.max(0.0));
    ui.allocate_ui(room, |ui| grid(ui, list, &rows));
    let chosen = list.selected().and_then(|id| {
        let mut all = versions.iter();
        all.find(|version| version.reference.version == id)
    });
    intent = buttons(ui, chosen.copied(), view.row.origin, texts).or(intent);
    if let Some(version) = chosen {
        files(ui, version, texts);
    }
    intent
}

fn grid(ui: &mut egui::Ui, list: &mut Versions, rows: &Rows) {
    let columns = lists::infos(&COLUMNS, rows.texts);
    let spec = CoreSpec {
        id_salt: SALT,
        columns: &columns,
        label: rows.texts.tr("templates.title"),
        has_more: false,
        loading: false,
        texts: rows.texts,
    };
    for action in core_view::show(ui, &mut list.core, rows, &spec) {
        // Enter and a double click select, as a click does.
        if let CoreAction::Open(id) = action {
            let _ = list.core.select(id);
        }
    }
}

/// The actions of the selected version, all disabled without one.
fn buttons(
    ui: &mut egui::Ui,
    version: Option<&TemplateVersionView>,
    origin: TemplateOrigin,
    texts: &'static Catalog,
) -> Option<Intent> {
    let allowed = version.map(|version| actions(version, origin));
    let id = version.map(|version| version.reference.version);
    let mut intent = None;
    ui.horizontal_wrapped(|ui| {
        type Entry = (
            &'static str,
            fn(&Actions) -> bool,
            fn(TemplateVersionId) -> Intent,
        );
        let entries: [Entry; 5] = [
            (
                "templates.history.customize",
                |a| a.customize,
                Intent::Customize,
            ),
            (
                "templates.history.clone",
                |a| a.clone_draft,
                Intent::CloneDraft,
            ),
            ("templates.history.edit", |a| a.edit, Intent::Edit),
            (
                "templates.history.select",
                |a| a.select_default,
                Intent::SelectDefault,
            ),
            ("templates.history.export", |a| a.export, Intent::Export),
        ];
        for (context, enabled, wanted) in entries {
            let enabled = allowed.as_ref().is_some_and(enabled);
            let button = egui::Button::new(texts.tr(context));
            if ui.add_enabled(enabled, button).clicked() {
                intent = id.map(wanted);
            }
        }
    });
    intent
}

/// The files of the selected version. CANON GAP: V118 also asks for the source
/// hash and the asset and package manifest, which the version view does not
/// carry.
fn files(ui: &mut egui::Ui, version: &TemplateVersionView, texts: &'static Catalog) {
    ui.weak(texts.tr("templates.history.files"));
    for path in &version.files {
        ui.label(&path.0);
    }
}
