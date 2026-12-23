//! The saved-view bar (FR-33, FR-60): apply, save, update, rename and delete
//! a grid view or a compound filter.
//!
//! The bar only asks. It returns a [`ViewBarAction`]; [`call`] turns it into
//! the typed [`ViewCall`] and [`execute`] runs that through [`ViewAdmin`] on
//! the worker, never on the interface thread. What a view stores is the
//! layout (`ColumnState`), the group column and the filter and the sort as
//! the module's own text. This crate has no JSON dependency, so the owner
//! brings a [`ViewCodec`] that reads and writes that text.
// UI-CANON-0.7 amendment AM-06 (awaiting ratification, docs/canon/ui-design-bible.md
// section 22): the saved-view bar is a C28 menu, a C29 field and a C51 confirmation.

use eframe::egui;
use wl_backend_api::{
    ModuleId, Result, SaveView, SavedView, ViewAdmin, ViewDefinition, ViewId, ViewKind,
    validate_view_name,
};

use super::layout::LayoutRefusal;
use super::model::{GridModel, GridQuery};
use crate::i18n::Catalog;
use crate::widgets::button::{self, ActionRole};
use crate::widgets::dialog::{self, Confirmation};

/// A query as text, in the two fields of a [`ViewDefinition`].
#[derive(Debug, Clone, PartialEq, Eq)]
#[allow(
    dead_code,
    reason = "no list draws the saved-view bar yet; its tests drive it"
)]
pub struct EncodedQuery {
    /// The module's filter, as its typed query reads it.
    pub filter: String,
    pub sort: Option<String>,
}

/// The module's reading and writing of a stored filter and sort.
#[allow(
    dead_code,
    reason = "no list draws the saved-view bar yet; its tests drive it"
)]
pub trait ViewCodec<Q> {
    fn encode(&self, query: &Q) -> EncodedQuery;
    /// `None` for text this version of the module cannot read.
    fn decode(&self, filter: &str, sort: Option<&str>) -> Option<Q>;
}

#[derive(Debug, Clone, PartialEq, Eq)]
#[allow(
    dead_code,
    reason = "no list draws the saved-view bar yet; its tests drive it"
)]
pub enum ViewBarAction {
    Apply(ViewId),
    /// `replace` names the view this one overwrites, at its revision.
    Save {
        name: String,
        replace: Option<(ViewId, i64)>,
    },
    Rename {
        id: ViewId,
        name: String,
        expected_revision: i64,
    },
    Delete {
        id: ViewId,
        expected_revision: i64,
    },
}

/// What the worker asks of [`ViewAdmin`].
#[derive(Debug, Clone, PartialEq, Eq)]
#[allow(
    dead_code,
    reason = "no list draws the saved-view bar yet; its tests drive it"
)]
pub enum ViewCall {
    Save(SaveView),
    Rename {
        id: ViewId,
        name: String,
        expected_revision: i64,
    },
    Delete {
        id: ViewId,
        expected_revision: i64,
    },
}

/// The backend call of an action; applying a view is local and has none.
#[allow(
    dead_code,
    reason = "no list draws the saved-view bar yet; its tests drive it"
)]
pub fn call<Q: GridQuery, I: Ord + Clone>(
    action: ViewBarAction,
    module: &ModuleId,
    kind: ViewKind,
    model: &GridModel<Q, I>,
    codec: &dyn ViewCodec<Q>,
) -> Option<ViewCall> {
    match action {
        ViewBarAction::Apply(_) => None,
        ViewBarAction::Save { name, replace } => Some(ViewCall::Save(SaveView {
            id: replace.map(|(id, _)| id),
            expected_revision: replace.map(|(_, revision)| revision),
            module: module.clone(),
            kind,
            name,
            definition: definition(kind, model, codec),
        })),
        ViewBarAction::Rename {
            id,
            name,
            expected_revision,
        } => Some(ViewCall::Rename {
            id,
            name,
            expected_revision,
        }),
        ViewBarAction::Delete {
            id,
            expected_revision,
        } => Some(ViewCall::Delete {
            id,
            expected_revision,
        }),
    }
}

/// A filter keeps the compound filter alone; a view keeps the whole grid.
#[allow(
    dead_code,
    reason = "no list draws the saved-view bar yet; its tests drive it"
)]
fn definition<Q: GridQuery, I: Ord + Clone>(
    kind: ViewKind,
    model: &GridModel<Q, I>,
    codec: &dyn ViewCodec<Q>,
) -> ViewDefinition {
    let encoded = codec.encode(model.query());
    let grid = kind != ViewKind::Filter;
    ViewDefinition {
        v: ViewDefinition::VERSION,
        filter: encoded.filter,
        sort: encoded.sort.filter(|_| grid),
        columns: if grid {
            model.layout().states()
        } else {
            Vec::new()
        },
        group_by: model.group().filter(|_| grid).cloned(),
        widgets: Vec::new(),
    }
}

/// Runs the call and reads the module's views again, so the bar shows what
/// the backend holds. A refusal (`VIEW_NAME_TAKEN`, `REVISION_CONFLICT`, ...)
/// is the caller's to show.
#[allow(
    dead_code,
    reason = "no list draws the saved-view bar yet; its tests drive it"
)]
pub fn execute(
    admin: &impl ViewAdmin,
    module: &ModuleId,
    kind: ViewKind,
    call: ViewCall,
) -> Result<Vec<SavedView>> {
    match call {
        ViewCall::Save(request) => drop(admin.save_view(&request)?),
        ViewCall::Rename {
            id,
            name,
            expected_revision,
        } => drop(admin.rename_view(id, name, expected_revision)?),
        ViewCall::Delete {
            id,
            expected_revision,
        } => admin.delete_view(id, expected_revision)?,
    }
    admin.list_views(module.clone(), kind)
}

#[derive(Debug, Clone, PartialEq, Eq)]
#[allow(
    dead_code,
    reason = "no list draws the saved-view bar yet; its tests drive it"
)]
pub enum ApplyRefusal {
    /// The stored text is not one this version of the module can read.
    Unreadable,
    /// The definition is of a version this build does not know.
    UnsupportedVersion,
    /// The stored layout leaves no column visible.
    Layout(LayoutRefusal),
}

#[derive(Debug, Clone, PartialEq, Eq)]
#[allow(
    dead_code,
    reason = "no list draws the saved-view bar yet; its tests drive it"
)]
pub struct Applied<Q> {
    /// The query to ask for page 1 of; `None` when a filter changed nothing.
    pub query: Option<Q>,
    /// Columns the view named that no longer exist.
    pub dropped: usize,
}

/// Puts a view into the model. A view restores the layout, the group, the
/// filter and the sort; a compound filter restores the filter alone and
/// keeps the grid's own sort and layout. A view that cannot be read changes
/// nothing.
#[allow(
    dead_code,
    reason = "no list draws the saved-view bar yet; its tests drive it"
)]
pub fn apply<Q: GridQuery, I: Ord + Clone>(
    model: &mut GridModel<Q, I>,
    view: &SavedView,
    codec: &dyn ViewCodec<Q>,
) -> std::result::Result<Applied<Q>, ApplyRefusal> {
    let stored = &view.definition;
    if stored.v != ViewDefinition::VERSION {
        return Err(ApplyRefusal::UnsupportedVersion);
    }
    let decoded = codec
        .decode(&stored.filter, stored.sort.as_deref())
        .ok_or(ApplyRefusal::Unreadable)?;
    let mut dropped = view.dropped_columns.len();
    if view.kind == ViewKind::Filter {
        let query = model.edit_filters(|current| *current = decoded);
        return Ok(Applied { query, dropped });
    }
    dropped += model
        .restore_layout(&stored.columns)
        .map_err(ApplyRefusal::Layout)?
        .len();
    let query = model.apply_saved(decoded, stored.group_by.clone());
    Ok(Applied {
        query: Some(query),
        dropped,
    })
}

#[allow(
    dead_code,
    reason = "no list draws the saved-view bar yet; its tests drive it"
)]
pub struct ViewBarSpec<'a> {
    pub id_salt: &'a str,
    /// `View` or `Filter`: the two kinds the bar manages.
    pub kind: ViewKind,
    pub views: &'a [SavedView],
    /// Columns the view just applied named that no longer exist.
    pub dropped: usize,
    pub texts: &'static Catalog,
}

#[derive(Clone, Default)]
#[allow(
    dead_code,
    reason = "no list draws the saved-view bar yet; its tests drive it"
)]
enum Mode {
    #[default]
    Idle,
    Saving,
    Renaming {
        id: ViewId,
        revision: i64,
    },
    Deleting {
        id: ViewId,
        revision: i64,
        name: String,
    },
}

#[derive(Clone, Default)]
#[allow(
    dead_code,
    reason = "no list draws the saved-view bar yet; its tests drive it"
)]
struct Memory {
    mode: Mode,
    text: String,
    /// Set when a field or a dialog opens, so that it takes the focus once.
    focus: bool,
}

#[allow(
    dead_code,
    reason = "no list draws the saved-view bar yet; its tests drive it"
)]
pub fn show(ui: &mut egui::Ui, spec: &ViewBarSpec) -> Option<ViewBarAction> {
    let key = egui::Id::new((spec.id_salt, "view-bar"));
    let mut memory = ui
        .data(|data| data.get_temp::<Memory>(key))
        .unwrap_or_default();
    let mut action = None;
    ui.horizontal_wrapped(|ui| {
        action = list(ui, spec, &mut memory);
        let save = match spec.kind {
            ViewKind::Filter => "grid.views.save_filter",
            _ => "grid.views.save_view",
        };
        if ui.button(spec.texts.tr(save)).clicked() {
            memory.mode = Mode::Saving;
            memory.text.clear();
            memory.focus = true;
        }
        dropped(ui, spec);
    });
    let editing = editor(ui, spec, &mut memory);
    let deleting = confirm_delete(ui, spec, &mut memory);
    ui.data_mut(|data| data.insert_temp(key, memory));
    action.or(editing).or(deleting)
}

#[allow(
    dead_code,
    reason = "no list draws the saved-view bar yet; its tests drive it"
)]
fn list(ui: &mut egui::Ui, spec: &ViewBarSpec, memory: &mut Memory) -> Option<ViewBarAction> {
    let texts = spec.texts;
    let title = match spec.kind {
        ViewKind::Filter => "grid.views.menu_filters",
        _ => "grid.views.menu_views",
    };
    let mut action = None;
    ui.menu_button(texts.tr(title), |ui| {
        if spec.views.is_empty() {
            ui.weak(texts.tr("grid.views.none"));
        }
        for view in spec.views {
            ui.menu_button(&view.name, |ui| {
                action = view_items(ui, spec, view, memory).or(action.take());
            });
        }
    });
    action
}

/// The four things one saved view offers.
#[allow(
    dead_code,
    reason = "no list draws the saved-view bar yet; its tests drive it"
)]
fn view_items(
    ui: &mut egui::Ui,
    spec: &ViewBarSpec,
    view: &SavedView,
    memory: &mut Memory,
) -> Option<ViewBarAction> {
    let texts = spec.texts;
    let args = [("name", view.name.as_str())];
    let mut action = None;
    if ui
        .button(texts.tr_args("grid.views.apply", &args))
        .clicked()
    {
        action = Some(ViewBarAction::Apply(view.id));
        ui.close();
    }
    if ui
        .button(texts.tr_args("grid.views.update", &args))
        .clicked()
    {
        action = Some(ViewBarAction::Save {
            name: view.name.clone(),
            replace: Some((view.id, view.revision)),
        });
        ui.close();
    }
    if ui
        .button(texts.tr_args("grid.views.rename", &args))
        .clicked()
    {
        memory.mode = Mode::Renaming {
            id: view.id,
            revision: view.revision,
        };
        memory.text = view.name.clone();
        memory.focus = true;
        ui.close();
    }
    let delete = texts.tr_args("grid.views.delete", &args);
    if button::add(ui, ActionRole::Destructive, true, &delete).clicked() {
        memory.mode = Mode::Deleting {
            id: view.id,
            revision: view.revision,
            name: view.name.clone(),
        };
        memory.focus = true;
        ui.close();
    }
    action
}

#[allow(
    dead_code,
    reason = "no list draws the saved-view bar yet; its tests drive it"
)]
fn dropped(ui: &mut egui::Ui, spec: &ViewBarSpec) {
    if spec.dropped == 0 {
        return;
    }
    let n = spec.dropped.to_string();
    let text = spec
        .texts
        .tr_plural("grid.views.dropped", spec.dropped as u64, &[("n", &n)]);
    ui.colored_label(ui.visuals().warn_fg_color, format!("⚠ {text}"));
}

/// The name field of a save or a rename.
#[allow(
    dead_code,
    reason = "no list draws the saved-view bar yet; its tests drive it"
)]
fn editor(ui: &mut egui::Ui, spec: &ViewBarSpec, memory: &mut Memory) -> Option<ViewBarAction> {
    let confirm = match memory.mode {
        Mode::Saving => "grid.views.save",
        Mode::Renaming { .. } => "grid.views.rename_confirm",
        Mode::Idle | Mode::Deleting { .. } => return None,
    };
    let texts = spec.texts;
    let mut entered = false;
    let mut cancelled = false;
    let valid = validate_view_name(&memory.text).is_ok();
    ui.horizontal(|ui| {
        let label = ui.label(texts.tr("grid.views.name"));
        let field = ui
            .add(crate::widgets::form::line(&mut memory.text))
            .labelled_by(label.id);
        if std::mem::take(&mut memory.focus) {
            field.request_focus();
        }
        entered = field.lost_focus() && ui.input(|input| input.key_pressed(egui::Key::Enter));
        cancelled = ui.input(|input| input.key_pressed(egui::Key::Escape));
        entered |= ui
            .add_enabled(valid, egui::Button::new(texts.tr(confirm)))
            .clicked();
        cancelled |= ui.button(texts.tr("grid.views.cancel")).clicked();
        if !valid {
            ui.colored_label(
                ui.visuals().warn_fg_color,
                format!("⚠ {}", texts.tr("grid.views.name_invalid")),
            );
        }
    });
    if cancelled {
        *memory = Memory::default();
        return None;
    }
    if !(entered && valid) {
        return None;
    }
    let name = memory.text.trim().to_owned();
    let action = match memory.mode {
        Mode::Renaming { id, revision } => ViewBarAction::Rename {
            id,
            name,
            expected_revision: revision,
        },
        _ => ViewBarAction::Save {
            name,
            replace: None,
        },
    };
    *memory = Memory::default();
    Some(action)
}

/// A view is removed only after C51 asks; Cancel has the focus.
#[allow(
    dead_code,
    reason = "no list draws the saved-view bar yet; its tests drive it"
)]
fn confirm_delete(
    ui: &mut egui::Ui,
    spec: &ViewBarSpec,
    memory: &mut Memory,
) -> Option<ViewBarAction> {
    let Mode::Deleting { id, revision, name } = memory.mode.clone() else {
        return None;
    };
    let texts = spec.texts;
    let title = texts.tr_args("grid.views.delete_title", &[("name", name.as_str())]);
    let note = texts.tr("grid.views.delete_note");
    let dialog = Confirmation {
        id: "grid_view_delete",
        title: &title,
        consequences: &[note],
        accept: texts.tr("grid.views.delete_accept"),
        role: ActionRole::Destructive,
    };
    let answer = dialog::show(ui.ctx(), &dialog, &mut memory.focus, texts)?;
    *memory = Memory::default();
    answer.then_some(ViewBarAction::Delete {
        id,
        expected_revision: revision,
    })
}

/// Test support shared by the tests of the destructive roles (FR-27, FR-28):
/// what a view paints, and whether a painted label sits on the C12 fill.
#[cfg(test)]
pub(crate) mod role_probe {
    use eframe::egui::{self, Shape, epaint::ClippedShape};
    use wl_design_system::ColorRole;

    use crate::widgets::palette::Role;

    /// Light, then dark.
    pub const THEMES: [bool; 2] = [false, true];

    /// The shapes of the last of eight frames of `show` in one theme; a dialog
    /// takes a frame to be measured and some time to fade in.
    pub fn drawn(dark: bool, mut show: impl FnMut(&mut egui::Ui)) -> Vec<ClippedShape> {
        let ctx = egui::Context::default();
        let visuals = if dark {
            egui::Visuals::dark()
        } else {
            egui::Visuals::light()
        };
        ctx.set_visuals(visuals);
        let mut shapes = Vec::new();
        // The clock advances so that a dialog finishes fading in: a fading
        // fill is not the role's colour yet.
        for frame in 0..8 {
            let input = egui::RawInput {
                time: Some(f64::from(frame) * 0.2),
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(900.0, 4000.0),
                )),
                ..Default::default()
            };
            shapes = ctx
                .run(input, |ctx| {
                    egui::CentralPanel::default().show(ctx, |ui| show(ui));
                })
                .shapes;
        }
        shapes
    }

    fn flatten<'a>(shape: &'a Shape, found: &mut Vec<&'a Shape>) {
        match shape {
            Shape::Vec(inner) => inner.iter().for_each(|shape| flatten(shape, found)),
            other => found.push(other),
        }
    }

    /// For each place `label` was painted, whether a rectangle in the C12
    /// `danger_bg` fill is under its centre.
    fn on_fill(shapes: &[ClippedShape], dark: bool, label: &str) -> Vec<bool> {
        let mut flat = Vec::new();
        shapes
            .iter()
            .for_each(|clipped| flatten(&clipped.shape, &mut flat));
        let danger = Role::of_role(ColorRole::DangerBg).of(dark);
        let fills = |at: egui::Pos2| {
            flat.iter().any(|shape| {
                matches!(shape, Shape::Rect(rect) if rect.fill == danger && rect.rect.contains(at))
            })
        };
        flat.iter()
            .filter_map(|shape| match shape {
                Shape::Text(text) if text.galley.text() == label => {
                    Some(text.pos + text.galley.rect.center().to_vec2())
                }
                _ => None,
            })
            .map(fills)
            .collect()
    }

    /// The button named `label` is drawn with the destructive role.
    #[track_caller]
    pub fn assert_destructive(shapes: &[ClippedShape], dark: bool, label: &str) {
        let found = on_fill(shapes, dark, label);
        assert!(
            !found.is_empty() && found.iter().all(|fill| *fill),
            "{label:?} is not destructive (dark {dark}): {found:?}"
        );
    }

    /// The button named `label` is drawn, and not with the destructive role.
    #[track_caller]
    pub fn assert_not_destructive(shapes: &[ClippedShape], dark: bool, label: &str) {
        let found = on_fill(shapes, dark, label);
        assert!(
            !found.is_empty() && found.iter().all(|fill| !*fill),
            "{label:?} is destructive or missing (dark {dark}): {found:?}"
        );
    }

    /// The key as one frame of input.
    pub fn key(key: egui::Key) -> egui::Event {
        egui::Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::default(),
        }
    }
}

#[cfg(test)]
mod role_tests {
    use super::role_probe::{THEMES, assert_destructive, assert_not_destructive, drawn};
    use super::*;
    use crate::i18n::catalog;
    use wl_backend_api::{Language, ModuleId, RecordId};

    fn saved() -> SavedView {
        SavedView {
            id: ViewId(RecordId::from_bytes([1; 16])),
            revision: 3,
            module: ModuleId::new("jobs").expect("a module"),
            kind: ViewKind::View,
            name: "Late".to_owned(),
            definition: ViewDefinition {
                v: ViewDefinition::VERSION,
                filter: String::new(),
                sort: None,
                columns: Vec::new(),
                group_by: None,
                widgets: Vec::new(),
            },
            dropped_columns: Vec::new(),
        }
    }

    fn spec(views: &[SavedView]) -> ViewBarSpec<'_> {
        ViewBarSpec {
            id_salt: "roles",
            kind: ViewKind::View,
            views,
            dropped: 0,
            texts: catalog(Language::En),
        }
    }

    #[test]
    fn deleting_a_view_is_destructive_and_applying_updating_or_renaming_it_is_not() {
        let texts = catalog(Language::En);
        let views = [saved()];
        for dark in THEMES {
            let mut memory = Memory::default();
            let shapes = drawn(dark, |ui| {
                view_items(ui, &spec(&views), &views[0], &mut memory);
            });
            assert_destructive(
                &shapes,
                dark,
                &texts.tr_args("grid.views.delete", &[("name", "Late")]),
            );
            for neutral in ["grid.views.apply", "grid.views.update", "grid.views.rename"] {
                let label = texts.tr_args(neutral, &[("name", "Late")]);
                assert_not_destructive(&shapes, dark, &label);
            }
        }
    }

    #[test]
    fn the_delete_confirmation_accepts_with_the_destructive_role_and_keeps_the_cancel_focus() {
        let texts = catalog(Language::En);
        let views = [saved()];
        for dark in THEMES {
            let mut memory = Memory {
                mode: Mode::Deleting {
                    id: views[0].id,
                    revision: 3,
                    name: "Late".to_owned(),
                },
                focus: true,
                ..Memory::default()
            };
            let shapes = drawn(dark, |ui| {
                assert_eq!(confirm_delete(ui, &spec(&views), &mut memory), None);
            });
            assert_destructive(&shapes, dark, texts.tr("grid.views.delete_accept"));
            assert_not_destructive(&shapes, dark, texts.tr("policy.confirm.cancel"));
        }
    }
}
