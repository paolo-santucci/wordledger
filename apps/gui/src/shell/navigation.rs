//! C04 module navigation: a sidebar, or on a narrow window a rail that opens
//! the same labelled list. The modules are in four groups that the owner can
//! fold; every group starts open.
// <!-- CANON GAP: no line icons exist yet, so the rail holds only the button
// that opens the drawer. -->

use eframe::egui;

use super::Route;
use super::routes::Group;
use crate::i18n::Catalog;
use crate::widgets::metrics::{
    EXPANDED_NAVIGATION, MARKER_WIDTH, RAIL_WIDTH, ROW_HEIGHT, SIDEBAR_WIDTH,
};
use crate::widgets::palette::{ColorRole, SMALL_SECTION_LABEL, color, styled};
use crate::widgets::scroll;

/// A module row: the compact control height, so that the four groups fit a
/// 900pt window (canon 2.4 allows 32 on desktop).
const NAVIGATION_ROW: f32 = wl_design_system::CONTROL_HEIGHT_COMPACT;
const NAVIGATION_GAP: f32 = 2.0;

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
    let row = egui::vec2(ui.available_width(), NAVIGATION_ROW);
    for group in Group::ALL {
        let heading = styled(
            ui,
            texts.tr(group.title()).to_uppercase(),
            SMALL_SECTION_LABEL,
        )
        .color(ui.visuals().weak_text_color());
        egui::CollapsingHeader::new(heading)
            .id_salt(group.title())
            .default_open(true)
            .show_unindented(ui, |ui| {
                ui.spacing_mut().item_spacing.y = NAVIGATION_GAP;
                for &route in group.routes() {
                    let selected = route == current;
                    let button =
                        egui::Button::selectable(selected, texts.tr(route.title())).min_size(row);
                    let response = ui.add(button);
                    if selected {
                        let mut marker = response.rect;
                        marker.set_width(MARKER_WIDTH);
                        let color = color(ui, ColorRole::Accent);
                        ui.painter().rect_filled(marker, 0.0, color);
                    }
                    if response.clicked() {
                        chosen = Some(route);
                    }
                }
            });
    }
    chosen
}
