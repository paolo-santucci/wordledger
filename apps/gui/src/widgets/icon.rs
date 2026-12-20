//! Canon 2.5 line icons: the Lucide glyphs bundled in `Lucide-subset.ttf`
//! (ISC), drawn as text in the private-use area. An icon never stands alone
//! for an action: it goes beside visible text, or carries an accessible name.

/// One glyph of the bundled subset.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Icon(pub char);

impl Icon {
    pub const HOUSE: Self = Self('\u{e0f5}');
    pub const DASHBOARD: Self = Self('\u{e1c1}');
    pub const CALENDAR: Self = Self('\u{e063}');
    pub const USER: Self = Self('\u{e19f}');
    pub const FOLDER: Self = Self('\u{e0d7}');
    pub const CLIPBOARD_CHECK: Self = Self('\u{e219}');
    pub const FILE: Self = Self('\u{e0c0}');
    pub const TIMER: Self = Self('\u{e1e0}');
    pub const FILE_TEXT: Self = Self('\u{e0cc}');
    pub const FILE_MINUS: Self = Self('\u{e0c6}');
    pub const ARROW_DOWN_LEFT: Self = Self('\u{e043}');
    pub const ARROW_UP_RIGHT: Self = Self('\u{e04d}');
    pub const LANDMARK: Self = Self('\u{e23a}');
    pub const LAYERS: Self = Self('\u{e529}');
    pub const TAG: Self = Self('\u{e17f}');
    pub const ARROW_LEFT_RIGHT: Self = Self('\u{e24a}');
    pub const FOLDER_OPEN: Self = Self('\u{e247}');
    pub const FILE_CODE: Self = Self('\u{e0c3}');
    pub const BOOK_OPEN: Self = Self('\u{e05f}');
    pub const PACKAGE: Self = Self('\u{e129}');
    pub const LIST_CHECKS: Self = Self('\u{e1d0}');
    pub const ARROW_DOWN_UP: Self = Self('\u{e046}');
    pub const SETTINGS: Self = Self('\u{e154}');
    pub const SHIELD_CHECK: Self = Self('\u{e1ff}');
    pub const SEARCH: Self = Self('\u{e151}');
    pub const MENU: Self = Self('\u{e115}');

    /// The glyph as text in the icon family, for a button or label.
    pub fn rich(self, ui: &eframe::egui::Ui, size: f32) -> eframe::egui::RichText {
        eframe::egui::RichText::new(self.0.to_string()).font(font(ui, size))
    }
}

/// The family that holds only the Lucide subset: the private-use code points
/// of the other bundled fonts (Inter, egui's emoji icons) are never asked.
pub const FAMILY: &str = "icons";

/// The icon font, or the proportional one where the bundled fonts are not
/// installed (a bare test context), so that drawing never panics.
pub fn font(ui: &eframe::egui::Ui, size: f32) -> eframe::egui::FontId {
    use eframe::egui::{FontFamily, FontId};
    let family = FontFamily::Name(FAMILY.into());
    if ui.fonts(|fonts| fonts.families().contains(&family)) {
        FontId::new(size, family)
    } else {
        FontId::proportional(size)
    }
}

#[cfg(test)]
mod tests {
    use super::Icon;

    /// Every glyph named here is in the bundled subset.
    #[test]
    fn every_icon_is_in_the_bundled_font() {
        let ctx = eframe::egui::Context::default();
        crate::widgets::palette::install(&ctx);
        // Fonts load on the first pass.
        let _ = ctx.run(Default::default(), |_| {});
        let font =
            eframe::egui::FontId::new(16.0, eframe::egui::FontFamily::Name(super::FAMILY.into()));
        for icon in [
            Icon::HOUSE,
            Icon::DASHBOARD,
            Icon::CALENDAR,
            Icon::USER,
            Icon::FOLDER,
            Icon::CLIPBOARD_CHECK,
            Icon::FILE,
            Icon::TIMER,
            Icon::FILE_TEXT,
            Icon::FILE_MINUS,
            Icon::ARROW_DOWN_LEFT,
            Icon::ARROW_UP_RIGHT,
            Icon::LANDMARK,
            Icon::LAYERS,
            Icon::TAG,
            Icon::ARROW_LEFT_RIGHT,
            Icon::FOLDER_OPEN,
            Icon::FILE_CODE,
            Icon::BOOK_OPEN,
            Icon::PACKAGE,
            Icon::LIST_CHECKS,
            Icon::ARROW_DOWN_UP,
            Icon::SETTINGS,
            Icon::SHIELD_CHECK,
            Icon::SEARCH,
            Icon::MENU,
        ] {
            let found = ctx.fonts_mut(|fonts| fonts.has_glyph(&font, icon.0));
            assert!(found, "{:x}", icon.0 as u32);
        }
    }
}
