//! The catalog views (V33 list, V34 editor). They draw what the model holds and
//! return what the owner asked for.
// <!-- CANON GAP: V34 picks a parent group or a group with the C19 search; the
// group lists of the contract have no search, so a C18 choice is used. -->
// <!-- CANON GAP: V34 offers languages as a finite choice; no language list
// exists, so the BCP 47 tag is typed. V33 "Default unit" has no stored field. -->

use std::cell::RefCell;

use eframe::egui;
use wl_backend_api::{ArchivedFilter, FieldId, ServiceGroupId, UnitId, UnitKind};

use super::Model;
use super::editing::{self, refused};
use super::model::{CatalogForm, Intent, Names, Record, Tab, Write};
use crate::features::{Context, Feature, PageLayout};
use crate::forms::pricing_editor::localized;
use crate::i18n::Catalog;
use crate::widgets::button::{self, ActionRole};
use crate::widgets::form::{self, Field};
use crate::widgets::grid::{self, Column, GridEvent, Row};
use crate::widgets::state::{self, PanelAction};
use crate::widgets::status::Tone;

const TABS: [(Tab, &str); 4] = [
    (Tab::Groups, "catalog.tab.groups"),
    (Tab::Services, "catalog.tab.services"),
    (Tab::Units, "catalog.tab.units"),
    (Tab::Ratios, "catalog.tab.ratios"),
];

const FILTERS: [(ArchivedFilter, &str); 3] = [
    (ArchivedFilter::Active, "catalog.filter.active"),
    (ArchivedFilter::Archived, "catalog.filter.archived"),
    (ArchivedFilter::All, "catalog.filter.all"),
];

const KINDS: [(UnitKind, &str); 5] = [
    (UnitKind::Words, "catalog.kind.words"),
    (UnitKind::Hours, "catalog.kind.hours"),
    (UnitKind::Pages, "catalog.kind.pages"),
    (UnitKind::Flat, "catalog.kind.flat"),
    (UnitKind::Custom, "catalog.kind.custom"),
];

impl Feature for Model {
    fn show(&mut self, ui: &mut egui::Ui, cx: &mut Context) {
        self.load(cx);
        let mut intent = if self.edit.open.is_some() {
            editor(ui, self, cx.texts)
        } else {
            list(ui, self, cx.texts)
        };
        let texts = cx.texts;
        let confirmed =
            self.edit
                .confirmation(ui.ctx(), |write| describe(write, texts), role, texts);
        intent = confirmed.map(Intent::Editor).or(intent);
        if let Some(intent) = intent {
            self.act(intent, cx);
            ui.ctx().request_repaint();
        }
    }

    fn invalidate(&mut self) {
        self.invalidate_all();
    }

    fn page_layout(&self) -> PageLayout {
        if self.edit.open.is_some() {
            PageLayout::OwnScroll
        } else {
            PageLayout::ShellScroll
        }
    }

    fn is_dirty(&self) -> bool {
        self.edit.is_dirty()
    }

    fn is_saving(&self) -> bool {
        self.edit.is_saving()
    }

    fn save(&mut self, cx: &mut Context) {
        self.act(Intent::Editor(editing::EditIntent::Save), cx);
    }

    fn discard(&mut self) {
        self.edit.discard();
    }

    fn close_editor(&mut self) {
        self.edit.close();
    }
}

/// FR-28: only the write that ends something is confirmed in the destructive role.
fn role(write: &Write) -> ActionRole {
    match write {
        Write::Archive(..) => ActionRole::Destructive,
        _ => ActionRole::Primary,
    }
}

fn describe(write: &Write, texts: &'static Catalog) -> (String, String, String) {
    let (title, consequence, accept) = match write {
        Write::Archive(..) => (
            "catalog.confirm.archive_title",
            "catalog.confirm.archive_body",
            "catalog.archive",
        ),
        Write::Unarchive(..) => (
            "catalog.confirm.unarchive_title",
            "catalog.confirm.unarchive_body",
            "catalog.unarchive",
        ),
        _ => (
            "catalog.confirm.save_title",
            "catalog.confirm.save_body",
            "catalog.confirm.save_accept",
        ),
    };
    [title, consequence, accept]
        .map(|context| texts.tr(context).to_owned())
        .into()
}

fn list(ui: &mut egui::Ui, model: &Model, texts: &'static Catalog) -> Option<Intent> {
    let mut intent = None;
    ui.horizontal_wrapped(|ui| {
        for (tab, name) in TABS {
            if ui
                .selectable_label(model.tab == tab, texts.tr(name))
                .clicked()
            {
                intent = Some(Intent::Tab(tab));
            }
        }
    });
    ui.horizontal_wrapped(|ui| {
        for (filter, name) in FILTERS {
            if ui.radio(model.filter == filter, texts.tr(name)).clicked() {
                intent = Some(Intent::Filter(filter));
            }
        }
    });
    intent = actions(ui, model, texts).or(intent);
    model.edit.show_failure(ui, texts);
    if let Some(panel) = model.list.panel() {
        let create = texts.tr("catalog.new");
        let action = state::show(ui, panel, Some(create), texts);
        return action
            .map(|action| match action {
                PanelAction::Create => Intent::New,
                PanelAction::Retry => Intent::Retry,
            })
            .or(intent);
    }
    if let Some(failure) = model.list.failure() {
        intent = state::error(ui, failure, texts)
            .map(|_| Intent::More)
            .or(intent);
    }
    table(ui, model, texts).or(intent)
}

/// The actions of the list and of its selected row.
fn actions(ui: &mut egui::Ui, model: &Model, texts: &'static Catalog) -> Option<Intent> {
    let selected = model
        .selected
        .and_then(|index| Some((index, model.list.rows().get(index)?)));
    let mut intent = None;
    ui.horizontal_wrapped(|ui| {
        if button::primary(ui, texts.tr("catalog.new")).clicked() {
            intent = Some(Intent::New);
        }
        let Some((index, record)) = selected else {
            return;
        };
        if record.can_edit() && ui.button(texts.tr("catalog.edit")).clicked() {
            intent = Some(Intent::Edit(index));
        }
        if !record.is_archived() {
            let archive = texts.tr("catalog.archive");
            if button::add(ui, ActionRole::Destructive, true, archive).clicked() {
                intent = Some(Intent::Archive(index));
            }
        }
        if record.can_unarchive() && ui.button(texts.tr("catalog.unarchive")).clicked() {
            intent = Some(Intent::Unarchive(index));
        }
    });
    intent
}

fn table(ui: &mut egui::Ui, model: &Model, texts: &'static Catalog) -> Option<Intent> {
    let titles: &[&str] = match model.tab {
        Tab::Groups => &["field.service_group.name", "field.service_group.parent"],
        Tab::Services => &[
            "field.service.name",
            "field.service.group",
            "field.service.service_type",
            "catalog.column.languages",
        ],
        Tab::Units => &["field.unit.name", "field.unit.kind"],
        Tab::Ratios => &["field.ratio.from", "field.ratio.to", "field.ratio.ratio"],
    };
    let columns: Vec<_> = titles
        .iter()
        .chain(&["catalog.column.status"])
        .map(|title| Column::text(texts.tr(title), 150.0))
        .collect();
    let empty = Names::default();
    let names = model.names.value().unwrap_or(&empty);
    let rows = model.list.rows();
    let row = |index: usize| row_of(&rows[index], names, model, texts);
    let event = grid::show(
        ui,
        "catalog",
        &columns,
        rows.len(),
        model.selected,
        model.list.has_more(),
        row,
        texts,
    );
    event.map(|event| match event {
        GridEvent::Select(index) => Intent::Select(index),
        GridEvent::Open(index) => Intent::Edit(index),
        GridEvent::More => Intent::More,
    })
}

fn group_name(names: &Names, id: ServiceGroupId) -> String {
    let found = names.groups.iter().find(|group| group.id == id);
    found.map(|group| group.name.clone()).unwrap_or_default()
}

fn unit_name(names: &Names, id: UnitId) -> String {
    let found = names.units.iter().find(|unit| unit.id == id);
    found.map(|unit| unit.name.clone()).unwrap_or_default()
}

fn kind_text(kind: Option<UnitKind>, code: &str, texts: &'static Catalog) -> String {
    let found = KINDS.iter().find(|(known, _)| Some(*known) == kind);
    found.map_or_else(|| code.to_owned(), |(_, name)| texts.tr(name).to_owned())
}

fn row_of(record: &Record, names: &Names, model: &Model, texts: &'static Catalog) -> Row {
    let cells = match record {
        Record::Group(view) => {
            let parent = view.parent.map(|id| group_name(names, id));
            vec![view.name.clone(), parent.unwrap_or_default()]
        }
        Record::Service(view) => vec![
            view.name.clone(),
            group_name(names, view.group),
            view.service_type.clone(),
            format!(
                "{} → {}",
                view.source_language.as_deref().unwrap_or("—"),
                view.target_language.as_deref().unwrap_or("—")
            ),
        ],
        Record::Unit(view) => vec![
            view.name.clone(),
            kind_text(view.kind.value, &view.kind.code, texts),
        ],
        Record::Ratio(view) => vec![
            unit_name(names, view.from),
            unit_name(names, view.to),
            localized(model.language(), &view.ratio),
        ],
    };
    let (tone, status) = match record {
        _ if record.is_archived() => (Tone::Warning, "catalog.status.archived"),
        Record::Unit(unit) if unit.kind.needs_review => (Tone::Warning, "catalog.status.review"),
        _ => (Tone::Neutral, "catalog.status.active"),
    };
    Row::new(cells).status(tone, texts.tr(status))
}

/// The fields and the failure scroll in the body; the commit bar stays below (C31).
fn editor(ui: &mut egui::Ui, model: &mut Model, texts: &'static Catalog) -> Option<Intent> {
    let focus = model.edit.take_focus();
    let empty = Names::default();
    let names = model.names.value().unwrap_or(&empty);
    let failure = model.names.failure();
    // The body edits the draft, the bar reads it: one after the other.
    let edit = RefCell::new(&mut model.edit);
    let body = |ui: &mut egui::Ui| {
        if let Some(failure) = failure {
            state::error(ui, failure, texts);
        }
        let mut edit = edit.borrow_mut();
        let open = edit.open.as_mut()?;
        let errors: Vec<_> = open.draft.errors().to_vec();
        let own = open.target.map(|target| target.id);
        form::error_summary(ui, &errors, texts);
        let first = errors.first().map(|error| error.field);
        let mut leading = focus && first.is_none();
        let mut field = |id, label: &'static str, required| {
            let error = errors
                .iter()
                .find(|error| **error == refused(id, error.reason));
            Field {
                label: texts.tr(label),
                required,
                error: error.map(|error| error.reason),
                focus: std::mem::take(&mut leading) || (focus && first == Some(id)),
            }
        };
        fields(ui, open.draft.value_mut(), names, own, &mut field, texts);
        let shown = |field, value| entry_text(field, value, names, texts);
        edit.messages(ui, shown, texts)
    };
    let bar = |ui: &mut egui::Ui| edit.borrow().bar(ui, texts);
    let (resolved, commit) = form::editor(ui, egui::Id::new("catalog-editor"), body, bar);
    commit.or(resolved).map(Intent::Editor)
}

/// An entry of a comparison: the name of a record or of a kind, never its code.
fn entry_text(field: FieldId, value: String, names: &Names, texts: &'static Catalog) -> String {
    let found = match field {
        FieldId::ServiceGroupParent | FieldId::ServiceGroup => names
            .groups
            .iter()
            .find(|group| group.id.0.to_string() == value)
            .map(|group| group.name.clone()),
        FieldId::RatioFrom | FieldId::RatioTo => names
            .units
            .iter()
            .find(|unit| unit.id.0.to_string() == value)
            .map(|unit| unit.name.clone()),
        FieldId::UnitKind => KINDS
            .iter()
            .find(|(kind, _)| format!("{kind:?}") == value)
            .map(|(_, name)| texts.tr(name).to_owned()),
        _ => None,
    };
    found.unwrap_or(value)
}

fn fields<'a>(
    ui: &mut egui::Ui,
    value: &mut CatalogForm,
    names: &Names,
    own: Option<wl_backend_api::RecordId>,
    field: &mut impl FnMut(wl_backend_api::FieldId, &'static str, bool) -> Field<'a>,
    texts: &'static Catalog,
) {
    use wl_backend_api::FieldId as F;
    let groups: Vec<_> = names
        .groups
        .iter()
        .filter(|group| group.archived_at.is_none() && Some(group.id.0) != own)
        .map(|group| (group.id, group.name.as_str()))
        .collect();
    let units: Vec<_> = names
        .units
        .iter()
        .filter(|unit| unit.archived_at.is_none())
        .map(|unit| (unit.id, unit.name.as_str()))
        .collect();
    match value {
        CatalogForm::Group { parent, name } => {
            let label = field(F::ServiceGroupName, "field.service_group.name", true);
            form::text(ui, label, name, texts);
            let label = field(F::ServiceGroupParent, "field.service_group.parent", false);
            editing::choice(ui, label, parent, &groups, texts);
        }
        CatalogForm::Service {
            group,
            name,
            service_type,
            source,
            target,
        } => {
            let label = field(F::ServiceGroup, "field.service.group", true);
            editing::choice(ui, label, group, &groups, texts);
            let label = field(F::ServiceName, "field.service.name", true);
            form::text(ui, label, name, texts);
            let label = field(F::ServiceServiceType, "field.service.service_type", true);
            form::text(ui, label, service_type, texts);
            let label = field(
                F::ServiceSourceLanguage,
                "field.service.source_language",
                false,
            );
            form::text(ui, label, source, texts);
            let label = field(
                F::ServiceTargetLanguage,
                "field.service.target_language",
                false,
            );
            form::text(ui, label, target, texts);
        }
        CatalogForm::Unit { kind, name } => {
            let label = field(F::UnitName, "field.unit.name", true);
            form::text(ui, label, name, texts);
            ui.label(texts.tr("field.unit.kind"));
            ui.horizontal_wrapped(|ui| {
                for (known, text) in KINDS {
                    ui.radio_value(kind, known, texts.tr(text));
                }
            });
        }
        CatalogForm::Ratio { from, to, ratio } => {
            let label = field(F::RatioFrom, "field.ratio.from", true);
            editing::choice(ui, label, from, &units, texts);
            let label = field(F::RatioTo, "field.ratio.to", true);
            editing::choice(ui, label, to, &units, texts);
            let label = field(F::RatioRatio, "field.ratio.ratio", true);
            form::number(ui, label, ratio, "×", texts);
        }
    }
}
