//! The finance contract over the local profile. Every method admits its caller
//! and hands the request to the application use case that owns it.

use wl_application::finance::{
    accounts, batch, cash, credits, eligibility, export, invoices, legacy, numbering, rates,
    reports, settlement,
};
use wl_backend_api::{
    AccountEntry, AccountQuery, AllocationInput, BatchId, BatchReport, BillableJob, BillableQuery,
    CalculateInvoice, CancelToken, CashQuery, CashRow, CashView, CivilDate, ClientAccountView,
    CreditNoteId, CreditNotePatch, CreditNoteQuery, CreditNoteRow, CreditNoteView, DiscardedDraft,
    ExchangeRateId, ExchangeRateView, Execution, ExportDocument, ExportRequest, FinanceBackend,
    FinancialSummaryView, IdempotencyKey, InvoiceBatchPreview, InvoiceBatchRequest, InvoiceDetail,
    InvoiceDraftPatch, InvoiceId, InvoiceQuery, InvoiceRow, InvoiceTotalsView, IssueCreditNote,
    IssueInvoice, Key, LegacyInvoiceId, LegacyInvoiceView, LegacyPaymentId, LegacyPaymentView,
    NewAdjustment, NewCashMovement, NewCreditNoteDraft, NewExchangeRate, NewInvoiceDraft,
    NumberingView, OperationId, Outcome, Page, PageRequest, PaymentBatchPreview,
    PaymentBatchRequest, PaymentId, RateKey, RateQuery, RealizedFxRow, RefundId, Result, Reversal,
    SettlementId, SettlementPreview, SettlementProposal, SettlementView, SummaryQuery,
    ValuationQuery, ValuationView, VoidDocument,
};
use wl_persistence::{JsonFinanceCodec, Rfc4180Renderer};

use super::{Runner, documents, runner};
use crate::{GuiBackend, LocalBackend};

/// Declares trait methods that run one use case under one operation.
macro_rules! use_cases {
    ($(
        fn $name:ident($($arg:ident: $type:ty),*) -> $output:ty = $op:ident, |$run:ident| $call:expr;
    )*) => {
        $(
            fn $name(&self, $($arg: $type),*) -> Result<$output> {
                let $run: &Runner = &runner(self.local(), OperationId::$op)?;
                $call
            }
        )*
    };
}

/// The external contract, identical for both backends.
macro_rules! compose_finance {
    ($backend:ty) => {
        impl FinanceBackend for $backend {
            fn issue_invoice(
                &self,
                id: InvoiceId,
                rev: i64,
                r: &IssueInvoice,
                key: Key<'_>,
                ex: Execution,
                cancel: &CancelToken,
            ) -> Result<Outcome<InvoiceDetail>> {
                documents::issue_invoice(self.local(), id, rev, r, key, ex, cancel)
            }

            fn issue_credit_note(
                &self,
                id: CreditNoteId,
                rev: i64,
                r: &IssueCreditNote,
                key: Key<'_>,
                ex: Execution,
                cancel: &CancelToken,
            ) -> Result<Outcome<CreditNoteView>> {
                documents::issue_credit_note(self.local(), id, rev, r, key, ex, cancel)
            }

            use_cases! {
                fn finance_today() -> CivilDate = FinanceToday,
                    |run| run.read(OperationId::FinanceToday, |_, ctx| Ok(ctx.today));
                fn billable_jobs(q: &BillableQuery, p: &PageRequest) -> Page<BillableJob>
                    = InvoiceBillableJobs, |run| eligibility::billable_jobs(run, q, p);
                fn list_invoices(q: &InvoiceQuery, p: &PageRequest) -> Page<InvoiceRow>
                    = InvoiceList, |run| invoices::list(run, q, p);
                fn invoice(id: InvoiceId) -> InvoiceDetail
                    = InvoiceGet, |run| invoices::get(run, id);
                fn legacy_invoice(id: LegacyInvoiceId) -> LegacyInvoiceView
                    = InvoiceGet, |run| legacy::invoice(run, id);
                fn calculate_invoice(r: &CalculateInvoice) -> InvoiceTotalsView
                    = InvoiceCalculate, |run| invoices::calculate(run, r);
                fn list_credit_notes(q: &CreditNoteQuery, p: &PageRequest) -> Page<CreditNoteRow>
                    = CreditNoteList, |run| credits::list(run, q, p);
                fn credit_note(id: CreditNoteId) -> CreditNoteView
                    = CreditNoteGet, |run| credits::get(run, id);
                fn list_payments(q: &CashQuery, p: &PageRequest) -> Page<CashRow>
                    = PaymentList, |run| cash::list_payments(run, q, p);
                fn payment(id: PaymentId) -> CashView
                    = PaymentGet, |run| cash::payment(run, id);
                fn legacy_payment(id: LegacyPaymentId) -> LegacyPaymentView
                    = PaymentGet, |run| legacy::payment(run, id);
                fn list_refunds(q: &CashQuery, p: &PageRequest) -> Page<CashRow>
                    = RefundList, |run| cash::list_refunds(run, q, p);
                fn refund(id: RefundId) -> CashView
                    = RefundGet, |run| cash::refund(run, id);
                fn settlement(id: SettlementId) -> SettlementView
                    = SettlementGet, |run| settlement::get(run, id);
                fn simulate_settlement(r: &SettlementProposal) -> SettlementPreview
                    = SettlementSimulate, |run| settlement::simulate(run, r);
                fn client_account(q: &AccountQuery) -> ClientAccountView
                    = AccountGet, |run| accounts::client_account(run, q);
                fn account_activity(q: &AccountQuery, p: &PageRequest) -> Page<AccountEntry>
                    = AccountActivity, |run| accounts::account_activity(run, q, p);
                fn financial_summary(q: &SummaryQuery) -> FinancialSummaryView
                    = FinanceSummary, |run| reports::summary(run, q);
                fn realized_fx(q: &SummaryQuery, p: &PageRequest) -> Page<RealizedFxRow>
                    = FinanceRealizedFx, |run| reports::realized_fx(run, q, p);
                fn valuation(q: &ValuationQuery) -> ValuationView
                    = FinanceValuation, |run| reports::valuation(run, q);
                fn export_report(r: &ExportRequest) -> ExportDocument = FinanceExport, |run| {
                    let op = OperationId::FinanceExport;
                    export::export(run, op, &JsonFinanceCodec, &Rfc4180Renderer, r)
                };
                fn list_rates(q: &RateQuery, p: &PageRequest) -> Page<ExchangeRateView>
                    = FxRateList, |run| rates::list(run, q, p);
                fn suggest_rate(q: &RateKey) -> Option<ExchangeRateView>
                    = FxRateSuggest, |run| rates::suggest(run, q);
                fn list_numbering() -> Vec<NumberingView>
                    = NumberingList, |run| numbering::list(run);
                fn preview_invoice_batch(r: &InvoiceBatchRequest) -> InvoiceBatchPreview
                    = BatchInvoicePreview, |run| batch::preview_invoices(run, r);
                fn preview_payment_batch(r: &PaymentBatchRequest) -> PaymentBatchPreview
                    = BatchPaymentPreview, |run| batch::preview_payments(run, r);
                fn batch(id: BatchId) -> BatchReport
                    = BatchGet, |run| batch::get(run, id);
                fn create_invoice_draft(r: &NewInvoiceDraft, key: Key<'_>) -> InvoiceDetail
                    = InvoiceCreateDraft, |run| invoices::create_draft(run, r, key);
                fn update_invoice_draft(id: InvoiceId, rev: i64, p: &InvoiceDraftPatch)
                    -> InvoiceDetail
                    = InvoiceUpdateDraft, |run| invoices::update_draft(run, id, rev, p);
                fn discard_invoice_draft(id: InvoiceId, rev: i64) -> DiscardedDraft
                    = InvoiceDiscardDraft, |run| invoices::discard_draft(run, id, rev);
                fn correct_invoice(id: InvoiceId, rev: i64, key: Key<'_>) -> InvoiceDetail
                    = InvoiceCorrect, |run| invoices::correct(run, id, rev, key);
                fn create_credit_note_draft(r: &NewCreditNoteDraft, key: Key<'_>)
                    -> CreditNoteView
                    = CreditNoteCreateDraft, |run| credits::create_draft(run, r, key);
                fn update_credit_note_draft(id: CreditNoteId, rev: i64, p: &CreditNotePatch)
                    -> CreditNoteView
                    = CreditNoteUpdateDraft, |run| credits::update_draft(run, id, rev, p);
                fn discard_credit_note_draft(id: CreditNoteId, rev: i64) -> DiscardedDraft
                    = CreditNoteDiscardDraft, |run| credits::discard_draft(run, id, rev);
                fn commit_invoice_batch(
                    r: &InvoiceBatchRequest,
                    key: &IdempotencyKey,
                    ex: Execution
                ) -> Outcome<BatchReport> = BatchInvoiceCommit,
                    |run| batch::commit_invoices(run, &JsonFinanceCodec, r, key, ex);
                fn void_invoice(id: InvoiceId, rev: i64, r: &VoidDocument, ex: Execution)
                    -> Outcome<InvoiceDetail>
                    = InvoiceVoid, |run| invoices::void(run, id, rev, r, ex);
                fn void_credit_note(id: CreditNoteId, rev: i64, r: &VoidDocument, ex: Execution)
                    -> Outcome<CreditNoteView>
                    = CreditNoteVoid, |run| credits::void(run, id, rev, r, ex);
                fn record_payment(r: &NewCashMovement, key: Key<'_>, ex: Execution)
                    -> Outcome<CashView>
                    = PaymentRecord, |run| cash::record_payment(run, r, key, ex);
                fn record_refund(r: &NewCashMovement, key: Key<'_>, ex: Execution)
                    -> Outcome<CashView>
                    = RefundRecord, |run| cash::record_refund(run, r, key, ex);
                fn allocate_payment(
                    id: PaymentId,
                    rev: i64,
                    r: &[AllocationInput],
                    key: Key<'_>,
                    ex: Execution
                ) -> Outcome<Vec<SettlementView>> = PaymentAllocate,
                    |run| settlement::allocate_payment(run, id, rev, r, key, ex);
                fn allocate_refund(
                    id: RefundId,
                    rev: i64,
                    r: &[AllocationInput],
                    key: Key<'_>,
                    ex: Execution
                ) -> Outcome<Vec<SettlementView>> = RefundAllocate,
                    |run| settlement::allocate_refund(run, id, rev, r, key, ex);
                fn record_adjustment(r: &NewAdjustment, key: Key<'_>, ex: Execution)
                    -> Outcome<SettlementView>
                    = AdjustmentRecord, |run| settlement::adjust(run, r, key, ex);
                fn reverse_settlement(
                    id: SettlementId,
                    target_rev: i64,
                    r: &Reversal,
                    ex: Execution
                ) -> Outcome<SettlementView> = SettlementReverse,
                    |run| settlement::reverse(run, id, target_rev, r, ex);
                fn reverse_payment(id: PaymentId, rev: i64, r: &Reversal, ex: Execution)
                    -> Outcome<CashView>
                    = PaymentReverse, |run| cash::reverse_payment(run, id, rev, r, ex);
                fn reverse_refund(id: RefundId, rev: i64, r: &Reversal, ex: Execution)
                    -> Outcome<CashView>
                    = RefundReverse, |run| cash::reverse_refund(run, id, rev, r, ex);
                fn add_rate(r: &NewExchangeRate, key: Key<'_>, ex: Execution)
                    -> Outcome<ExchangeRateView>
                    = FxRateAdd, |run| rates::add(run, r, key, ex);
                fn supersede_rate(
                    id: ExchangeRateId,
                    rev: i64,
                    r: &NewExchangeRate,
                    ex: Execution
                ) -> Outcome<ExchangeRateView> = FxRateSupersede,
                    |run| rates::supersede(run, id, rev, r, ex);
                fn commit_payment_batch(
                    r: &PaymentBatchRequest,
                    key: &IdempotencyKey,
                    ex: Execution
                ) -> Outcome<BatchReport> = BatchPaymentCommit,
                    |run| batch::commit_payments(run, &JsonFinanceCodec, r, key, ex);
            }
        }
    };
}

compose_finance!(LocalBackend);
compose_finance!(GuiBackend);
