//! The allocation editor (C61, C82) and the right-aligned cash rows (C84).
// <!-- CANON GAP: C61 lists three amount totals and a grid; the UI adds no
// amounts, so the received, unallocated and remaining figures are those of the
// payment and of the plan, and each invoice is a block of labelled fields. The
// historical and actual base values and the implied rate come with the plan,
// not while typing. A refusal names a field, not a row, so it is shown on every
// row it can apply to. No over-allocation warning is drawn before the backend
// refuses. V110 asks for a single "Confirm amounts"; the plan is asked first.
// -->

use eframe::egui;
use wl_backend_api::FieldId;

use super::form::AllocationRow;
use super::model::Intent;
pub(super) use crate::forms::flow::{Refused, figure};
use crate::i18n::Catalog;
use crate::widgets::form;
use crate::widgets::metrics::FIELD_GAP;

/// One block per invoice and the button that adds another.
pub fn editor(
    ui: &mut egui::Ui,
    rows: &mut [AllocationRow],
    cash_currency: &str,
    mut refused: Refused,
    choosable: bool,
    texts: &'static Catalog,
    intents: &mut Vec<Intent>,
) {
    let cash_currency = cash_currency.trim().to_uppercase();
    for (index, row) in rows.iter_mut().enumerate() {
        ui.strong(format!("{} · {}", row.name, row.currency));
        let cross = row.is_cross(&cash_currency);
        let label = texts.tr("payments.field.allocation_amount");
        let id = FieldId::AllocationDocumentAmount;
        let field = refused.field(id, label, true, &row.document_amount);
        form::number(ui, field, &mut row.document_amount, &row.currency, texts);
        if cross {
            let label = texts.tr("payments.field.allocation_cash");
            let id = FieldId::AllocationCashAmount;
            let field = refused.field(id, label, true, &row.cash_amount);
            form::number(ui, field, &mut row.cash_amount, &cash_currency, texts);
        }
        let label = texts.tr("payments.field.allocation_on");
        let id = FieldId::AllocationEffectiveOn;
        let field = refused.field(id, label, false, &row.effective_on);
        form::date(ui, field, &mut row.effective_on, texts);
        let remove = texts.tr("payments.allocation.remove");
        if ui.button(format!("{remove} · {}", row.name)).clicked() {
            intents.push(Intent::RemoveAllocation(index));
        }
        ui.add_space(FIELD_GAP);
    }
    let add = egui::Button::new(texts.tr("payments.allocation.add"));
    if ui.add_enabled(choosable, add).clicked() {
        intents.push(Intent::AddInvoice);
    }
    ui.add_space(FIELD_GAP);
}
