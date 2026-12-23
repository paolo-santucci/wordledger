//! What one module, or the window, asks another module to start. The shell
//! holds it until the guard of unsaved changes lets the route be opened, then
//! the module of the route receives it.

use wl_backend_api::{Amount, ClientId, InvoiceId};

use crate::features::documents::Ask;
use crate::features::refunds::RefundStart;

/// A payment of one issued invoice.
// The payments module receives it from TASK-20 of the canon plan.
#[allow(dead_code)]
#[derive(Debug, Clone)]
pub struct PaymentStart {
    pub client: ClientId,
    pub client_name: String,
    pub invoice: InvoiceId,
    /// Its number, else its code.
    pub invoice_name: String,
    /// The currency of the invoice, as the backend gave it.
    pub currency: String,
    /// What is left to pay, as the backend gave it.
    pub outstanding: Option<Amount>,
}

/// A credit note of one issued invoice.
// The credit notes module receives it from TASK-21 of the canon plan.
#[allow(dead_code)]
#[derive(Debug, Clone, Copy)]
pub struct CreditStart {
    pub invoice: InvoiceId,
}

// Payment and CreditNote are first asked by the invoice actions, TASK-30.
// One value lives at a time, so the size of the largest variant costs nothing.
#[allow(dead_code, clippy::large_enum_variant)]
pub enum Handoff {
    /// Ctrl+N on the current route.
    New,
    Payment(PaymentStart),
    CreditNote(CreditStart),
    Refund(RefundStart),
    Document(Ask),
}
