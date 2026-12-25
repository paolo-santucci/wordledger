//! The rows an import of another program writes into the business tables.
//!
//! They are the rows of [`crate::FixtureBatch`] with what only an import has:
//! texts the synthetic data never carries, prices that are history, and the
//! invoices whose source gives no evidence for a posting of this version, which
//! keep the read-only shape of an earlier schema.

use std::fmt;

use crate::{
    AllocationRow, BusinessRows, ClientRow, CurrencyCode, InvoiceLineRow, InvoiceRow, JobRow,
    PaymentRow, PriceRow, RecordId, UtcTimestamp,
};

/// What an imported client holds beyond a client row and its detail.
#[derive(Clone, PartialEq, Eq)]
pub struct ImportedClientRow {
    pub client_id: RecordId,
    pub kind: String,
    pub address: Option<String>,
    pub tax_code: Option<String>,
    pub notes: Option<String>,
    pub archived_at: Option<UtcTimestamp>,
}

/// Free text of the record `owner_id`.
#[derive(Clone, PartialEq, Eq)]
pub struct ImportedNoteRow {
    pub owner_id: RecordId,
    pub text: String,
}

/// Everything one import loads. A row refers only to rows of this value.
#[derive(Clone, Default, PartialEq, Eq)]
pub struct ImportedRecords {
    /// The currency every base value below is in; absent when nothing is
    /// loaded, which leaves the dataset's own.
    pub base_currency: Option<CurrencyCode>,
    pub clients: Vec<ClientRow>,
    pub client_extras: Vec<ImportedClientRow>,
    pub contact_notes: Vec<ImportedNoteRow>,
    pub jobs: Vec<JobRow>,
    pub job_notes: Vec<ImportedNoteRow>,
    /// Superseded prices, archived as they are loaded.
    pub archived_prices: Vec<PriceRow>,
    /// Read-only invoices: the source lacks what a posting needs, such as an
    /// exchange rate.
    pub legacy_invoices: Vec<InvoiceRow>,
    pub legacy_invoice_lines: Vec<InvoiceLineRow>,
    pub legacy_payments: Vec<PaymentRow>,
    pub legacy_allocations: Vec<AllocationRow>,
    pub business: BusinessRows,
}

/// A debug print shows sizes, never a value of the source.
impl fmt::Debug for ImportedRecords {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "ImportedRecords({} clients, {} jobs, {} invoices, {} legacy invoices)",
            self.clients.len(),
            self.jobs.len(),
            self.business.finance.invoices.len(),
            self.legacy_invoices.len()
        )
    }
}
