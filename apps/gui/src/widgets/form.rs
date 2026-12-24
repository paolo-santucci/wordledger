//! The parts of an editor (C20, C21, C26 to C32). They keep the typed text as
//! it is; reading it is the draft's job at save.
// <!-- CANON GAP: C20 requires an explicit "Now" shortcut; M3 has no local
// time-zone source without a new dependency (OQ-24). -->

use eframe::egui;
use wl_backend_api::{BackendError, FieldError, FieldId, FieldReason};

use super::metrics::{FIELD_GAP, FORM_MAX_WIDTH, NOTES_HEIGHT, TWO_COLUMNS};
use super::palette::{CONTROL_LABEL, styled};
use super::scroll;
use crate::i18n::Catalog;
use crate::messages::Failure;
use crate::shell::keys::{self, Shortcut};
use wl_design_system::CONTROL_HEIGHT_COMPACT;

/// The label and the state of one input.
#[derive(Debug, Clone, Copy)]
pub struct Field<'a> {
    pub label: &'a str,
    pub required: bool,
    pub error: Option<FieldReason>,
    /// Set for the first invalid field right after a refused save.
    pub focus: bool,
}

/// Label above, then the input it names, then its message (C30).
fn labelled(
    ui: &mut egui::Ui,
    field: Field,
    texts: &'static Catalog,
    add: impl FnOnce(&mut egui::Ui) -> egui::Response,
) -> egui::Response {
    let label = if field.required {
        texts.tr_args("shell.field.required", &[("label", field.label)])
    } else {
        field.label.to_owned()
    };
    // The label sits close above its input and the fields are FIELD_GAP
    // apart (C26): the default item spacing would add 8 pt to each.
    let response = ui
        .scope(|ui| {
            ui.spacing_mut().item_spacing.y = LABEL_GAP;
            let label = ui.label(styled(ui, label, CONTROL_LABEL));
            let response = add(ui).labelled_by(label.id);
            if field.focus {
                response.request_focus();
            }
            if let Some(reason) = field.error {
                validation(ui, reason, texts);
            }
            response
        })
        .inner;
    ui.add_space((FIELD_GAP - ui.spacing().item_spacing.y).max(0.0));
    response
}

/// The caption of a field that is not a text input, such as a group of
/// choices or a drop-down list: the style of the label of a text field.
pub fn caption(ui: &mut egui::Ui, text: &str) -> egui::Response {
    ui.label(styled(ui, text.to_owned(), CONTROL_LABEL))
}

/// From a label to the input it names.
const LABEL_GAP: f32 = 4.0;

fn reason_text(field: FieldId, reason: FieldReason, texts: &'static Catalog) -> &'static str {
    let error = BackendError::Validation(FieldError { field, reason });
    let failure = Failure::from(error);
    failure.detail(texts).unwrap_or(failure.message(texts))
}

/// Why a field is refused, in words and with a mark.
pub fn validation(ui: &mut egui::Ui, reason: FieldReason, texts: &'static Catalog) {
    // The message depends on the reason only.
    let message = reason_text(FieldId::ClientName, reason, texts);
    let color = ui.visuals().error_fg_color;
    ui.colored_label(color, format!("⚠ {message}"));
}

/// The top summary of a form with more than one refused field.
pub fn error_summary(ui: &mut egui::Ui, errors: &[FieldError], texts: &'static Catalog) {
    if errors.len() < 2 {
        return;
    }
    let color = ui.visuals().error_fg_color;
    for error in errors {
        let name = format!("field.{}", error.field.code());
        let reason = reason_text(error.field, error.reason, texts);
        ui.colored_label(color, format!("⚠ {}: {reason}", texts.tr(&name)));
    }
}

/// C27.
pub fn text(
    ui: &mut egui::Ui,
    field: Field,
    value: &mut String,
    texts: &'static Catalog,
) -> egui::Response {
    labelled(ui, field, texts, |ui| ui.add(line(value)))
}

/// A single-line input at the compact control height (canon 2.4).
pub fn line(value: &mut String) -> egui::TextEdit<'_> {
    egui::TextEdit::singleline(value)
        .margin(egui::Margin::symmetric(8, 6))
        .min_size(egui::vec2(0.0, CONTROL_HEIGHT_COMPACT))
}

/// C28.
pub fn multiline(
    ui: &mut egui::Ui,
    field: Field,
    value: &mut String,
    texts: &'static Catalog,
) -> egui::Response {
    labelled(ui, field, texts, |ui| {
        let edit = egui::TextEdit::multiline(value)
            .desired_width(f32::INFINITY)
            .margin(egui::Margin::symmetric(8, 6));
        ui.add_sized(egui::vec2(ui.available_width(), NOTES_HEIGHT), edit)
    })
}

/// C20, a date without time.
pub fn date(
    ui: &mut egui::Ui,
    field: Field,
    value: &mut String,
    texts: &'static Catalog,
) -> egui::Response {
    hinted(ui, field, value, "shell.date.hint", texts)
}

/// C20, a wall-clock date and time.
pub fn date_time(
    ui: &mut egui::Ui,
    field: Field,
    value: &mut String,
    texts: &'static Catalog,
) -> egui::Response {
    hinted(ui, field, value, "shell.date_time.hint", texts)
}

/// The expected format stays visible below the input.
fn hinted(
    ui: &mut egui::Ui,
    field: Field,
    value: &mut String,
    hint: &'static str,
    texts: &'static Catalog,
) -> egui::Response {
    labelled(ui, field, texts, |ui| {
        let response = ui.add(line(value));
        ui.weak(texts.tr(hint));
        response
    })
}

/// C21: right-aligned digits with the currency or unit beside them.
pub fn number(
    ui: &mut egui::Ui,
    field: Field,
    value: &mut String,
    suffix: &str,
    texts: &'static Catalog,
) -> egui::Response {
    labelled(ui, field, texts, |ui| {
        ui.horizontal(|ui| {
            let edit = line(value).horizontal_align(egui::Align::RIGHT);
            let response = ui.add(edit);
            ui.label(suffix);
            response
        })
        .inner
    })
}

/// C29: selectable text, not a disabled input.
pub fn read_only(ui: &mut egui::Ui, label: &str, value: &str) {
    let label = ui.weak(label);
    let value = egui::Label::new(value).selectable(true).wrap();
    ui.add(value).labelled_by(label.id);
    ui.add_space(FIELD_GAP);
}

/// C32: a value of the backend; an absent one is not zero.
pub fn derived_amount(
    ui: &mut egui::Ui,
    label: &str,
    amount: Option<&str>,
    currency: &str,
    texts: &'static Catalog,
) {
    let text = match amount {
        Some(amount) => format!("{amount} {currency}"),
        None => texts.tr("shell.value.unavailable").to_owned(),
    };
    read_only(ui, label, &text);
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Commit {
    Save,
    Cancel,
}

/// C31: the height of the commit bar.
pub const BAR_HEIGHT: f32 = 56.0;
/// The least of its body that an editor keeps in a window that is too short.
pub const MIN_BODY: f32 = 36.0;

/// The body above and the bar below, both inside `page`. In a window shorter
/// than bar plus `MIN_BODY` the body keeps its minimum and the bar gets the rest.
fn split(page: egui::Rect) -> (egui::Rect, egui::Rect) {
    let bar = (page.height() - MIN_BODY).clamp(0.0, BAR_HEIGHT);
    page.split_top_bottom_at_y(page.bottom() - bar)
}

/// C31 editor frame (C-7): the body scrolls above a commit bar that stays in
/// the bottom of the page. The body is drawn first, so that Tab and the
/// accessibility tree read the fields before the actions; a focused field
/// scrolls inside the body, clear of the bar. Failure text and the C53
/// comparison belong in `body`, never in `bar`. The page must not scroll
/// itself (`PageLayout::OwnScroll`).
pub fn editor<B, C>(
    ui: &mut egui::Ui,
    id: egui::Id,
    body: impl FnOnce(&mut egui::Ui) -> B,
    bar: impl FnOnce(&mut egui::Ui) -> C,
) -> (B, C) {
    let page = ui.available_rect_before_wrap();
    let (body_rect, bar_rect) = split(page);
    let body = ui
        .scope_builder(egui::UiBuilder::new().max_rect(body_rect), |ui| {
            let area = egui::ScrollArea::vertical()
                .id_salt(id)
                .auto_shrink([false, false])
                // egui keeps 64pt of a scroll area by default: more than the
                // body may take of a short window.
                .min_scrolled_height(MIN_BODY)
                .max_height(body_rect.height());
            scroll::show(ui, area, body)
        })
        .inner;
    let bar = ui
        .scope_builder(egui::UiBuilder::new().max_rect(bar_rect), |ui| {
            // Too short a window cuts the bar; it never leaves the page.
            ui.set_clip_rect(ui.clip_rect().intersect(bar_rect));
            bar(ui)
        })
        .inner;
    ui.advance_cursor_after_rect(page);
    (body, bar)
}

/// Set by the shell before it draws the page: a modal dialog of the shell (the
/// V43 guard) is waiting, even one that is drawn after the page.
#[derive(Clone, Copy)]
struct ShellModal(bool);

fn shell_modal_key() -> egui::Id {
    egui::Id::new("shell-modal")
}

/// Called once a frame, before the page is drawn.
pub fn set_shell_modal(ctx: &egui::Context, open: bool) {
    ctx.data_mut(|data| data.insert_temp(shell_modal_key(), ShellModal(open)));
}

/// Whether a modal dialog (C51, V43) is above `ui`. Keys such as Ctrl+S must
/// not reach a view behind it (FR-30): neither consume nor act on them. An
/// egui modal counts from the frame after it is first drawn, a shell modal
/// from the frame it is pending.
pub fn modal_open(ui: &egui::Ui) -> bool {
    let above = ui
        .ctx()
        .memory(|memory| memory.top_modal_layer())
        .is_some_and(|layer| layer != ui.layer_id());
    shell_modal(ui.ctx()) || above
}

/// [`modal_open`] for the window as a whole, which is inside no modal.
pub fn any_modal_open(ctx: &egui::Context) -> bool {
    shell_modal(ctx) || ctx.memory(|memory| memory.top_modal_layer()).is_some()
}

fn shell_modal(ctx: &egui::Context) -> bool {
    ctx.data(|data| data.get_temp::<ShellModal>(shell_modal_key()))
        .is_some_and(|ShellModal(open)| open)
}

/// C31: the dirty text, Save (also Ctrl+S) and Cancel. A save in flight
/// disables another one. Behind a modal dialog Ctrl+S does nothing and stays
/// unconsumed.
pub fn commit_bar(
    ui: &mut egui::Ui,
    dirty: bool,
    saving: bool,
    texts: &'static Catalog,
) -> Option<Commit> {
    let shortcut = keys::take(ui, Shortcut::Save);
    ui.separator();
    // The state on the left; Save then Cancel on the right, Cancel rightmost
    // (Windows order on every platform, owner decision of 19 December 2026).
    let chosen = ui.horizontal(|ui| {
        if saving {
            ui.spinner();
            ui.label(texts.tr("shell.commit.saving"));
        } else if dirty {
            ui.label(texts.tr("shell.commit.dirty"));
        }
        // Laid out left to right, so that Tab follows the reading order, and
        // pushed right by the width the pair took in the previous frame.
        let width_id = ui.id().with("commit-actions");
        let last = ui
            .data(|data| data.get_temp::<f32>(width_id))
            .unwrap_or(0.0);
        ui.add_space((ui.available_width() - last).max(0.0));
        let actions = ui.horizontal(|ui| {
            let save = texts.tr("shell.commit.save");
            let save = super::button::add(ui, super::button::ActionRole::Primary, !saving, save);
            let cancel = ui.button(texts.tr("shell.commit.cancel")).clicked();
            let cancel = cancel.then_some(Commit::Cancel);
            save.clicked().then_some(Commit::Save).or(cancel)
        });
        let width = actions.response.rect.width();
        if (width - last).abs() > 0.5 {
            ui.data_mut(|data| data.insert_temp(width_id, width));
            ui.ctx().request_repaint();
        }
        actions.inner
    });
    chosen
        .inner
        .or((shortcut && !saving).then_some(Commit::Save))
}

/// C16: a radio whose accessible name holds its option and its group, so that
/// the options of different groups stay distinct (FR-26).
pub fn radio(
    ui: &mut egui::Ui,
    selected: bool,
    option: &str,
    group: &str,
    texts: &'static Catalog,
) -> egui::Response {
    let response = ui.radio(selected, option);
    let args = [("option", option), ("group", group)];
    let name = texts.tr_args("shell.radio.name", &args);
    ui.ctx()
        .accesskit_node_builder(response.id, |node| node.set_label(name));
    response
}

/// C26: two columns when the content is wide enough, else one in the same
/// reading and Tab order.
pub fn columns(
    ui: &mut egui::Ui,
    first: impl FnOnce(&mut egui::Ui),
    second: impl FnOnce(&mut egui::Ui),
) {
    if ui.available_width() >= TWO_COLUMNS {
        // The content width decides, never the window's; a wide page keeps
        // the form at its maximum, at the start of the page.
        ui.scope(|ui| {
            ui.set_max_width(ui.available_width().min(FORM_MAX_WIDTH));
            ui.columns(2, |columns| {
                first(&mut columns[0]);
                second(&mut columns[1]);
            });
        });
    } else {
        first(ui);
        second(ui);
    }
}
