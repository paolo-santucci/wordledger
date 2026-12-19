//! Framework-independent WordLegger design tokens (canon 2.2 to 2.4).
//! Dimensions are egui logical points. This crate has no dependencies; the
//! GUI applies the tokens to the egui style (`apps/gui/src/widgets/palette.rs`).

/// An opaque sRGB colour: red, green, blue.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rgb(pub u8, pub u8, pub u8);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Theme {
    Light,
    Dark,
}

/// What a colour is for. Views name a role, never a colour.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ColorRole {
    Canvas,
    Sidebar,
    Surface,
    Subtle,
    Line,
    Text,
    Muted,
    Faint,
    Accent,
    AccentHover,
    OnAccent,
    Selection,
    Focus,
    Success,
    SuccessBg,
    Warning,
    WarningBg,
    Danger,
    DangerBg,
    Info,
    InfoBg,
    Disabled,
    DisabledText,
    ControlBorder,
}

impl ColorRole {
    pub const fn color(self, theme: Theme) -> Rgb {
        let (light, dark) = match self {
            Self::Canvas => (0xF6F7F9, 0x151B23),
            Self::Sidebar => (0xEDF0F3, 0x1B2430),
            Self::Surface => (0xFFFFFF, 0x212B37),
            Self::Subtle => (0xF1F4F6, 0x293542),
            Self::Line => (0xD3D9E1, 0x465362),
            Self::Text => (0x172434, 0xEDF1F5),
            Self::Muted => (0x526477, 0xB5C2D0),
            Self::Faint => (0x657487, 0x9FADBC),
            Self::Accent => (0x176B73, 0x83D5D4),
            Self::AccentHover => (0x125960, 0xA3E5E4),
            Self::OnAccent => (0xFFFFFF, 0x12272A),
            Self::Selection => (0xDCEFF0, 0x244B50),
            Self::Focus => (0x176B73, 0x83D5D4),
            Self::Success => (0x236647, 0x8DDBAF),
            Self::SuccessBg => (0xE5F3EA, 0x244235),
            Self::Warning => (0x87530D, 0xF1C477),
            Self::WarningBg => (0xFFF1D8, 0x493921),
            Self::Danger => (0xA82A3C, 0xFFA2AE),
            Self::DangerBg => (0xFCE9EC, 0x502D37),
            Self::Info => (0x315B91, 0xA9C9FF),
            Self::InfoBg => (0xE6EEF9, 0x2B405D),
            Self::Disabled => (0xE6E9ED, 0x303C48),
            Self::DisabledText => (0x687584, 0x9AA7B5),
            Self::ControlBorder => (0x82909E, 0x77899A),
        };
        match theme {
            Theme::Light => rgb(light),
            Theme::Dark => rgb(dark),
        }
    }
}

const fn rgb(hex: u32) -> Rgb {
    let [_, red, green, blue] = hex.to_be_bytes();
    Rgb(red, green, blue)
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TextStyle {
    pub size: f32,
    pub weight: u16,
    pub line_height: f32,
    pub monospace: bool,
}

const fn text(size: f32, weight: u16, line_height: f32) -> TextStyle {
    TextStyle {
        size,
        weight,
        line_height,
        monospace: false,
    }
}

pub const DISPLAY: TextStyle = text(28.0, 600, 36.0);
pub const PAGE_TITLE: TextStyle = text(24.0, 600, 32.0);
pub const SECTION: TextStyle = text(17.0, 600, 24.0);
pub const BODY: TextStyle = text(14.0, 400, 20.0);
pub const CONTROL_LABEL: TextStyle = text(13.0, 500, 18.0);
pub const CAPTION: TextStyle = text(12.0, 400, 17.0);
pub const SMALL_SECTION_LABEL: TextStyle = text(11.0, 600, 16.0);
pub const CODE: TextStyle = TextStyle {
    monospace: true,
    ..text(13.0, 400, 20.0)
};

// <!-- CANON GAP: 2.4 names space.0 to space.10 but lists twelve values. -->
/// The spacing scale; layout uses no other distance.
pub const SPACE: [f32; 12] = [
    0.0, 2.0, 4.0, 8.0, 12.0, 16.0, 20.0, 24.0, 32.0, 40.0, 48.0, 64.0,
];

pub const PAGE_PADDING_WIDE: f32 = 24.0;
pub const PAGE_PADDING_COMPACT: f32 = 16.0;
pub const FORM_COLUMN_GAP: f32 = 24.0;
pub const FIELD_LABEL_GAP: f32 = 4.0;
pub const FIELD_GAP: f32 = 12.0;
pub const SECTION_GAP: f32 = 24.0;
pub const TOOLBAR_HEIGHT: f32 = 56.0;
pub const CONTROL_HEIGHT: f32 = 36.0;
pub const CONTROL_HEIGHT_COMPACT: f32 = 32.0;
pub const TARGET_COMFORTABLE: f32 = 44.0;
pub const GRID_ROW_COMPACT: f32 = 30.0;
pub const GRID_ROW: f32 = 36.0;
pub const GRID_ROW_COMFORTABLE: f32 = 44.0;
pub const GRID_HEADER_HEIGHT: f32 = 36.0;
pub const SIDEBAR_WIDTH: f32 = 216.0;
pub const SIDEBAR_RAIL_WIDTH: f32 = 56.0;
pub const INSPECTOR_WIDTH: f32 = 320.0;
pub const RADIUS_CONTROL: f32 = 6.0;
pub const RADIUS_PANEL: f32 = 8.0;
pub const RADIUS_MODAL: f32 = 12.0;
pub const STROKE: f32 = 1.0;
pub const FOCUS_STROKE: f32 = 2.0;

#[cfg(test)]
mod tests {
    use super::ColorRole::*;
    use super::*;

    /// WCAG 2.1 relative luminance of an sRGB colour.
    fn luminance(colour: Rgb) -> f64 {
        let channel = |value: u8| {
            let value = f64::from(value) / 255.0;
            if value <= 0.04045 {
                value / 12.92
            } else {
                ((value + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * channel(colour.0) + 0.7152 * channel(colour.1) + 0.0722 * channel(colour.2)
    }

    fn contrast(first: ColorRole, second: ColorRole, theme: Theme) -> f64 {
        let first = luminance(first.color(theme));
        let second = luminance(second.color(theme));
        (first.max(second) + 0.05) / (first.min(second) + 0.05)
    }

    /// The pairs of canon 19.1.
    const TEXT_PAIRS: [(ColorRole, ColorRole); 16] = [
        (Text, Canvas),
        (Text, Surface),
        (Text, Sidebar),
        (Muted, Canvas),
        (Muted, Surface),
        (Muted, Sidebar),
        (Faint, Surface),
        (OnAccent, Accent),
        (OnAccent, AccentHover),
        (Success, SuccessBg),
        (Warning, WarningBg),
        (Danger, DangerBg),
        (Info, InfoBg),
        (Text, Selection),
        (Accent, Surface),
        (Danger, Surface),
    ];
    const NON_TEXT_PAIRS: [(ColorRole, ColorRole); 4] = [
        (Focus, Surface),
        (Focus, Canvas),
        (ControlBorder, Surface),
        (ControlBorder, Canvas),
    ];

    fn below(pairs: &[(ColorRole, ColorRole)], threshold: f64) -> Vec<String> {
        let mut found = Vec::new();
        for theme in [Theme::Light, Theme::Dark] {
            for &(first, second) in pairs {
                let ratio = contrast(first, second, theme);
                if ratio < threshold {
                    found.push(format!("{theme:?} {first:?}/{second:?}: {ratio:.2}"));
                }
            }
        }
        found
    }

    #[test]
    fn text_pairs_meet_four_and_a_half_to_one() {
        assert_eq!(below(&TEXT_PAIRS, 4.5), Vec::<String>::new());
    }

    #[test]
    fn non_text_pairs_meet_three_to_one() {
        assert_eq!(below(&NON_TEXT_PAIRS, 3.0), Vec::<String>::new());
    }

    #[test]
    fn colours_and_spacing_are_those_of_the_canon() {
        assert_eq!(Accent.color(Theme::Light), Rgb(0x17, 0x6B, 0x73));
        assert_eq!(Accent.color(Theme::Dark), Rgb(0x83, 0xD5, 0xD4));
        assert_eq!(
            SPACE,
            [0, 2, 4, 8, 12, 16, 20, 24, 32, 40, 48, 64].map(|points: u8| f32::from(points))
        );
    }
}
