//! The scripted finance operations of the mock.

use super::*;

impl FinanceBackend for MockBackend {
    /// The cancel token is not part of the recorded call.
    fn issue_invoice(
        &self,
        id: InvoiceId,
        rev: i64,
        r: &IssueInvoice,
        key: Key<'_>,
        ex: Execution,
        _cancel: &CancelToken,
    ) -> Result<Outcome<InvoiceDetail>> {
        self.scripted("issue_invoice", &(id, rev, r, key, ex))
    }

    /// The cancel token is not part of the recorded call.
    fn issue_credit_note(
        &self,
        id: CreditNoteId,
        rev: i64,
        r: &IssueCreditNote,
        key: Key<'_>,
        ex: Execution,
        _cancel: &CancelToken,
    ) -> Result<Outcome<CreditNoteView>> {
        self.scripted("issue_credit_note", &(id, rev, r, key, ex))
    }

    fn billable_jobs(&self, q: &BillableQuery, p: &PageRequest) -> Result<Page<BillableJob>> {
        self.scripted_page("billable_jobs", p, &(q, p))
    }

    fn list_invoices(&self, q: &InvoiceQuery, p: &PageRequest) -> Result<Page<InvoiceRow>> {
        self.scripted_page("list_invoices", p, &(q, p))
    }

    fn list_credit_notes(
        &self,
        q: &CreditNoteQuery,
        p: &PageRequest,
    ) -> Result<Page<CreditNoteRow>> {
        self.scripted_page("list_credit_notes", p, &(q, p))
    }

    fn list_payments(&self, q: &CashQuery, p: &PageRequest) -> Result<Page<CashRow>> {
        self.scripted_page("list_payments", p, &(q, p))
    }

    fn list_refunds(&self, q: &CashQuery, p: &PageRequest) -> Result<Page<CashRow>> {
        self.scripted_page("list_refunds", p, &(q, p))
    }

    fn account_activity(&self, q: &AccountQuery, p: &PageRequest) -> Result<Page<AccountEntry>> {
        self.scripted_page("account_activity", p, &(q, p))
    }

    fn realized_fx(&self, q: &SummaryQuery, p: &PageRequest) -> Result<Page<RealizedFxRow>> {
        self.scripted_page("realized_fx", p, &(q, p))
    }

    fn list_rates(&self, q: &RateQuery, p: &PageRequest) -> Result<Page<ExchangeRateView>> {
        self.scripted_page("list_rates", p, &(q, p))
    }

    scripted! {
        fn finance_today() -> CivilDate;
        fn invoice(id: InvoiceId) -> InvoiceDetail;
        fn legacy_invoice(id: LegacyInvoiceId) -> LegacyInvoiceView;
        fn calculate_invoice(r: &CalculateInvoice) -> InvoiceTotalsView;
        fn credit_note(id: CreditNoteId) -> CreditNoteView;
        fn payment(id: PaymentId) -> CashView;
        fn legacy_payment(id: LegacyPaymentId) -> LegacyPaymentView;
        fn refund(id: RefundId) -> CashView;
        fn settlement(id: SettlementId) -> SettlementView;
        fn simulate_settlement(r: &SettlementProposal) -> SettlementPreview;
        fn client_account(q: &AccountQuery) -> ClientAccountView;
        fn financial_summary(q: &SummaryQuery) -> FinancialSummaryView;
        fn valuation(q: &ValuationQuery) -> ValuationView;
        fn export_report(r: &ExportRequest) -> ExportDocument;
        fn suggest_rate(q: &RateKey) -> Option<ExchangeRateView>;
        fn list_numbering() -> Vec<NumberingView>;
        fn preview_invoice_batch(r: &InvoiceBatchRequest) -> InvoiceBatchPreview;
        fn preview_payment_batch(r: &PaymentBatchRequest) -> PaymentBatchPreview;
        fn batch(id: BatchId) -> BatchReport;
        fn create_invoice_draft(r: &NewInvoiceDraft, key: Key<'_>) -> InvoiceDetail;
        fn update_invoice_draft(id: InvoiceId, rev: i64, p: &InvoiceDraftPatch) -> InvoiceDetail;
        fn discard_invoice_draft(id: InvoiceId, rev: i64) -> DiscardedDraft;
        fn correct_invoice(id: InvoiceId, rev: i64, key: Key<'_>) -> InvoiceDetail;
        fn create_credit_note_draft(r: &NewCreditNoteDraft, key: Key<'_>) -> CreditNoteView;
        fn update_credit_note_draft(
            id: CreditNoteId,
            rev: i64,
            p: &CreditNotePatch,
        ) -> CreditNoteView;
        fn discard_credit_note_draft(id: CreditNoteId, rev: i64) -> DiscardedDraft;
        fn commit_invoice_batch(
            r: &InvoiceBatchRequest,
            key: &IdempotencyKey,
            ex: Execution,
        ) -> Outcome<BatchReport>;
        fn void_invoice(
            id: InvoiceId,
            rev: i64,
            r: &VoidDocument,
            ex: Execution,
        ) -> Outcome<InvoiceDetail>;
        fn void_credit_note(
            id: CreditNoteId,
            rev: i64,
            r: &VoidDocument,
            ex: Execution,
        ) -> Outcome<CreditNoteView>;
        fn record_payment(r: &NewCashMovement, key: Key<'_>, ex: Execution) -> Outcome<CashView>;
        fn record_refund(r: &NewCashMovement, key: Key<'_>, ex: Execution) -> Outcome<CashView>;
        fn allocate_payment(
            id: PaymentId,
            rev: i64,
            r: &[AllocationInput],
            key: Key<'_>,
            ex: Execution,
        ) -> Outcome<Vec<SettlementView>>;
        fn allocate_refund(
            id: RefundId,
            rev: i64,
            r: &[AllocationInput],
            key: Key<'_>,
            ex: Execution,
        ) -> Outcome<Vec<SettlementView>>;
        fn record_adjustment(
            r: &NewAdjustment,
            key: Key<'_>,
            ex: Execution,
        ) -> Outcome<SettlementView>;
        fn reverse_settlement(
            id: SettlementId,
            target_rev: i64,
            r: &Reversal,
            ex: Execution,
        ) -> Outcome<SettlementView>;
        fn reverse_payment(
            id: PaymentId,
            rev: i64,
            r: &Reversal,
            ex: Execution,
        ) -> Outcome<CashView>;
        fn reverse_refund(id: RefundId, rev: i64, r: &Reversal, ex: Execution) -> Outcome<CashView>;
        fn add_rate(r: &NewExchangeRate, key: Key<'_>, ex: Execution) -> Outcome<ExchangeRateView>;
        fn supersede_rate(
            id: ExchangeRateId,
            rev: i64,
            r: &NewExchangeRate,
            ex: Execution,
        ) -> Outcome<ExchangeRateView>;
        fn commit_payment_batch(
            r: &PaymentBatchRequest,
            key: &IdempotencyKey,
            ex: Execution,
        ) -> Outcome<BatchReport>;
    }
}

impl FinanceSettingsAdmin for MockBackend {
    scripted! {
        fn define_numbering(r: &NumberingInput) -> NumberingView;
        fn update_numbering(id: NumberingId, rev: i64, r: &NumberingInput) -> NumberingView;
        fn archive_numbering(id: NumberingId, rev: i64) -> NumberingView;
        fn set_next_number(
            id: NumberingId,
            rev: i64,
            period: &str,
            next_value: u64,
        ) -> NumberingView;
        fn base_currency() -> BaseCurrencyView;
        fn set_base_currency(currency: &str, rev: i64) -> BaseCurrencyView;
        fn save_export(r: &ExportRequest, destination: &Path) -> ExportSaved;
    }
}
