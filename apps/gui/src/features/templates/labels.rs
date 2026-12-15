//! The catalog contexts and plain texts of the template enums.

use eframe::egui;
use wl_backend_api::{
    DocumentType, Incompatibility, Language, LocalizedText, ResolutionStep, TemplateOrigin,
    TemplateRow, TemplateVersionRef, VersionState,
};

use crate::i18n::Catalog;
use crate::messages::Failure;

/// A refusal in words and with a mark, and the reason when the failure has one.
/// It has no retry: the action that failed is still in front of the reader.
pub fn failure(ui: &mut egui::Ui, failure: Failure, texts: &'static Catalog) {
    let color = ui.visuals().error_fg_color;
    ui.colored_label(color, format!("⚠ {}", failure.message(texts)));
    if let Some(detail) = failure.detail(texts) {
        ui.label(detail);
    }
}

pub fn doc_type(doc_type: DocumentType) -> &'static str {
    match doc_type {
        DocumentType::PriceList => "templates.type.price_list",
        DocumentType::Quotation => "templates.type.quotation",
        DocumentType::ProjectConfirmation => "templates.type.project_confirmation",
        DocumentType::JobConfirmation => "templates.type.job_confirmation",
        DocumentType::Invoice => "templates.type.invoice",
        DocumentType::CreditNote => "templates.type.credit_note",
        DocumentType::PaymentSummary => "templates.type.payment_summary",
        DocumentType::RefundSummary => "templates.type.refund_summary",
        DocumentType::AccountStatement => "templates.type.account_statement",
    }
}

pub fn origin(origin: TemplateOrigin) -> &'static str {
    match origin {
        TemplateOrigin::Builtin => "templates.origin.builtin",
        TemplateOrigin::Imported => "templates.origin.imported",
        TemplateOrigin::Derived => "templates.origin.derived",
        TemplateOrigin::Legacy => "templates.origin.legacy",
    }
}

/// The state of a version; a built-in one is told apart because it is immutable
/// for another reason.
pub fn version_state(state: VersionState, origin: TemplateOrigin) -> &'static str {
    match (state, origin) {
        (VersionState::Draft, _) => "templates.state.draft",
        (VersionState::Published, TemplateOrigin::Builtin) => "templates.state.builtin",
        (VersionState::Published, _) => "templates.state.published",
    }
}

pub fn step(step: ResolutionStep) -> &'static str {
    match step {
        ResolutionStep::Explicit => "templates.source.explicit",
        ResolutionStep::Client => "templates.source.client",
        ResolutionStep::Global => "templates.source.global",
    }
}

pub fn incompatibility(why: Incompatibility) -> &'static str {
    match why {
        Incompatibility::DocumentType => "templates.incompat.document_type",
        Incompatibility::SchemaMajor => "templates.incompat.schema_major",
        Incompatibility::Language => "templates.incompat.language",
    }
}

pub fn language(language: Language) -> &'static str {
    match language {
        Language::It => "templates.language.it",
        Language::En => "templates.language.en",
    }
}

pub fn localized(text: &LocalizedText, language: Language) -> &str {
    match language {
        Language::It => &text.it,
        Language::En => &text.en,
    }
}

pub fn version_no(number: u32) -> String {
    format!("v{number}")
}

/// A version as "Name v3", the name being the one listed or, for a template not
/// listed, nothing but the number.
pub fn version_text(
    reference: TemplateVersionRef,
    rows: &[TemplateRow],
    language: Language,
    texts: &'static Catalog,
) -> String {
    let number = version_no(reference.version_no);
    match rows.iter().find(|row| row.id == reference.template) {
        Some(row) => format!("{} {number}", localized(&row.name, language)),
        None => format!("{} {number}", texts.tr("templates.unlisted")),
    }
}
