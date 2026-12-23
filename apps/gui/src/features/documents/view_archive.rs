//! V123: the issued document as it is stored, read only, with the actions the
//! stored PDF takes: open and print through the system, export, and a
//! regeneration that is another rendition.
// <!-- CANON GAP: V123 asks for a file chooser on export; a path typed by the
// owner stands in for it until the native chooser is wired. The backend decides
// whether the path is acceptable, and refuses one that exists. -->

use eframe::egui;
use wl_backend_api::{
    DesktopAction, DesktopOutcome, DesktopUnavailable, IntegrityState, Language, PdfFormat,
    RenditionId, RenditionRole, RenditionRow, RenditionView, SaveWhat,
};

use super::archive::{Archive, Done};
use super::panel::{outcome_text, result};
use super::stages::validation_outcome;
use super::worker::Bundle;
use crate::i18n::Catalog;
use crate::widgets::form::read_only;
use crate::widgets::metrics::SECTION_GAP;
use crate::widgets::state;
use crate::widgets::status::{self, Tone};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Intent {
    Back,
    /// Reads the archive again.
    Retry,
    /// Repeats the action that failed.
    RetryAction,
    Select(RenditionId),
    Open(DesktopAction),
    Export(SaveWhat),
    Regenerate,
}

fn role_word(role: RenditionRole) -> &'static str {
    match role {
        RenditionRole::Original => "documents.role.original",
        RenditionRole::Regeneration => "documents.role.regeneration",
        RenditionRole::Generated => "documents.role.generated",
    }
}

fn language_word(language: Language) -> &'static str {
    match language {
        Language::It => "documents.language.it",
        Language::En => "documents.language.en",
    }
}

fn format_word(format: PdfFormat) -> &'static str {
    match format {
        PdfFormat::Pdf => "documents.format.pdf",
        PdfFormat::PdfA2u => "documents.format.pdfa_short",
    }
}

fn integrity_word(state: IntegrityState) -> &'static str {
    match state {
        IntegrityState::Intact => "documents.integrity.intact",
        IntegrityState::Altered => "documents.integrity.altered",
        IntegrityState::Missing => "documents.integrity.missing",
    }
}

pub fn show(ui: &mut egui::Ui, archive: &mut Archive, texts: &'static Catalog) -> Vec<Intent> {
    let mut intents = Vec::new();
    ui.heading(texts.tr("documents.archive.title"));
    if ui.button(texts.tr("documents.back")).clicked() {
        intents.push(Intent::Back);
    }
    let name = archive
        .record
        .number
        .as_ref()
        .or(archive.record.code.as_ref());
    ui.label(name.cloned().unwrap_or_default());
    if let Some(failure) = archive.list.failure() {
        if state::error(ui, failure, texts).is_some() {
            intents.push(Intent::Retry);
        }
        return intents;
    }
    if let Some(evidence) = archive.evidence() {
        result(ui, &evidence, texts);
    }
    renditions(ui, archive, texts, &mut intents);
    if let Some(view) = archive.view.value().cloned() {
        provenance(ui, &view, texts);
        actions(ui, archive, &view, texts, &mut intents);
    } else if let Some(failure) = archive.view.failure() {
        if state::error(ui, failure, texts).is_some() {
            intents.push(Intent::Retry);
        }
    } else {
        ui.spinner();
        ui.label(texts.tr("shell.state.loading"));
    }
    outcome(ui, archive, texts, &mut intents);
    intents
}

fn row_text(row: &RenditionRow, texts: &'static Catalog) -> String {
    let role = texts.tr(role_word(row.role));
    let language = texts.tr(language_word(row.language));
    format!(
        "{role} · {language} · {}",
        texts.tr(format_word(row.format))
    )
}

/// Each rendition apart; only the original is called the original (C87).
fn renditions(
    ui: &mut egui::Ui,
    archive: &Archive,
    texts: &'static Catalog,
    intents: &mut Vec<Intent>,
) {
    let Some(rows) = archive.list.value() else {
        ui.spinner();
        return;
    };
    ui.add_space(SECTION_GAP);
    ui.strong(texts.tr("documents.archive.renditions"));
    for row in rows {
        let chosen = archive.selected == Some(row.id);
        if ui.selectable_label(chosen, row_text(row, texts)).clicked() {
            intents.push(Intent::Select(row.id));
        }
    }
}

/// C87: the actual format, the validation, the compiler and the stored hash.
fn provenance(ui: &mut egui::Ui, view: &RenditionView, texts: &'static Catalog) {
    ui.add_space(SECTION_GAP);
    ui.strong(texts.tr("documents.archive.provenance"));
    let name = view.record.number.as_ref().or(view.record.code.as_ref());
    read_only(
        ui,
        texts.tr("documents.archive.document"),
        name.map_or("", String::as_str),
    );
    let validation = outcome_text(&validation_outcome(&view.validation), texts);
    let format = format!("{} · {validation}", texts.tr(format_word(view.format)));
    read_only(ui, texts.tr("documents.archive.format"), &format);
    let template = format!("v{}", view.template.version_no);
    read_only(ui, texts.tr("documents.archive.template"), &template);
    let mut snapshot = texts.tr(language_word(view.language)).to_owned();
    if view.captured_after_issue {
        snapshot = format!(
            "{snapshot} · {}",
            texts.tr("documents.archive.captured_after")
        );
    }
    read_only(ui, texts.tr("documents.archive.snapshot"), &snapshot);
    let hash = format!(
        "{} · {}",
        view.pdf_sha256,
        texts.tr(integrity_word(view.integrity))
    );
    read_only(ui, texts.tr("documents.archive.hash"), &hash);
    let compiler = format!("{} · {}", view.compiler, view.fonts_sha256);
    read_only(ui, texts.tr("documents.archive.compiler"), &compiler);
    read_only(
        ui,
        texts.tr("documents.archive.bundle"),
        texts.tr("documents.bundle.unchecked"),
    );
    for warning in &view.warnings {
        status::label(ui, Tone::Warning, &warning.message);
    }
}

fn actions(
    ui: &mut egui::Ui,
    archive: &mut Archive,
    view: &RenditionView,
    texts: &'static Catalog,
    intents: &mut Vec<Intent>,
) {
    ui.add_space(SECTION_GAP);
    let busy = archive.is_busy();
    ui.horizontal_wrapped(|ui| {
        let open = if view.role == RenditionRole::Original {
            "documents.archive.open"
        } else {
            "documents.archive.open_rendition"
        };
        let button = |context| egui::Button::new(texts.tr(context));
        if ui.add_enabled(!busy, button(open)).clicked() {
            intents.push(Intent::Open(DesktopAction::Open));
        }
        if ui
            .add_enabled(!busy, button("documents.archive.print"))
            .clicked()
        {
            intents.push(Intent::Open(DesktopAction::Print));
        }
        if ui
            .add_enabled(!busy, button("documents.archive.regenerate"))
            .clicked()
        {
            intents.push(Intent::Regenerate);
        }
        if busy {
            ui.spinner();
        }
    });
    let label = ui.label(texts.tr("documents.archive.target"));
    let field = ui
        .add(crate::widgets::form::line(&mut archive.target))
        .labelled_by(label.id);
    if std::mem::take(&mut archive.focus_target) {
        field.request_focus();
    }
    if archive.target_missing {
        status::label(
            ui,
            Tone::Warning,
            texts.tr("documents.archive.target_required"),
        );
    }
    ui.horizontal_wrapped(|ui| {
        let pdf = egui::Button::new(texts.tr("documents.archive.export_pdf"));
        if ui.add_enabled(!busy, pdf).clicked() {
            intents.push(Intent::Export(SaveWhat::Pdf));
        }
        let bundle = egui::Button::new(texts.tr("documents.archive.export_bundle"));
        if ui.add_enabled(!busy, bundle).clicked() {
            intents.push(Intent::Export(SaveWhat::Bundle));
        }
    });
}

fn unavailable_word(reason: DesktopUnavailable) -> &'static str {
    match reason {
        DesktopUnavailable::NoHandler => "documents.desktop.no_handler",
        DesktopUnavailable::PortalMissing => "documents.desktop.portal_missing",
        DesktopUnavailable::Cancelled => "documents.desktop.cancelled",
    }
}

/// What the last action did. An unavailable handler is an outcome, with the
/// export offered; a bundle with a gap is never called complete.
fn outcome(
    ui: &mut egui::Ui,
    archive: &Archive,
    texts: &'static Catalog,
    intents: &mut Vec<Intent>,
) {
    match &archive.done {
        None => {}
        Some(Err(failure)) => {
            if state::error(ui, *failure, texts).is_some() {
                intents.push(Intent::RetryAction);
            }
        }
        Some(Ok(Done::Opened(DesktopOutcome::Done))) => {
            ui.label(texts.tr("documents.desktop.done"));
        }
        Some(Ok(Done::Opened(DesktopOutcome::Unavailable(reason)))) => {
            status::label(ui, Tone::Warning, texts.tr(unavailable_word(*reason)));
            ui.label(texts.tr("documents.desktop.export_offered"));
        }
        Some(Ok(Done::Saved {
            what: SaveWhat::Pdf,
            ..
        })) => {
            ui.label(texts.tr("documents.archive.saved_pdf"));
        }
        Some(Ok(Done::Saved { bundle, .. })) => bundle_outcome(ui, bundle.as_ref(), texts),
        Some(Ok(Done::Regenerated)) => {
            ui.label(texts.tr("documents.archive.regenerated"));
        }
    }
}

fn bundle_outcome(ui: &mut egui::Ui, bundle: Option<&Bundle>, texts: &'static Catalog) {
    match bundle {
        Some(Bundle { complete: true, .. }) => {
            ui.label(texts.tr("documents.bundle.complete"));
        }
        Some(bundle) => {
            status::label(ui, Tone::Warning, texts.tr("documents.bundle.incomplete"));
            for name in &bundle.omitted {
                ui.label(name);
            }
        }
        None => {
            ui.label(texts.tr("documents.bundle.unchecked"));
        }
    }
    ui.label(texts.tr("documents.bundle.fonts"));
}
