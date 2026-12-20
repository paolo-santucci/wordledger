//! Right alignment that keeps reading and Tab order left to right.
//!
//! egui's right-to-left layout adds widgets from the right edge, so the first
//! widget added lands rightmost and Tab runs backwards. Here the widgets are
//! added left to right after a gap the width of what they took last frame.

use eframe::egui;

/// Adds `contents` against the right edge of the current row.
pub fn right<R>(ui: &mut egui::Ui, salt: &str, contents: impl FnOnce(&mut egui::Ui) -> R) -> R {
    let id = ui.id().with(salt);
    let width = ui.data(|data| data.get_temp::<f32>(id)).unwrap_or(0.0);
    ui.add_space((ui.available_width() - width).max(0.0));
    let start = ui.cursor().min.x;
    let result = contents(ui);
    let used = ui.min_rect().right() - start;
    if (used - width).abs() > 0.5 {
        ui.data_mut(|data| data.insert_temp(id, used));
        ui.ctx().request_repaint();
    }
    result
}
