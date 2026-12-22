//! The canon theme (ui-design-bible 2.2 to 2.4): every colour role, the type
//! scale, the radii and the strokes, read from `wl-design-system` and applied
//! to the egui style of both themes. Light and dark are complete themes; a
//! role is never derived by inverting. Views name a role, never a colour.

use eframe::egui::{self, Color32, CornerRadius, FontFamily, FontId, Stroke, TextStyle};
use wl_backend_api::ThemeMode;
use wl_design_system as tokens;
pub use wl_design_system::ColorRole;

/// A role with its value in each theme.
#[derive(Debug, Clone, Copy)]
pub struct Role {
    pub light: Color32,
    pub dark: Color32,
}

impl Role {
    pub const fn of_role(role: ColorRole) -> Self {
        Self {
            light: convert(role.color(tokens::Theme::Light)),
            dark: convert(role.color(tokens::Theme::Dark)),
        }
    }

    pub const fn of(self, dark_mode: bool) -> Color32 {
        if dark_mode { self.dark } else { self.light }
    }
}

const fn convert(colour: tokens::Rgb) -> Color32 {
    Color32::from_rgb(colour.0, colour.1, colour.2)
}

pub const FOCUS: Role = Role::of_role(ColorRole::Focus);
#[cfg(test)]
pub const WARNING: Role = Role::of_role(ColorRole::Warning);
#[cfg(test)]
pub const DANGER: Role = Role::of_role(ColorRole::Danger);

/// The width of the focus outline, in logical points.
pub const FOCUS_WIDTH: f32 = tokens::FOCUS_STROKE;

/// The colour of `role` in the theme `ui` is drawn with.
pub fn color(ui: &egui::Ui, role: ColorRole) -> Color32 {
    Role::of_role(role).of(ui.visuals().dark_mode)
}

pub fn focus(dark_mode: bool) -> Color32 {
    FOCUS.of(dark_mode)
}

/// The font families of the canon weights (2.3). egui 0.33 has no weight per
/// text, so each weight is a family of its own; regular is `Proportional`.
pub const MEDIUM: &str = "medium";
pub const SEMIBOLD: &str = "semibold";

/// Text styles beyond egui's own, named after the canon tokens.
pub const DISPLAY: &str = "display";
pub const SECTION: &str = "section";
pub const CONTROL_LABEL: &str = "control-label";
pub const SMALL_SECTION_LABEL: &str = "small-section-label";

/// `text` in the canon text style `name`, or in the body style where the
/// theme is not installed (a bare context, as in the headless tests).
/// A font of a bundled family, or the proportional one where the bundled
/// fonts are not installed (a bare test context).
pub fn family_font(ui: &egui::Ui, size: f32, family: &str) -> egui::FontId {
    let family = FontFamily::Name(family.into());
    if ui.fonts(|fonts| fonts.families().contains(&family)) {
        egui::FontId::new(size, family)
    } else {
        egui::FontId::proportional(size)
    }
}

pub fn styled(ui: &egui::Ui, text: impl Into<String>, name: &str) -> egui::RichText {
    let style = TextStyle::Name(name.into());
    let text = egui::RichText::new(text);
    if ui.style().text_styles.contains_key(&style) {
        text.text_style(style)
    } else {
        text
    }
}

fn family(weight: u16) -> FontFamily {
    match weight {
        0..=450 => FontFamily::Proportional,
        451..=550 => FontFamily::Name(MEDIUM.into()),
        _ => FontFamily::Name(SEMIBOLD.into()),
    }
}

fn font(style: tokens::TextStyle) -> FontId {
    let family = if style.monospace {
        FontFamily::Monospace
    } else {
        family(style.weight)
    };
    FontId::new(style.size, family)
}

/// The font data name of the bundled Lucide subset.
const ICONS: &str = "Lucide";

/// The font data name of the Chinese, Japanese and Korean face (OFL-1.1).
const CJK: &str = "NotoSansCJKsc-Regular";

/// Inter in the three canon weights, ahead of egui's bundled fonts, which stay
/// as the fallback for symbols Inter lacks. Noto Sans CJK comes last in every
/// text family, for the characters no earlier face has.
fn fonts() -> egui::FontDefinitions {
    let mut fonts = egui::FontDefinitions::default();
    let fallback = fonts
        .families
        .get(&FontFamily::Proportional)
        .cloned()
        .unwrap_or_default();
    let faces: [(&str, &'static [u8], FontFamily); 3] = [
        (
            "Inter-Regular",
            include_bytes!("../../assets/fonts/Inter-Regular.ttf"),
            FontFamily::Proportional,
        ),
        (
            "Inter-Medium",
            include_bytes!("../../assets/fonts/Inter-Medium.ttf"),
            FontFamily::Name(MEDIUM.into()),
        ),
        (
            "Inter-SemiBold",
            include_bytes!("../../assets/fonts/Inter-SemiBold.ttf"),
            FontFamily::Name(SEMIBOLD.into()),
        ),
    ];
    for (name, bytes, family) in faces {
        fonts
            .font_data
            .insert(name.to_owned(), egui::FontData::from_static(bytes).into());
        let mut chain = vec![name.to_owned()];
        chain.extend(fallback.iter().cloned());
        fonts.families.insert(family, chain);
    }
    // Monospace keeps egui's bundled face; Inter only fills its gaps.
    if let Some(mono) = fonts.families.get_mut(&FontFamily::Monospace) {
        mono.push("Inter-Regular".to_owned());
    }
    fonts.font_data.insert(
        CJK.to_owned(),
        egui::FontData::from_static(include_bytes!(
            "../../assets/fonts/NotoSansCJKsc-Regular.otf"
        ))
        .into(),
    );
    for family in [
        FontFamily::Proportional,
        FontFamily::Name(MEDIUM.into()),
        FontFamily::Name(SEMIBOLD.into()),
        FontFamily::Monospace,
    ] {
        if let Some(chain) = fonts.families.get_mut(&family) {
            chain.push(CJK.to_owned());
        }
    }
    // Lucide line icons (ISC, canon 2.5) in a family of their own (`widgets::icon`).
    fonts.font_data.insert(
        ICONS.to_owned(),
        egui::FontData::from_static(include_bytes!("../../assets/fonts/Lucide-subset.ttf")).into(),
    );
    fonts.families.insert(
        FontFamily::Name(crate::widgets::icon::FAMILY.into()),
        vec![ICONS.to_owned()],
    );
    fonts
}

fn text_styles() -> std::collections::BTreeMap<TextStyle, FontId> {
    [
        (TextStyle::Small, font(tokens::CAPTION)),
        (TextStyle::Body, font(tokens::BODY)),
        (TextStyle::Button, font(tokens::BODY)),
        (TextStyle::Heading, font(tokens::PAGE_TITLE)),
        (TextStyle::Monospace, font(tokens::CODE)),
        (TextStyle::Name(DISPLAY.into()), font(tokens::DISPLAY)),
        (TextStyle::Name(SECTION.into()), font(tokens::SECTION)),
        (
            TextStyle::Name(CONTROL_LABEL.into()),
            font(tokens::CONTROL_LABEL),
        ),
        (
            TextStyle::Name(SMALL_SECTION_LABEL.into()),
            font(tokens::SMALL_SECTION_LABEL),
        ),
    ]
    .into()
}

fn radius(points: f32) -> CornerRadius {
    // The canon radii are whole points, well below 255.
    CornerRadius::same(points as u8)
}

fn widget(fill: Color32, border: Stroke, text: Color32) -> egui::style::WidgetVisuals {
    egui::style::WidgetVisuals {
        bg_fill: fill,
        weak_bg_fill: fill,
        bg_stroke: border,
        corner_radius: radius(tokens::RADIUS_CONTROL),
        fg_stroke: Stroke::new(tokens::STROKE, text),
        expansion: 0.0,
    }
}

/// The canon visuals of one theme, starting from egui's own so that every
/// field the canon does not name keeps a sensible value.
fn visuals(dark: bool) -> egui::Visuals {
    let role = |role: ColorRole| Role::of_role(role).of(dark);
    let line = Stroke::new(tokens::STROKE, role(ColorRole::Line));
    let border = Stroke::new(tokens::STROKE, role(ColorRole::ControlBorder));
    let text = role(ColorRole::Text);
    let mut visuals = if dark {
        egui::Visuals::dark()
    } else {
        egui::Visuals::light()
    };
    visuals.panel_fill = role(ColorRole::Canvas);
    visuals.window_fill = role(ColorRole::Surface);
    visuals.window_stroke = line;
    visuals.window_corner_radius = radius(tokens::RADIUS_MODAL);
    visuals.menu_corner_radius = radius(tokens::RADIUS_PANEL);
    visuals.extreme_bg_color = role(ColorRole::Surface);
    visuals.text_edit_bg_color = Some(role(ColorRole::Surface));
    visuals.faint_bg_color = role(ColorRole::Subtle);
    visuals.code_bg_color = role(ColorRole::Subtle);
    visuals.hyperlink_color = role(ColorRole::Accent);
    visuals.warn_fg_color = role(ColorRole::Warning);
    visuals.error_fg_color = role(ColorRole::Danger);
    visuals.weak_text_color = Some(role(ColorRole::Muted));
    visuals.selection.bg_fill = role(ColorRole::Selection);
    visuals.selection.stroke = Stroke::new(tokens::STROKE, text);
    visuals.text_cursor.stroke = Stroke::new(tokens::FOCUS_STROKE, role(ColorRole::Accent));
    let widgets = &mut visuals.widgets;
    widgets.noninteractive = widget(role(ColorRole::Surface), line, text);
    widgets.noninteractive.corner_radius = radius(tokens::RADIUS_PANEL);
    widgets.inactive = widget(role(ColorRole::Surface), border, text);
    widgets.hovered = widget(role(ColorRole::Subtle), border, text);
    widgets.active = widget(
        role(ColorRole::Selection),
        Stroke::new(tokens::STROKE, role(ColorRole::Accent)),
        text,
    );
    widgets.open = widget(role(ColorRole::Subtle), border, text);
    visuals
}

/// Installs the canon theme for both the light and the dark style; egui picks
/// the one the system asks for.
pub fn install(ctx: &egui::Context) {
    ctx.set_fonts(fonts());
    for (theme, dark) in [(egui::Theme::Light, false), (egui::Theme::Dark, true)] {
        ctx.style_mut_of(theme, |style| {
            style.visuals = visuals(dark);
            style.text_styles = text_styles();
            let spacing = &mut style.spacing;
            spacing.item_spacing = egui::vec2(tokens::SPACE[3], tokens::SPACE[3]);
            spacing.button_padding = egui::vec2(tokens::SPACE[4], tokens::SPACE[2]);
            spacing.interact_size.y = tokens::CONTROL_HEIGHT_COMPACT;
            spacing.menu_margin = egui::Margin::same(tokens::SPACE[3] as i8);
            spacing.window_margin = egui::Margin::same(tokens::SPACE[7] as i8);
        });
    }
}

/// Draws with the stored theme: only System follows the operating system.
pub fn apply_theme(ctx: &egui::Context, theme: ThemeMode) {
    ctx.set_theme(match theme {
        ThemeMode::System => egui::ThemePreference::System,
        ThemeMode::Light => egui::ThemePreference::Light,
        ThemeMode::Dark => egui::ThemePreference::Dark,
    });
}

/// Draws the outline round the control that has the keyboard focus: an
/// independent 2 pt stroke, offset outside the control so that it stays
/// visible over hover, selection and error states (canon 2.2). It follows the
/// part of the control that is on screen, never its clipped-away remainder.
pub fn paint_focus(ctx: &egui::Context) {
    let Some(id) = ctx.memory(|memory| memory.focused()) else {
        return;
    };
    let Some(response) = ctx.read_response(id) else {
        return;
    };
    let shown = response.interact_rect;
    if !shown.is_positive() {
        return;
    }
    let layer = egui::LayerId::new(egui::Order::Foreground, egui::Id::new("focus-outline"));
    let stroke = egui::Stroke::new(FOCUS_WIDTH, focus(ctx.style().visuals.dark_mode));
    ctx.layer_painter(layer).rect_stroke(
        shown.expand(FOCUS_WIDTH / 2.0),
        tokens::RADIUS_CONTROL,
        stroke,
        egui::StrokeKind::Middle,
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn both_themes_paint_the_canon_surfaces() {
        for dark in [false, true] {
            let visuals = visuals(dark);
            assert_eq!(visuals.dark_mode, dark);
            assert_eq!(
                visuals.panel_fill,
                Role::of_role(ColorRole::Canvas).of(dark)
            );
            assert_eq!(
                visuals.window_fill,
                Role::of_role(ColorRole::Surface).of(dark)
            );
            assert_eq!(
                visuals.selection.bg_fill,
                Role::of_role(ColorRole::Selection).of(dark)
            );
            assert_eq!(
                visuals.widgets.inactive.bg_stroke.color,
                Role::of_role(ColorRole::ControlBorder).of(dark)
            );
            assert_eq!(
                visuals.hyperlink_color,
                Role::of_role(ColorRole::Accent).of(dark)
            );
        }
    }

    #[test]
    fn every_canon_text_style_has_its_size_and_weight() {
        let styles = text_styles();
        let body = &styles[&TextStyle::Body];
        assert_eq!(body.size, tokens::BODY.size);
        assert_eq!(body.family, FontFamily::Proportional);
        let title = &styles[&TextStyle::Heading];
        assert_eq!(title.size, tokens::PAGE_TITLE.size);
        assert_eq!(title.family, FontFamily::Name(SEMIBOLD.into()));
        let label = &styles[&TextStyle::Name(CONTROL_LABEL.into())];
        assert_eq!(label.family, FontFamily::Name(MEDIUM.into()));
        assert_eq!(styles[&TextStyle::Monospace].family, FontFamily::Monospace);
    }

    #[test]
    fn the_three_weights_are_bundled_with_a_fallback() {
        let fonts = fonts();
        for family in [
            FontFamily::Proportional,
            FontFamily::Name(MEDIUM.into()),
            FontFamily::Name(SEMIBOLD.into()),
        ] {
            let chain = &fonts.families[&family];
            assert!(chain[0].starts_with("Inter-"), "{family:?}");
            assert!(chain.len() > 1, "{family:?} has no fallback");
        }
    }

    fn dark_under(ctx: &egui::Context, system: egui::Theme) -> bool {
        let input = egui::RawInput {
            system_theme: Some(system),
            ..Default::default()
        };
        let _ = ctx.run(input, |_| {});
        ctx.style().visuals.dark_mode
    }

    #[test]
    fn fr_36_only_the_system_choice_follows_the_system() {
        let ctx = egui::Context::default();
        for (mode, preference) in [
            (ThemeMode::System, egui::ThemePreference::System),
            (ThemeMode::Light, egui::ThemePreference::Light),
            (ThemeMode::Dark, egui::ThemePreference::Dark),
        ] {
            apply_theme(&ctx, mode);
            assert_eq!(ctx.options(|options| options.theme_preference), preference);
        }
        apply_theme(&ctx, ThemeMode::System);
        assert!(dark_under(&ctx, egui::Theme::Dark));
        assert!(!dark_under(&ctx, egui::Theme::Light));
        for (mode, dark) in [(ThemeMode::Light, false), (ThemeMode::Dark, true)] {
            apply_theme(&ctx, mode);
            assert_eq!(dark_under(&ctx, egui::Theme::Dark), dark);
            assert_eq!(dark_under(&ctx, egui::Theme::Light), dark);
        }
    }

    fn text_families() -> [FontFamily; 4] {
        [
            FontFamily::Proportional,
            FontFamily::Name(MEDIUM.into()),
            FontFamily::Name(SEMIBOLD.into()),
            FontFamily::Monospace,
        ]
    }

    /// A context that has run the one frame egui needs to load the fonts.
    fn context_with_fonts() -> egui::Context {
        let ctx = egui::Context::default();
        ctx.set_fonts(fonts());
        let _ = ctx.run(egui::RawInput::default(), |_| {});
        ctx
    }

    #[test]
    fn the_cjk_face_is_the_last_fallback_of_every_text_family() {
        let fonts = fonts();
        for family in text_families() {
            let chain = &fonts.families[&family];
            assert_eq!(chain.last().map(String::as_str), Some(CJK), "{family:?}");
            // Monospace keeps egui's bundled face ahead of Inter.
            if family != FontFamily::Monospace {
                assert!(chain[0].starts_with("Inter-"), "{family:?}");
            }
        }
        let icons = FontFamily::Name(crate::widgets::icon::FAMILY.into());
        assert_eq!(fonts.families[&icons], [ICONS]);
    }

    #[test]
    fn every_text_family_draws_chinese_japanese_and_korean() {
        // Han (simplified, traditional, Japanese), Hiragana, Katakana,
        // Hangul and full-width punctuation.
        let sample = "汉語気ひらがなカタカナ한글。、！？（）：";
        let ctx = context_with_fonts();
        for family in text_families() {
            let font = FontId::new(tokens::BODY.size, family);
            for character in sample.chars() {
                let found = ctx.fonts_mut(|fonts| fonts.has_glyph(&font, character));
                assert!(found, "{:?} has no glyph for {character}", font.family);
            }
            let galley = ctx.fonts_mut(|fonts| {
                fonts.layout_no_wrap(sample.to_owned(), font.clone(), Color32::BLACK)
            });
            for glyph in galley.rows.iter().flat_map(|row| row.glyphs.iter()) {
                assert!(!glyph.uv_rect.is_nothing(), "{} is blank", glyph.chr);
            }
        }
    }

    #[test]
    fn scripts_without_a_bundled_face_are_drawn_without_panicking() {
        // Arabic, Hebrew, Thai, Devanagari and an unassigned code point.
        let sample = "مرحبا שלום สวัสดี नमस्ते \u{0378}";
        let ctx = context_with_fonts();
        for family in text_families() {
            let font = FontId::new(tokens::BODY.size, family);
            let galley = ctx
                .fonts_mut(|fonts| fonts.layout_no_wrap(sample.to_owned(), font, Color32::BLACK));
            assert!(!galley.rows.is_empty());
        }
    }
}
