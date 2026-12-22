//! V93 and the strip of a guided flow (C56, C54). Both only draw and report
//! what was chosen.

use eframe::egui;

use super::flows::Flow;
use super::topics::Topic;
use crate::i18n::Catalog;
use crate::shell::keys::{self, Binding};
use crate::widgets::scroll;

/// Canon C56 asks for 600 to 800 points.
const WIDTH: f32 = 640.0;

/// The most of the dialog that the topic and the shortcuts take before they
/// scroll, so that the flows and Close stay in the minimum window.
const READING_HEIGHT: f32 = 360.0;

pub enum DialogAction {
    Close,
    Start(Flow),
}

// <!-- CANON GAP: V93 also lists the version, the license and copying the
// diagnostics. Those belong to the About dialog (FR-103); this view shows the
// topic, the shortcuts and the guided flows only. -->
/// The V93 dialog. `focus` is set on the frame that opens it: the safe default,
/// Close, takes the focus.
pub fn dialog(
    ctx: &egui::Context,
    topic: Option<Topic>,
    focus: bool,
    texts: &'static Catalog,
) -> Option<DialogAction> {
    let modal = egui::Modal::new(egui::Id::new("help-topic")).show(ctx, |ui| {
        ui.set_max_width(WIDTH);
        ui.heading(texts.tr("help.title"));
        let area = egui::ScrollArea::vertical()
            .id_salt("help-reading")
            .max_height(READING_HEIGHT);
        scroll::show(ui, area, |ui| {
            if let Some(topic) = topic {
                ui.strong(texts.tr(topic.title));
                ui.label(texts.tr(topic.body));
            }
            ui.separator();
            shortcuts(ui, &keys::REGISTRY, texts);
        });
        ui.separator();
        let started = flows(ui, texts);
        ui.separator();
        let close = ui.button(texts.tr("help.close"));
        if focus {
            close.request_focus();
        }
        started
            .map(DialogAction::Start)
            .or(close.clicked().then_some(DialogAction::Close))
    });
    let dismissed = modal.should_close().then_some(DialogAction::Close);
    modal.inner.or(dismissed)
}

pub(super) fn shortcuts(ui: &mut egui::Ui, bindings: &[Binding], texts: &'static Catalog) {
    ui.strong(texts.tr("help.shortcuts.heading"));
    egui::Grid::new("help-shortcuts").show(ui, |ui| {
        for binding in bindings {
            ui.monospace(keys::key_display(binding, texts));
            ui.label(texts.tr(binding.action_text));
            ui.end_row();
        }
    });
}

fn flows(ui: &mut egui::Ui, texts: &'static Catalog) -> Option<Flow> {
    ui.strong(texts.tr("help.guided.heading"));
    ui.label(texts.tr("help.guided.intro"));
    ui.horizontal_wrapped(|ui| {
        let mut started = None;
        for flow in Flow::ALL {
            if ui.button(texts.tr(flow.label())).clicked() {
                started = Some(flow);
            }
        }
        started
    })
    .inner
}

pub enum StripAction {
    Next,
    End,
}

/// What the strip of a running flow shows.
pub struct Strip {
    pub flow: Flow,
    pub step: &'static str,
    pub number: usize,
    pub total: usize,
    pub has_next: bool,
    pub can_next: bool,
}

/// The progress of the running flow, below the form it opened.
pub fn strip(ctx: &egui::Context, strip: &Strip, texts: &'static Catalog) -> Option<StripAction> {
    egui::Area::new(egui::Id::new("help-guide"))
        .anchor(egui::Align2::RIGHT_BOTTOM, [-12.0, -12.0])
        .show(ctx, |ui| {
            egui::Frame::popup(ui.style())
                .show(ui, |ui| {
                    ui.strong(texts.tr(strip.flow.label()));
                    let number = strip.number.to_string();
                    let total = strip.total.to_string();
                    let args = [
                        ("n", number.as_str()),
                        ("total", total.as_str()),
                        ("step", texts.tr(strip.step)),
                    ];
                    ui.label(texts.tr_args("help.guide.progress", &args));
                    if strip.has_next && !strip.can_next {
                        ui.label(texts.tr("help.guide.next_blocked"));
                    }
                    ui.horizontal(|ui| {
                        let next = strip.has_next
                            && ui
                                .add_enabled(
                                    strip.can_next,
                                    egui::Button::new(texts.tr("help.guide.next")),
                                )
                                .clicked();
                        let end = ui.button(texts.tr("help.guide.end")).clicked();
                        end.then_some(StripAction::End)
                            .or(next.then_some(StripAction::Next))
                    })
                    .inner
                })
                .inner
        })
        .inner
}
