//! What a finished write makes stale (FR-38).
//!
//! The invalidation table says which modules a finished operation touched;
//! this says how each of them drops what it cached. The module that wrote has
//! just applied its own reply and is left as it is. A module that keeps no
//! page across a write elsewhere has nothing to drop.

use wl_backend_api::OperationId;

use super::{Module, invalidates};
use crate::features::{Feature, Features};
use crate::worker::Event;

/// The operation a reply reports as applied, and the module that sent it.
/// `None` for a read, a preview and a failed write.
pub fn written(event: &Event) -> Option<(OperationId, Module)> {
    use crate::features::settings::{base_currency, folders};
    use crate::features::{batch, credit_notes, files, invoices, payments, rates, refunds};
    Some(match event {
        // A saved invoice may be a draft, a void or a correction, and a discard
        // may follow a posting: the widest of them, since over-listing costs one
        // read and under-listing shows a stale lock or a stale balance.
        Event::Invoices(
            _,
            Ok(invoices::worker::Reply::Saved(_) | invoices::worker::Reply::Discarded),
        ) => (OperationId::InvoiceVoid, Module::Invoices),
        Event::Invoices(_, Ok(invoices::worker::Reply::Issued(..))) => {
            (OperationId::InvoiceIssue, Module::Invoices)
        }
        Event::CreditNotes(
            _,
            Ok(
                credit_notes::worker::Reply::Saved(..)
                | credit_notes::worker::Reply::Issued(..)
                | credit_notes::worker::Reply::Discarded,
            ),
        ) => (OperationId::CreditNoteIssue, Module::CreditNotes),
        Event::Payments(
            _,
            Ok(payments::worker::Reply::Saved(_) | payments::worker::Reply::Posted),
        ) => (OperationId::PaymentRecord, Module::Payments),
        Event::Refunds(
            _,
            Ok(refunds::worker::Reply::Saved(_) | refunds::worker::Reply::Posted),
        ) => (OperationId::RefundRecord, Module::Refunds),
        // A commit that failed may have applied some of its items.
        Event::Batch(_, Ok(batch::worker::Reply::Done(_)) | Err(_)) => {
            (OperationId::BatchInvoiceCommit, Module::Batch)
        }
        Event::Rates(_, Ok(rates::worker::Reply::Saved)) => (OperationId::FxRateAdd, Module::Rates),
        Event::BaseCurrency(_, Ok(base_currency::Reply::Changed)) => {
            (OperationId::SettingsSetBaseCurrency, Module::Settings)
        }
        Event::Folders(_, Ok(folders::Reply::RootSet)) => {
            (OperationId::BusinessRootSet, Module::Settings)
        }
        // Moving the root and recovering an interrupted move leave the same
        // modules stale; a failed run may have moved some of the files and is
        // read again by the files module itself.
        Event::Files(
            _,
            Ok(files::worker::Reply::Relocated(_) | files::worker::Reply::Recovered(_)),
        ) => (OperationId::RelocationRun, Module::Files),
        _ => return None,
    })
}

/// Drops the caches of the modules the operation makes stale, except the
/// writer's own.
pub fn mark(features: &mut Features, operation: OperationId, writer: Module) {
    invalidates(operation)
        .iter()
        .filter(|&&module| module != writer)
        .for_each(|&module| drop_cache(features, module));
}

fn drop_cache(features: &mut Features, module: Module) {
    match module {
        // Every report is in the base currency, and what the first ledger
        // write fixes shows in the base-currency setting.
        Module::Accounts => {
            features.accounts.invalidate_reports();
            features.settings.base_currency.reload();
        }
        Module::Invoices => {
            features.invoices.list.invalidate();
            features.invoices.record.invalidate();
        }
        Module::CreditNotes => {
            features.credit_notes.list.invalidate();
            features.credit_notes.record.invalidate();
        }
        Module::Payments => {
            features.payments.list.invalidate();
            features.payments.record.invalidate();
        }
        Module::Jobs => {
            features.jobs.list.invalidate();
            features.jobs.record.invalidate();
        }
        // A refund shows what the invoice payments realized.
        Module::Refunds => features.refunds.record.invalidate(),
        Module::Rates => features.rates.list.invalidate(),
        // The numbering shows the next numbers and the folders group the root.
        Module::Settings => {
            features.settings.base_currency.reload();
            features.settings.numbering.refresh();
            features.settings.folders.refresh_view();
        }
        Module::Files => features.files.refresh_root(),
        Module::Knowledge => features.knowledge.refresh_tree(),
        // A finished rebuild answers the query that found the index missing.
        Module::Search => Feature::invalidate(&mut features.search),
        // These keep no page that a write elsewhere changes, or read again on
        // every visit.
        Module::Clients
        | Module::Catalog
        | Module::Prices
        | Module::Projects
        | Module::Quotes
        | Module::Batch
        | Module::Templates
        | Module::Documents
        | Module::Proposals
        // Time, calendar and dashboard keep no page yet; their features read
        // again on every visit.
        | Module::Time
        | Module::Calendar
        | Module::Dashboard => {}
    }
}
