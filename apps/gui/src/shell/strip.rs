//! C66 open-record strip: one tab for each open record, shown only while more
//! than one is open. The tab names the record and carries its dirty dot; the
//! unsaved, conflict and other-dataset states are also in its accessible name,
//! so none rests on a colour or a dot alone.
// UI-CANON-0.7 amendment AM-08 (awaiting ratification, docs/canon/ui-design-bible.md
// section 22): tab words and states are the catalog's and are also in the accessible
// name.

use eframe::egui;

use super::Route;
use super::records::Entry;
use crate::forms::records::{DraftId, RecordSummary};
use crate::i18n::Catalog;
use crate::widgets::metrics::ROW_HEIGHT;
use crate::widgets::scroll;

/// Within the 120 to 240 of C66, close button included.
const TAB_WIDTH: f32 = 180.0;

pub enum Action {
    /// Bring this record to the front, in its module.
    Show(Route, DraftId),
    Close(Route, DraftId),
}

/// The accessible name of a tab: the title and each state it is in.
pub fn tab_name(summary: &RecordSummary, texts: &'static Catalog) -> String {
    let states = [
        (summary.dirty, "shell.strip.unsaved"),
        (summary.conflict, "shell.strip.conflict"),
        (summary.marked, "shell.strip.other_dataset"),
    ];
    let mut name = summary.title.clone();
    for context in states
        .iter()
        .filter(|(on, _)| *on)
        .map(|(_, context)| context)
    {
        name.push_str(", ");
        name.push_str(texts.tr(context));
    }
    name
}

fn marker(summary: &RecordSummary) -> &'static str {
    if summary.conflict {
        "⚠ "
    } else if summary.dirty {
        "● "
    } else {
        ""
    }
}

/// Draws the strip, if more than one record is open, and returns what was chosen.
pub fn show(
    ui: &mut egui::Ui,
    entries: &[Entry],
    current: Route,
    texts: &'static Catalog,
) -> Option<Action> {
    if entries.len() < 2 {
        return None;
    }
    let action = scroll::show(
        ui,
        egui::ScrollArea::horizontal().id_salt("open-records"),
        |ui| {
            ui.horizontal(|ui| {
                let tabs = entries.iter().map(|entry| tab(ui, entry, current, texts));
                tabs.fold(None, Option::or)
            })
            .inner
        },
    );
    if entries.iter().any(|entry| entry.summary.marked) {
        let color = ui.visuals().warn_fg_color;
        ui.colored_label(
            color,
            format!("⚠ {}", texts.tr("shell.record.dataset_changed")),
        );
    }
    action
}

fn tab(
    ui: &mut egui::Ui,
    entry: &Entry,
    current: Route,
    texts: &'static Catalog,
) -> Option<Action> {
    let summary = &entry.summary;
    ui.push_id(summary.id, |ui| {
        let selected = summary.active && entry.route == current;
        let label = format!("{}{}", marker(summary), summary.title);
        let button = egui::Button::selectable(selected, label).truncate();
        let size = egui::vec2(TAB_WIDTH - ROW_HEIGHT, ROW_HEIGHT);
        let shown = ui.add_sized(size, button);
        let name = tab_name(summary, texts);
        shown.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, &name));
        let close_name = texts.tr_args("shell.strip.close", &[("record", &summary.title)]);
        let close = ui.add_sized(egui::vec2(ROW_HEIGHT, ROW_HEIGHT), egui::Button::new("×"));
        close
            .widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, &close_name));
        if close.on_hover_text(&close_name).clicked() {
            Some(Action::Close(entry.route, summary.id))
        } else if shown.on_hover_text(&name).clicked() {
            Some(Action::Show(entry.route, summary.id))
        } else {
            None
        }
    })
    .inner
}
