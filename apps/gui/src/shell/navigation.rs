//! C04 module navigation: a sidebar, or on a narrow window a rail that opens
//! the same labelled list. The modules are in four groups that the owner can
//! fold; every group starts open.
// The rail holds the button that opens the drawer; the module icons are in
// the labelled list only, so that no icon stands without its name (2.5).

use eframe::egui;

use super::Route;
use super::keys::{self, Shortcut};
use super::routes::Group;
use crate::i18n::Catalog;
use crate::widgets::icon::{self, Icon};
use crate::widgets::metrics::{
    COLLAPSIBLE_NAVIGATION, EXPANDED_NAVIGATION, MARKER_WIDTH, RAIL_WIDTH, ROW_HEIGHT,
    SIDEBAR_WIDTH,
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
const ICON_INSET: f32 = 8.0;
const ICON_SIZE: f32 = 16.0;
const LABEL_INSET: f32 = ICON_INSET + ICON_SIZE + 4.0;
/// The brand tile of the sidebar (mockups: a 28pt accent square).
const TILE: f32 = 28.0;
const PRODUCT: &str = "WordLegger";
/// The icon size of the rail's menu button.
const ROW_ICON: f32 = 20.0;
/// The sidebar's side padding.
const SIDEBAR_INSET: i8 = 8;
/// The side padding of the rail's menu button: the icon and this padding
/// twice stay inside the rail's content width.
const RAIL_BUTTON_PADDING: f32 = 8.0;

/// How the navigation is arranged at a window width (bible 3.1).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NavBand {
    /// Below 1040: the 56pt rail; its menu opens the labelled drawer.
    Rail,
    /// 1040 to 1279: the sidebar, which the owner may fold into the rail.
    Collapsible,
    /// From 1280: the 216pt sidebar.
    Expanded,
}

/// The arrangement for a window this wide. Any width is valid: below 900 the
/// rail stays and the page scrolls.
pub fn band(width: f32) -> NavBand {
    if width >= EXPANDED_NAVIGATION {
        NavBand::Expanded
    } else if width >= COLLAPSIBLE_NAVIGATION {
        NavBand::Collapsible
    } else {
        NavBand::Rail
    }
}

/// Whether the text fits one line of this width in a button.
pub fn fits(ui: &egui::Ui, text: &str, width: f32) -> bool {
    let font = egui::TextStyle::Button.resolve(ui.style());
    let galley = ui
        .painter()
        .layout_no_wrap(text.to_owned(), font, egui::Color32::PLACEHOLDER);
    galley.size().x <= width
}

/// Whether the owner folded the sidebar of the collapsible band: transient
/// widget state, kept in egui memory.
fn folded_key() -> egui::Id {
    egui::Id::new("navigation-folded")
}

/// The module the owner chose.
pub fn show(
    ui: &mut egui::Ui,
    current: Route,
    drawer_open: &mut bool,
    texts: &'static Catalog,
) -> Option<Route> {
    let band = band(ui.ctx().content_rect().width());
    let drawer = band == NavBand::Rail;
    let folded = ui
        .data(|data| data.get_temp::<bool>(folded_key()))
        .unwrap_or(false);
    let listed = match band {
        NavBand::Rail => *drawer_open,
        NavBand::Collapsible => !folded,
        NavBand::Expanded => true,
    };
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
            if band != NavBand::Expanded {
                let mut open = listed;
                menu_button(ui, &mut open, texts);
                if open != listed {
                    if drawer {
                        *drawer_open = open;
                    } else {
                        ui.data_mut(|data| data.insert_temp(folded_key(), !open));
                    }
                }
            }
            brand(ui, texts, listed);
            if !listed {
                return None;
            }
            // More modules than a 900pt window holds: the bar is solid, not a
            // hairline that shows on hover, so the cut row reads as scrolling.
            ui.spacing_mut().scroll = egui::style::ScrollStyle::solid();
            scroll::show(ui, egui::ScrollArea::vertical(), |ui| {
                list(ui, current, texts)
            })
        })
        .inner;
    let dismissed = drawer && *drawer_open && keys::take(ui, Shortcut::Escape);
    if drawer && (chosen.is_some() || dismissed) {
        *drawer_open = false;
    }
    chosen
}

fn menu_button(ui: &mut egui::Ui, open: &mut bool, texts: &'static Catalog) {
    // The rail is 56 wide: the button must fit in it, whatever the padding.
    ui.spacing_mut().button_padding.x = RAIL_BUTTON_PADDING;
    let response = ui.add_sized(
        egui::vec2(ui.available_width(), ROW_HEIGHT),
        egui::Button::new(Icon::MENU.rich(ui, ROW_ICON))
            .min_size(egui::vec2(0.0, ROW_HEIGHT))
            .selected(*open),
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
                    let title = texts.tr(route.title());
                    let mut response = ui.add(button);
                    // A cut label keeps its full text in the accessible name
                    // (the button's own) and shows it in a tooltip (EC-44).
                    if !fits(ui, title, row.x - 2.0 * LABEL_INSET) {
                        response = response.on_hover_text(title);
                    }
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
