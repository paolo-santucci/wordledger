//! The actions of one invoice (V20): a table of what its status offers, each
//! action on or off by itself with the reason shown, all drawn through the
//! action button (C10 to C12). Nothing here writes: each action is an intent,
//! and the backend still decides.

use wl_backend_api::{DocumentStatus, InvoiceDetail};

use super::model::Intent;
use super::view_record::{Page, blocker_labels};
use super::worker::Invoice;
use crate::features::refunds::worker::is_left;
use crate::forms::flow::action_button;
use crate::widgets::button::ActionRole;
use crate::widgets::status::{self, Tone};

const RECORD_PAYMENT: &str = "invoices.action.record_payment";
const CREDIT_NOTE: &str = "invoices.action.credit_note";
const OPEN_DOCUMENT: &str = "invoices.action.open_document";
const EXPORT_DOCUMENT: &str = "invoices.action.export_document";
const NOTHING_TO_PAY: &str = "invoices.action.paid";
const VOID_BLOCKED: &str = "invoices.void.blocked";
/// While a request is in flight no action starts another.
const BUSY: &str = "shell.state.loading";

/// Whether an action can be started now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Availability {
    Enabled,
    /// Drawn disabled, with the reason as a visible label and in the tooltip.
    Disabled {
        reason: &'static str,
    },
}

/// One action of the row: the catalog context of its label, what it asks for,
/// its role (C10 when none) and whether it can be started.
#[derive(Debug, Clone, Copy)]
pub struct InvoiceAction {
    pub label: &'static str,
    pub intent: Intent,
    pub role: Option<ActionRole>,
    pub availability: Availability,
}

impl InvoiceAction {
    fn new(label: &'static str, intent: Intent, role: Option<ActionRole>) -> Self {
        Self {
            label,
            intent,
            role,
            availability: Availability::Enabled,
        }
    }

    fn unless(mut self, reason: Option<&'static str>) -> Self {
        if let Some(reason) = reason {
            self.availability = Availability::Disabled { reason };
        }
        self
    }
}

/// Whether the text of the outstanding amount is above zero: no sign, and a
/// digit other than zero. The text is the backend's and is never parsed.
fn is_owed(text: &str) -> bool {
    !text.starts_with('-') && is_left(text)
}

/// Whether the invoice has something left to pay.
pub(super) fn owes(detail: &InvoiceDetail) -> bool {
    let balance = detail.balance.as_ref();
    balance.is_some_and(|balance| is_owed(&balance.outstanding.amount))
}

/// What the status of the invoice offers (V20), each action with its own
/// state. Pure: it reads the detail and the busy flag and computes no amount.
pub fn record_actions(detail: &InvoiceDetail, busy: bool) -> Vec<InvoiceAction> {
    let destructive = Some(ActionRole::Destructive);
    let archived = detail.original.is_some();
    let documents = [
        (OPEN_DOCUMENT, Intent::OpenDocument),
        (EXPORT_DOCUMENT, Intent::ExportDocument),
    ];
    let documents = documents
        .into_iter()
        .filter(|_| archived)
        .map(|(label, intent)| InvoiceAction::new(label, intent, None));
    let mut actions: Vec<InvoiceAction> = match detail.status {
        DocumentStatus::Draft => vec![
            InvoiceAction::new("invoices.review", Intent::Review, None),
            InvoiceAction::new("invoices.edit", Intent::Edit, None),
            InvoiceAction::new("invoices.discard", Intent::Discard, destructive),
            InvoiceAction::new("documents.record.preview", Intent::Preview, None),
        ],
        DocumentStatus::Issued => {
            let payment = InvoiceAction::new(
                RECORD_PAYMENT,
                Intent::RecordPayment,
                Some(ActionRole::Primary),
            );
            let blocked = (!detail.void_blockers.is_empty()).then_some(VOID_BLOCKED);
            [
                payment.unless((!owes(detail)).then_some(NOTHING_TO_PAY)),
                InvoiceAction::new(CREDIT_NOTE, Intent::CreditNote, None),
            ]
            .into_iter()
            .chain(documents)
            .chain([InvoiceAction::new("invoices.void", Intent::Void, destructive).unless(blocked)])
            .collect()
        }
        DocumentStatus::Void => [InvoiceAction::new(
            "invoices.correct",
            Intent::Correct,
            None,
        )]
        .into_iter()
        .chain(documents)
        .collect(),
    };
    if busy {
        for action in &mut actions {
            action.availability = Availability::Disabled { reason: BUSY };
        }
    }
    actions
}

/// Draws the row, then the reason of each action that is off (except while
/// busy, which the spinner says), then the records that block the void.
pub(super) fn show(
    ui: &mut eframe::egui::Ui,
    page: &Page,
    invoice: &Invoice,
    busy: bool,
    intents: &mut Vec<Intent>,
) {
    let actions = record_actions(&invoice.detail, busy);
    ui.horizontal_wrapped(|ui| {
        for action in &actions {
            let enabled = action.availability == Availability::Enabled;
            let response = action_button(ui, action.role, enabled, page.texts.tr(action.label));
            let response = match action.availability {
                Availability::Disabled { reason } => {
                    response.on_disabled_hover_text(page.texts.tr(reason))
                }
                Availability::Enabled => response,
            };
            if response.clicked() {
                intents.push(action.intent);
            }
        }
        if busy {
            ui.spinner();
        }
    });
    let mut reasons: Vec<&'static str> = actions
        .iter()
        .filter_map(|action| match action.availability {
            Availability::Disabled { reason } if reason != BUSY => Some(reason),
            _ => None,
        })
        .collect();
    reasons.dedup();
    for reason in &reasons {
        let tone = if *reason == VOID_BLOCKED {
            Tone::Warning
        } else {
            Tone::Neutral
        };
        status::label(ui, tone, page.texts.tr(reason));
    }
    if reasons.contains(&VOID_BLOCKED) {
        let blockers = blocker_labels(invoice, page).join("; ");
        page.field(ui, "invoices.field.blockers", &blockers);
    }
}
