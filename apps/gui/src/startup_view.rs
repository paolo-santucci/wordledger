//! Draws a startup screen: one column, the heading as initial focus, then the
//! actions with the safe default first in Tab order and rightmost on screen.

use eframe::egui;

use crate::startup::Action;
use crate::view_model::{ViewModel, action_label};

const COLUMN_WIDTH: f32 = 600.0;
const ACTION_HEIGHT: f32 = 36.0;
const SECTION_GAP: f32 = 16.0;
const TITLE_SIZE: f32 = 24.0;

pub fn show(
    ui: &mut egui::Ui,
    model: &ViewModel,
    english: bool,
    focus_heading: bool,
) -> Option<Action> {
    let width = ui.available_width().min(COLUMN_WIDTH);
    let margin = (ui.available_width() - width) / 2.0;
    ui.horizontal_top(|ui| {
        ui.add_space(margin);
        ui.vertical(|ui| {
            ui.set_width(width);
            // Room for the actions even when they wrap onto separate lines.
            let rows = model.actions.len() as f32;
            let reserved = rows * (ACTION_HEIGHT + SECTION_GAP);
            egui::ScrollArea::vertical()
                .max_height((ui.available_height() - reserved).max(0.0))
                .auto_shrink([false, true])
                .show(ui, |ui| content(ui, model, focus_heading));
            ui.add_space(SECTION_GAP);
            actions(ui, model, english)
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

fn actions(ui: &mut egui::Ui, model: &ViewModel, english: bool) -> Option<Action> {
    let layout = egui::Layout::right_to_left(egui::Align::Min).with_main_wrap(true);
    let size = egui::vec2(ui.available_width(), ACTION_HEIGHT);
    ui.allocate_ui_with_layout(size, layout, |ui| {
        let mut chosen = None;
        for &action in &model.actions {
            let button = egui::Button::new(action_label(action, english))
                .min_size(egui::vec2(0.0, ACTION_HEIGHT));
            let clicked = ui.add(button).clicked();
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::startup::tests::{LEGACY, loaded};
    use crate::view_model::view;
    use wl_backend_api::DatasetState;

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
                chosen = show(ui, model, true, focus_heading);
            });
        });
        chosen
    }

    /// What `activate` triggers after each number of Tab presses from the
    /// initial focus, without duplicates and in Tab order.
    fn reachable(state: DatasetState, activate: egui::Key) -> Vec<Action> {
        let model = view(&loaded(state), true).expect("a startup screen");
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
        for state in [DatasetState::NotInitialized, LEGACY] {
            assert_eq!(reachable(state, egui::Key::Enter), [Action::Close]);
        }
    }

    #[test]
    fn every_action_is_reachable_by_keyboard_with_the_safe_one_first() {
        assert_eq!(
            reachable(DatasetState::NotInitialized, egui::Key::Space),
            [Action::Close, Action::CreateDataset]
        );
        assert_eq!(
            reachable(LEGACY, egui::Key::Space),
            [Action::Close, Action::Upgrade]
        );
    }
}
