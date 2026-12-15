//! V118: the versions of a template. A published or built-in version never
//! changes: it can be customized or cloned into a draft, selected as the default
//! for new documents or exported; only a draft is edited.

use eframe::egui;
use wl_backend_api::{
    Language, TemplateOrigin, TemplateVersionId, TemplateVersionView, TemplateView, VersionState,
};

use super::labels;
use crate::i18n::Catalog;
use crate::widgets::form;
use crate::widgets::grid::{self, Column, GridEvent, Row};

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

/// `selected` follows the newest version until the reader picks another.
pub fn show(
    ui: &mut egui::Ui,
    view: &TemplateView,
    selected: &mut Option<TemplateVersionId>,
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
    let chosen = versions
        .iter()
        .position(|version| Some(version.reference.version) == *selected)
        .unwrap_or(0);
    if let Some(version) = versions.get(chosen) {
        *selected = Some(version.reference.version);
    }
    let columns = [
        Column::text(texts.tr("templates.column.version"), 96.0),
        Column::text(texts.tr("templates.column.state"), 200.0),
        Column::text(texts.tr("templates.column.languages"), 128.0),
        Column::text(texts.tr("templates.column.schema"), 96.0),
        Column::text(texts.tr("templates.column.documents"), 200.0),
        Column::text(texts.tr("templates.column.default"), 160.0),
    ];
    let row = |index: usize| {
        let version = versions[index];
        let state = texts.tr(labels::version_state(version.state, view.row.origin));
        let used = if version.used {
            texts.tr("templates.history.used")
        } else {
            texts.tr("templates.history.unused")
        };
        let marker = if default_version == Some(version.reference.version) {
            texts.tr("templates.history.default")
        } else {
            ""
        };
        let languages: Vec<&str> = version
            .languages
            .iter()
            .map(|language| texts.tr(labels::language(*language)))
            .collect();
        Row::new([
            labels::version_no(version.reference.version_no),
            state.to_owned(),
            languages.join(" / "),
            version.schema_major.to_string(),
            used.to_owned(),
            marker.to_owned(),
        ])
    };
    let event = grid::show(
        ui,
        "templates-versions",
        &columns,
        versions.len(),
        Some(chosen),
        false,
        row,
        texts,
    );
    if let Some(GridEvent::Select(index) | GridEvent::Open(index)) = event
        && let Some(version) = versions.get(index)
    {
        *selected = Some(version.reference.version);
    }
    if let Some(version) = versions.get(chosen) {
        intent = buttons(ui, version, view.row.origin, texts).or(intent);
        files(ui, version, texts);
    }
    intent
}

fn buttons(
    ui: &mut egui::Ui,
    version: &TemplateVersionView,
    origin: TemplateOrigin,
    texts: &'static Catalog,
) -> Option<Intent> {
    let allowed = actions(version, origin);
    let id = version.reference.version;
    let mut intent = None;
    ui.horizontal_wrapped(|ui| {
        let mut button = |enabled: bool, context: &'static str, wanted: Intent| {
            let button = egui::Button::new(texts.tr(context));
            if ui.add_enabled(enabled, button).clicked() {
                intent = Some(wanted);
            }
        };
        button(
            allowed.customize,
            "templates.history.customize",
            Intent::Customize(id),
        );
        button(
            allowed.clone_draft,
            "templates.history.clone",
            Intent::CloneDraft(id),
        );
        button(allowed.edit, "templates.history.edit", Intent::Edit(id));
        button(
            allowed.select_default,
            "templates.history.select",
            Intent::SelectDefault(id),
        );
        button(
            allowed.export,
            "templates.history.export",
            Intent::Export(id),
        );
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
