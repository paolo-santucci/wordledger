//! The settings views (V35 mode and statuses, V75 mode review, V137 status
//! editor). They draw what the model holds and return what the owner asked for.
// <!-- CANON GAP: V137 names a colour but the canon has no custom-status
// palette or swatch (OQ-27); the six colours are shown as words only. -->
// <!-- CANON GAP: V75 and C81 ask for consequence rows to be announced once;
// egui has no live region, and arrows move focus without selecting. -->

use eframe::egui;
use wl_backend_api::{
    ArchivedFilter, ColumnId, FieldError, FieldId, SpecialStatusId, SpecialStatusView,
    WorkflowMode, WorkflowView,
};

use super::model::{
    APPLIES_TO, COLOURS, Intent, ModeReview, STATUS_COLUMNS, StatusForm, column_infos, context_of,
};
use super::worker::Write;
use super::{Model, Page};
use crate::features::catalog::editing::{self, EditIntent};
use crate::features::{Context, Feature, PageLayout};
use crate::i18n::Catalog;
use crate::messages::Failure;
use crate::shell::keys::{self, Shortcut};
use crate::widgets::button::{self, ActionRole};
use crate::widgets::form::{self, Commit, Field};
use crate::widgets::grid::core_view::{self, CoreAction, CoreSpec};
use crate::widgets::grid::view::{Cell, GridRows};
use crate::widgets::metrics::SECTION_GAP;
use crate::widgets::mode;
use crate::widgets::state::{self, Panel, PanelAction};
use crate::widgets::status::Tone;

const FILTERS: [(ArchivedFilter, &str); 3] = [
    (ArchivedFilter::Active, "catalog.filter.active"),
    (ArchivedFilter::Archived, "catalog.filter.archived"),
    (ArchivedFilter::All, "catalog.filter.all"),
];

impl Feature for Model {
    fn show(&mut self, ui: &mut egui::Ui, cx: &mut Context) {
        self.load(cx);
        let texts = cx.texts;
        // An editor takes the page, as a record editor does, and scrolls its own
        // body above its fixed bar (`PageLayout::OwnScroll`).
        if self.numbering.editor.is_some() {
            return self.numbering.show(ui, cx);
        }
        if self.folders.is_editing() {
            return self.folders.show_editor(ui, cx);
        }
        if self.issuer.is_editing() {
            return self.issuer.show_editor(ui, cx);
        }
        if self.documents.is_editing() {
            return self.documents.show_editor(ui, cx);
        }
        let mut intent = if self.edit.open.is_some() {
            editor(ui, self, texts)
        } else if self.review.is_some() {
            review(ui, self, texts)
        } else if self.page == Page::Preferences {
            let focus = std::mem::take(&mut self.focus_page);
            self.preferences.show_page(ui, focus, cx)
        } else {
            let entry = preferences_entry(ui, std::mem::take(&mut self.focus_page), texts);
            let intent = overview(ui, self, texts).or(entry);
            ui.add_space(SECTION_GAP);
            self.base_currency.show(ui, cx);
            ui.add_space(SECTION_GAP);
            self.numbering.show(ui, cx);
            ui.add_space(SECTION_GAP);
            self.folders.show(ui, cx);
            ui.add_space(SECTION_GAP);
            self.issuer.show(ui, cx);
            ui.add_space(SECTION_GAP);
            self.documents.show(ui, cx);
            ui.add_space(SECTION_GAP);
            self.preferences.show_formats(ui, cx);
            intent
        };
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
        if self.editing() {
            PageLayout::OwnScroll
        } else {
            PageLayout::ShellScroll
        }
    }

    fn is_dirty(&self) -> bool {
        self.edit.is_dirty()
            || self.review.as_ref().is_some_and(ModeReview::is_dirty)
            || self.numbering.is_dirty()
            || self.base_currency.is_dirty()
            || self.folders.is_dirty()
            || self.issuer.is_dirty()
            || self.documents.is_dirty()
    }

    fn is_saving(&self) -> bool {
        self.edit.is_saving()
            || self.review.as_ref().is_some_and(ModeReview::is_saving)
            || self.numbering.is_saving()
            || self.base_currency.is_saving()
            || self.folders.is_saving()
            || self.issuer.is_saving()
            || self.documents.is_saving()
    }

    fn save(&mut self, cx: &mut Context) {
        if self.numbering.editor.is_some() {
            return self.numbering.save(cx);
        }
        if self.folders.is_dirty() {
            return self.folders.save(cx);
        }
        if self.issuer.is_dirty() {
            return self.issuer.save(cx);
        }
        if self.documents.is_dirty() {
            return self.documents.save(cx);
        }
        // Only its confirmation changes the base currency, and only the
        // overview shows it.
        let overview = self.edit.open.is_none() && self.review.is_none();
        if overview && self.base_currency.is_dirty() {
            self.page = Page::Overview;
            return self.base_currency.ask();
        }
        let intent = if self.review.is_some() {
            Intent::ApplyMode
        } else {
            Intent::Editor(EditIntent::Save)
        };
        self.act(intent, cx);
    }

    fn discard(&mut self) {
        self.edit.discard();
        self.review = None;
        self.numbering.close();
        self.base_currency.close();
        self.close_groups();
    }

    fn close_editor(&mut self) {
        self.edit.close();
        self.review = None;
        self.numbering.close();
        self.base_currency.close();
        self.close_groups();
    }
}

impl Model {
    /// Whether an editor drawn in the fixed frame of `form::editor` is open: the
    /// branches of `show` that take the page.
    fn editing(&self) -> bool {
        self.numbering.editor.is_some()
            || self.folders.is_editing()
            || self.issuer.is_editing()
            || self.documents.is_editing()
            || self.edit.open.is_some()
            || self.review.is_some()
    }

    fn close_groups(&mut self) {
        self.folders.close();
        self.issuer.close();
        self.documents.close();
    }
}

/// Ctrl+S of a bar with its own actions, from the shortcut registry. Behind a
/// modal dialog it does nothing and stays unconsumed (FR-30).
pub(super) fn save_key(ui: &egui::Ui) -> bool {
    keys::take(ui, Shortcut::Save)
}

/// C31: the dirty text, or the save in flight.
pub(super) fn state_text(ui: &mut egui::Ui, dirty: bool, saving: bool, texts: &'static Catalog) {
    if saving {
        ui.spinner();
        ui.label(texts.tr("shell.commit.saving"));
    } else if dirty {
        ui.label(texts.tr("shell.commit.dirty"));
    }
}

/// C31 for a bar whose actions are not Save and Cancel: the state on the left
/// and `actions` on the right, in the order given, so that Tab follows the
/// reading order. The row is pushed right by the width it took in the frame
/// before.
pub(super) fn action_row<R>(
    ui: &mut egui::Ui,
    state: impl FnOnce(&mut egui::Ui),
    actions: impl FnOnce(&mut egui::Ui) -> R,
) -> R {
    ui.separator();
    ui.horizontal(|ui| {
        state(ui);
        let width_id = ui.id().with("action-row");
        let last = ui
            .data(|data| data.get_temp::<f32>(width_id))
            .unwrap_or(0.0);
        ui.add_space((ui.available_width() - last).max(0.0));
        let row = ui.horizontal(actions);
        let width = row.response.rect.width();
        if (width - last).abs() > 0.5 {
            ui.data_mut(|data| data.insert_temp(width_id, width));
            ui.ctx().request_repaint();
        }
        row.inner
    })
    .inner
}

/// Only archiving is confirmed, and it ends the status (FR-28).
fn role(_: &Write) -> ActionRole {
    ActionRole::Destructive
}

/// Only archiving is confirmed.
fn describe(_: &Write, texts: &'static Catalog) -> (String, String, String) {
    let [title, body, accept] = [
        "settings.status.archive_title",
        "settings.status.archive_body",
        "settings.status.archive_accept",
    ]
    .map(|context| texts.tr(context).to_owned());
    (title, body, accept)
}

fn mode_name(mode: WorkflowMode) -> &'static str {
    match mode {
        WorkflowMode::Mixed => "shell.mode.mixed",
        WorkflowMode::Project => "shell.mode.project",
        WorkflowMode::Independent => "shell.mode.independent",
    }
}

/// The way to the Preferences page, at the top of Settings.
fn preferences_entry(ui: &mut egui::Ui, focus: bool, texts: &'static Catalog) -> Option<Intent> {
    let entry = ui.button(texts.tr("settings.preferences.open"));
    if focus {
        entry.request_focus();
    }
    ui.add_space(SECTION_GAP);
    entry.clicked().then_some(Intent::OpenPreferences)
}

/// V35: the committed mode, read only, and the statuses.
fn overview(ui: &mut egui::Ui, model: &mut Model, texts: &'static Catalog) -> Option<Intent> {
    let mut intent = committed_mode(ui, model, texts);
    ui.add_space(SECTION_GAP);
    ui.strong(texts.tr("settings.status.title"));
    intent = filters(ui, model, texts).or(intent);
    intent = actions(ui, model, texts).or(intent);
    model.edit.show_failure(ui, texts);
    if let Some(panel) = model.list.panel() {
        let action = state::show(ui, panel, Some(texts.tr("settings.status.new")), texts);
        let cleared = panel == Panel::NoMatches && clear_filters(ui, texts);
        let action = action.map(|action| match action {
            PanelAction::Create => Intent::New,
            PanelAction::Retry => Intent::Retry,
        });
        return cleared
            .then_some(Intent::Filter(ArchivedFilter::Active))
            .or(action)
            .or(intent);
    }
    table(ui, model, texts).or(intent)
}

fn committed_mode(ui: &mut egui::Ui, model: &Model, texts: &'static Catalog) -> Option<Intent> {
    if let Some(failure) = model.workflow.failure() {
        return state::error(ui, failure, texts).map(|_| Intent::Retry);
    }
    let Some(view) = model.workflow.value() else {
        loading(ui, texts);
        return None;
    };
    let label = texts.tr("field.workflow.mode");
    let name = view.mode.value.map(mode_name);
    let shown = name.map_or(view.mode.code.as_str(), |context| texts.tr(context));
    form::read_only(ui, label, shown);
    if name.is_none() {
        let color = ui.visuals().warn_fg_color;
        ui.colored_label(color, format!("⚠ {}", texts.tr("failure.needs_review")));
    }
    let change = egui::Button::new(texts.tr("settings.mode.change"));
    let clicked = ui.add_enabled(name.is_some(), change).clicked();
    clicked.then_some(Intent::ChangeMode)
}

fn loading(ui: &mut egui::Ui, texts: &'static Catalog) {
    ui.spinner();
    ui.label(texts.tr("shell.state.loading"));
}

/// What the bar of V75 needs of the review, read before the body takes it.
#[derive(Clone, Copy)]
struct ReviewBar {
    can_apply: bool,
    dirty: bool,
    saving: bool,
    focus_cancel: bool,
}

/// V75: the only place the mode changes.
fn review(ui: &mut egui::Ui, model: &mut Model, texts: &'static Catalog) -> Option<Intent> {
    let can_apply = model.can_apply();
    let open = model.review.as_mut()?;
    let bar = ReviewBar {
        can_apply,
        dirty: open.is_dirty(),
        saving: open.is_saving(),
        focus_cancel: std::mem::take(&mut open.focus_cancel),
    };
    let id = egui::Id::new("settings-mode-review");
    let (intent, chosen) = form::editor(
        ui,
        id,
        |ui| review_body(ui, model, texts),
        |ui| mode_bar(ui, bar, texts),
    );
    chosen.or(intent)
}

fn review_body(ui: &mut egui::Ui, model: &mut Model, texts: &'static Catalog) -> Option<Intent> {
    let review = model.review.as_mut()?;
    ui.strong(texts.tr("settings.mode.change_title"));
    let current = texts.tr(mode_name(review.current()));
    form::read_only(ui, texts.tr("settings.mode.current"), current);
    ui.label(texts.tr("settings.mode.new"));
    mode::show(ui, &mut review.selected, texts);
    ui.add_space(SECTION_GAP);
    consequences(ui, review.selected, texts);
    let intent = counts(ui, model.workflow.value(), model.workflow.failure(), texts);
    let changed = texts.tr("settings.mode.changed_none");
    form::read_only(ui, texts.tr("settings.mode.changed"), changed);
    ui.label(texts.tr("settings.mode.changed_detail"));
    let review = model.review.as_mut()?;
    mode_failure(ui, review.failure, texts);
    intent
}

fn consequences(ui: &mut egui::Ui, selected: WorkflowMode, texts: &'static Catalog) {
    let (jobs, projects) = match selected {
        WorkflowMode::Mixed => ("settings.mode.jobs_mixed", "settings.mode.projects_allowed"),
        WorkflowMode::Project => (
            "settings.mode.jobs_project",
            "settings.mode.projects_allowed",
        ),
        WorkflowMode::Independent => (
            "settings.mode.jobs_independent",
            "settings.mode.projects_forbidden",
        ),
    };
    form::read_only(ui, texts.tr("settings.mode.jobs"), texts.tr(jobs));
    form::read_only(ui, texts.tr("settings.mode.projects"), texts.tr(projects));
}

/// The counts of the backend; without them there is nothing to apply.
fn counts(
    ui: &mut egui::Ui,
    view: Option<&WorkflowView>,
    failure: Option<Failure>,
    texts: &'static Catalog,
) -> Option<Intent> {
    if let Some(view) = view {
        let (projects, jobs) = (view.projects.to_string(), view.jobs.to_string());
        let args = [("projects", projects.as_str()), ("jobs", jobs.as_str())];
        let text = texts.tr_args("settings.mode.counts", &args);
        form::read_only(ui, texts.tr("settings.mode.existing"), &text);
        return None;
    }
    let Some(failure) = failure else {
        loading(ui, texts);
        return None;
    };
    ui.label(texts.tr("settings.mode.counts_unavailable"));
    state::error(ui, failure, texts).map(|_| Intent::Retry)
}

fn mode_failure(ui: &mut egui::Ui, failure: Option<Failure>, texts: &'static Catalog) {
    let Some(failure) = failure else {
        return;
    };
    let color = ui.visuals().error_fg_color;
    if failure == Failure::from(wl_backend_api::BackendError::Conflict) {
        let text = texts.tr("settings.mode.changed_elsewhere");
        ui.colored_label(color, format!("⚠ {text}"));
        return;
    }
    let text = texts.tr("settings.mode.unchanged");
    ui.colored_label(color, format!("⚠ {text} {}", failure.message(texts)));
    if let Some(detail) = failure.detail(texts) {
        ui.label(detail);
    }
}

/// C31: Apply, then Cancel rightmost (AM-13). Cancel is safe, so it takes the
/// focus when the review opens.
fn mode_bar(ui: &mut egui::Ui, bar: ReviewBar, texts: &'static Catalog) -> Option<Intent> {
    let shortcut = save_key(ui);
    let chosen = action_row(
        ui,
        |ui| state_text(ui, bar.dirty, bar.saving, texts),
        |ui| {
            let apply = texts.tr("settings.mode.apply");
            let apply = button::add(ui, ActionRole::Primary, bar.can_apply, apply);
            let cancel = ui.button(texts.tr("shell.commit.cancel"));
            if bar.focus_cancel {
                cancel.request_focus();
            }
            let cancel = cancel.clicked().then_some(Intent::CancelMode);
            apply.clicked().then_some(Intent::ApplyMode).or(cancel)
        },
    );
    chosen.or(shortcut.then_some(Intent::ApplyMode))
}

fn filters(ui: &mut egui::Ui, model: &Model, texts: &'static Catalog) -> Option<Intent> {
    let mut intent = None;
    ui.horizontal_wrapped(|ui| {
        for (filter, name) in FILTERS {
            if ui.radio(model.filter == filter, texts.tr(name)).clicked() {
                intent = Some(Intent::Filter(filter));
            }
        }
    });
    intent
}

/// The actions of the list and of its selected row: without a selection the
/// single-record ones are drawn disabled.
fn actions(ui: &mut egui::Ui, model: &Model, texts: &'static Catalog) -> Option<Intent> {
    let selected = model.selected();
    let read_only = selected.is_some_and(|status| status.archived_at.is_some());
    let active = selected
        .filter(|status| status.archived_at.is_none())
        .map(|status| status.id);
    let mut intent = None;
    ui.horizontal_wrapped(|ui| {
        if ui.button(texts.tr("settings.status.new")).clicked() {
            intent = Some(Intent::New);
        }
        // An archived status is read only: it has no actions to disable.
        if read_only {
            return;
        }
        let edit = egui::Button::new(texts.tr("settings.status.edit"));
        if ui.add_enabled(active.is_some(), edit).clicked() {
            intent = active.map(Intent::Edit);
        }
        let archive = texts.tr("settings.status.archive");
        if button::add(ui, ActionRole::Destructive, active.is_some(), archive).clicked() {
            intent = active.map(Intent::Archive);
        }
    });
    intent
}

/// The Clear filters action of the no-match state (V42).
// <!-- CANON GAP: no catalog context is neutral to the module for Clear
// filters; the invoices one is reused, as the template lists do. -->
fn clear_filters(ui: &mut egui::Ui, texts: &'static Catalog) -> bool {
    let clear = ui.vertical_centered(|ui| ui.button(texts.tr("invoices.filter.clear")));
    clear.inner.clicked()
}

/// The loaded statuses as the grid reads them.
struct Rows<'a> {
    rows: &'a [SpecialStatusView],
    texts: &'static Catalog,
}

impl GridRows<SpecialStatusId> for Rows<'_> {
    fn len(&self) -> usize {
        self.rows.len()
    }

    fn id(&self, index: usize) -> SpecialStatusId {
        self.rows[index].id
    }

    fn cell(&self, index: usize, column: &ColumnId) -> Cell {
        let (status, texts) = (&self.rows[index], self.texts);
        match column.as_str() {
            "name" => Cell::text(status.name.as_str()),
            "colour" => Cell::text(texts.tr(context_of(&COLOURS, status.colour.value))),
            "applies_to" => Cell::text(texts.tr(context_of(&APPLIES_TO, status.applies_to.value))),
            _ if status.archived_at.is_some() => {
                Cell::status(Tone::Warning, texts.tr("catalog.status.archived"))
            }
            _ => Cell::status(Tone::Neutral, texts.tr("catalog.status.active")),
        }
    }
}

/// The statuses on the grid core. Every status is read at once, so there is
/// no later page; Enter and a double click edit an active status.
fn table(ui: &mut egui::Ui, model: &mut Model, texts: &'static Catalog) -> Option<Intent> {
    let columns = column_infos(&STATUS_COLUMNS, texts);
    let rows = Rows {
        rows: model.list.rows(),
        texts,
    };
    let spec = CoreSpec {
        id_salt: "special-statuses",
        columns: &columns,
        label: texts.tr("settings.status.title"),
        has_more: false,
        loading: false,
        texts,
    };
    let actions = core_view::show(ui, &mut model.core.0, &rows, &spec);
    actions.into_iter().find_map(|action| match action {
        CoreAction::Open(id) => Some(Intent::Edit(id)),
        // A click selects inside the core; nothing is paged.
        CoreAction::Selected(_) | CoreAction::More => None,
    })
}

/// The entry of a field, with its error and the focus it may take once.
fn field<'a>(label: &'a str, id: FieldId, errors: &[FieldError], focus: &mut bool) -> Field<'a> {
    let error = errors.iter().find(|error| error.field == id);
    let first = errors.first().is_none_or(|error| error.field == id);
    Field {
        label,
        required: true,
        error: error.map(|error| error.reason),
        focus: first && std::mem::take(focus),
    }
}

/// A choice among the values of one closed set.
fn choice<T: Copy + PartialEq>(
    ui: &mut egui::Ui,
    entry: Field,
    chosen: &mut Option<T>,
    table: &[(T, &'static str)],
    texts: &'static Catalog,
) {
    let options: Vec<_> = table
        .iter()
        .map(|&(value, context)| (value, texts.tr(context)))
        .collect();
    editing::choice(ui, entry, chosen, &options, texts);
}

/// V137. A status never changes the structural status of a record. The failure
/// and the comparison scroll with the fields; the bar stays below them. The bar
/// is `form::commit_bar` itself, as `Editing::bar` borrows the editing state
/// that the body holds.
fn editor(ui: &mut egui::Ui, model: &mut Model, texts: &'static Catalog) -> Option<Intent> {
    let mut focus = model.edit.take_focus();
    let (dirty, saving) = (model.edit.is_dirty(), model.edit.is_saving());
    let id = egui::Id::new("settings-status-editor");
    let (messages, commit) = form::editor(
        ui,
        id,
        |ui| status_body(ui, model, &mut focus, texts),
        |ui| form::commit_bar(ui, dirty, saving, texts),
    );
    let commit = commit.map(|commit| match commit {
        Commit::Save => EditIntent::Save,
        Commit::Cancel => EditIntent::Cancel,
    });
    commit.or(messages).map(Intent::Editor)
}

fn status_body(
    ui: &mut egui::Ui,
    model: &mut Model,
    focus: &mut bool,
    texts: &'static Catalog,
) -> Option<EditIntent> {
    let open = model.edit.open.as_mut()?;
    let errors = open.draft.errors().to_vec();
    form::error_summary(ui, &errors, texts);
    let value: &mut StatusForm = open.draft.value_mut();
    let label = texts.tr("field.special_status.name");
    let entry = field(label, FieldId::SpecialStatusName, &errors, focus);
    form::text(ui, entry, &mut value.name, texts);
    let label = texts.tr("field.special_status.colour");
    let entry = field(label, FieldId::SpecialStatusColour, &errors, focus);
    choice(ui, entry, &mut value.colour, &COLOURS, texts);
    let label = texts.tr("field.special_status.applies_to");
    let entry = field(label, FieldId::SpecialStatusAppliesTo, &errors, focus);
    choice(ui, entry, &mut value.applies_to, &APPLIES_TO, texts);
    for (label, value) in [
        ("settings.status.structural", "settings.status.unchanged"),
        ("settings.status.references", "settings.status.retained"),
    ] {
        form::read_only(ui, texts.tr(label), texts.tr(value));
    }
    let shown = |id: FieldId, entry: String| {
        if id == FieldId::SpecialStatusName {
            entry
        } else {
            texts.tr(&entry).to_owned()
        }
    };
    model.edit.messages(ui, shown, texts)
}
