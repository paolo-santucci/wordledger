//! The canon dimensions these widgets use, in logical points (canon 2.4, C19,
//! C28, C47). The GUI may not depend on `wl-design-system`, which the
//! architecture check keeps without consumers, so they are repeated here.
//! Colours come from the egui visuals.

pub const CONTROL_HEIGHT: f32 = 36.0;
pub const ROW_HEIGHT: f32 = 36.0;
pub const FIELD_GAP: f32 = 12.0;
pub const SECTION_GAP: f32 = 24.0;
pub const NOTES_HEIGHT: f32 = 96.0;
/// From this content width a form has two columns (C26).
pub const TWO_COLUMNS: f32 = 960.0;
pub const EMPTY_TEXT_WIDTH: f32 = 420.0;
pub const PICKER_WIDTH: f32 = 560.0;
pub const PICKER_HEIGHT: f32 = 480.0;
pub const SIDEBAR_WIDTH: f32 = 216.0;
pub const RAIL_WIDTH: f32 = 56.0;
/// From this window width the module navigation is expanded (canon 3.1).
pub const EXPANDED_NAVIGATION: f32 = 1040.0;
pub const MARKER_WIDTH: f32 = 3.0;
