//! Draws a startup screen: one column, the heading as initial focus, then the
//! actions with the safe default first in Tab order and rightmost on screen.

use eframe::egui;

use crate::i18n::Catalog;
use crate::startup::{Action, Startup};
use crate::view_model::{ViewModel, action_label};
use crate::widgets::scroll;

const COLUMN_WIDTH: f32 = 600.0;
const ACTION_HEIGHT: f32 = 36.0;
const SECTION_GAP: f32 = 16.0;
const TITLE_SIZE: f32 = 24.0;
/// Below this width every action may need its own line.
const TWO_PER_LINE_WIDTH: f32 = 520.0;

pub fn show(
    ui: &mut egui::Ui,
    model: &ViewModel,
    texts: &'static Catalog,
    focus_heading: bool,
) -> Option<Action> {
    let width = ui.available_width().min(COLUMN_WIDTH);
    let margin = (ui.available_width() - width) / 2.0;
    // Room for the actions even when they wrap.
    let count = model.actions.len();
    let rows = if width < TWO_PER_LINE_WIDTH {
        count
    } else {
        count.min(1) + count / 2
    };
    let reserved = rows as f32 * (ACTION_HEIGHT + SECTION_GAP);
    // The area spans the window, so its bar is at the edge; the column is in it.
    let area = egui::ScrollArea::vertical()
        .max_height((ui.available_height() - reserved).max(0.0))
        .auto_shrink([false, true]);
    scroll::show(ui, area, |ui| {
        column(ui, margin, width, |ui| content(ui, model, focus_heading));
    });
    ui.add_space(SECTION_GAP);
    column(ui, margin, width, |ui| actions(ui, model, texts))
}

/// `add` in a column of `width` points that starts `margin` points in.
fn column<R>(
    ui: &mut egui::Ui,
    margin: f32,
    width: f32,
    add: impl FnOnce(&mut egui::Ui) -> R,
) -> R {
    ui.horizontal_top(|ui| {
        ui.add_space(margin);
        ui.vertical(|ui| {
            ui.set_width(width);
            add(ui)
        })
        .inner
    })
    .inner
}

fn content(ui: &mut egui::Ui, model: &ViewModel, focus_heading: bool) {
    let title = egui::RichText::new(model.heading).size(TITLE_SIZE).strong();
    let heading = ui.add(egui::Label::new(title).sense(egui::Sense::focusable_noninteractive()));
    if focus_heading {
        heading.request_focus();
    }
    for note in &model.notes {
        ui.add_space(SECTION_GAP);
        ui.label(*note);
    }
    if let Some(stage) = model.progress {
        ui.add_space(SECTION_GAP);
        ui.horizontal(|ui| {
            ui.spinner();
            ui.label(stage);
        });
    }
    for row in &model.rows {
        ui.add_space(SECTION_GAP / 2.0);
        let label = ui.label(egui::RichText::new(row.label).small());
        ui.label(&row.value).labelled_by(label.id);
    }
}

fn actions(ui: &mut egui::Ui, model: &ViewModel, texts: &'static Catalog) -> Option<Action> {
    let layout = egui::Layout::right_to_left(egui::Align::Min).with_main_wrap(true);
    let size = egui::vec2(ui.available_width(), ACTION_HEIGHT);
    ui.allocate_ui_with_layout(size, layout, |ui| {
        let mut chosen = None;
        for &action in &model.actions {
            let button = egui::Button::new(action_label(action, texts))
                .min_size(egui::vec2(0.0, ACTION_HEIGHT));
            let enabled = model.disabled != Some(action);
            let clicked = ui.add_enabled(enabled, button).clicked();
            // egui reports Enter on a focused button as a click.
            let by_enter = ui.input(|input| input.key_pressed(egui::Key::Enter));
            if clicked && (action.activates_on_enter() || !by_enter) {
                chosen = Some(action);
            }
        }
        chosen
    })
    .inner
}

/// The second confirmation of a new dataset over a damaged one (C51): the safe
/// button is focused first and Enter never accepts. `Some(true)` accepts.
pub fn confirm_create(
    ctx: &egui::Context,
    startup: &mut Startup,
    texts: &'static Catalog,
) -> Option<bool> {
    if !startup.confirming_create() {
        return None;
    }
    let focus = startup.take_confirm_focus();
    // CANON GAP: no canon view confirms the creation of a new dataset.
    let modal = egui::Modal::new(egui::Id::new("create-confirmation")).show(ctx, |ui| {
        ui.strong(texts.tr("startup.create.heading"));
        ui.label(texts.tr("startup.create.confirm_damaged"));
        let mut answer = None;
        ui.horizontal(|ui| {
            let cancel = ui.button(texts.tr("policy.confirm.cancel"));
            if focus {
                cancel.request_focus();
            }
            let accept = ui.button(texts.tr("action.create_dataset"));
            let by_enter = ui.input(|input| input.key_pressed(egui::Key::Enter));
            if cancel.clicked() {
                answer = Some(false);
            } else if accept.clicked() && !by_enter {
                answer = Some(true);
            }
        });
        answer
    });
    if focus {
        ctx.request_repaint();
    }
    modal
        .inner
        .or_else(|| modal.should_close().then_some(false))
}

/// The screens outside the shell, in the whole window (FR-46, NFR-02).
#[cfg(test)]
pub(crate) mod layout {
    use eframe::egui;
    use wl_backend_api::{BackendError, CopyAsideReport, DamageReason, DatasetState, Language};

    use crate::acceptance_tests::{SCALES, Window};
    use crate::layout_tests::{Size, run_scene};
    use crate::shell::Route;
    use crate::startup::tests::{LEGACY, loaded, status};
    use crate::startup::{Action, Completion, Startup};

    /// Both sizes at scale 1.0 and the minimum one at 2.0 as well.
    pub(crate) fn windows() -> impl Iterator<Item = (Language, f32, Size)> {
        [Language::It, Language::En]
            .into_iter()
            .flat_map(|language| {
                SCALES
                    .into_iter()
                    .map(move |scale| (language, scale, Size::Min))
                    .chain([(language, 1.0, Size::Wide)])
            })
    }

    /// The harness audit of a scene, which runs at scale 1.0.
    pub(crate) fn assert_scene_is_clean(route: Route, scene: &str) {
        for size in [Size::Min, Size::Wide] {
            for language in [Language::It, Language::En] {
                let found = run_scene(route, scene, size, language);
                assert!(found.is_empty(), "{scene} {size:?} {language:?}: {found:?}");
            }
        }
    }

    /// The named actions are drawn inside the window, nothing leaves it
    /// sideways and every stop of Tab is wholly visible.
    pub(crate) fn assert_inside(
        window: &mut Window,
        actions: &[&'static str],
        modal: bool,
        what: &str,
    ) {
        let at = format!(
            "{what} {:?} x{} {:?}",
            window.language, window.scale, window.canvas
        );
        for &action in actions {
            let name = window.tr(action);
            let bounds = window
                .tree()
                .nodes
                .iter()
                .find(|(_, node)| {
                    node.role() == eframe::egui::accesskit::Role::Button
                        && window.name_of(node) == name
                })
                .and_then(|(_, node)| node.bounds())
                .unwrap_or_else(|| panic!("{at}: no button {name:?}"));
            let (width, height) = (f64::from(window.canvas.x), f64::from(window.canvas.y));
            assert!(
                bounds.x0 >= 0.0 && bounds.y0 >= 0.0 && bounds.x1 <= width && bounds.y1 <= height,
                "{at}: {name:?} at {bounds:?}"
            );
        }
        // A modal covers the page: what lies under it is not walked.
        let mut problems = window.outside(false);
        // An action row is laid out right to left, so that the safe default is
        // first in Tab order and rightmost: not the reading order, by design.
        let walked = window.walk(modal).into_iter();
        problems.extend(walked.filter(|problem| !problem.starts_with("Tab goes back")));
        assert!(problems.is_empty(), "{at}: {problems:#?}");
    }

    fn over(language: Language, scale: f32, size: Size, startup: Startup) -> Window {
        let mut window = Window::open(language, scale, size);
        window.app.startup = startup;
        window.settle();
        window
    }

    fn blocked_upgrade() -> Startup {
        let mut startup = loaded(LEGACY);
        assert!(startup.begin(Action::Upgrade).is_some());
        let completion = Completion {
            status: Ok(status(LEGACY)),
            error: Some(BackendError::PreOperationBackupFailed.into()),
        };
        startup.completed(startup.generation(), completion);
        startup
    }

    fn confirming_create() -> Startup {
        let mut startup = loaded(DatasetState::Damaged(DamageReason::Truncated));
        startup.begin(Action::CopyAside);
        let report = CopyAsideReport {
            location_display: format!("/synthetic/{}", "quarantine-".repeat(30)),
            files: 1,
            bytes: 1,
        };
        startup.copied_aside(startup.generation(), Ok(report));
        startup.begin(Action::CreateDataset);
        startup
    }

    #[test]
    fn the_startup_scene_has_no_layout_violation() {
        assert_scene_is_clean(Route::Home, "startup");
    }

    #[test]
    fn every_startup_action_is_inside_the_window() {
        for (language, scale, size) in windows() {
            let open = |startup| over(language, scale, size, startup);
            let mut window = open(loaded(DatasetState::NotInitialized));
            let actions = ["action.close", "action.create_dataset"];
            assert_inside(&mut window, &actions, false, "not initialized");

            let damaged = DatasetState::Damaged(DamageReason::Truncated);
            let mut window = open(loaded(damaged));
            let actions = ["action.close", "action.restore_backup"];
            assert_inside(&mut window, &actions, false, "damaged");

            let mut window = open(blocked_upgrade());
            let actions = ["action.close", "action.retry_backup"];
            assert_inside(&mut window, &actions, false, "blocked upgrade");

            let mut window = open(confirming_create());
            let actions = ["policy.confirm.cancel", "action.create_dataset"];
            assert_inside(&mut window, &actions, true, "create confirmation");
        }
    }

    #[test]
    fn a_long_italian_error_wraps_inside_the_column() {
        let mut window = over(Language::It, 1.0, Size::Min, blocked_upgrade());
        window.settle();
        let texts = crate::i18n::catalog(Language::It);
        let failure = crate::messages::Failure::from(BackendError::PreOperationBackupFailed);
        let reason = failure.message(texts);
        let longest = window
            .tree()
            .nodes
            .iter()
            .filter(|(_, node)| node.role() == egui::accesskit::Role::Label)
            .filter(|(_, node)| {
                node.value()
                    .or_else(|| node.label())
                    .is_some_and(|text| text.contains(reason))
            })
            .filter_map(|(_, node)| node.bounds())
            .max_by(|a, b| a.width().total_cmp(&b.width()))
            .expect("the reason is shown");
        assert!(longest.x0 >= 0.0 && longest.x1 <= 900.0, "{longest:?}");
        assert!(longest.width() <= 600.0, "{longest:?}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::i18n::catalog;
    use crate::startup::tests::{LEGACY, loaded};
    use crate::view_model::view;
    use wl_backend_api::{DamageReason, DatasetState, Language};

    fn frame(
        ctx: &egui::Context,
        model: &ViewModel,
        key: Option<egui::Key>,
        focus_heading: bool,
    ) -> Option<Action> {
        let events = key
            .map(|key| egui::Event::Key {
                key,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::default(),
            })
            .into_iter()
            .collect();
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(900.0, 640.0),
            )),
            events,
            ..Default::default()
        };
        let mut chosen = None;
        let _ = ctx.run(input, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                chosen = show(ui, model, catalog(Language::En), focus_heading);
            });
        });
        chosen
    }

    /// What `activate` triggers after each number of Tab presses from the
    /// initial focus, without duplicates and in Tab order.
    fn reachable(state: DatasetState, activate: egui::Key) -> Vec<Action> {
        let model = view(&loaded(state), catalog(Language::En)).expect("a startup screen");
        let mut found = Vec::new();
        for tabs in 0..12 {
            let ctx = egui::Context::default();
            frame(&ctx, &model, None, true);
            frame(&ctx, &model, None, false);
            for _ in 0..tabs {
                frame(&ctx, &model, Some(egui::Key::Tab), false);
                frame(&ctx, &model, None, false);
            }
            if let Some(action) = frame(&ctx, &model, Some(activate), false)
                && !found.contains(&action)
            {
                found.push(action);
            }
        }
        found
    }

    #[test]
    fn enter_never_creates_or_upgrades() {
        assert_eq!(reachable(LEGACY, egui::Key::Enter), [Action::Close]);
        // Restoring only opens a screen; nothing is written.
        assert_eq!(
            reachable(DatasetState::NotInitialized, egui::Key::Enter),
            [Action::Close, Action::RestoreBackup]
        );
    }

    #[test]
    fn every_action_is_reachable_by_keyboard_with_the_safe_one_first() {
        assert_eq!(
            reachable(DatasetState::NotInitialized, egui::Key::Space),
            [Action::Close, Action::CreateDataset, Action::RestoreBackup]
        );
        assert_eq!(
            reachable(LEGACY, egui::Key::Space),
            [Action::Close, Action::Upgrade]
        );
    }

    #[test]
    fn damage_offers_no_creation_before_a_copy_and_the_registry_only_two_actions() {
        let truncated = DatasetState::Damaged(DamageReason::Truncated);
        assert_eq!(
            reachable(truncated, egui::Key::Space),
            [
                Action::Close,
                Action::RestoreBackup,
                Action::CopyAside,
                Action::ShowRecovery,
                Action::CopyDiagnostics
            ]
        );
        let registry = DatasetState::Damaged(DamageReason::RegistryDamaged);
        assert_eq!(
            reachable(registry, egui::Key::Space),
            [Action::Close, Action::CopyAside, Action::ShowRecovery]
        );
    }

    /// The answers reachable in the second confirmation of a creation.
    fn confirmation_answers(activate: egui::Key) -> Vec<bool> {
        let mut found = Vec::new();
        for tabs in 0..6 {
            let ctx = egui::Context::default();
            let mut startup = loaded(DatasetState::Damaged(DamageReason::Truncated));
            startup.begin(Action::CopyAside);
            let report = wl_backend_api::CopyAsideReport {
                location_display: "/synthetic/quarantine".to_owned(),
                files: 1,
                bytes: 1,
            };
            startup.copied_aside(startup.generation(), Ok(report));
            startup.begin(Action::CreateDataset);
            let mut press = |key: Option<egui::Key>| {
                let events = key
                    .map(|key| egui::Event::Key {
                        key,
                        physical_key: None,
                        pressed: true,
                        repeat: false,
                        modifiers: egui::Modifiers::default(),
                    })
                    .into_iter()
                    .collect();
                let input = egui::RawInput {
                    events,
                    ..Default::default()
                };
                let mut answer = None;
                let _ = ctx.run(input, |ctx| {
                    answer = confirm_create(ctx, &mut startup, catalog(Language::En));
                });
                answer
            };
            press(None);
            press(None);
            for _ in 0..tabs {
                press(Some(egui::Key::Tab));
                press(None);
            }
            if let Some(answer) = press(Some(activate))
                && !found.contains(&answer)
            {
                found.push(answer);
            }
        }
        found
    }

    #[test]
    fn the_second_confirmation_defaults_to_cancel_and_enter_never_creates() {
        assert_eq!(confirmation_answers(egui::Key::Space), [false, true]);
        assert_eq!(confirmation_answers(egui::Key::Enter), [false]);
    }
}
