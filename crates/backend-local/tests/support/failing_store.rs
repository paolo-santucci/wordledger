//! A test-only wrapper of a business store that stops one write step (OQ-51):
//! the step fails with a chosen error, or the process parks there to be killed.
//! Every port call is delegated to the real store, so no production failpoint
//! exists. A write step is one writing port call, and the commit that follows
//! the work of a write transaction.

use std::{
    fs,
    path::PathBuf,
    sync::{
        Arc, Mutex,
        atomic::{AtomicUsize, Ordering},
    },
    thread,
};
use wl_application::DocumentStoreTx;
use wl_application::documents::{
    BlobRef, BlobTx, FactsTx, IssueJournalTx, IssuerTx, RecordKey, RenditionTx, StoredFacts,
    StoredIssueJournal, StoredIssuer, StoredRendition,
};
use wl_application::files::{
    FileEntryTx, FolderTx, FsOperationTx, IncidentResolution, IncidentTx, StoredFileEntry,
    StoredFileVersion, StoredFolderTemplate, StoredFsOperation, StoredFsStep, StoredIncident,
    StoredRecordFolder, StoredSubject,
};
use wl_application::templates::{
    StoredDefault, StoredLegacySource, StoredTemplate, StoredTemplateFile, StoredTemplateVersion,
    TemplateTx,
};
use wl_backend_api::{
    DefaultScope, DocumentQuery, DocumentType, FileEntryId, FileQuery, FolderKind, FsOperationId,
    IncidentId, IncidentQuery, LegacySourceId, RenditionId, TemplateId, TemplateQuery,
    TemplateVersionId, VirtualPath,
};

use wl_application::query::Keyset;
use wl_application::{
    AuditActor, AuditEntry, AuditSeq, BatchTx, BusinessStore, BusinessTx, CashKind, CashRef,
    CashTx, ChannelOwner, CodeSeries, CreditIssueStamp, CreditTx, CreditVoidStamp, CrmTx,
    DifferencePosition, FinanceReportTx, IdempotencyTx, InvoiceTx, IssueStamp, LedgerRef, LedgerTx,
    LegacyFinanceTx, LegacyOwner, NumberingTx, PartyRef, PricingRef, PricingTx, QuoteTx, RateTx,
    RatioRef, ReferenceTx, ServiceRef, SettingsTx, SpecialStatusRef, StatusOwner, StoredBatch,
    StoredBatchItem, StoredBatchRun, StoredCash, StoredCashReversal, StoredChannel, StoredClient,
    StoredComponent, StoredContact, StoredConversion, StoredCounter, StoredCreditLine,
    StoredCreditNote, StoredDemo, StoredDocument, StoredDocumentNumber, StoredFee,
    StoredHistoryEntry, StoredIdempotency, StoredInvoice, StoredInvoiceLine, StoredJob,
    StoredJobBilling, StoredLedger, StoredLegacyAllocation, StoredLegacyInvoice, StoredLegacyLine,
    StoredLegacyPayment, StoredMembershipChange, StoredPrice, StoredPriceKey, StoredProject,
    StoredQuote, StoredQuoteItem, StoredRate, StoredRateSnapshot, StoredReversal, StoredSequence,
    StoredService, StoredServiceGroup, StoredSettings, StoredSettlement, StoredSettlementRow,
    StoredShareAdjustment, StoredSpecialStatus, StoredUnit, StoredUnitRatio, UnitRef, VoidStamp,
    WorkTx,
};
use wl_backend_api::{
    BackendError, BatchId, BillableQuery, CashQuery, CatalogQuery, ClientId, ClientQuery,
    ContactId, ContactQuery, CreditNoteId, CreditNoteQuery, DocumentKind, DocumentTarget,
    ExchangeRateId, HistoryEntryId, HistoryQuery, IdempotencyKey, InvoiceId, InvoiceQuery, JobId,
    JobQuery, LegacyInvoiceId, LegacyPaymentId, NumberingId, OperationId, PaymentId, PriceId,
    PriceQuery, ProjectId, ProjectQuery, QuoteId, QuoteQuery, RateQuery, RefundId, Result,
    ServiceGroupId, ServiceId, ServiceQuery, SettlementId, SpecialStatusId, UnitId, UnitRatioId,
};
use wl_domain::{
    ChannelKind, CivilDate, DatasetSummary, FixtureBatch, HumanCode, KnownValueProbe, RecordId,
    UtcTimestamp,
};

/// What happens at the chosen step.
pub enum Fault {
    /// The step is not taken and answers this error.
    Error(BackendError),
    /// The process writes this file and waits there to be killed.
    Hang(PathBuf),
}

type Observer = Box<dyn Fn() + Send + Sync>;

/// Counts the write steps of one use case, over all its transactions, and stops
/// the one numbered `at`, counting from 1.
pub struct Schedule {
    at: usize,
    fault: Fault,
    taken: AtomicUsize,
    steps: Mutex<Vec<&'static str>>,
    after_commit: Option<Observer>,
}

impl Schedule {
    pub fn new(at: usize, fault: Fault) -> Self {
        Self {
            at,
            fault,
            taken: AtomicUsize::new(0),
            steps: Mutex::default(),
            after_commit: None,
        }
    }

    /// Stops no step.
    pub fn never() -> Self {
        Self::new(0, Fault::Error(BackendError::Storage))
    }

    /// Calls `observer` after each committed write transaction.
    pub fn after_commit(mut self, observer: impl Fn() + Send + Sync + 'static) -> Self {
        self.after_commit = Some(Box::new(observer));
        self
    }

    /// The steps reached so far, in order.
    pub fn steps(&self) -> Vec<&'static str> {
        self.steps.lock().unwrap().clone()
    }

    fn step(&self, name: &'static str) -> Result<()> {
        self.steps.lock().unwrap().push(name);
        if self.taken.fetch_add(1, Ordering::SeqCst) + 1 != self.at {
            return Ok(());
        }
        match &self.fault {
            Fault::Error(error) => Err(*error),
            Fault::Hang(marker) => {
                fs::write(marker, name).expect("the marker is writable");
                loop {
                    thread::park();
                }
            }
        }
    }

    fn committed(&self) {
        if let Some(observer) = &self.after_commit {
            observer();
        }
    }
}

/// Every port of a business transaction.
trait Ports:
    BusinessTx
    + ReferenceTx
    + CrmTx
    + PricingTx
    + WorkTx
    + QuoteTx
    + SettingsTx
    + IdempotencyTx
    + InvoiceTx
    + CreditTx
    + CashTx
    + LedgerTx
    + NumberingTx
    + RateTx
    + FinanceReportTx
    + BatchTx
    + LegacyFinanceTx
    + DocumentStoreTx
{
}

impl<T> Ports for T where
    T: BusinessTx
        + ReferenceTx
        + CrmTx
        + PricingTx
        + WorkTx
        + QuoteTx
        + SettingsTx
        + IdempotencyTx
        + InvoiceTx
        + CreditTx
        + CashTx
        + LedgerTx
        + NumberingTx
        + RateTx
        + FinanceReportTx
        + BatchTx
        + LegacyFinanceTx
        + DocumentStoreTx
{
}

pub struct FailingStore<S> {
    inner: S,
    schedule: Arc<Schedule>,
}

impl<S> FailingStore<S> {
    pub fn new(inner: S, schedule: Arc<Schedule>) -> Self {
        Self { inner, schedule }
    }
}

/// The transaction of the wrapped store, with its write steps counted.
pub struct FailingTx<'a> {
    inner: &'a mut dyn Ports,
    schedule: &'a Schedule,
}

impl<S: BusinessStore + 'static> BusinessStore for FailingStore<S> {
    type Tx<'a>
        = FailingTx<'a>
    where
        Self: 'a;

    fn read<T>(&self, work: impl FnOnce(&mut Self::Tx<'_>) -> Result<T>) -> Result<T> {
        self.inner.read(|tx| {
            work(&mut FailingTx {
                inner: tx,
                schedule: &self.schedule,
            })
        })
    }

    fn write<T>(&self, work: impl FnOnce(&mut Self::Tx<'_>) -> Result<T>) -> Result<T> {
        let done = self.inner.write(|tx| {
            let done = work(&mut FailingTx {
                inner: tx,
                schedule: &self.schedule,
            })?;
            self.schedule.step("commit")?;
            Ok(done)
        })?;
        self.schedule.committed();
        Ok(done)
    }
}

impl BusinessTx for FailingTx<'_> {
    fn epoch(&mut self) -> Result<u32> {
        self.inner.epoch()
    }

    fn demo(&mut self) -> Result<StoredDemo> {
        self.inner.demo()
    }

    fn store_demo(&mut self, demo: StoredDemo) -> Result<()> {
        self.schedule.step("store_demo")?;
        self.inner.store_demo(demo)
    }

    fn append_audit(&mut self, entry: AuditEntry) -> Result<AuditSeq> {
        self.schedule.step("append_audit")?;
        self.inner.append_audit(entry)
    }

    fn allocate_code(
        &mut self,
        series: CodeSeries,
        at: UtcTimestamp,
        actor: AuditActor,
    ) -> Result<HumanCode> {
        self.schedule.step("allocate_code")?;
        self.inner.allocate_code(series, at, actor)
    }

    fn summary(&mut self) -> Result<DatasetSummary> {
        self.inner.summary()
    }

    fn known_value(&mut self, probe: &KnownValueProbe) -> Result<Option<String>> {
        self.inner.known_value(probe)
    }

    fn bulk_load(
        &mut self,
        batch: &FixtureBatch,
        at: UtcTimestamp,
        actor: AuditActor,
    ) -> Result<()> {
        self.schedule.step("bulk_load")?;
        self.inner.bulk_load(batch, at, actor)
    }
}

impl ReferenceTx for FailingTx<'_> {
    fn lineage_id(&mut self) -> Result<RecordId> {
        self.inner.lineage_id()
    }

    fn party(&mut self, id: ClientId) -> Result<Option<PartyRef>> {
        self.inner.party(id)
    }

    fn contact_owner(&mut self, id: ContactId) -> Result<Option<(ClientId, bool)>> {
        self.inner.contact_owner(id)
    }

    fn project_owner(&mut self, id: ProjectId) -> Result<Option<(ClientId, String)>> {
        self.inner.project_owner(id)
    }

    fn service_ref(&mut self, id: ServiceId) -> Result<Option<ServiceRef>> {
        self.inner.service_ref(id)
    }

    fn unit_ref(&mut self, id: UnitId) -> Result<Option<UnitRef>> {
        self.inner.unit_ref(id)
    }

    fn ratio_ref(&mut self, id: UnitRatioId) -> Result<Option<RatioRef>> {
        self.inner.ratio_ref(id)
    }

    fn special_status_ref(&mut self, id: SpecialStatusId) -> Result<Option<SpecialStatusRef>> {
        self.inner.special_status_ref(id)
    }
}

impl CrmTx for FailingTx<'_> {
    fn client(&mut self, id: ClientId) -> Result<Option<StoredClient>> {
        self.inner.client(id)
    }

    fn list_clients(
        &mut self,
        query: &ClientQuery,
        after: Option<&Keyset>,
        limit: u16,
    ) -> Result<Vec<StoredClient>> {
        self.inner.list_clients(query, after, limit)
    }

    fn insert_client(&mut self, client: &StoredClient) -> Result<()> {
        self.schedule.step("insert_client")?;
        self.inner.insert_client(client)
    }

    fn update_client(&mut self, client: &StoredClient) -> Result<()> {
        self.schedule.step("update_client")?;
        self.inner.update_client(client)
    }

    fn contact(&mut self, id: ContactId) -> Result<Option<StoredContact>> {
        self.inner.contact(id)
    }

    fn list_contacts(
        &mut self,
        query: &ContactQuery,
        after: Option<&Keyset>,
        limit: u16,
    ) -> Result<Vec<StoredContact>> {
        self.inner.list_contacts(query, after, limit)
    }

    fn insert_contact(&mut self, contact: &StoredContact) -> Result<()> {
        self.schedule.step("insert_contact")?;
        self.inner.insert_contact(contact)
    }

    fn update_contact(&mut self, contact: &StoredContact) -> Result<()> {
        self.schedule.step("update_contact")?;
        self.inner.update_contact(contact)
    }

    fn history_entry(&mut self, id: HistoryEntryId) -> Result<Option<StoredHistoryEntry>> {
        self.inner.history_entry(id)
    }

    fn list_history(
        &mut self,
        query: &HistoryQuery,
        after: Option<&Keyset>,
        limit: u16,
    ) -> Result<Vec<StoredHistoryEntry>> {
        self.inner.list_history(query, after, limit)
    }

    fn insert_history_entry(&mut self, entry: &StoredHistoryEntry) -> Result<()> {
        self.schedule.step("insert_history_entry")?;
        self.inner.insert_history_entry(entry)
    }

    fn update_history_entry(&mut self, entry: &StoredHistoryEntry) -> Result<()> {
        self.schedule.step("update_history_entry")?;
        self.inner.update_history_entry(entry)
    }

    fn channels(&mut self, owner: ChannelOwner, kind: ChannelKind) -> Result<Vec<StoredChannel>> {
        self.inner.channels(owner, kind)
    }

    fn replace_channels(
        &mut self,
        owner: ChannelOwner,
        kind: ChannelKind,
        channels: &[StoredChannel],
    ) -> Result<()> {
        self.schedule.step("replace_channels")?;
        self.inner.replace_channels(owner, kind, channels)
    }

    fn categories(&mut self, client: ClientId) -> Result<Vec<String>> {
        self.inner.categories(client)
    }

    fn replace_categories(&mut self, client: ClientId, categories: &[String]) -> Result<()> {
        self.schedule.step("replace_categories")?;
        self.inner.replace_categories(client, categories)
    }
}

impl PricingTx for FailingTx<'_> {
    fn service_group(&mut self, id: ServiceGroupId) -> Result<Option<StoredServiceGroup>> {
        self.inner.service_group(id)
    }

    fn list_service_groups(
        &mut self,
        query: &CatalogQuery,
        after: Option<&Keyset>,
        limit: u16,
    ) -> Result<Vec<StoredServiceGroup>> {
        self.inner.list_service_groups(query, after, limit)
    }

    fn insert_service_group(&mut self, group: &StoredServiceGroup) -> Result<()> {
        self.schedule.step("insert_service_group")?;
        self.inner.insert_service_group(group)
    }

    fn update_service_group(&mut self, group: &StoredServiceGroup) -> Result<()> {
        self.schedule.step("update_service_group")?;
        self.inner.update_service_group(group)
    }

    fn group_ancestors(&mut self, id: ServiceGroupId) -> Result<Vec<StoredServiceGroup>> {
        self.inner.group_ancestors(id)
    }

    fn service(&mut self, id: ServiceId) -> Result<Option<StoredService>> {
        self.inner.service(id)
    }

    fn list_services(
        &mut self,
        query: &ServiceQuery,
        after: Option<&Keyset>,
        limit: u16,
    ) -> Result<Vec<StoredService>> {
        self.inner.list_services(query, after, limit)
    }

    fn insert_service(&mut self, service: &StoredService) -> Result<()> {
        self.schedule.step("insert_service")?;
        self.inner.insert_service(service)
    }

    fn update_service(&mut self, service: &StoredService) -> Result<()> {
        self.schedule.step("update_service")?;
        self.inner.update_service(service)
    }

    fn unit(&mut self, id: UnitId) -> Result<Option<StoredUnit>> {
        self.inner.unit(id)
    }

    fn list_units(
        &mut self,
        query: &CatalogQuery,
        after: Option<&Keyset>,
        limit: u16,
    ) -> Result<Vec<StoredUnit>> {
        self.inner.list_units(query, after, limit)
    }

    fn insert_unit(&mut self, unit: &StoredUnit) -> Result<()> {
        self.schedule.step("insert_unit")?;
        self.inner.insert_unit(unit)
    }

    fn update_unit(&mut self, unit: &StoredUnit) -> Result<()> {
        self.schedule.step("update_unit")?;
        self.inner.update_unit(unit)
    }

    fn unit_ratio(&mut self, id: UnitRatioId) -> Result<Option<StoredUnitRatio>> {
        self.inner.unit_ratio(id)
    }

    fn list_unit_ratios(
        &mut self,
        query: &CatalogQuery,
        after: Option<&Keyset>,
        limit: u16,
    ) -> Result<Vec<StoredUnitRatio>> {
        self.inner.list_unit_ratios(query, after, limit)
    }

    fn insert_unit_ratio(&mut self, ratio: &StoredUnitRatio) -> Result<()> {
        self.schedule.step("insert_unit_ratio")?;
        self.inner.insert_unit_ratio(ratio)
    }

    fn update_unit_ratio(&mut self, ratio: &StoredUnitRatio) -> Result<()> {
        self.schedule.step("update_unit_ratio")?;
        self.inner.update_unit_ratio(ratio)
    }

    fn active_ratio(&mut self, from: UnitId, to: UnitId) -> Result<Option<StoredUnitRatio>> {
        self.inner.active_ratio(from, to)
    }

    fn price(&mut self, id: PriceId) -> Result<Option<StoredPrice>> {
        self.inner.price(id)
    }

    fn list_prices(
        &mut self,
        query: &PriceQuery,
        after: Option<&Keyset>,
        limit: u16,
    ) -> Result<Vec<StoredPrice>> {
        self.inner.list_prices(query, after, limit)
    }

    fn insert_price(&mut self, price: &StoredPrice) -> Result<()> {
        self.schedule.step("insert_price")?;
        self.inner.insert_price(price)
    }

    fn update_price(&mut self, price: &StoredPrice) -> Result<()> {
        self.schedule.step("update_price")?;
        self.inner.update_price(price)
    }

    fn active_price(&mut self, key: &StoredPriceKey) -> Result<Option<StoredPrice>> {
        self.inner.active_price(key)
    }

    fn open_items_referencing(&mut self, reference: PricingRef) -> Result<u32> {
        self.inner.open_items_referencing(reference)
    }
}

impl WorkTx for FailingTx<'_> {
    fn project(&mut self, id: ProjectId) -> Result<Option<StoredProject>> {
        self.inner.project(id)
    }

    fn list_projects(
        &mut self,
        query: &ProjectQuery,
        after: Option<&Keyset>,
        limit: u16,
    ) -> Result<Vec<StoredProject>> {
        self.inner.list_projects(query, after, limit)
    }

    fn insert_project(&mut self, project: &StoredProject) -> Result<()> {
        self.schedule.step("insert_project")?;
        self.inner.insert_project(project)
    }

    fn update_project(&mut self, project: &StoredProject) -> Result<()> {
        self.schedule.step("update_project")?;
        self.inner.update_project(project)
    }

    fn count_projects(&mut self) -> Result<u64> {
        self.inner.count_projects()
    }

    fn job(&mut self, id: JobId) -> Result<Option<StoredJob>> {
        self.inner.job(id)
    }

    fn list_jobs(
        &mut self,
        query: &JobQuery,
        after: Option<&Keyset>,
        limit: u16,
    ) -> Result<Vec<StoredJob>> {
        self.inner.list_jobs(query, after, limit)
    }

    fn list_jobs_sorted(
        &mut self,
        query: &JobQuery,
        after: Option<&wl_application::query::ListAfter>,
        limit: u16,
    ) -> Result<wl_application::query::Listing<StoredJob>> {
        self.inner.list_jobs_sorted(query, after, limit)
    }

    fn insert_job(&mut self, job: &StoredJob) -> Result<()> {
        self.schedule.step("insert_job")?;
        self.inner.insert_job(job)
    }

    fn update_job(&mut self, job: &StoredJob) -> Result<()> {
        self.schedule.step("update_job")?;
        self.inner.update_job(job)
    }

    fn count_jobs(&mut self) -> Result<u64> {
        self.inner.count_jobs()
    }

    fn insert_membership_change(&mut self, change: &StoredMembershipChange) -> Result<()> {
        self.schedule.step("insert_membership_change")?;
        self.inner.insert_membership_change(change)
    }

    fn special_status(&mut self, id: SpecialStatusId) -> Result<Option<StoredSpecialStatus>> {
        self.inner.special_status(id)
    }

    fn list_special_statuses(
        &mut self,
        query: &CatalogQuery,
        after: Option<&Keyset>,
        limit: u16,
    ) -> Result<Vec<StoredSpecialStatus>> {
        self.inner.list_special_statuses(query, after, limit)
    }

    fn insert_special_status(&mut self, status: &StoredSpecialStatus) -> Result<()> {
        self.schedule.step("insert_special_status")?;
        self.inner.insert_special_status(status)
    }

    fn update_special_status(&mut self, status: &StoredSpecialStatus) -> Result<()> {
        self.schedule.step("update_special_status")?;
        self.inner.update_special_status(status)
    }

    fn special_statuses_of(&mut self, owner: StatusOwner) -> Result<Vec<SpecialStatusId>> {
        self.inner.special_statuses_of(owner)
    }

    fn replace_special_statuses(
        &mut self,
        owner: StatusOwner,
        statuses: &[SpecialStatusId],
    ) -> Result<()> {
        self.schedule.step("replace_special_statuses")?;
        self.inner.replace_special_statuses(owner, statuses)
    }
}

impl QuoteTx for FailingTx<'_> {
    fn quote(&mut self, id: QuoteId) -> Result<Option<StoredQuote>> {
        self.inner.quote(id)
    }

    fn list_quotes(
        &mut self,
        query: &QuoteQuery,
        after: Option<&Keyset>,
        limit: u16,
    ) -> Result<Vec<StoredQuote>> {
        self.inner.list_quotes(query, after, limit)
    }

    fn insert_quote(&mut self, quote: &StoredQuote) -> Result<()> {
        self.schedule.step("insert_quote")?;
        self.inner.insert_quote(quote)
    }

    fn update_quote(&mut self, quote: &StoredQuote) -> Result<()> {
        self.schedule.step("update_quote")?;
        self.inner.update_quote(quote)
    }

    fn items(&mut self, quote: QuoteId) -> Result<Vec<StoredQuoteItem>> {
        self.inner.items(quote)
    }

    fn replace_items(&mut self, quote: QuoteId, items: &[StoredQuoteItem]) -> Result<()> {
        self.schedule.step("replace_items")?;
        self.inner.replace_items(quote, items)
    }

    fn mark_converted(&mut self, quote: QuoteId, conversion: &StoredConversion) -> Result<bool> {
        self.schedule.step("mark_converted")?;
        self.inner.mark_converted(quote, conversion)
    }

    fn converted_jobs(&mut self, quote: QuoteId) -> Result<Vec<JobId>> {
        self.inner.converted_jobs(quote)
    }
}

impl SettingsTx for FailingTx<'_> {
    fn business_settings(&mut self) -> Result<StoredSettings> {
        self.inner.business_settings()
    }

    fn update_business_settings(&mut self, settings: &StoredSettings) -> Result<()> {
        self.schedule.step("update_business_settings")?;
        self.inner.update_business_settings(settings)
    }
}

impl IdempotencyTx for FailingTx<'_> {
    fn idempotency(
        &mut self,
        actor: AuditActor,
        operation: OperationId,
        key: &IdempotencyKey,
    ) -> Result<Option<StoredIdempotency>> {
        self.inner.idempotency(actor, operation, key)
    }

    fn insert_idempotency(&mut self, record: &StoredIdempotency) -> Result<()> {
        self.schedule.step("insert_idempotency")?;
        self.inner.insert_idempotency(record)
    }
}

impl InvoiceTx for FailingTx<'_> {
    fn invoice(&mut self, id: InvoiceId) -> Result<Option<StoredInvoice>> {
        self.inner.invoice(id)
    }

    fn invoice_lines(&mut self, id: InvoiceId) -> Result<Vec<StoredInvoiceLine>> {
        self.inner.invoice_lines(id)
    }

    fn components(&mut self, owner: DocumentTarget) -> Result<Vec<StoredComponent>> {
        self.inner.components(owner)
    }

    fn list_invoices(
        &mut self,
        filter: &InvoiceQuery,
        after: Option<&Keyset>,
        limit: u16,
    ) -> Result<Vec<StoredInvoice>> {
        self.inner.list_invoices(filter, after, limit)
    }

    fn list_invoices_sorted(
        &mut self,
        query: &InvoiceQuery,
        after: Option<&wl_application::query::ListAfter>,
        limit: u16,
    ) -> Result<wl_application::query::Listing<wl_application::finance::ListedInvoice>> {
        self.inner.list_invoices_sorted(query, after, limit)
    }

    fn insert_invoice_draft(&mut self, draft: &StoredInvoice) -> Result<()> {
        self.schedule.step("insert_invoice_draft")?;
        self.inner.insert_invoice_draft(draft)
    }

    fn replace_draft_lines(
        &mut self,
        invoice: InvoiceId,
        lines: &[StoredInvoiceLine],
    ) -> Result<()> {
        self.schedule.step("replace_draft_lines")?;
        self.inner.replace_draft_lines(invoice, lines)
    }

    fn replace_components(
        &mut self,
        owner: DocumentTarget,
        components: &[StoredComponent],
    ) -> Result<()> {
        self.schedule.step("replace_components")?;
        self.inner.replace_components(owner, components)
    }

    fn update_draft_header(&mut self, draft: &StoredInvoice) -> Result<()> {
        self.schedule.step("update_draft_header")?;
        self.inner.update_draft_header(draft)
    }

    fn delete_draft(&mut self, id: InvoiceId) -> Result<()> {
        self.schedule.step("delete_draft")?;
        InvoiceTx::delete_draft(&mut *self.inner, id)
    }

    fn mark_issued(&mut self, stamp: &IssueStamp) -> Result<bool> {
        self.schedule.step("mark_issued")?;
        self.inner.mark_issued(stamp)
    }

    fn mark_void(&mut self, stamp: &VoidStamp) -> Result<bool> {
        self.schedule.step("mark_void")?;
        self.inner.mark_void(stamp)
    }

    fn bump_invoice(&mut self, id: InvoiceId, expected: i64) -> Result<bool> {
        self.schedule.step("bump_invoice")?;
        self.inner.bump_invoice(id, expected)
    }

    fn job_billing(&mut self, job: JobId) -> Result<Option<StoredJobBilling>> {
        self.inner.job_billing(job)
    }

    fn insert_job_billing(&mut self, billing: &StoredJobBilling) -> Result<()> {
        self.schedule.step("insert_job_billing")?;
        self.inner.insert_job_billing(billing)
    }

    fn delete_job_billing(&mut self, job: JobId) -> Result<()> {
        self.schedule.step("delete_job_billing")?;
        self.inner.delete_job_billing(job)
    }

    fn billable_candidates(
        &mut self,
        filter: &BillableQuery,
        after: Option<&Keyset>,
        limit: u16,
    ) -> Result<Vec<StoredJob>> {
        self.inner.billable_candidates(filter, after, limit)
    }

    fn open_billable_candidates(
        &mut self,
        filter: &BillableQuery,
        after: Option<&Keyset>,
        limit: u16,
    ) -> Result<Vec<StoredJob>> {
        self.inner.open_billable_candidates(filter, after, limit)
    }
}

impl CreditTx for FailingTx<'_> {
    fn credit_note(&mut self, id: CreditNoteId) -> Result<Option<StoredCreditNote>> {
        self.inner.credit_note(id)
    }

    fn credit_lines(&mut self, id: CreditNoteId) -> Result<Vec<StoredCreditLine>> {
        self.inner.credit_lines(id)
    }

    fn credits_of_invoice(&mut self, invoice: InvoiceId) -> Result<Vec<StoredCreditNote>> {
        self.inner.credits_of_invoice(invoice)
    }

    fn list_credit_notes(
        &mut self,
        filter: &CreditNoteQuery,
        after: Option<&Keyset>,
        limit: u16,
    ) -> Result<Vec<StoredCreditNote>> {
        self.inner.list_credit_notes(filter, after, limit)
    }

    fn insert_credit_draft(&mut self, draft: &StoredCreditNote) -> Result<()> {
        self.schedule.step("insert_credit_draft")?;
        self.inner.insert_credit_draft(draft)
    }

    fn update_credit_header(&mut self, draft: &StoredCreditNote) -> Result<()> {
        self.schedule.step("update_credit_header")?;
        self.inner.update_credit_header(draft)
    }

    fn replace_credit_lines(
        &mut self,
        credit_note: CreditNoteId,
        lines: &[StoredCreditLine],
    ) -> Result<()> {
        self.schedule.step("replace_credit_lines")?;
        self.inner.replace_credit_lines(credit_note, lines)
    }

    fn delete_credit_draft(&mut self, id: CreditNoteId) -> Result<()> {
        self.schedule.step("delete_credit_draft")?;
        self.inner.delete_credit_draft(id)
    }

    fn mark_credit_issued(&mut self, stamp: &CreditIssueStamp) -> Result<bool> {
        self.schedule.step("mark_credit_issued")?;
        self.inner.mark_credit_issued(stamp)
    }

    fn mark_credit_void(&mut self, stamp: &CreditVoidStamp) -> Result<bool> {
        self.schedule.step("mark_credit_void")?;
        self.inner.mark_credit_void(stamp)
    }

    fn bump_credit(&mut self, id: CreditNoteId, expected: i64) -> Result<bool> {
        self.schedule.step("bump_credit")?;
        self.inner.bump_credit(id, expected)
    }
}

impl CashTx for FailingTx<'_> {
    fn payment(&mut self, id: PaymentId) -> Result<Option<StoredCash>> {
        self.inner.payment(id)
    }

    fn refund(&mut self, id: RefundId) -> Result<Option<StoredCash>> {
        self.inner.refund(id)
    }

    fn list_cash(
        &mut self,
        kind: CashKind,
        filter: &CashQuery,
        after: Option<&Keyset>,
        limit: u16,
    ) -> Result<Vec<StoredCash>> {
        self.inner.list_cash(kind, filter, after, limit)
    }

    fn insert_payment(&mut self, payment: &StoredCash) -> Result<()> {
        self.schedule.step("insert_payment")?;
        self.inner.insert_payment(payment)
    }

    fn insert_refund(&mut self, refund: &StoredCash) -> Result<()> {
        self.schedule.step("insert_refund")?;
        self.inner.insert_refund(refund)
    }

    fn insert_fee(&mut self, fee: &StoredFee) -> Result<()> {
        self.schedule.step("insert_fee")?;
        self.inner.insert_fee(fee)
    }

    fn fee_of(&mut self, movement: CashRef) -> Result<Option<StoredFee>> {
        self.inner.fee_of(movement)
    }

    fn insert_cash_reversal(&mut self, reversal: &StoredCashReversal) -> Result<()> {
        self.schedule.step("insert_cash_reversal")?;
        self.inner.insert_cash_reversal(reversal)
    }

    fn cash_reversal_of(&mut self, movement: CashRef) -> Result<Option<StoredCashReversal>> {
        self.inner.cash_reversal_of(movement)
    }

    fn bump_cash(&mut self, movement: CashRef, expected: i64) -> Result<bool> {
        self.schedule.step("bump_cash")?;
        self.inner.bump_cash(movement, expected)
    }
}

impl LedgerTx for FailingTx<'_> {
    fn ledger(&mut self, owner: LedgerRef) -> Result<Option<StoredLedger>> {
        self.inner.ledger(owner)
    }

    fn settlement(&mut self, id: SettlementId) -> Result<Option<StoredSettlement>> {
        self.inner.settlement(id)
    }

    fn next_seq(&mut self, owner: LedgerRef) -> Result<i64> {
        self.schedule.step("next_seq")?;
        self.inner.next_seq(owner)
    }

    fn insert_settlement(&mut self, settlement: &StoredSettlement) -> Result<()> {
        self.schedule.step("insert_settlement")?;
        self.inner.insert_settlement(settlement)
    }

    fn insert_reversal(&mut self, reversal: &StoredReversal) -> Result<()> {
        self.schedule.step("insert_reversal")?;
        self.inner.insert_reversal(reversal)
    }

    fn insert_share_adjustments(&mut self, adjustments: &[StoredShareAdjustment]) -> Result<()> {
        self.schedule.step("insert_share_adjustments")?;
        self.inner.insert_share_adjustments(adjustments)
    }
}

impl NumberingTx for FailingTx<'_> {
    fn active_sequence(
        &mut self,
        kind: DocumentKind,
        client: Option<ClientId>,
    ) -> Result<Option<StoredSequence>> {
        self.inner.active_sequence(kind, client)
    }

    fn sequences(&mut self) -> Result<Vec<StoredSequence>> {
        self.inner.sequences()
    }

    fn insert_sequence(&mut self, sequence: &StoredSequence) -> Result<()> {
        self.schedule.step("insert_sequence")?;
        self.inner.insert_sequence(sequence)
    }

    fn update_sequence(&mut self, sequence: &StoredSequence) -> Result<()> {
        self.schedule.step("update_sequence")?;
        self.inner.update_sequence(sequence)
    }

    fn counter(&mut self, sequence: NumberingId, period: &str) -> Result<Option<StoredCounter>> {
        self.inner.counter(sequence, period)
    }

    fn take_number(&mut self, sequence: NumberingId, period: &str) -> Result<u64> {
        self.schedule.step("take_number")?;
        self.inner.take_number(sequence, period)
    }

    fn set_counter(&mut self, sequence: NumberingId, period: &str, next_value: u64) -> Result<()> {
        self.schedule.step("set_counter")?;
        self.inner.set_counter(sequence, period, next_value)
    }

    fn max_used(&mut self, sequence: NumberingId, period: &str) -> Result<Option<u64>> {
        self.inner.max_used(sequence, period)
    }

    fn number_taken(&mut self, kind: DocumentKind, number: &str) -> Result<bool> {
        self.inner.number_taken(kind, number)
    }

    fn code_exists(&mut self, text: &str) -> Result<bool> {
        self.inner.code_exists(text)
    }

    fn insert_document_number(&mut self, number: &StoredDocumentNumber) -> Result<()> {
        self.schedule.step("insert_document_number")?;
        self.inner.insert_document_number(number)
    }
}

impl RateTx for FailingTx<'_> {
    fn insert_snapshot(&mut self, snapshot: &StoredRateSnapshot) -> Result<()> {
        self.schedule.step("insert_snapshot")?;
        self.inner.insert_snapshot(snapshot)
    }

    fn snapshot(&mut self, id: RecordId) -> Result<Option<StoredRateSnapshot>> {
        self.inner.snapshot(id)
    }

    fn rate(&mut self, id: ExchangeRateId) -> Result<Option<StoredRate>> {
        self.inner.rate(id)
    }

    fn list_rates(
        &mut self,
        filter: &RateQuery,
        after: Option<&Keyset>,
        limit: u16,
    ) -> Result<Vec<StoredRate>> {
        self.inner.list_rates(filter, after, limit)
    }

    fn latest_rate(
        &mut self,
        currency: &str,
        base_currency: &str,
        on_or_before: CivilDate,
    ) -> Result<Option<StoredRate>> {
        self.inner
            .latest_rate(currency, base_currency, on_or_before)
    }

    fn insert_rate(&mut self, rate: &StoredRate) -> Result<()> {
        self.schedule.step("insert_rate")?;
        self.inner.insert_rate(rate)
    }

    fn mark_superseded(
        &mut self,
        id: ExchangeRateId,
        by: ExchangeRateId,
        at: UtcTimestamp,
    ) -> Result<bool> {
        self.schedule.step("mark_superseded")?;
        self.inner.mark_superseded(id, by, at)
    }
}

impl FinanceReportTx for FailingTx<'_> {
    fn documents_in(
        &mut self,
        from: CivilDate,
        to: CivilDate,
        client: Option<ClientId>,
    ) -> Result<Vec<StoredDocument>> {
        self.inner.documents_in(from, to, client)
    }

    fn movements_in(
        &mut self,
        from: CivilDate,
        to: CivilDate,
        client: Option<ClientId>,
    ) -> Result<Vec<StoredCash>> {
        self.inner.movements_in(from, to, client)
    }

    fn settlement_rows_in(
        &mut self,
        from: CivilDate,
        to: CivilDate,
        client: Option<ClientId>,
    ) -> Result<Vec<StoredSettlementRow>> {
        self.inner.settlement_rows_in(from, to, client)
    }

    fn open_documents(
        &mut self,
        as_of: CivilDate,
        client: Option<ClientId>,
    ) -> Result<Vec<StoredDocument>> {
        self.inner.open_documents(as_of, client)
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
        self.inner
            .difference_positions(kind, from, to, client, after, limit)
    }

    fn difference_rows(&mut self, at: &DifferencePosition) -> Result<Vec<StoredSettlementRow>> {
        self.inner.difference_rows(at)
    }
}

impl BatchTx for FailingTx<'_> {
    fn insert_run(&mut self, run: &StoredBatchRun) -> Result<()> {
        self.schedule.step("insert_run")?;
        self.inner.insert_run(run)
    }

    fn insert_items(&mut self, items: &[StoredBatchItem]) -> Result<()> {
        self.schedule.step("insert_items")?;
        self.inner.insert_items(items)
    }

    fn run(&mut self, id: BatchId) -> Result<Option<StoredBatch>> {
        self.inner.run(id)
    }

    fn pending_items(&mut self, run: BatchId) -> Result<Vec<StoredBatchItem>> {
        self.inner.pending_items(run)
    }

    fn mark_item(&mut self, item: &StoredBatchItem) -> Result<()> {
        self.schedule.step("mark_item")?;
        self.inner.mark_item(item)
    }

    fn finish_run(&mut self, id: BatchId, at: UtcTimestamp) -> Result<()> {
        self.schedule.step("finish_run")?;
        self.inner.finish_run(id, at)
    }
}

impl LegacyFinanceTx for FailingTx<'_> {
    fn legacy_invoice(&mut self, id: LegacyInvoiceId) -> Result<Option<StoredLegacyInvoice>> {
        self.inner.legacy_invoice(id)
    }

    fn legacy_lines(&mut self, id: LegacyInvoiceId) -> Result<Vec<StoredLegacyLine>> {
        self.inner.legacy_lines(id)
    }

    fn legacy_allocations(&mut self, owner: LegacyOwner) -> Result<Vec<StoredLegacyAllocation>> {
        self.inner.legacy_allocations(owner)
    }

    fn legacy_payment(&mut self, id: LegacyPaymentId) -> Result<Option<StoredLegacyPayment>> {
        self.inner.legacy_payment(id)
    }

    fn list_legacy_invoices(
        &mut self,
        client: Option<ClientId>,
        after: Option<&Keyset>,
        limit: u16,
    ) -> Result<Vec<StoredLegacyInvoice>> {
        self.inner.list_legacy_invoices(client, after, limit)
    }

    fn list_legacy_payments(
        &mut self,
        client: Option<ClientId>,
        after: Option<&Keyset>,
        limit: u16,
    ) -> Result<Vec<StoredLegacyPayment>> {
        self.inner.list_legacy_payments(client, after, limit)
    }

    fn legacy_billing(&mut self, job: JobId) -> Result<Vec<LegacyInvoiceId>> {
        self.inner.legacy_billing(job)
    }

    fn duplicate_billed_jobs(
        &mut self,
        after: Option<JobId>,
        limit: u16,
    ) -> Result<Vec<(JobId, Vec<LegacyInvoiceId>)>> {
        self.inner.duplicate_billed_jobs(after, limit)
    }
}

impl BlobTx for FailingTx<'_> {
    fn register_blob(&mut self, blob: &BlobRef, at: UtcTimestamp) -> Result<()> {
        self.schedule.step("register_blob")?;
        self.inner.register_blob(blob, at)
    }
    fn blob(&mut self, sha256: &str) -> Result<Option<BlobRef>> {
        self.inner.blob(sha256)
    }
}

impl IssuerTx for FailingTx<'_> {
    fn issuer(&mut self) -> Result<Option<StoredIssuer>> {
        self.inner.issuer()
    }
    fn save_issuer(&mut self, issuer: &StoredIssuer) -> Result<()> {
        self.schedule.step("save_issuer")?;
        self.inner.save_issuer(issuer)
    }
}

impl FactsTx for FailingTx<'_> {
    fn facts(&mut self, id: RecordId) -> Result<Option<StoredFacts>> {
        self.inner.facts(id)
    }
    fn facts_of(&mut self, record: RecordKey) -> Result<Option<StoredFacts>> {
        self.inner.facts_of(record)
    }
    fn insert_facts(&mut self, facts: &StoredFacts) -> Result<()> {
        self.schedule.step("insert_facts")?;
        self.inner.insert_facts(facts)
    }
}

impl RenditionTx for FailingTx<'_> {
    fn rendition(&mut self, id: RenditionId) -> Result<Option<StoredRendition>> {
        self.inner.rendition(id)
    }
    fn list_renditions(
        &mut self,
        query: &DocumentQuery,
        after: Option<&Keyset>,
        limit: u16,
    ) -> Result<Vec<StoredRendition>> {
        self.inner.list_renditions(query, after, limit)
    }
    fn original_of(&mut self, record: RecordKey) -> Result<Option<StoredRendition>> {
        self.inner.original_of(record)
    }
    fn version_is_used(&mut self, version: TemplateVersionId) -> Result<bool> {
        self.inner.version_is_used(version)
    }
    fn insert_rendition(&mut self, rendition: &StoredRendition) -> Result<()> {
        self.schedule.step("insert_rendition")?;
        self.inner.insert_rendition(rendition)
    }
}

impl IssueJournalTx for FailingTx<'_> {
    fn journal_by_key(&mut self, key: &IdempotencyKey) -> Result<Option<StoredIssueJournal>> {
        self.inner.journal_by_key(key)
    }
    fn unfinished_journals(&mut self) -> Result<Vec<StoredIssueJournal>> {
        self.inner.unfinished_journals()
    }
    fn insert_journal(&mut self, row: &StoredIssueJournal) -> Result<()> {
        self.schedule.step("insert_journal")?;
        self.inner.insert_journal(row)
    }
    fn update_journal(&mut self, row: &StoredIssueJournal) -> Result<()> {
        self.schedule.step("update_journal")?;
        self.inner.update_journal(row)
    }
}

impl TemplateTx for FailingTx<'_> {
    fn template(&mut self, id: TemplateId) -> Result<Option<StoredTemplate>> {
        self.inner.template(id)
    }
    fn template_by_code(&mut self, code: &str) -> Result<Option<StoredTemplate>> {
        self.inner.template_by_code(code)
    }
    fn list_templates(
        &mut self,
        query: &TemplateQuery,
        after: Option<&Keyset>,
        limit: u16,
    ) -> Result<Vec<StoredTemplate>> {
        self.inner.list_templates(query, after, limit)
    }
    fn insert_template(&mut self, template: &StoredTemplate) -> Result<()> {
        self.schedule.step("insert_template")?;
        self.inner.insert_template(template)
    }
    fn update_template(&mut self, template: &StoredTemplate) -> Result<()> {
        self.schedule.step("update_template")?;
        self.inner.update_template(template)
    }
    fn version(&mut self, id: TemplateVersionId) -> Result<Option<StoredTemplateVersion>> {
        self.inner.version(id)
    }
    fn versions_of(&mut self, template: TemplateId) -> Result<Vec<StoredTemplateVersion>> {
        self.inner.versions_of(template)
    }
    fn insert_version(
        &mut self,
        version: &StoredTemplateVersion,
        files: &[StoredTemplateFile],
    ) -> Result<()> {
        self.schedule.step("insert_version")?;
        self.inner.insert_version(version, files)
    }
    fn update_version(&mut self, version: &StoredTemplateVersion) -> Result<()> {
        self.schedule.step("update_version")?;
        self.inner.update_version(version)
    }
    fn delete_draft(&mut self, id: TemplateVersionId) -> Result<()> {
        self.schedule.step("delete_draft")?;
        TemplateTx::delete_draft(&mut *self.inner, id)
    }
    fn version_files(&mut self, id: TemplateVersionId) -> Result<Vec<StoredTemplateFile>> {
        self.inner.version_files(id)
    }
    fn put_version_file(
        &mut self,
        draft: TemplateVersionId,
        file: &StoredTemplateFile,
    ) -> Result<()> {
        self.schedule.step("put_version_file")?;
        self.inner.put_version_file(draft, file)
    }
    fn remove_version_file(&mut self, draft: TemplateVersionId, path: &VirtualPath) -> Result<()> {
        self.schedule.step("remove_version_file")?;
        self.inner.remove_version_file(draft, path)
    }
    fn default_for(
        &mut self,
        scope: DefaultScope,
        doc_type: DocumentType,
    ) -> Result<Option<StoredDefault>> {
        self.inner.default_for(scope, doc_type)
    }
    fn save_default(&mut self, default: &StoredDefault) -> Result<()> {
        self.schedule.step("save_default")?;
        self.inner.save_default(default)
    }
    fn delete_default(&mut self, scope: DefaultScope, doc_type: DocumentType) -> Result<()> {
        self.schedule.step("delete_default")?;
        self.inner.delete_default(scope, doc_type)
    }
    fn legacy_source(&mut self, id: LegacySourceId) -> Result<Option<StoredLegacySource>> {
        self.inner.legacy_source(id)
    }
    fn insert_legacy_source(&mut self, source: &StoredLegacySource) -> Result<()> {
        self.schedule.step("insert_legacy_source")?;
        self.inner.insert_legacy_source(source)
    }
    fn set_legacy_mapping(&mut self, id: LegacySourceId, template: TemplateId) -> Result<()> {
        self.schedule.step("set_legacy_mapping")?;
        self.inner.set_legacy_mapping(id, template)
    }
}

impl FolderTx for FailingTx<'_> {
    fn folder_template(&mut self, kind: FolderKind) -> Result<Option<StoredFolderTemplate>> {
        self.inner.folder_template(kind)
    }
    fn save_folder_template(&mut self, template: &StoredFolderTemplate) -> Result<()> {
        self.schedule.step("save_folder_template")?;
        self.inner.save_folder_template(template)
    }
    fn record_folder(&mut self, owner: RecordKey) -> Result<Option<StoredRecordFolder>> {
        self.inner.record_folder(owner)
    }
    fn folder_by_fold_key(&mut self, fold_key: &str) -> Result<Option<StoredRecordFolder>> {
        self.inner.folder_by_fold_key(fold_key)
    }
    fn record_folders(&mut self) -> Result<Vec<StoredRecordFolder>> {
        self.inner.record_folders()
    }
    fn save_record_folder(&mut self, folder: &StoredRecordFolder) -> Result<()> {
        self.schedule.step("save_record_folder")?;
        self.inner.save_record_folder(folder)
    }
}

impl FileEntryTx for FailingTx<'_> {
    fn file_entry(&mut self, id: FileEntryId) -> Result<Option<StoredFileEntry>> {
        self.inner.file_entry(id)
    }
    fn list_file_entries(
        &mut self,
        query: &FileQuery,
        after: Option<&Keyset>,
        limit: u16,
    ) -> Result<Vec<StoredFileEntry>> {
        self.inner.list_file_entries(query, after, limit)
    }
    fn live_file_entries(&mut self, owner: Option<RecordKey>) -> Result<Vec<StoredFileEntry>> {
        self.inner.live_file_entries(owner)
    }
    fn entry_by_fold_key(&mut self, fold_key: &str) -> Result<Option<StoredFileEntry>> {
        self.inner.entry_by_fold_key(fold_key)
    }
    fn insert_file_entry(&mut self, entry: &StoredFileEntry) -> Result<()> {
        self.schedule.step("insert_file_entry")?;
        self.inner.insert_file_entry(entry)
    }
    fn update_file_entry(&mut self, entry: &StoredFileEntry) -> Result<()> {
        self.schedule.step("update_file_entry")?;
        self.inner.update_file_entry(entry)
    }
    fn file_versions(&mut self, entry: FileEntryId) -> Result<Vec<StoredFileVersion>> {
        self.inner.file_versions(entry)
    }
    fn insert_file_version(
        &mut self,
        entry: &StoredFileEntry,
        version: &StoredFileVersion,
    ) -> Result<()> {
        self.schedule.step("insert_file_version")?;
        self.inner.insert_file_version(entry, version)
    }
}

impl FsOperationTx for FailingTx<'_> {
    fn fs_operation(&mut self, id: FsOperationId) -> Result<Option<StoredFsOperation>> {
        self.inner.fs_operation(id)
    }
    fn fs_operation_by_key(&mut self, key: &IdempotencyKey) -> Result<Option<StoredFsOperation>> {
        self.inner.fs_operation_by_key(key)
    }
    fn pending_fs_operations(&mut self) -> Result<Vec<StoredFsOperation>> {
        self.inner.pending_fs_operations()
    }
    fn fs_steps(&mut self, id: FsOperationId) -> Result<Vec<StoredFsStep>> {
        self.inner.fs_steps(id)
    }
    fn insert_fs_operation(
        &mut self,
        operation: &StoredFsOperation,
        steps: &[StoredFsStep],
    ) -> Result<()> {
        self.schedule.step("insert_fs_operation")?;
        self.inner.insert_fs_operation(operation, steps)
    }
    fn update_fs_operation(&mut self, operation: &StoredFsOperation) -> Result<()> {
        self.schedule.step("update_fs_operation")?;
        self.inner.update_fs_operation(operation)
    }
    fn update_fs_step(&mut self, id: FsOperationId, step: &StoredFsStep) -> Result<()> {
        self.schedule.step("update_fs_step")?;
        self.inner.update_fs_step(id, step)
    }
}

impl IncidentTx for FailingTx<'_> {
    fn list_incidents(
        &mut self,
        query: &IncidentQuery,
        after: Option<&Keyset>,
        limit: u16,
    ) -> Result<Vec<StoredIncident>> {
        self.inner.list_incidents(query, after, limit)
    }
    fn open_incident(
        &mut self,
        subject: &StoredSubject,
        expected_sha256: &str,
    ) -> Result<Option<StoredIncident>> {
        self.inner.open_incident(subject, expected_sha256)
    }
    fn insert_incident(&mut self, incident: &StoredIncident) -> Result<()> {
        self.schedule.step("insert_incident")?;
        self.inner.insert_incident(incident)
    }
    fn resolve_incident(
        &mut self,
        id: IncidentId,
        at: UtcTimestamp,
        resolution: IncidentResolution,
    ) -> Result<()> {
        self.schedule.step("resolve_incident")?;
        self.inner.resolve_incident(id, at, resolution)
    }
}
