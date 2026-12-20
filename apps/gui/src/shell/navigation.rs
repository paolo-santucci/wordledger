//! C04 module navigation: a sidebar, or on a narrow window a rail that opens
//! the same labelled list. The modules are in four groups that the owner can
//! fold; every group starts open.
// The rail holds the button that opens the drawer; the module icons are in
// the labelled list only, so that no icon stands without its name (2.5).

use eframe::egui;

use super::Route;
use super::routes::Group;
use crate::i18n::Catalog;
use crate::widgets::icon::{self, Icon};
use crate::widgets::metrics::{
    EXPANDED_NAVIGATION, MARKER_WIDTH, RAIL_WIDTH, ROW_HEIGHT, SIDEBAR_WIDTH,
};
use crate::widgets::palette::{
    ColorRole, SEMIBOLD, SMALL_SECTION_LABEL, color, family_font, styled,
};
use crate::widgets::scroll;

/// A module row: the compact control height, so that the four groups fit a
/// 900pt window (canon 2.4 allows 32 on desktop).
const NAVIGATION_ROW: f32 = wl_design_system::CONTROL_HEIGHT_COMPACT;
const NAVIGATION_GAP: f32 = 2.0;
/// The icon column of a module row: 12pt inset, a 16pt icon, 10pt gap.
const ICON_INSET: f32 = 10.0;
const ICON_SIZE: f32 = 16.0;
const LABEL_INSET: f32 = ICON_INSET + ICON_SIZE + 8.0;
/// The brand tile of the sidebar (mockups: a 28pt accent square).
const TILE: f32 = 28.0;
const PRODUCT: &str = "WordLegger";
/// The icon size of the rail's menu button.
const ROW_ICON: f32 = 20.0;
/// The sidebar's side padding.
const SIDEBAR_INSET: i8 = 12;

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
    // C04: the sidebar has its own fill and a 1pt line on its right edge.
    let frame = egui::Frame::side_top_panel(ui.style())
        .fill(color(ui, ColorRole::Sidebar))
        .inner_margin(egui::Margin::symmetric(SIDEBAR_INSET, 8));
    let panel = egui::SidePanel::left(id)
        .resizable(false)
        .frame(frame)
        .exact_width(width);
    let chosen = panel
        .show_inside(ui, |ui| {
            // On a rail the menu comes first, so that it stays above the
            // header row and Tab reads the window top down.
            if compact {
                menu_button(ui, drawer_open, texts);
            }
            brand(ui, texts, listed);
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
        egui::Button::new(Icon::MENU.rich(ui, ROW_ICON)).selected(*open),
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
                ui.spacing_mut().button_padding.x = LABEL_INSET;
                for &route in group.routes() {
                    let selected = route == current;
                    let button = egui::Button::selectable(selected, texts.tr(route.title()))
                        .truncate()
                        .min_size(row);
                    let response = ui.add(button);
                    paint_icon(ui, &response, route.icon(), selected);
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

/// The icon of a module row, drawn in the row's own padding so that the
/// accessible name stays the module's title alone.
fn paint_icon(ui: &egui::Ui, response: &egui::Response, icon: Icon, selected: bool) {
    let visuals = ui.style().interact_selectable(response, selected);
    let center = egui::pos2(
        response.rect.left() + ICON_INSET + ICON_SIZE / 2.0,
        response.rect.center().y,
    );
    ui.painter().text(
        center,
        egui::Align2::CENTER_CENTER,
        icon.0,
        icon::font(ui, ICON_SIZE),
        visuals.text_color(),
    );
}

/// The top of the sidebar: the temporary navigation mark of the mockups (a
/// "W" tile, canon 1.3), the product name and the kind of workspace.
fn brand(ui: &mut egui::Ui, texts: &'static Catalog, named: bool) {
    ui.add_space(8.0);
    ui.horizontal(|ui| {
        let (tile, response) = ui.allocate_exact_size(egui::vec2(TILE, TILE), egui::Sense::hover());
        response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Label, true, PRODUCT));
        let painter = ui.painter();
        painter.rect_filled(
            tile,
            wl_design_system::RADIUS_CONTROL,
            color(ui, ColorRole::Accent),
        );
        painter.text(
            tile.center(),
            egui::Align2::CENTER_CENTER,
            "W",
            family_font(ui, 16.0, SEMIBOLD),
            color(ui, ColorRole::OnAccent),
        );
        if !named {
            return;
        }
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            ui.label(egui::RichText::new(PRODUCT).font(family_font(ui, 16.0, SEMIBOLD)));
            ui.label(
                egui::RichText::new(texts.tr("shell.brand.workspace"))
                    .small()
                    .weak(),
            );
        });
    });
    ui.add_space(12.0);
}
