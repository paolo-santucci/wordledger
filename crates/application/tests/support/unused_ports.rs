//! The business ports of a fake transaction whose use cases never reach them.

/// The financial ports alone, for a fake that implements the others itself.
#[allow(unused_macros, reason = "the runner tests implement the billing ports")]
macro_rules! unused_finance_ports {
    ($tx:ty) => {
        unused_ledger_ports!($tx);
        unused_billing_ports!($tx);
    };
}

/// The financial ports that no use case of the runner or of the jobs reaches.
macro_rules! unused_ledger_ports {
    ($tx:ty) => {
        const _: () = {
            use wl_application::query::Keyset;
            use wl_application::{
                CashKind, CashRef, CashTx, CreditIssueStamp, CreditTx, CreditVoidStamp,
                DifferencePosition, FinanceReportTx, LedgerRef, LedgerTx, NumberingTx, RateTx,
                StoredCash, StoredCashReversal, StoredCounter, StoredCreditLine, StoredCreditNote,
                StoredDocument, StoredDocumentNumber, StoredFee, StoredLedger, StoredRate,
                StoredRateSnapshot, StoredReversal, StoredSequence, StoredSettlement,
                StoredSettlementRow, StoredShareAdjustment,
            };
            use wl_backend_api::{
                CashQuery, ClientId, CreditNoteId, CreditNoteQuery, DocumentKind, ExchangeRateId,
                InvoiceId, NumberingId, PaymentId, RateQuery, RecordId, RefundId, Result,
                SettlementId,
            };
            use wl_domain::{CivilDate, UtcTimestamp};

            impl CreditTx for $tx {
                fn credit_note(&mut self, _: CreditNoteId) -> Result<Option<StoredCreditNote>> {
                    unreachable!("no use case under test reaches it")
                }
                fn credit_lines(&mut self, _: CreditNoteId) -> Result<Vec<StoredCreditLine>> {
                    unreachable!("no use case under test reaches it")
                }
                fn credits_of_invoice(&mut self, _: InvoiceId) -> Result<Vec<StoredCreditNote>> {
                    unreachable!("no use case under test reaches it")
                }
                fn list_credit_notes(
                    &mut self,
                    _: &CreditNoteQuery,
                    _: Option<&Keyset>,
                    _: u16,
                ) -> Result<Vec<StoredCreditNote>> {
                    unreachable!("no use case under test reaches it")
                }
                fn insert_credit_draft(&mut self, _: &StoredCreditNote) -> Result<()> {
                    unreachable!("no use case under test reaches it")
                }
                fn update_credit_header(&mut self, _: &StoredCreditNote) -> Result<()> {
                    unreachable!("no use case under test reaches it")
                }
                fn replace_credit_lines(
                    &mut self,
                    _: CreditNoteId,
                    _: &[StoredCreditLine],
                ) -> Result<()> {
                    unreachable!("no use case under test reaches it")
                }
                fn delete_credit_draft(&mut self, _: CreditNoteId) -> Result<()> {
                    unreachable!("no use case under test reaches it")
                }
                fn mark_credit_issued(&mut self, _: &CreditIssueStamp) -> Result<bool> {
                    unreachable!("no use case under test reaches it")
                }
                fn mark_credit_void(&mut self, _: &CreditVoidStamp) -> Result<bool> {
                    unreachable!("no use case under test reaches it")
                }
                fn bump_credit(&mut self, _: CreditNoteId, _: i64) -> Result<bool> {
                    unreachable!("no use case under test reaches it")
                }
            }
            impl CashTx for $tx {
                fn payment(&mut self, _: PaymentId) -> Result<Option<StoredCash>> {
                    unreachable!("no use case under test reaches it")
                }
                fn refund(&mut self, _: RefundId) -> Result<Option<StoredCash>> {
                    unreachable!("no use case under test reaches it")
                }
                fn list_cash(
                    &mut self,
                    _: CashKind,
                    _: &CashQuery,
                    _: Option<&Keyset>,
                    _: u16,
                ) -> Result<Vec<StoredCash>> {
                    unreachable!("no use case under test reaches it")
                }
                fn insert_payment(&mut self, _: &StoredCash) -> Result<()> {
                    unreachable!("no use case under test reaches it")
                }
                fn insert_refund(&mut self, _: &StoredCash) -> Result<()> {
                    unreachable!("no use case under test reaches it")
                }
                fn insert_fee(&mut self, _: &StoredFee) -> Result<()> {
                    unreachable!("no use case under test reaches it")
                }
                fn fee_of(&mut self, _: CashRef) -> Result<Option<StoredFee>> {
                    unreachable!("no use case under test reaches it")
                }
                fn insert_cash_reversal(&mut self, _: &StoredCashReversal) -> Result<()> {
                    unreachable!("no use case under test reaches it")
                }
                fn cash_reversal_of(&mut self, _: CashRef) -> Result<Option<StoredCashReversal>> {
                    unreachable!("no use case under test reaches it")
                }
                fn bump_cash(&mut self, _: CashRef, _: i64) -> Result<bool> {
                    unreachable!("no use case under test reaches it")
                }
            }
            impl LedgerTx for $tx {
                fn ledger(&mut self, _: LedgerRef) -> Result<Option<StoredLedger>> {
                    unreachable!("no use case under test reaches it")
                }
                fn settlement(&mut self, _: SettlementId) -> Result<Option<StoredSettlement>> {
                    unreachable!("no use case under test reaches it")
                }
                fn next_seq(&mut self, _: LedgerRef) -> Result<i64> {
                    unreachable!("no use case under test reaches it")
                }
                fn insert_settlement(&mut self, _: &StoredSettlement) -> Result<()> {
                    unreachable!("no use case under test reaches it")
                }
                fn insert_reversal(&mut self, _: &StoredReversal) -> Result<()> {
                    unreachable!("no use case under test reaches it")
                }
                fn insert_share_adjustments(&mut self, _: &[StoredShareAdjustment]) -> Result<()> {
                    unreachable!("no use case under test reaches it")
                }
            }
            impl NumberingTx for $tx {
                fn active_sequence(
                    &mut self,
                    _: DocumentKind,
                    _: Option<ClientId>,
                ) -> Result<Option<StoredSequence>> {
                    unreachable!("no use case under test reaches it")
                }
                fn sequences(&mut self) -> Result<Vec<StoredSequence>> {
                    unreachable!("no use case under test reaches it")
                }
                fn insert_sequence(&mut self, _: &StoredSequence) -> Result<()> {
                    unreachable!("no use case under test reaches it")
                }
                fn update_sequence(&mut self, _: &StoredSequence) -> Result<()> {
                    unreachable!("no use case under test reaches it")
                }
                fn counter(&mut self, _: NumberingId, _: &str) -> Result<Option<StoredCounter>> {
                    unreachable!("no use case under test reaches it")
                }
                fn take_number(&mut self, _: NumberingId, _: &str) -> Result<u64> {
                    unreachable!("no use case under test reaches it")
                }
                fn set_counter(&mut self, _: NumberingId, _: &str, _: u64) -> Result<()> {
                    unreachable!("no use case under test reaches it")
                }
                fn max_used(&mut self, _: NumberingId, _: &str) -> Result<Option<u64>> {
                    unreachable!("no use case under test reaches it")
                }
                fn number_taken(&mut self, _: DocumentKind, _: &str) -> Result<bool> {
                    unreachable!("no use case under test reaches it")
                }
                fn code_exists(&mut self, _: &str) -> Result<bool> {
                    unreachable!("no use case under test reaches it")
                }
                fn insert_document_number(&mut self, _: &StoredDocumentNumber) -> Result<()> {
                    unreachable!("no use case under test reaches it")
                }
            }
            impl RateTx for $tx {
                fn insert_snapshot(&mut self, _: &StoredRateSnapshot) -> Result<()> {
                    unreachable!("no use case under test reaches it")
                }
                fn snapshot(&mut self, _: RecordId) -> Result<Option<StoredRateSnapshot>> {
                    unreachable!("no use case under test reaches it")
                }
                fn rate(&mut self, _: ExchangeRateId) -> Result<Option<StoredRate>> {
                    unreachable!("no use case under test reaches it")
                }
                fn list_rates(
                    &mut self,
                    _: &RateQuery,
                    _: Option<&Keyset>,
                    _: u16,
                ) -> Result<Vec<StoredRate>> {
                    unreachable!("no use case under test reaches it")
                }
                fn latest_rate(
                    &mut self,
                    _: &str,
                    _: &str,
                    _: CivilDate,
                ) -> Result<Option<StoredRate>> {
                    unreachable!("no use case under test reaches it")
                }
                fn insert_rate(&mut self, _: &StoredRate) -> Result<()> {
                    unreachable!("no use case under test reaches it")
                }
                fn mark_superseded(
                    &mut self,
                    _: ExchangeRateId,
                    _: ExchangeRateId,
                    _: UtcTimestamp,
                ) -> Result<bool> {
                    unreachable!("no use case under test reaches it")
                }
            }
            impl FinanceReportTx for $tx {
                fn documents_in(
                    &mut self,
                    _: CivilDate,
                    _: CivilDate,
                    _: Option<ClientId>,
                ) -> Result<Vec<StoredDocument>> {
                    unreachable!("no use case under test reaches it")
                }
                fn movements_in(
                    &mut self,
                    _: CivilDate,
                    _: CivilDate,
                    _: Option<ClientId>,
                ) -> Result<Vec<StoredCash>> {
                    unreachable!("no use case under test reaches it")
                }
                fn settlement_rows_in(
                    &mut self,
                    _: CivilDate,
                    _: CivilDate,
                    _: Option<ClientId>,
                ) -> Result<Vec<StoredSettlementRow>> {
                    unreachable!("no use case under test reaches it")
                }
                fn open_documents(
                    &mut self,
                    _: CivilDate,
                    _: Option<ClientId>,
                ) -> Result<Vec<StoredDocument>> {
                    unreachable!("no use case under test reaches it")
                }
                fn difference_positions(
                    &mut self,
                    _: &str,
                    _: CivilDate,
                    _: CivilDate,
                    _: Option<ClientId>,
                    _: Option<&DifferencePosition>,
                    _: u16,
                ) -> Result<Vec<DifferencePosition>> {
                    unreachable!("no use case under test reaches it")
                }
                fn difference_rows(
                    &mut self,
                    _: &DifferencePosition,
                ) -> Result<Vec<StoredSettlementRow>> {
                    unreachable!("no use case under test reaches it")
                }
            }
        };
    };
}

/// The billing and batch ports, for a fake that does not implement them.
#[allow(unused_macros, reason = "the runner tests implement the billing ports")]
macro_rules! unused_billing_ports {
    ($tx:ty) => {
        const _: () = {
            use wl_application::query::Keyset;
            use wl_application::{
                BatchTx, InvoiceTx, IssueStamp, LegacyFinanceTx, LegacyOwner, StoredBatch,
                StoredBatchItem, StoredBatchRun, StoredComponent, StoredInvoice, StoredInvoiceLine,
                StoredJob, StoredJobBilling, StoredLegacyAllocation, StoredLegacyInvoice,
                StoredLegacyLine, StoredLegacyPayment, VoidStamp,
            };
            use wl_backend_api::{
                BatchId, BillableQuery, ClientId, DocumentTarget, InvoiceId, InvoiceQuery, JobId,
                LegacyInvoiceId, LegacyPaymentId, Result,
            };
            use wl_domain::UtcTimestamp;

            impl InvoiceTx for $tx {
                fn invoice(&mut self, _: InvoiceId) -> Result<Option<StoredInvoice>> {
                    unreachable!("no use case under test reaches it")
                }
                fn invoice_lines(&mut self, _: InvoiceId) -> Result<Vec<StoredInvoiceLine>> {
                    unreachable!("no use case under test reaches it")
                }
                fn components(&mut self, _: DocumentTarget) -> Result<Vec<StoredComponent>> {
                    unreachable!("no use case under test reaches it")
                }
                fn list_invoices(
                    &mut self,
                    _: &InvoiceQuery,
                    _: Option<&Keyset>,
                    _: u16,
                ) -> Result<Vec<StoredInvoice>> {
                    unreachable!("no use case under test reaches it")
                }
                fn list_invoices_sorted(
                    &mut self,
                    _: &InvoiceQuery,
                    _: Option<&wl_application::query::ListAfter>,
                    _: u16,
                ) -> Result<wl_application::query::Listing<wl_application::finance::ListedInvoice>>
                {
                    unreachable!("no use case under test reaches it")
                }
                fn insert_invoice_draft(&mut self, _: &StoredInvoice) -> Result<()> {
                    unreachable!("no use case under test reaches it")
                }
                fn replace_draft_lines(
                    &mut self,
                    _: InvoiceId,
                    _: &[StoredInvoiceLine],
                ) -> Result<()> {
                    unreachable!("no use case under test reaches it")
                }
                fn replace_components(
                    &mut self,
                    _: DocumentTarget,
                    _: &[StoredComponent],
                ) -> Result<()> {
                    unreachable!("no use case under test reaches it")
                }
                fn update_draft_header(&mut self, _: &StoredInvoice) -> Result<()> {
                    unreachable!("no use case under test reaches it")
                }
                fn delete_draft(&mut self, _: InvoiceId) -> Result<()> {
                    unreachable!("no use case under test reaches it")
                }
                fn mark_issued(&mut self, _: &IssueStamp) -> Result<bool> {
                    unreachable!("no use case under test reaches it")
                }
                fn mark_void(&mut self, _: &VoidStamp) -> Result<bool> {
                    unreachable!("no use case under test reaches it")
                }
                fn bump_invoice(&mut self, _: InvoiceId, _: i64) -> Result<bool> {
                    unreachable!("no use case under test reaches it")
                }
                fn job_billing(&mut self, _: JobId) -> Result<Option<StoredJobBilling>> {
                    unreachable!("no use case under test reaches it")
                }
                fn insert_job_billing(&mut self, _: &StoredJobBilling) -> Result<()> {
                    unreachable!("no use case under test reaches it")
                }
                fn delete_job_billing(&mut self, _: JobId) -> Result<()> {
                    unreachable!("no use case under test reaches it")
                }
                fn billable_candidates(
                    &mut self,
                    _: &BillableQuery,
                    _: Option<&Keyset>,
                    _: u16,
                ) -> Result<Vec<StoredJob>> {
                    unreachable!("no use case under test reaches it")
                }
                fn open_billable_candidates(
                    &mut self,
                    _: &BillableQuery,
                    _: Option<&Keyset>,
                    _: u16,
                ) -> Result<Vec<StoredJob>> {
                    unreachable!("no use case under test reaches it")
                }
            }
            impl BatchTx for $tx {
                fn insert_run(&mut self, _: &StoredBatchRun) -> Result<()> {
                    unreachable!("no use case under test reaches it")
                }
                fn insert_items(&mut self, _: &[StoredBatchItem]) -> Result<()> {
                    unreachable!("no use case under test reaches it")
                }
                fn run(&mut self, _: BatchId) -> Result<Option<StoredBatch>> {
                    unreachable!("no use case under test reaches it")
                }
                fn pending_items(&mut self, _: BatchId) -> Result<Vec<StoredBatchItem>> {
                    unreachable!("no use case under test reaches it")
                }
                fn mark_item(&mut self, _: &StoredBatchItem) -> Result<()> {
                    unreachable!("no use case under test reaches it")
                }
                fn finish_run(&mut self, _: BatchId, _: UtcTimestamp) -> Result<()> {
                    unreachable!("no use case under test reaches it")
                }
            }
            impl LegacyFinanceTx for $tx {
                fn legacy_invoice(
                    &mut self,
                    _: LegacyInvoiceId,
                ) -> Result<Option<StoredLegacyInvoice>> {
                    unreachable!("no use case under test reaches it")
                }
                fn legacy_lines(&mut self, _: LegacyInvoiceId) -> Result<Vec<StoredLegacyLine>> {
                    unreachable!("no use case under test reaches it")
                }
                fn legacy_allocations(
                    &mut self,
                    _: LegacyOwner,
                ) -> Result<Vec<StoredLegacyAllocation>> {
                    unreachable!("no use case under test reaches it")
                }
                fn legacy_payment(
                    &mut self,
                    _: LegacyPaymentId,
                ) -> Result<Option<StoredLegacyPayment>> {
                    unreachable!("no use case under test reaches it")
                }
                fn list_legacy_invoices(
                    &mut self,
                    _: Option<ClientId>,
                    _: Option<&Keyset>,
                    _: u16,
                ) -> Result<Vec<StoredLegacyInvoice>> {
                    unreachable!("no use case under test reaches it")
                }
                fn list_legacy_payments(
                    &mut self,
                    _: Option<ClientId>,
                    _: Option<&Keyset>,
                    _: u16,
                ) -> Result<Vec<StoredLegacyPayment>> {
                    unreachable!("no use case under test reaches it")
                }
                fn legacy_billing(&mut self, _: JobId) -> Result<Vec<LegacyInvoiceId>> {
                    unreachable!("no use case under test reaches it")
                }
                fn duplicate_billed_jobs(
                    &mut self,
                    _: Option<JobId>,
                    _: u16,
                ) -> Result<Vec<(JobId, Vec<LegacyInvoiceId>)>> {
                    unreachable!("no use case under test reaches it")
                }
            }
        };
    };
}

#[allow(
    unused_macros,
    reason = "the runner tests expand only the ledger ports"
)]
macro_rules! unused_ports {
    ($tx:ty) => {
        const _: () = {
            use wl_application::{
                AuditActor, ChannelOwner, CrmTx, IdempotencyTx, PartyRef, PricingRef, PricingTx,
                QuoteTx, RatioRef, ReferenceTx, ServiceRef, SettingsTx, SpecialStatusRef,
                StatusOwner, StoredChannel, StoredClient, StoredContact, StoredConversion,
                StoredHistoryEntry, StoredIdempotency, StoredJob, StoredMembershipChange,
                StoredPrice, StoredPriceKey, StoredProject, StoredQuote, StoredQuoteItem,
                StoredService, StoredServiceGroup, StoredSettings, StoredSpecialStatus, StoredUnit,
                StoredUnitRatio, UnitRef, WorkTx, query::Keyset,
            };
            use wl_backend_api::{
                CatalogQuery, ClientId, ClientQuery, ContactId, ContactQuery, HistoryEntryId,
                HistoryQuery, IdempotencyKey, JobId, JobQuery, OperationId, PriceId, PriceQuery,
                ProjectId, ProjectQuery, QuoteId, QuoteQuery, Result, ServiceGroupId, ServiceId,
                ServiceQuery, SpecialStatusId, UnitId, UnitRatioId,
            };
            use wl_domain::{ChannelKind, RecordId};

            impl ReferenceTx for $tx {
                fn lineage_id(&mut self) -> Result<RecordId> {
                    unreachable!("no use case under test reaches it")
                }
                fn party(&mut self, _: ClientId) -> Result<Option<PartyRef>> {
                    unreachable!("no use case under test reaches it")
                }
                fn contact_owner(&mut self, _: ContactId) -> Result<Option<(ClientId, bool)>> {
                    unreachable!("no use case under test reaches it")
                }
                fn project_owner(&mut self, _: ProjectId) -> Result<Option<(ClientId, String)>> {
                    unreachable!("no use case under test reaches it")
                }
                fn service_ref(&mut self, _: ServiceId) -> Result<Option<ServiceRef>> {
                    unreachable!("no use case under test reaches it")
                }
                fn unit_ref(&mut self, _: UnitId) -> Result<Option<UnitRef>> {
                    unreachable!("no use case under test reaches it")
                }
                fn ratio_ref(&mut self, _: UnitRatioId) -> Result<Option<RatioRef>> {
                    unreachable!("no use case under test reaches it")
                }
                fn special_status_ref(
                    &mut self,
                    _: SpecialStatusId,
                ) -> Result<Option<SpecialStatusRef>> {
                    unreachable!("no use case under test reaches it")
                }
            }
            impl CrmTx for $tx {
                fn client(&mut self, _: ClientId) -> Result<Option<StoredClient>> {
                    unreachable!("no use case under test reaches it")
                }
                fn list_clients(
                    &mut self,
                    _: &ClientQuery,
                    _: Option<&Keyset>,
                    _: u16,
                ) -> Result<Vec<StoredClient>> {
                    unreachable!("no use case under test reaches it")
                }
                fn insert_client(&mut self, _: &StoredClient) -> Result<()> {
                    unreachable!("no use case under test reaches it")
                }
                fn update_client(&mut self, _: &StoredClient) -> Result<()> {
                    unreachable!("no use case under test reaches it")
                }
                fn contact(&mut self, _: ContactId) -> Result<Option<StoredContact>> {
                    unreachable!("no use case under test reaches it")
                }
                fn list_contacts(
                    &mut self,
                    _: &ContactQuery,
                    _: Option<&Keyset>,
                    _: u16,
                ) -> Result<Vec<StoredContact>> {
                    unreachable!("no use case under test reaches it")
                }
                fn insert_contact(&mut self, _: &StoredContact) -> Result<()> {
                    unreachable!("no use case under test reaches it")
                }
                fn update_contact(&mut self, _: &StoredContact) -> Result<()> {
                    unreachable!("no use case under test reaches it")
                }
                fn history_entry(
                    &mut self,
                    _: HistoryEntryId,
                ) -> Result<Option<StoredHistoryEntry>> {
                    unreachable!("no use case under test reaches it")
                }
                fn list_history(
                    &mut self,
                    _: &HistoryQuery,
                    _: Option<&Keyset>,
                    _: u16,
                ) -> Result<Vec<StoredHistoryEntry>> {
                    unreachable!("no use case under test reaches it")
                }
                fn insert_history_entry(&mut self, _: &StoredHistoryEntry) -> Result<()> {
                    unreachable!("no use case under test reaches it")
                }
                fn update_history_entry(&mut self, _: &StoredHistoryEntry) -> Result<()> {
                    unreachable!("no use case under test reaches it")
                }
                fn channels(
                    &mut self,
                    _: ChannelOwner,
                    _: ChannelKind,
                ) -> Result<Vec<StoredChannel>> {
                    unreachable!("no use case under test reaches it")
                }
                fn replace_channels(
                    &mut self,
                    _: ChannelOwner,
                    _: ChannelKind,
                    _: &[StoredChannel],
                ) -> Result<()> {
                    unreachable!("no use case under test reaches it")
                }
                fn categories(&mut self, _: ClientId) -> Result<Vec<String>> {
                    unreachable!("no use case under test reaches it")
                }
                fn replace_categories(&mut self, _: ClientId, _: &[String]) -> Result<()> {
                    unreachable!("no use case under test reaches it")
                }
            }
            impl PricingTx for $tx {
                fn service_group(
                    &mut self,
                    _: ServiceGroupId,
                ) -> Result<Option<StoredServiceGroup>> {
                    unreachable!("no use case under test reaches it")
                }
                fn list_service_groups(
                    &mut self,
                    _: &CatalogQuery,
                    _: Option<&Keyset>,
                    _: u16,
                ) -> Result<Vec<StoredServiceGroup>> {
                    unreachable!("no use case under test reaches it")
                }
                fn insert_service_group(&mut self, _: &StoredServiceGroup) -> Result<()> {
                    unreachable!("no use case under test reaches it")
                }
                fn update_service_group(&mut self, _: &StoredServiceGroup) -> Result<()> {
                    unreachable!("no use case under test reaches it")
                }
                fn group_ancestors(
                    &mut self,
                    _: ServiceGroupId,
                ) -> Result<Vec<StoredServiceGroup>> {
                    unreachable!("no use case under test reaches it")
                }
                fn service(&mut self, _: ServiceId) -> Result<Option<StoredService>> {
                    unreachable!("no use case under test reaches it")
                }
                fn list_services(
                    &mut self,
                    _: &ServiceQuery,
                    _: Option<&Keyset>,
                    _: u16,
                ) -> Result<Vec<StoredService>> {
                    unreachable!("no use case under test reaches it")
                }
                fn insert_service(&mut self, _: &StoredService) -> Result<()> {
                    unreachable!("no use case under test reaches it")
                }
                fn update_service(&mut self, _: &StoredService) -> Result<()> {
                    unreachable!("no use case under test reaches it")
                }
                fn unit(&mut self, _: UnitId) -> Result<Option<StoredUnit>> {
                    unreachable!("no use case under test reaches it")
                }
                fn list_units(
                    &mut self,
                    _: &CatalogQuery,
                    _: Option<&Keyset>,
                    _: u16,
                ) -> Result<Vec<StoredUnit>> {
                    unreachable!("no use case under test reaches it")
                }
                fn insert_unit(&mut self, _: &StoredUnit) -> Result<()> {
                    unreachable!("no use case under test reaches it")
                }
                fn update_unit(&mut self, _: &StoredUnit) -> Result<()> {
                    unreachable!("no use case under test reaches it")
                }
                fn unit_ratio(&mut self, _: UnitRatioId) -> Result<Option<StoredUnitRatio>> {
                    unreachable!("no use case under test reaches it")
                }
                fn list_unit_ratios(
                    &mut self,
                    _: &CatalogQuery,
                    _: Option<&Keyset>,
                    _: u16,
                ) -> Result<Vec<StoredUnitRatio>> {
                    unreachable!("no use case under test reaches it")
                }
                fn insert_unit_ratio(&mut self, _: &StoredUnitRatio) -> Result<()> {
                    unreachable!("no use case under test reaches it")
                }
                fn update_unit_ratio(&mut self, _: &StoredUnitRatio) -> Result<()> {
                    unreachable!("no use case under test reaches it")
                }
                fn active_ratio(
                    &mut self,
                    _: UnitId,
                    _: UnitId,
                ) -> Result<Option<StoredUnitRatio>> {
                    unreachable!("no use case under test reaches it")
                }
                fn price(&mut self, _: PriceId) -> Result<Option<StoredPrice>> {
                    unreachable!("no use case under test reaches it")
                }
                fn list_prices(
                    &mut self,
                    _: &PriceQuery,
                    _: Option<&Keyset>,
                    _: u16,
                ) -> Result<Vec<StoredPrice>> {
                    unreachable!("no use case under test reaches it")
                }
                fn insert_price(&mut self, _: &StoredPrice) -> Result<()> {
                    unreachable!("no use case under test reaches it")
                }
                fn update_price(&mut self, _: &StoredPrice) -> Result<()> {
                    unreachable!("no use case under test reaches it")
                }
                fn active_price(&mut self, _: &StoredPriceKey) -> Result<Option<StoredPrice>> {
                    unreachable!("no use case under test reaches it")
                }
                fn open_items_referencing(&mut self, _: PricingRef) -> Result<u32> {
                    unreachable!("no use case under test reaches it")
                }
            }
            impl WorkTx for $tx {
                fn project(&mut self, _: ProjectId) -> Result<Option<StoredProject>> {
                    unreachable!("no use case under test reaches it")
                }
                fn list_projects(
                    &mut self,
                    _: &ProjectQuery,
                    _: Option<&Keyset>,
                    _: u16,
                ) -> Result<Vec<StoredProject>> {
                    unreachable!("no use case under test reaches it")
                }
                fn insert_project(&mut self, _: &StoredProject) -> Result<()> {
                    unreachable!("no use case under test reaches it")
                }
                fn update_project(&mut self, _: &StoredProject) -> Result<()> {
                    unreachable!("no use case under test reaches it")
                }
                fn count_projects(&mut self) -> Result<u64> {
                    unreachable!("no use case under test reaches it")
                }
                fn job(&mut self, _: JobId) -> Result<Option<StoredJob>> {
                    unreachable!("no use case under test reaches it")
                }
                fn list_jobs(
                    &mut self,
                    _: &JobQuery,
                    _: Option<&Keyset>,
                    _: u16,
                ) -> Result<Vec<StoredJob>> {
                    unreachable!("no use case under test reaches it")
                }
                fn list_jobs_sorted(
                    &mut self,
                    _: &JobQuery,
                    _: Option<&wl_application::query::ListAfter>,
                    _: u16,
                ) -> Result<wl_application::query::Listing<StoredJob>> {
                    unreachable!("no use case under test reaches it")
                }
                fn insert_job(&mut self, _: &StoredJob) -> Result<()> {
                    unreachable!("no use case under test reaches it")
                }
                fn update_job(&mut self, _: &StoredJob) -> Result<()> {
                    unreachable!("no use case under test reaches it")
                }
                fn count_jobs(&mut self) -> Result<u64> {
                    unreachable!("no use case under test reaches it")
                }
                fn insert_membership_change(&mut self, _: &StoredMembershipChange) -> Result<()> {
                    unreachable!("no use case under test reaches it")
                }
                fn special_status(
                    &mut self,
                    _: SpecialStatusId,
                ) -> Result<Option<StoredSpecialStatus>> {
                    unreachable!("no use case under test reaches it")
                }
                fn list_special_statuses(
                    &mut self,
                    _: &CatalogQuery,
                    _: Option<&Keyset>,
                    _: u16,
                ) -> Result<Vec<StoredSpecialStatus>> {
                    unreachable!("no use case under test reaches it")
                }
                fn insert_special_status(&mut self, _: &StoredSpecialStatus) -> Result<()> {
                    unreachable!("no use case under test reaches it")
                }
                fn update_special_status(&mut self, _: &StoredSpecialStatus) -> Result<()> {
                    unreachable!("no use case under test reaches it")
                }
                fn special_statuses_of(&mut self, _: StatusOwner) -> Result<Vec<SpecialStatusId>> {
                    unreachable!("no use case under test reaches it")
                }
                fn replace_special_statuses(
                    &mut self,
                    _: StatusOwner,
                    _: &[SpecialStatusId],
                ) -> Result<()> {
                    unreachable!("no use case under test reaches it")
                }
            }
            impl QuoteTx for $tx {
                fn quote(&mut self, _: QuoteId) -> Result<Option<StoredQuote>> {
                    unreachable!("no use case under test reaches it")
                }
                fn list_quotes(
                    &mut self,
                    _: &QuoteQuery,
                    _: Option<&Keyset>,
                    _: u16,
                ) -> Result<Vec<StoredQuote>> {
                    unreachable!("no use case under test reaches it")
                }
                fn insert_quote(&mut self, _: &StoredQuote) -> Result<()> {
                    unreachable!("no use case under test reaches it")
                }
                fn update_quote(&mut self, _: &StoredQuote) -> Result<()> {
                    unreachable!("no use case under test reaches it")
                }
                fn items(&mut self, _: QuoteId) -> Result<Vec<StoredQuoteItem>> {
                    unreachable!("no use case under test reaches it")
                }
                fn replace_items(&mut self, _: QuoteId, _: &[StoredQuoteItem]) -> Result<()> {
                    unreachable!("no use case under test reaches it")
                }
                fn mark_converted(&mut self, _: QuoteId, _: &StoredConversion) -> Result<bool> {
                    unreachable!("no use case under test reaches it")
                }
                fn converted_jobs(&mut self, _: QuoteId) -> Result<Vec<JobId>> {
                    unreachable!("no use case under test reaches it")
                }
            }
            impl SettingsTx for $tx {
                fn business_settings(&mut self) -> Result<StoredSettings> {
                    unreachable!("no use case under test reaches it")
                }
                fn update_business_settings(&mut self, _: &StoredSettings) -> Result<()> {
                    unreachable!("no use case under test reaches it")
                }
            }
            impl IdempotencyTx for $tx {
                fn idempotency(
                    &mut self,
                    _: AuditActor,
                    _: OperationId,
                    _: &IdempotencyKey,
                ) -> Result<Option<StoredIdempotency>> {
                    unreachable!("no use case under test reaches it")
                }
                fn insert_idempotency(&mut self, _: &StoredIdempotency) -> Result<()> {
                    unreachable!("no use case under test reaches it")
                }
            }
        };
        unused_finance_ports!($tx);
    };
}
