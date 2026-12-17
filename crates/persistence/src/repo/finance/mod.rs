//! The financial ports on [`SqliteBusinessTx`]. Every port is implemented here
//! whole and each method calls the function of the same name in the file of its
//! aggregate.

mod batch;
mod cash;
mod credits;
mod invoices;
mod ledger;
mod legacy;
mod numbering;
mod rates;
mod reports;

use wl_application::finance::ListedInvoice;
use wl_application::{
    BatchTx, CashKind, CashRef, CashTx, CreditIssueStamp, CreditTx, CreditVoidStamp,
    DifferencePosition, FinanceReportTx, InvoiceTx, IssueStamp, LedgerRef, LedgerTx,
    LegacyFinanceTx, LegacyOwner, NumberingTx, RateTx, StoredBatch, StoredBatchItem,
    StoredBatchRun, StoredCash, StoredCashReversal, StoredComponent, StoredCounter,
    StoredCreditLine, StoredCreditNote, StoredDocument, StoredDocumentNumber, StoredFee,
    StoredInvoice, StoredInvoiceLine, StoredJob, StoredJobBilling, StoredLedger,
    StoredLegacyAllocation, StoredLegacyInvoice, StoredLegacyLine, StoredLegacyPayment, StoredRate,
    StoredRateSnapshot, StoredReversal, StoredSequence, StoredSettlement, StoredSettlementRow,
    StoredShareAdjustment, VoidStamp,
    query::{Keyset, ListAfter, Listing},
};
use wl_backend_api::{
    BatchId, BillableQuery, CashQuery, ClientId, CreditNoteId, CreditNoteQuery, DocumentKind,
    DocumentTarget, ExchangeRateId, InvoiceId, InvoiceQuery, JobId, LegacyInvoiceId,
    LegacyPaymentId, NumberingId, PaymentId, RateQuery, RecordId, RefundId, Result, SettlementId,
};
use wl_domain::{CivilDate, UtcTimestamp};

use crate::SqliteBusinessTx;

impl InvoiceTx for SqliteBusinessTx<'_> {
    fn invoice(&mut self, id: InvoiceId) -> Result<Option<StoredInvoice>> {
        invoices::invoice(self, id)
    }

    fn invoice_lines(&mut self, id: InvoiceId) -> Result<Vec<StoredInvoiceLine>> {
        invoices::invoice_lines(self, id)
    }

    fn components(&mut self, owner: DocumentTarget) -> Result<Vec<StoredComponent>> {
        invoices::components(self, owner)
    }

    fn list_invoices(
        &mut self,
        filter: &InvoiceQuery,
        after: Option<&Keyset>,
        limit: u16,
    ) -> Result<Vec<StoredInvoice>> {
        invoices::list_invoices(self, filter, after, limit)
    }

    fn list_invoices_sorted(
        &mut self,
        query: &InvoiceQuery,
        after: Option<&ListAfter>,
        limit: u16,
    ) -> Result<Listing<ListedInvoice>> {
        invoices::list_invoices_sorted(self, query, after, limit)
    }

    fn insert_invoice_draft(&mut self, draft: &StoredInvoice) -> Result<()> {
        invoices::insert_invoice_draft(self, draft)
    }

    fn replace_draft_lines(
        &mut self,
        invoice: InvoiceId,
        lines: &[StoredInvoiceLine],
    ) -> Result<()> {
        invoices::replace_draft_lines(self, invoice, lines)
    }

    fn replace_components(
        &mut self,
        owner: DocumentTarget,
        components: &[StoredComponent],
    ) -> Result<()> {
        invoices::replace_components(self, owner, components)
    }

    fn update_draft_header(&mut self, draft: &StoredInvoice) -> Result<()> {
        invoices::update_draft_header(self, draft)
    }

    fn delete_draft(&mut self, id: InvoiceId) -> Result<()> {
        invoices::delete_draft(self, id)
    }

    fn mark_issued(&mut self, stamp: &IssueStamp) -> Result<bool> {
        invoices::mark_issued(self, stamp)
    }

    fn mark_void(&mut self, stamp: &VoidStamp) -> Result<bool> {
        invoices::mark_void(self, stamp)
    }

    fn bump_invoice(&mut self, id: InvoiceId, expected: i64) -> Result<bool> {
        invoices::bump_invoice(self, id, expected)
    }

    fn job_billing(&mut self, job: JobId) -> Result<Option<StoredJobBilling>> {
        invoices::job_billing(self, job)
    }

    fn insert_job_billing(&mut self, billing: &StoredJobBilling) -> Result<()> {
        invoices::insert_job_billing(self, billing)
    }

    fn delete_job_billing(&mut self, job: JobId) -> Result<()> {
        invoices::delete_job_billing(self, job)
    }

    fn billable_candidates(
        &mut self,
        filter: &BillableQuery,
        after: Option<&Keyset>,
        limit: u16,
    ) -> Result<Vec<StoredJob>> {
        invoices::billable_candidates(self, filter, after, limit)
    }

    fn open_billable_candidates(
        &mut self,
        filter: &BillableQuery,
        after: Option<&Keyset>,
        limit: u16,
    ) -> Result<Vec<StoredJob>> {
        invoices::open_billable_candidates(self, filter, after, limit)
    }
}

impl CreditTx for SqliteBusinessTx<'_> {
    fn credit_note(&mut self, id: CreditNoteId) -> Result<Option<StoredCreditNote>> {
        credits::credit_note(self, id)
    }

    fn credit_lines(&mut self, id: CreditNoteId) -> Result<Vec<StoredCreditLine>> {
        credits::credit_lines(self, id)
    }

    fn credits_of_invoice(&mut self, invoice: InvoiceId) -> Result<Vec<StoredCreditNote>> {
        credits::credits_of_invoice(self, invoice)
    }

    fn list_credit_notes(
        &mut self,
        filter: &CreditNoteQuery,
        after: Option<&Keyset>,
        limit: u16,
    ) -> Result<Vec<StoredCreditNote>> {
        credits::list_credit_notes(self, filter, after, limit)
    }

    fn insert_credit_draft(&mut self, draft: &StoredCreditNote) -> Result<()> {
        credits::insert_credit_draft(self, draft)
    }

    fn update_credit_header(&mut self, draft: &StoredCreditNote) -> Result<()> {
        credits::update_credit_header(self, draft)
    }

    fn replace_credit_lines(
        &mut self,
        credit_note: CreditNoteId,
        lines: &[StoredCreditLine],
    ) -> Result<()> {
        credits::replace_credit_lines(self, credit_note, lines)
    }

    fn delete_credit_draft(&mut self, id: CreditNoteId) -> Result<()> {
        credits::delete_credit_draft(self, id)
    }

    fn mark_credit_issued(&mut self, stamp: &CreditIssueStamp) -> Result<bool> {
        credits::mark_credit_issued(self, stamp)
    }

    fn mark_credit_void(&mut self, stamp: &CreditVoidStamp) -> Result<bool> {
        credits::mark_credit_void(self, stamp)
    }

    fn bump_credit(&mut self, id: CreditNoteId, expected: i64) -> Result<bool> {
        credits::bump_credit(self, id, expected)
    }
}

impl NumberingTx for SqliteBusinessTx<'_> {
    fn active_sequence(
        &mut self,
        kind: DocumentKind,
        client: Option<ClientId>,
    ) -> Result<Option<StoredSequence>> {
        numbering::active_sequence(self, kind, client)
    }

    fn sequences(&mut self) -> Result<Vec<StoredSequence>> {
        numbering::sequences(self)
    }

    fn insert_sequence(&mut self, sequence: &StoredSequence) -> Result<()> {
        numbering::insert_sequence(self, sequence)
    }

    fn update_sequence(&mut self, sequence: &StoredSequence) -> Result<()> {
        numbering::update_sequence(self, sequence)
    }

    fn counter(&mut self, sequence: NumberingId, period: &str) -> Result<Option<StoredCounter>> {
        numbering::counter(self, sequence, period)
    }

    fn take_number(&mut self, sequence: NumberingId, period: &str) -> Result<u64> {
        numbering::take_number(self, sequence, period)
    }

    fn set_counter(&mut self, sequence: NumberingId, period: &str, next_value: u64) -> Result<()> {
        numbering::set_counter(self, sequence, period, next_value)
    }

    fn max_used(&mut self, sequence: NumberingId, period: &str) -> Result<Option<u64>> {
        numbering::max_used(self, sequence, period)
    }

    fn number_taken(&mut self, kind: DocumentKind, number: &str) -> Result<bool> {
        numbering::number_taken(self, kind, number)
    }

    fn code_exists(&mut self, text: &str) -> Result<bool> {
        numbering::code_exists(self, text)
    }

    fn insert_document_number(&mut self, number: &StoredDocumentNumber) -> Result<()> {
        numbering::insert_document_number(self, number)
    }
}

impl RateTx for SqliteBusinessTx<'_> {
    fn insert_snapshot(&mut self, snapshot: &StoredRateSnapshot) -> Result<()> {
        rates::insert_snapshot(self, snapshot)
    }

    fn snapshot(&mut self, id: RecordId) -> Result<Option<StoredRateSnapshot>> {
        rates::snapshot(self, id)
    }

    fn rate(&mut self, id: ExchangeRateId) -> Result<Option<StoredRate>> {
        rates::rate(self, id)
    }

    fn list_rates(
        &mut self,
        filter: &RateQuery,
        after: Option<&Keyset>,
        limit: u16,
    ) -> Result<Vec<StoredRate>> {
        rates::list_rates(self, filter, after, limit)
    }

    fn latest_rate(
        &mut self,
        currency: &str,
        base_currency: &str,
        on_or_before: CivilDate,
    ) -> Result<Option<StoredRate>> {
        rates::latest_rate(self, currency, base_currency, on_or_before)
    }

    fn insert_rate(&mut self, rate: &StoredRate) -> Result<()> {
        rates::insert_rate(self, rate)
    }

    fn mark_superseded(
        &mut self,
        id: ExchangeRateId,
        by: ExchangeRateId,
        at: UtcTimestamp,
    ) -> Result<bool> {
        rates::mark_superseded(self, id, by, at)
    }
}

impl CashTx for SqliteBusinessTx<'_> {
    fn payment(&mut self, id: PaymentId) -> Result<Option<StoredCash>> {
        cash::payment(self, id)
    }

    fn refund(&mut self, id: RefundId) -> Result<Option<StoredCash>> {
        cash::refund(self, id)
    }

    fn list_cash(
        &mut self,
        kind: CashKind,
        filter: &CashQuery,
        after: Option<&Keyset>,
        limit: u16,
    ) -> Result<Vec<StoredCash>> {
        cash::list_cash(self, kind, filter, after, limit)
    }

    fn insert_payment(&mut self, payment: &StoredCash) -> Result<()> {
        cash::insert_payment(self, payment)
    }

    fn insert_refund(&mut self, refund: &StoredCash) -> Result<()> {
        cash::insert_refund(self, refund)
    }

    fn insert_fee(&mut self, fee: &StoredFee) -> Result<()> {
        cash::insert_fee(self, fee)
    }

    fn fee_of(&mut self, movement: CashRef) -> Result<Option<StoredFee>> {
        cash::fee_of(self, movement)
    }

    fn insert_cash_reversal(&mut self, reversal: &StoredCashReversal) -> Result<()> {
        cash::insert_cash_reversal(self, reversal)
    }

    fn cash_reversal_of(&mut self, movement: CashRef) -> Result<Option<StoredCashReversal>> {
        cash::cash_reversal_of(self, movement)
    }

    fn bump_cash(&mut self, movement: CashRef, expected: i64) -> Result<bool> {
        cash::bump_cash(self, movement, expected)
    }
}

impl LedgerTx for SqliteBusinessTx<'_> {
    fn ledger(&mut self, owner: LedgerRef) -> Result<Option<StoredLedger>> {
        ledger::ledger(self, owner)
    }

    fn settlement(&mut self, id: SettlementId) -> Result<Option<StoredSettlement>> {
        ledger::settlement(self, id)
    }

    fn next_seq(&mut self, owner: LedgerRef) -> Result<i64> {
        ledger::next_seq(self, owner)
    }

    fn insert_settlement(&mut self, settlement: &StoredSettlement) -> Result<()> {
        ledger::insert_settlement(self, settlement)
    }

    fn insert_reversal(&mut self, reversal: &StoredReversal) -> Result<()> {
        ledger::insert_reversal(self, reversal)
    }

    fn insert_share_adjustments(&mut self, adjustments: &[StoredShareAdjustment]) -> Result<()> {
        ledger::insert_share_adjustments(self, adjustments)
    }
}

impl FinanceReportTx for SqliteBusinessTx<'_> {
    fn documents_in(
        &mut self,
        from: CivilDate,
        to: CivilDate,
        client: Option<ClientId>,
    ) -> Result<Vec<StoredDocument>> {
        reports::documents_in(self, from, to, client)
    }

    fn movements_in(
        &mut self,
        from: CivilDate,
        to: CivilDate,
        client: Option<ClientId>,
    ) -> Result<Vec<StoredCash>> {
        reports::movements_in(self, from, to, client)
    }

    fn settlement_rows_in(
        &mut self,
        from: CivilDate,
        to: CivilDate,
        client: Option<ClientId>,
    ) -> Result<Vec<StoredSettlementRow>> {
        reports::settlement_rows_in(self, from, to, client)
    }

    fn open_documents(
        &mut self,
        as_of: CivilDate,
        client: Option<ClientId>,
    ) -> Result<Vec<StoredDocument>> {
        reports::open_documents(self, as_of, client)
    }

    fn difference_positions(
        &mut self,
        kind: &str,
        from: CivilDate,
        to: CivilDate,
        client: Option<ClientId>,
        after: Option<&DifferencePosition>,
        limit: u16,
    ) -> Result<Vec<DifferencePosition>> {
        reports::difference_positions(self, kind, from, to, client, after, limit)
    }

    fn difference_rows(&mut self, at: &DifferencePosition) -> Result<Vec<StoredSettlementRow>> {
        reports::difference_rows(self, at)
    }
}

impl BatchTx for SqliteBusinessTx<'_> {
    fn insert_run(&mut self, run: &StoredBatchRun) -> Result<()> {
        batch::insert_run(self, run)
    }

    fn insert_items(&mut self, items: &[StoredBatchItem]) -> Result<()> {
        batch::insert_items(self, items)
    }

    fn run(&mut self, id: BatchId) -> Result<Option<StoredBatch>> {
        batch::run(self, id)
    }

    fn pending_items(&mut self, run: BatchId) -> Result<Vec<StoredBatchItem>> {
        batch::pending_items(self, run)
    }

    fn mark_item(&mut self, item: &StoredBatchItem) -> Result<()> {
        batch::mark_item(self, item)
    }

    fn finish_run(&mut self, id: BatchId, at: UtcTimestamp) -> Result<()> {
        batch::finish_run(self, id, at)
    }
}

impl LegacyFinanceTx for SqliteBusinessTx<'_> {
    fn legacy_invoice(&mut self, id: LegacyInvoiceId) -> Result<Option<StoredLegacyInvoice>> {
        legacy::legacy_invoice(self, id)
    }

    fn legacy_lines(&mut self, id: LegacyInvoiceId) -> Result<Vec<StoredLegacyLine>> {
        legacy::legacy_lines(self, id)
    }

    fn legacy_allocations(&mut self, owner: LegacyOwner) -> Result<Vec<StoredLegacyAllocation>> {
        legacy::legacy_allocations(self, owner)
    }

    fn legacy_payment(&mut self, id: LegacyPaymentId) -> Result<Option<StoredLegacyPayment>> {
        legacy::legacy_payment(self, id)
    }

    fn list_legacy_invoices(
        &mut self,
        client: Option<ClientId>,
        after: Option<&Keyset>,
        limit: u16,
    ) -> Result<Vec<StoredLegacyInvoice>> {
        legacy::list_legacy_invoices(self, client, after, limit)
    }

    fn list_legacy_payments(
        &mut self,
        client: Option<ClientId>,
        after: Option<&Keyset>,
        limit: u16,
    ) -> Result<Vec<StoredLegacyPayment>> {
        legacy::list_legacy_payments(self, client, after, limit)
    }

    fn legacy_billing(&mut self, job: JobId) -> Result<Vec<LegacyInvoiceId>> {
        legacy::legacy_billing(self, job)
    }

    fn duplicate_billed_jobs(
        &mut self,
        after: Option<JobId>,
        limit: u16,
    ) -> Result<Vec<(JobId, Vec<LegacyInvoiceId>)>> {
        legacy::duplicate_billed_jobs(self, after, limit)
    }
}
