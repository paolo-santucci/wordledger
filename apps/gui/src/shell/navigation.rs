//! C04 module navigation: a sidebar, or on a narrow window a rail that opens
//! the same labelled list.
// <!-- CANON GAP: no line icons exist yet, so the rail holds only the button
// that opens the drawer. -->

use eframe::egui;

use super::Route;
use crate::i18n::Catalog;
use crate::widgets::metrics::{
    EXPANDED_NAVIGATION, MARKER_WIDTH, RAIL_WIDTH, ROW_HEIGHT, SIDEBAR_WIDTH,
};
use crate::widgets::scroll;

/// The module the owner chose.
pub fn show(
    ui: &mut egui::Ui,
    current: Route,
    drawer_open: &mut bool,
    texts: &'static Catalog,
) -> Option<Route> {
    let compact = ui.ctx().content_rect().width() < EXPANDED_NAVIGATION;
    let listed = !compact || *drawer_open;
    let width = if listed { SIDEBAR_WIDTH } else { RAIL_WIDTH };
    let id = if listed { "modules" } else { "module-rail" };
    let panel = egui::SidePanel::left(id)
        .resizable(false)
        .exact_width(width);
    let chosen = panel
        .show_inside(ui, |ui| {
            if compact {
                menu_button(ui, drawer_open, texts);
            }
            if !listed {
                return None;
            }
            scroll::show(ui, egui::ScrollArea::vertical(), |ui| {
                list(ui, current, texts)
            })
        })
        .inner;
    let dismissed = ui.input(|input| input.key_pressed(egui::Key::Escape));
    if chosen.is_some() || dismissed {
        *drawer_open = false;
    }
    chosen
}

fn menu_button(ui: &mut egui::Ui, open: &mut bool, texts: &'static Catalog) {
    let response = ui.add_sized(
        egui::vec2(ui.available_width(), ROW_HEIGHT),
        egui::Button::new("☰").selected(*open),
    );
    let name = texts.tr("shell.navigation.menu");
    response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, name));
    if response.on_hover_text(name).clicked() {
        *open = !*open;
    }
}

fn list(ui: &mut egui::Ui, current: Route, texts: &'static Catalog) -> Option<Route> {
    let mut chosen = None;
    for route in Route::ALL.into_iter().filter(|route| route.is_listed()) {
        let selected = route == current;
        let button = egui::Button::selectable(selected, texts.tr(route.title()))
            .min_size(egui::vec2(ui.available_width(), ROW_HEIGHT));
        let response = ui.add(button);
        if selected {
            let mut marker = response.rect;
            marker.set_width(MARKER_WIDTH);
            let color = ui.visuals().selection.stroke.color;
            ui.painter().rect_filled(marker, 0.0, color);
        }
        if response.clicked() {
            chosen = Some(route);
        }
    }
    chosen
}
