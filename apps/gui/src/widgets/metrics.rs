//! The canon dimensions these widgets use, in logical points (canon 2.4, C19,
//! C28, C47). The values the canon names come from `wl-design-system`; the
//! others are widget sizes of this window. Colours come from `palette`.

use wl_design_system as tokens;

pub const CONTROL_HEIGHT: f32 = tokens::CONTROL_HEIGHT;
pub const ROW_HEIGHT: f32 = tokens::GRID_ROW;
pub const FIELD_GAP: f32 = tokens::FIELD_GAP;
pub const SECTION_GAP: f32 = tokens::SECTION_GAP;
/// The Work notes editor of the job form (canon 5: 116pt minimum).
pub const NOTES_HEIGHT: f32 = 116.0;
/// From this content width a form has two columns (C26).
pub const TWO_COLUMNS: f32 = 960.0;
pub const EMPTY_TEXT_WIDTH: f32 = 420.0;
pub const PICKER_WIDTH: f32 = 560.0;
pub const PICKER_HEIGHT: f32 = 480.0;
pub const SIDEBAR_WIDTH: f32 = tokens::SIDEBAR_WIDTH;
pub const RAIL_WIDTH: f32 = tokens::SIDEBAR_RAIL_WIDTH;
/// From this window width the sidebar is shown and the owner may collapse it
/// into the rail (canon 3.1); below it the rail opens an overlay drawer.
pub const COLLAPSIBLE_NAVIGATION: f32 = 1040.0;
/// From this window width the 216pt sidebar is always shown (canon 3.1).
pub const EXPANDED_NAVIGATION: f32 = 1280.0;
/// The widest a form (and so a two-column page) grows (canon 3.1).
pub const FORM_MAX_WIDTH: f32 = 1200.0;
pub const MARKER_WIDTH: f32 = 3.0;
