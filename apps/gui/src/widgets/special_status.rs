//! Special statuses (FR-25) as the project and job views show and assign them:
//! in words, never by colour alone (C43).
// <!-- CANON GAP: V137 special status colours have no canon palette here; the
// colour is written as a word, which C43 requires anyway. -->

use eframe::egui;
use wl_backend_api::{SpecialStatusId, SpecialStatusView, StatusColour};

use crate::i18n::Catalog;

/// A special status with its colour in words and whether it is archived.
pub fn name(status: &SpecialStatusView, texts: &'static Catalog) -> String {
    let colour = match status.colour.value {
        Some(StatusColour::Amber) => texts.tr("projects.colour.amber"),
        Some(StatusColour::Blue) => texts.tr("projects.colour.blue"),
        Some(StatusColour::Green) => texts.tr("projects.colour.green"),
        Some(StatusColour::Red) => texts.tr("projects.colour.red"),
        Some(StatusColour::Violet) => texts.tr("projects.colour.violet"),
        Some(StatusColour::Grey) => texts.tr("projects.colour.grey"),
        None => &status.colour.code,
    };
    let context = if status.archived_at.is_some() {
        "projects.special.archived"
    } else {
        "projects.special.named"
    };
    texts.tr_args(context, &[("name", &status.name), ("colour", colour)])
}

/// One checkbox per offered status, the first one taking the focus if asked;
/// returns the one the owner toggled.
pub fn checklist(
    ui: &mut egui::Ui,
    offered: &[SpecialStatusView],
    assigned: &[SpecialStatusId],
    focus: bool,
    texts: &'static Catalog,
) -> Option<SpecialStatusId> {
    let mut toggled = None;
    for (index, status) in offered.iter().enumerate() {
        let mut checked = assigned.contains(&status.id);
        let response = ui.checkbox(&mut checked, name(status, texts));
        if focus && index == 0 {
            response.request_focus();
        }
        if response.changed() {
            toggled = Some(status.id);
        }
    }
    toggled
}

/// Assigns or removes a status, keeping the list sorted.
pub fn toggle(assigned: &mut Vec<SpecialStatusId>, status: SpecialStatusId) {
    match assigned.binary_search(&status) {
        Ok(index) => {
            assigned.remove(index);
        }
        Err(index) => assigned.insert(index, status),
    }
}
