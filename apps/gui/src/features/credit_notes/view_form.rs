//! The draft editor (V22): the original invoice, what is credited of it and the
//! limits the backend reports.
// <!-- CANON GAP: V22 lists a credit date, a reason and a tax basis choice. The
// contract takes the date at issue (V65), has no reason for a draft and keeps
// the tax basis of the invoice. Stored notes are not returned, so an empty field
// keeps them. V22 names line grid and allocation components; the shared grid
// opens rows and does not edit them, so each line is a labelled input. -->

use eframe::egui;
use wl_backend_api::{FieldId, InvoiceDetail, InvoiceId};

use super::model::{Editor, Intent, Model};
use super::view::Page;
use crate::forms::flow::action_button;
use crate::i18n::Catalog;
use crate::widgets::button::ActionRole;
use crate::widgets::conflict::{self, Resolution};
use crate::widgets::dialog::{self, Confirmation};
use crate::widgets::form::{self, Commit, Field};
use crate::widgets::picker::Picker;
use crate::widgets::state;
use crate::widgets::status::{self, Tone};

pub fn show(ui: &mut egui::Ui, model: &mut Model, page: Page, intents: &mut Vec<Intent>) {
    let invoice = model.editor_invoice().cloned();
    let Some(editor) = &mut model.editor else {
        return;
    };
    let texts = page.texts;
    ui.strong(texts.tr(if editor.note.is_some() {
        "credit_notes.draft.edit_title"
    } else {
        "credit_notes.draft.new_title"
    }));
    // The bar reads these; the body owns the editor while it is drawn.
    let bar = Bar::of(editor);
    let mut chosen = None;
    let body = |ui: &mut egui::Ui| {
        form::error_summary(ui, &editor.errors, texts);
        // A stored draft keeps its invoice.
        if editor.note.is_none() {
            let choose = ui.button(texts.tr("credit_notes.invoice.choose"));
            if choose.clicked() {
                intents.push(Intent::ChooseInvoice);
            }
            if editor.focus == Some(FieldId::CreditNoteInvoice) {
                editor.focus = None;
                choose.request_focus();
            }
        }
        if let Some(reason) = editor.error(FieldId::CreditNoteInvoice) {
            form::validation(ui, reason, texts);
        }
        if let Some(failure) = editor.invoice.failure()
            && state::error(ui, failure, texts).is_some()
        {
            editor.invoice.invalidate();
        }
        match &invoice {
            Some(invoice) => credited(ui, editor, invoice, page),
            // A failed read leaves the editor empty under its error (EC-39).
            None if editor.entries.invoice.is_some() && editor.invoice.failure().is_none() => {
                ui.spinner();
                ui.label(texts.tr("shell.state.loading"));
            }
            None => {}
        }
        let notes = Field {
            label: texts.tr("credit_notes.field.notes"),
            required: false,
            error: editor.error(FieldId::CreditNoteNotes),
            focus: false,
        };
        form::multiline(ui, notes, &mut editor.entries.notes, texts);
        if editor.note.is_some() {
            ui.weak(texts.tr("credit_notes.notes.kept"));
        }
        messages(ui, editor, page, intents);
    };
    let commit = |ui: &mut egui::Ui| chosen = draft_bar(ui, &bar, texts);
    form::editor(ui, egui::Id::new("credit-note-draft"), body, commit);
    intents.extend(chosen);
    picker(ui.ctx(), &mut editor.picker, page, intents);
    discard_dialog(ui.ctx(), editor, page, intents);
}

/// The invoice facts, the scope and the amounts, with the limits of each line.
fn credited(ui: &mut egui::Ui, editor: &mut Editor, invoice: &InvoiceDetail, page: Page) {
    let texts = page.texts;
    let number = invoice.number.as_deref().unwrap_or(&invoice.code);
    page.field(ui, "credit_notes.field.invoice", number);
    if let Some(client) = &invoice.client_snapshot {
        page.field(ui, "credit_notes.field.client", &client.name);
    }
    page.field(ui, "credit_notes.field.currency", &invoice.currency);
    page.amount(
        ui,
        "credit_notes.field.invoice_total",
        &invoice.totals.total,
    );
    page.amount(
        ui,
        "credit_notes.field.tax_basis",
        &invoice.totals.tax_basis,
    );
    if let Some(balance) = &invoice.balance {
        page.amount(ui, "credit_notes.field.outstanding", &balance.outstanding);
        let label = "credit_notes.field.refundable_capacity";
        page.amount(ui, label, &balance.refundable_capacity);
    }
    ui.horizontal_wrapped(|ui| {
        for (by_line, name) in [
            (false, "credit_notes.scope.remainder"),
            (true, "credit_notes.scope.lines"),
        ] {
            let chosen = editor.entries.by_line == by_line;
            if ui.radio(chosen, texts.tr(name)).clicked() {
                editor.entries.by_line = by_line;
            }
        }
    });
    if !editor.entries.by_line {
        return;
    }
    // One refusal covers the lines; it takes the first input.
    let mut error = editor.error(FieldId::CreditNoteLines);
    let mut focus = editor.focus == Some(FieldId::CreditNoteLines);
    if focus {
        editor.focus = None;
    }
    for line in &invoice.lines {
        ui.strong(format!("{}. {}", line.position, line.description));
        page.amount(ui, "credit_notes.field.line_total", &line.amount);
        page.amount(ui, "credit_notes.field.line_credited", &line.credited);
        let position = line.position.to_string();
        let args = [("line", position.as_str())];
        let label = texts.tr_args("credit_notes.field.line_amount", &args);
        let field = Field {
            label: &label,
            required: false,
            error: error.take(),
            focus: std::mem::take(&mut focus),
        };
        let mut text = editor.entries.amount(line.id).to_owned();
        form::number(ui, field, &mut text, &invoice.currency, texts);
        editor.entries.set_amount(line.id, text);
    }
}

/// What the bar needs of the editor.
struct Bar {
    dirty: bool,
    pending: bool,
    /// Nothing is in flight and no change elsewhere is waiting.
    idle: bool,
    stored: bool,
}

impl Bar {
    fn of(editor: &Editor) -> Self {
        Self {
            dirty: editor.is_dirty(),
            pending: editor.is_pending(),
            idle: !editor.is_pending() && !editor.stale,
            stored: editor.note.is_some(),
        }
    }
}

/// The failure, the conflict and the stored mark: they scroll with the fields,
/// above the fixed commit bar.
fn messages(ui: &mut egui::Ui, editor: &Editor, page: Page, intents: &mut Vec<Intent>) {
    let texts = page.texts;
    if let Some(failure) = editor.failure {
        page.failed(ui, failure, editor.why.as_ref());
    }
    if editor.stale {
        match conflict::show(ui, &[], texts) {
            Some(Resolution::KeepDraft) => intents.push(Intent::Keep),
            Some(Resolution::Reload) => intents.push(Intent::Reload),
            _ => {}
        }
    } else if editor.note.is_some() && !editor.is_dirty() {
        status::label(ui, Tone::Neutral, texts.tr("credit_notes.draft.stored"));
    }
}

/// The bar of the draft (C31, AM-13): Review and Discard, then the dirty text,
/// Save and Cancel rightmost.
fn draft_bar(ui: &mut egui::Ui, bar: &Bar, texts: &'static Catalog) -> Option<Intent> {
    ui.separator();
    ui.horizontal(|ui| {
        let review = egui::Button::new(texts.tr("credit_notes.review"));
        let reviewed = ui.add_enabled(bar.idle, review).clicked();
        let discard = Some(ActionRole::Destructive);
        let discarded = bar.stored
            && action_button(ui, discard, bar.idle, texts.tr("credit_notes.discard")).clicked();
        let commit =
            form::commit_bar(ui, bar.dirty, bar.pending, texts).map(|commit| match commit {
                Commit::Save => Intent::Save,
                Commit::Cancel => Intent::Close,
            });
        let own = reviewed.then_some(Intent::Review);
        own.or(discarded.then_some(Intent::Discard)).or(commit)
    })
    .inner
}

fn picker(
    ctx: &egui::Context,
    picker: &mut Picker<InvoiceId>,
    page: Page,
    intents: &mut Vec<Intent>,
) {
    let title = page.texts.tr("credit_notes.invoice.choose");
    if let Some(event) = picker.show(ctx, title, None, page.texts) {
        intents.push(Intent::Picker(event));
    }
}

fn discard_dialog(ctx: &egui::Context, editor: &mut Editor, page: Page, intents: &mut Vec<Intent>) {
    let texts = page.texts;
    let Some(focus) = &mut editor.discarding else {
        return;
    };
    let dialog = Confirmation {
        id: "credit-note-discard",
        title: texts.tr("credit_notes.discard.title"),
        consequences: &[texts.tr("credit_notes.discard.consequence")],
        accept: texts.tr("credit_notes.discard.confirm"),
        role: ActionRole::Destructive,
    };
    if let Some(accept) = dialog::show(ctx, &dialog, focus, texts) {
        intents.push(Intent::DecideDiscard(accept));
    }
}
