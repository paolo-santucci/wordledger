//! The parts of an issue that the invoices and the credit notes show alike: the
//! options (C63, C86), the stages (C78, V104, V105), the validation that blocks
//! (V121) and the confirmation of an ordinary PDF (V122).

use eframe::egui;
use wl_backend_api::Language;

use super::options::{Blocked, Intent, Options, Review, TemplateChoice};
use super::stages::{Evidence, Outcome, Row, next_action, result_rows};
use crate::i18n::Catalog;
use crate::messages::Failure;
use crate::widgets::form::read_only;
use crate::widgets::metrics::SECTION_GAP;
use crate::widgets::paged::Remote;
use crate::widgets::status::{self, Tone};

/// The height of a stage row (C78).
const STAGE_HEIGHT: f32 = 44.0;

/// The words of an outcome. Each is distinct, and the colour never carries it.
pub fn outcome_text(outcome: &Outcome, texts: &'static Catalog) -> String {
    match outcome {
        Outcome::NotRun => texts.tr("documents.outcome.not_run").to_owned(),
        Outcome::Pending => texts.tr("documents.outcome.pending").to_owned(),
        Outcome::Done(None) => texts.tr("documents.outcome.done").to_owned(),
        Outcome::Done(Some(detail)) => format!("{} · {detail}", texts.tr("documents.outcome.done")),
        Outcome::Failed(failure) => {
            format!(
                "{} · {}",
                texts.tr("documents.outcome.failed"),
                failure.message(texts)
            )
        }
        Outcome::Unavailable(reason) => {
            format!(
                "{} · {}",
                texts.tr("documents.outcome.unavailable"),
                texts.tr(reason)
            )
        }
        Outcome::NotRequested => texts.tr("documents.outcome.not_requested").to_owned(),
    }
}

fn tone(outcome: &Outcome) -> Tone {
    match outcome {
        Outcome::Failed(_) => Tone::Danger,
        Outcome::Unavailable(_) => Tone::Warning,
        _ => Tone::Neutral,
    }
}

/// C78: the name of each stage and its outcome at the trailing edge.
pub fn stages(ui: &mut egui::Ui, rows: &[Row], texts: &'static Catalog) {
    for row in rows {
        let size = egui::vec2(ui.available_width(), STAGE_HEIGHT);
        let layout = egui::Layout::left_to_right(egui::Align::Center);
        ui.allocate_ui_with_layout(size, layout, |ui| {
            ui.label(texts.tr(row.stage.label()));
            let trailing = egui::Layout::right_to_left(egui::Align::Center);
            ui.with_layout(trailing, |ui| {
                status::label(ui, tone(&row.outcome), &outcome_text(&row.outcome, texts));
            });
        });
    }
}

/// The failure with the words that explain it.
pub fn failure_line(ui: &mut egui::Ui, failure: Failure, texts: &'static Catalog) {
    let color = ui.visuals().error_fg_color;
    ui.colored_label(color, format!("⚠ {}", failure.message(texts)));
    if let Some(detail) = failure.detail(texts) {
        ui.label(detail);
    }
}

/// V105: issue, PDF, validation and archive apart, what to do next and what the
/// renderer warned of.
pub fn result(ui: &mut egui::Ui, evidence: &Evidence, texts: &'static Catalog) {
    ui.add_space(SECTION_GAP);
    ui.strong(texts.tr("documents.result.title"));
    stages(ui, &result_rows(evidence), texts);
    read_only(
        ui,
        texts.tr("documents.stage.next"),
        texts.tr(next_action(evidence)),
    );
    match evidence {
        Evidence::Refused(failure) => failure_line(ui, *failure, texts),
        Evidence::Issued(issued) => {
            if let Err(failure) = &issued.rendition {
                failure_line(ui, *failure, texts);
            }
            let warnings = issued
                .rendition
                .iter()
                .flat_map(|rendition| &rendition.warnings);
            for warning in warnings {
                let place = warning.path.as_deref().unwrap_or("");
                let text = format!("{place} {}", warning.message);
                status::label(ui, Tone::Warning, text.trim());
            }
        }
    }
}

/// The document of an issue review: its options, the stages known before the
/// commit and what the last attempt left. The confirmation of an ordinary PDF
/// replaces the rest, so that its words are never mixed with another cancel.
pub fn issue(
    ui: &mut egui::Ui,
    chosen: &mut Options,
    review: &Review,
    rows: &[Row],
    interface: Language,
    texts: &'static Catalog,
    intents: &mut Vec<Intent>,
) {
    if review.ordinary_open {
        ordinary(ui, review.blocked, texts, intents);
        return;
    }
    options(ui, chosen, &review.choices, interface, texts);
    ui.add_space(SECTION_GAP);
    ui.strong(texts.tr("documents.review.stages"));
    stages(ui, rows, texts);
    if let Some(blocked) = review.blocked {
        validation(ui, blocked, texts, intents);
    }
    if let Some(attempt) = &review.attempt {
        result(ui, attempt, texts);
    }
}

/// C63 and C86: the template, the language of the document and the format, apart
/// from the language of the interface.
pub fn options(
    ui: &mut egui::Ui,
    options: &mut Options,
    choices: &Remote<Vec<TemplateChoice>>,
    interface: Language,
    texts: &'static Catalog,
) {
    ui.add_space(SECTION_GAP);
    ui.strong(texts.tr("documents.review.title"));
    ui.label(texts.tr("documents.review.template"));
    let default = texts.tr("documents.template.default");
    ui.radio_value(&mut options.template, None, default);
    for choice in choices.value().into_iter().flatten() {
        let label = choice.label(interface);
        ui.radio_value(&mut options.template, Some(choice.version), label);
    }
    // The backend refuses a version that does not fit the document.
    if choices.failure().is_some() {
        ui.weak(texts.tr("documents.template.unavailable"));
    }
    language(ui, &mut options.language, true, texts);
    ui.label(texts.tr("documents.review.format"));
    let format = if options.ordinary {
        "documents.format.ordinary"
    } else {
        "documents.format.pdfa"
    };
    ui.label(texts.tr(format));
}

/// The language of the document. `client` offers the language of the client.
pub fn language(
    ui: &mut egui::Ui,
    chosen: &mut Option<Language>,
    client: bool,
    texts: &'static Catalog,
) {
    ui.label(texts.tr("documents.review.language"));
    if client {
        ui.radio_value(chosen, None, texts.tr("documents.language.client"));
    }
    ui.radio_value(
        chosen,
        Some(Language::It),
        texts.tr("documents.language.it"),
    );
    ui.radio_value(
        chosen,
        Some(Language::En),
        texts.tr("documents.language.en"),
    );
}

/// V121: why the validation blocks the issue, and the two ways on.
pub fn validation(
    ui: &mut egui::Ui,
    blocked: Blocked,
    texts: &'static Catalog,
    intents: &mut Vec<Intent>,
) {
    ui.add_space(SECTION_GAP);
    ui.strong(texts.tr("documents.validation.title"));
    let rows = [
        (
            "documents.validation.requested",
            texts.tr("documents.value.pdfa"),
        ),
        (
            "documents.validation.compilation",
            texts.tr("documents.value.passed"),
        ),
        ("documents.validation.validator", texts.tr(blocked.reason)),
        (
            "documents.validation.conformance",
            texts.tr("documents.value.unverified"),
        ),
        (
            "documents.validation.alternative",
            texts.tr("documents.value.ordinary_alternative"),
        ),
        (
            "documents.validation.issue_status",
            texts.tr("documents.value.not_issued"),
        ),
    ];
    for (label, value) in rows {
        read_only(ui, texts.tr(label), value);
    }
    ui.horizontal_wrapped(|ui| {
        if ui.button(texts.tr("documents.validation.retry")).clicked() {
            intents.push(Intent::Retry);
        }
        if ui
            .button(texts.tr("documents.validation.choose_ordinary"))
            .clicked()
        {
            intents.push(Intent::ChooseOrdinary);
        }
    });
}

/// V122: the consequence of an ordinary PDF, for this document only. Enter never
/// accepts.
pub fn ordinary(
    ui: &mut egui::Ui,
    blocked: Option<Blocked>,
    texts: &'static Catalog,
    intents: &mut Vec<Intent>,
) {
    ui.strong(texts.tr("documents.ordinary.title"));
    let reason = blocked.map_or("documents.reason.unknown", |blocked| blocked.reason);
    let rows = [
        ("documents.ordinary.original", "documents.value.pdfa"),
        ("documents.ordinary.alternative", "documents.value.ordinary"),
        ("documents.ordinary.reason", reason),
        ("documents.ordinary.claim", "documents.ordinary.no_claim"),
        (
            "documents.ordinary.output",
            "documents.ordinary.not_generated",
        ),
        (
            "documents.ordinary.scope",
            "documents.ordinary.this_document",
        ),
    ];
    for (label, value) in rows {
        read_only(ui, texts.tr(label), texts.tr(value));
    }
    ui.label(texts.tr("documents.ordinary.consequence"));
    ui.horizontal(|ui| {
        if ui.button(texts.tr("documents.ordinary.cancel")).clicked() {
            intents.push(Intent::CancelOrdinary);
        }
        let accepted = ui.button(texts.tr("documents.ordinary.confirm")).clicked();
        if accepted && !ui.input(|input| input.key_pressed(egui::Key::Enter)) {
            intents.push(Intent::ConfirmOrdinary);
        }
    });
}
