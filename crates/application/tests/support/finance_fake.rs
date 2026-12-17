//! An in-memory transaction over every port the financial use cases reach. A
//! write commits only when its work succeeds, and every mutating call is noted
//! even when it is rolled back. It refuses what the database refuses: a change
//! of the wrong status, a child of a posted document and a job billed twice.

#[path = "documents_fake.rs"]
mod documents_fake;
#[path = "no_documents.rs"]
mod no_documents;

use std::collections::BTreeSet;
use std::sync::{Arc, Mutex};

use wl_application::CashKind;
use wl_application::finance::*;
use wl_application::query::Keyset;
use wl_application::runner::UseCase;
use wl_application::{
    AccessGate, AuditActor, AuditEntry, AuditSeq, BatchTx, BusinessStore, BusinessTx, ChannelOwner,
    CodeSeries, CrmTx, Fingerprinter, Grant, HeldLock, IdempotencyTx, LockKind, PartyRef,
    PricingRef, PricingTx, ProfileLock, QuoteTx, RatioRef, ReferenceTx, ServiceRef, SettingsTx,
    SpecialStatusRef, StatusOwner, StoredBatch, StoredBatchItem, StoredBatchRun, StoredChannel,
    StoredClient, StoredContact, StoredConversion, StoredDemo, StoredHistoryEntry,
    StoredIdempotency, StoredJob, StoredMembershipChange, StoredPrice, StoredPriceKey,
    StoredProject, StoredQuote, StoredQuoteItem, StoredService, StoredServiceGroup, StoredSettings,
    StoredSpecialStatus, StoredUnit, StoredUnitRatio, UnitRef, WorkTx,
};
use wl_backend_api::*;
use wl_domain::{ChannelKind, CivilDate, FixedClock, HumanCode, IdSource, RecordId, UtcTimestamp};

pub const NOW: &str = "2027-01-10T10:00:00.000Z";

pub fn now() -> UtcTimestamp {
    UtcTimestamp::parse_rfc3339(NOW).unwrap()
}

#[derive(Clone)]
pub struct Data {
    pub settings: StoredSettings,
    pub clients: Vec<StoredClient>,
    pub jobs: Vec<StoredJob>,
    pub invoices: Vec<StoredInvoice>,
    pub lines: Vec<StoredInvoiceLine>,
    pub components: Vec<StoredComponent>,
    pub billing: Vec<StoredJobBilling>,
    pub credits: Vec<StoredCreditNote>,
    pub credit_lines: Vec<StoredCreditLine>,
    pub settlements: Vec<StoredSettlement>,
    pub reversals: Vec<StoredReversal>,
    pub adjustments: Vec<StoredShareAdjustment>,
    pub sequences: Vec<StoredSequence>,
    pub counters: Vec<StoredCounter>,
    pub numbers: Vec<StoredDocumentNumber>,
    pub snapshots: Vec<StoredRateSnapshot>,
    pub legacy_invoices: Vec<StoredLegacyInvoice>,
    pub legacy_billing: Vec<(JobId, LegacyInvoiceId)>,
    pub legacy_lines: Vec<(LegacyInvoiceId, StoredLegacyLine)>,
    pub legacy_allocations: Vec<StoredLegacyAllocation>,
    pub legacy_payments: Vec<StoredLegacyPayment>,
    pub batches: Vec<StoredBatch>,
    pub payments: Vec<StoredCash>,
    pub refunds: Vec<StoredCash>,
    pub fees: Vec<StoredFee>,
    pub cash_reversals: Vec<StoredCashReversal>,
    pub rates: Vec<StoredRate>,
    pub audit: Vec<AuditEntry>,
    pub idempotency: Vec<StoredIdempotency>,
    pub codes: u32,
    pub docs: documents_fake::Docs,
}

impl Default for Data {
    fn default() -> Self {
        Self {
            settings: StoredSettings {
                workflow_mode: "standard".to_owned(),
                default_currency: "EUR".to_owned(),
                revision: 0,
            },
            clients: Vec::new(),
            jobs: Vec::new(),
            invoices: Vec::new(),
            lines: Vec::new(),
            components: Vec::new(),
            billing: Vec::new(),
            credits: Vec::new(),
            credit_lines: Vec::new(),
            settlements: Vec::new(),
            reversals: Vec::new(),
            adjustments: Vec::new(),
            sequences: Vec::new(),
            counters: Vec::new(),
            numbers: Vec::new(),
            snapshots: Vec::new(),
            legacy_invoices: Vec::new(),
            legacy_billing: Vec::new(),
            legacy_lines: Vec::new(),
            legacy_allocations: Vec::new(),
            legacy_payments: Vec::new(),
            batches: Vec::new(),
            payments: Vec::new(),
            refunds: Vec::new(),
            fees: Vec::new(),
            cash_reversals: Vec::new(),
            rates: Vec::new(),
            audit: Vec::new(),
            idempotency: Vec::new(),
            codes: 0,
            docs: Default::default(),
        }
    }
}

#[derive(Default)]
struct World {
    data: Data,
    calls: Vec<&'static str>,
    ids: u64,
}

#[derive(Clone, Default)]
pub struct Fake(Arc<Mutex<World>>);

#[allow(dead_code, reason = "each test target uses its own part")]
impl Fake {
    pub fn runner(&self) -> UseCase<Fake, Fake, Fake, Fake> {
        UseCase::new(
            self.clone(),
            self.clone(),
            self.clone(),
            self.clone(),
            Box::new(FixedClock::new(now())),
            Box::new(self.clone()),
            Box::new(self.clone()),
            AuditActor::Cli,
        )
    }

    /// Runs `work` in a committed write.
    pub fn write_tx<T>(&self, work: impl FnOnce(&mut FakeTx) -> Result<T>) -> Result<T> {
        BusinessStore::write(self, work)
    }

    /// The committed rows.
    pub fn data(&self) -> Data {
        self.0.lock().unwrap().data.clone()
    }

    pub fn edit(&self, change: impl FnOnce(&mut Data)) {
        change(&mut self.0.lock().unwrap().data);
    }

    /// The mutating calls since the last time they were taken.
    pub fn take_calls(&self) -> Vec<&'static str> {
        std::mem::take(&mut self.0.lock().unwrap().calls)
    }
}

impl IdSource for Fake {
    fn next_id(&self) -> RecordId {
        let mut world = self.0.lock().unwrap();
        world.ids += 1;
        let mut bytes = [0x40; 16];
        bytes[8..].copy_from_slice(&world.ids.to_be_bytes());
        RecordId::from_bytes(bytes)
    }
}

pub struct FakeTx {
    data: Data,
    world: Arc<Mutex<World>>,
}

impl FakeTx {
    fn call(&self, name: &'static str) {
        self.world.lock().unwrap().calls.push(name);
    }
}

impl BusinessStore for Fake {
    type Tx<'a> = FakeTx;

    fn read<T>(&self, work: impl FnOnce(&mut FakeTx) -> Result<T>) -> Result<T> {
        work(&mut FakeTx {
            data: self.data(),
            world: self.0.clone(),
        })
    }

    fn write<T>(&self, work: impl FnOnce(&mut FakeTx) -> Result<T>) -> Result<T> {
        let mut tx = FakeTx {
            data: self.data(),
            world: self.0.clone(),
        };
        let output = work(&mut tx)?;
        self.0.lock().unwrap().data = tx.data;
        Ok(output)
    }
}

struct Release;

impl ProfileLock for Fake {
    fn acquire(&self, _: LockKind) -> Result<HeldLock> {
        Ok(HeldLock::new(Release))
    }
}

impl AccessGate for Fake {
    fn guarded<T>(
        &self,
        _: OperationId,
        _: &[FieldId],
        action: impl FnOnce(Grant) -> Result<T>,
    ) -> Result<T> {
        action(Grant {
            policy_revision: Some(1),
        })
    }
}

impl Fingerprinter for Fake {
    fn of<T: Serialize + ?Sized>(&self, _: &T) -> Result<String> {
        Ok("f".repeat(64))
    }
}

impl wl_application::LocalCalendar for Fake {
    fn local_date(&self, at: UtcTimestamp) -> Result<CivilDate> {
        Ok(at.date())
    }
}

no_documents::no_document_store!(templates and files: FakeTx);

impl BusinessTx for FakeTx {
    fn epoch(&mut self) -> Result<u32> {
        Ok(1)
    }
    fn demo(&mut self) -> Result<StoredDemo> {
        unreachable!("no use case under test reaches it")
    }
    fn store_demo(&mut self, _: StoredDemo) -> Result<()> {
        unreachable!("no use case under test reaches it")
    }
    fn append_audit(&mut self, entry: AuditEntry) -> Result<AuditSeq> {
        self.call("append_audit");
        self.data.audit.push(entry);
        Ok(AuditSeq(self.data.audit.len() as i64))
    }
    fn allocate_code(
        &mut self,
        series: CodeSeries,
        _: UtcTimestamp,
        _: AuditActor,
    ) -> Result<HumanCode> {
        self.call("allocate_code");
        self.data.codes += 1;
        let prefix = match series {
            CodeSeries::CreditNote => "CN",
            CodeSeries::Payment => "PM",
            CodeSeries::Refund => "RF",
            _ => "IV",
        };
        HumanCode::parse(&format!("{prefix}-{:06}", self.data.codes))
            .map_err(|_| BackendError::InvalidValue)
    }
}

impl ReferenceTx for FakeTx {
    fn lineage_id(&mut self) -> Result<RecordId> {
        Ok(RecordId::from_bytes([0xaa; 16]))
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
    fn special_status_ref(&mut self, _: SpecialStatusId) -> Result<Option<SpecialStatusRef>> {
        unreachable!("no use case under test reaches it")
    }
}

impl CrmTx for FakeTx {
    fn client(&mut self, id: ClientId) -> Result<Option<StoredClient>> {
        Ok(self.data.clients.iter().find(|row| row.id == id).cloned())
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
    fn history_entry(&mut self, _: HistoryEntryId) -> Result<Option<StoredHistoryEntry>> {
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
    fn channels(&mut self, _: ChannelOwner, _: ChannelKind) -> Result<Vec<StoredChannel>> {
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

impl PricingTx for FakeTx {
    fn service_group(&mut self, _: ServiceGroupId) -> Result<Option<StoredServiceGroup>> {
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
    fn group_ancestors(&mut self, _: ServiceGroupId) -> Result<Vec<StoredServiceGroup>> {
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
    fn active_ratio(&mut self, _: UnitId, _: UnitId) -> Result<Option<StoredUnitRatio>> {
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

impl WorkTx for FakeTx {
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
    fn job(&mut self, id: JobId) -> Result<Option<StoredJob>> {
        Ok(self.data.jobs.iter().find(|row| row.id == id).cloned())
    }
    fn list_jobs(&mut self, _: &JobQuery, _: Option<&Keyset>, _: u16) -> Result<Vec<StoredJob>> {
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
    fn special_status(&mut self, _: SpecialStatusId) -> Result<Option<StoredSpecialStatus>> {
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
    fn replace_special_statuses(&mut self, _: StatusOwner, _: &[SpecialStatusId]) -> Result<()> {
        unreachable!("no use case under test reaches it")
    }
}

impl QuoteTx for FakeTx {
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

impl SettingsTx for FakeTx {
    fn business_settings(&mut self) -> Result<StoredSettings> {
        Ok(self.data.settings.clone())
    }
    fn update_business_settings(&mut self, settings: &StoredSettings) -> Result<()> {
        self.call("update_business_settings");
        self.data.settings = settings.clone();
        Ok(())
    }
}

impl IdempotencyTx for FakeTx {
    fn idempotency(
        &mut self,
        actor: AuditActor,
        operation: OperationId,
        key: &IdempotencyKey,
    ) -> Result<Option<StoredIdempotency>> {
        let found = self
            .data
            .idempotency
            .iter()
            .find(|row| row.actor == actor && row.operation == operation && row.key == *key);
        Ok(found.cloned())
    }
    fn insert_idempotency(&mut self, row: &StoredIdempotency) -> Result<()> {
        self.data.idempotency.push(row.clone());
        Ok(())
    }
}

/// The rows after `after` in `(created_at,id)` order.
fn page<T: Clone>(
    rows: impl Iterator<Item = T>,
    at: impl Fn(&T) -> (UtcTimestamp, RecordId),
    after: Option<&Keyset>,
    limit: u16,
) -> Vec<T> {
    let mut rows: Vec<_> = rows.collect();
    rows.sort_by_key(|row| at(row));
    rows.into_iter()
        .filter(|row| {
            let (created, id) = at(row);
            after.is_none_or(|last| (created.to_rfc3339(), id) > (last.key.clone(), last.id))
        })
        .take(usize::from(limit))
        .collect()
}

fn require(held: bool) -> Result<()> {
    if held {
        Ok(())
    } else {
        Err(BackendError::Storage)
    }
}

impl FakeTx {
    fn invoice_row(&mut self, id: InvoiceId) -> Result<&mut StoredInvoice> {
        self.data
            .invoices
            .iter_mut()
            .find(|row| row.id == id)
            .ok_or(BackendError::Storage)
    }

    fn credit_row(&mut self, id: CreditNoteId) -> Result<&mut StoredCreditNote> {
        self.data
            .credits
            .iter_mut()
            .find(|row| row.id == id)
            .ok_or(BackendError::Storage)
    }

    fn require_draft(&mut self, owner: DocumentTarget) -> Result<()> {
        let status = match owner {
            DocumentTarget::Invoice(id) => self.invoice_row(id)?.status.clone(),
            DocumentTarget::CreditNote(id) => self.credit_row(id)?.status.clone(),
        };
        require(status == "draft")
    }
}

impl InvoiceTx for FakeTx {
    fn invoice(&mut self, id: InvoiceId) -> Result<Option<StoredInvoice>> {
        Ok(self.data.invoices.iter().find(|row| row.id == id).cloned())
    }
    fn invoice_lines(&mut self, id: InvoiceId) -> Result<Vec<StoredInvoiceLine>> {
        let mut lines: Vec<_> = self
            .data
            .lines
            .iter()
            .filter(|line| line.invoice == id)
            .cloned()
            .collect();
        lines.sort_by_key(|line| line.position);
        Ok(lines)
    }
    fn components(&mut self, owner: DocumentTarget) -> Result<Vec<StoredComponent>> {
        let mut rows: Vec<_> = self
            .data
            .components
            .iter()
            .filter(|row| row.owner == owner)
            .cloned()
            .collect();
        rows.sort_by_key(|row| row.position);
        Ok(rows)
    }
    /// Both schemas in creation order; the fake does not sort by the query.
    fn list_invoices_sorted(
        &mut self,
        filter: &InvoiceQuery,
        after: Option<&wl_application::query::ListAfter>,
        limit: u16,
    ) -> Result<wl_application::query::Listing<wl_application::finance::ListedInvoice>> {
        use wl_application::{
            finance::ListedInvoice,
            query::{Listed, Listing},
        };
        let mut rows: Vec<(String, RecordId, ListedInvoice)> = Vec::new();
        for row in &self.data.invoices {
            let wanted = filter.client.is_none_or(|client| row.client == client)
                && filter
                    .status
                    .is_none_or(|status| row.status == wl_domain::CodeSet::code(status));
            if wanted && (!filter.overdue_only || row.status == "issued") {
                rows.push((
                    row.created_at.to_rfc3339(),
                    row.id.0,
                    ListedInvoice::New(row.id),
                ));
            }
        }
        if !filter.overdue_only && filter.status.is_none_or(|s| s == DocumentStatus::Issued) {
            for row in &self.data.legacy_invoices {
                if filter.client.is_none_or(|client| row.client == client) {
                    rows.push((
                        row.created_at.to_rfc3339(),
                        row.id.0,
                        ListedInvoice::Legacy(row.id),
                    ));
                }
            }
        }
        rows.sort_by(|a, b| (&a.0, a.1).cmp(&(&b.0, b.1)));
        let total = rows.len() as u64;
        let resume = after.and_then(|after| {
            let key = after.position.clone().or_else(|| {
                rows.iter()
                    .find(|row| row.1 == after.id)
                    .map(|row| row.0.clone())
            })?;
            Some((key, after.id))
        });
        let rows = rows
            .into_iter()
            .filter(|row| {
                resume
                    .as_ref()
                    .is_none_or(|last| (&row.0, row.1) > (&last.0, last.1))
            })
            .take(usize::from(limit))
            .map(|(position, id, row)| Listed { id, row, position })
            .collect();
        Ok(Listing { rows, total })
    }
    fn list_invoices(
        &mut self,
        filter: &InvoiceQuery,
        after: Option<&Keyset>,
        limit: u16,
    ) -> Result<Vec<StoredInvoice>> {
        let rows = self.data.invoices.iter().filter(|row| {
            filter.client.is_none_or(|client| row.client == client)
                && filter
                    .status
                    .is_none_or(|status| row.status == wl_domain::CodeSet::code(status))
                && (!filter.overdue_only || row.status == "issued")
        });
        Ok(page(
            rows.cloned(),
            |row| (row.created_at, row.id.0),
            after,
            limit,
        ))
    }
    fn insert_invoice_draft(&mut self, draft: &StoredInvoice) -> Result<()> {
        self.call("insert_invoice_draft");
        self.data.invoices.push(draft.clone());
        Ok(())
    }
    fn replace_draft_lines(&mut self, id: InvoiceId, lines: &[StoredInvoiceLine]) -> Result<()> {
        self.call("replace_draft_lines");
        self.require_draft(DocumentTarget::Invoice(id))?;
        self.data.lines.retain(|line| line.invoice != id);
        self.data.lines.extend_from_slice(lines);
        self.data.billing.retain_mut(|billing| {
            if billing.invoice != id {
                return true;
            }
            let kept = lines.iter().find(|line| line.job == billing.job);
            kept.map(|line| billing.line = line.id).is_some()
        });
        Ok(())
    }
    fn replace_components(
        &mut self,
        owner: DocumentTarget,
        components: &[StoredComponent],
    ) -> Result<()> {
        self.call("replace_components");
        self.require_draft(owner)?;
        self.data.components.retain(|row| row.owner != owner);
        self.data.components.extend_from_slice(components);
        Ok(())
    }
    fn update_draft_header(&mut self, draft: &StoredInvoice) -> Result<()> {
        self.call("update_draft_header");
        let row = self.invoice_row(draft.id)?;
        row.notes.clone_from(&draft.notes);
        row.due_on = draft.due_on;
        Ok(())
    }
    fn delete_draft(&mut self, id: InvoiceId) -> Result<()> {
        self.call("delete_draft");
        self.require_draft(DocumentTarget::Invoice(id))?;
        self.data.billing.retain(|row| row.invoice != id);
        self.data
            .components
            .retain(|row| row.owner != DocumentTarget::Invoice(id));
        self.data.lines.retain(|row| row.invoice != id);
        self.data.invoices.retain(|row| row.id != id);
        Ok(())
    }
    fn mark_issued(&mut self, stamp: &IssueStamp) -> Result<bool> {
        self.call("mark_issued");
        let row = self.invoice_row(stamp.invoice)?;
        if row.status != "draft" {
            return Ok(false);
        }
        row.status = "issued".to_owned();
        row.due_on = Some(stamp.due_on);
        row.posting = Some(stamp.posting.clone());
        row.client_facts = Some(stamp.client_facts.clone());
        Ok(true)
    }
    fn mark_void(&mut self, stamp: &VoidStamp) -> Result<bool> {
        self.call("mark_void");
        let row = self.invoice_row(stamp.invoice)?;
        if row.status != "issued" {
            return Ok(false);
        }
        row.status = "void".to_owned();
        row.void = Some(stamp.void.clone());
        Ok(true)
    }
    fn bump_invoice(&mut self, id: InvoiceId, expected: i64) -> Result<bool> {
        self.call("bump_invoice");
        let row = self.invoice_row(id)?;
        let current = row.revision == expected;
        row.revision += i64::from(current);
        Ok(current)
    }
    fn job_billing(&mut self, job: JobId) -> Result<Option<StoredJobBilling>> {
        Ok(self.data.billing.iter().find(|row| row.job == job).cloned())
    }
    fn insert_job_billing(&mut self, billing: &StoredJobBilling) -> Result<()> {
        self.call("insert_job_billing");
        self.require_draft(DocumentTarget::Invoice(billing.invoice))?;
        if self.job_billing(billing.job)?.is_some() {
            return Err(BackendError::Rule(RuleViolation::JobAlreadyBilled));
        }
        self.data.billing.push(billing.clone());
        Ok(())
    }
    fn delete_job_billing(&mut self, job: JobId) -> Result<()> {
        self.call("delete_job_billing");
        if let Some(billing) = self.job_billing(job)? {
            require(self.invoice_row(billing.invoice)?.status != "issued")?;
        }
        self.data.billing.retain(|row| row.job != job);
        Ok(())
    }
    fn open_billable_candidates(
        &mut self,
        filter: &BillableQuery,
        after: Option<&Keyset>,
        limit: u16,
    ) -> Result<Vec<StoredJob>> {
        let mut open = self.billable_candidates(filter, after, u16::MAX)?;
        let data = &self.data;
        open.retain(|job| {
            job.status == "delivered"
                && job.cancelled_at.is_none()
                && !data.billing.iter().any(|row| row.job == job.id)
                && !data.legacy_billing.iter().any(|row| row.0 == job.id)
        });
        open.truncate(limit.into());
        Ok(open)
    }
    fn billable_candidates(
        &mut self,
        filter: &BillableQuery,
        after: Option<&Keyset>,
        limit: u16,
    ) -> Result<Vec<StoredJob>> {
        let rows = self.data.jobs.iter().filter(|job| {
            filter.client.is_none_or(|client| job.client == client)
                && filter
                    .project
                    .is_none_or(|project| job.project == Some(project))
                && filter
                    .currency
                    .as_ref()
                    .is_none_or(|currency| job.currency == *currency)
        });
        Ok(page(
            rows.cloned(),
            |job| (job.created_at, job.id.0),
            after,
            limit,
        ))
    }
}

impl CreditTx for FakeTx {
    fn credit_note(&mut self, id: CreditNoteId) -> Result<Option<StoredCreditNote>> {
        Ok(self.data.credits.iter().find(|row| row.id == id).cloned())
    }
    fn credit_lines(&mut self, id: CreditNoteId) -> Result<Vec<StoredCreditLine>> {
        Ok(self
            .data
            .credit_lines
            .iter()
            .filter(|row| row.credit_note == id)
            .cloned()
            .collect())
    }
    fn credits_of_invoice(&mut self, invoice: InvoiceId) -> Result<Vec<StoredCreditNote>> {
        Ok(self
            .data
            .credits
            .iter()
            .filter(|row| row.invoice == invoice)
            .cloned()
            .collect())
    }
    fn list_credit_notes(
        &mut self,
        filter: &CreditNoteQuery,
        after: Option<&Keyset>,
        limit: u16,
    ) -> Result<Vec<StoredCreditNote>> {
        let rows = self.data.credits.iter().filter(|row| {
            filter.client.is_none_or(|client| row.client == client)
                && filter
                    .status
                    .is_none_or(|status| row.status == wl_domain::CodeSet::code(status))
        });
        Ok(page(
            rows.cloned(),
            |row| (row.created_at, row.id.0),
            after,
            limit,
        ))
    }
    fn insert_credit_draft(&mut self, draft: &StoredCreditNote) -> Result<()> {
        self.call("insert_credit_draft");
        self.data.credits.push(draft.clone());
        Ok(())
    }
    fn update_credit_header(&mut self, draft: &StoredCreditNote) -> Result<()> {
        self.call("update_credit_header");
        self.require_draft(DocumentTarget::CreditNote(draft.id))?;
        let row = self.credit_row(draft.id)?;
        row.notes.clone_from(&draft.notes);
        row.scope.clone_from(&draft.scope);
        Ok(())
    }
    fn replace_credit_lines(&mut self, id: CreditNoteId, lines: &[StoredCreditLine]) -> Result<()> {
        self.call("replace_credit_lines");
        self.require_draft(DocumentTarget::CreditNote(id))?;
        self.data.credit_lines.retain(|row| row.credit_note != id);
        self.data.credit_lines.extend_from_slice(lines);
        Ok(())
    }
    fn delete_credit_draft(&mut self, id: CreditNoteId) -> Result<()> {
        self.call("delete_credit_draft");
        self.require_draft(DocumentTarget::CreditNote(id))?;
        self.data.credit_lines.retain(|row| row.credit_note != id);
        self.data.credits.retain(|row| row.id != id);
        Ok(())
    }
    fn mark_credit_issued(&mut self, stamp: &CreditIssueStamp) -> Result<bool> {
        self.call("mark_credit_issued");
        let row = self.credit_row(stamp.credit_note)?;
        if row.status != "draft" {
            return Ok(false);
        }
        row.status = "issued".to_owned();
        row.posting = Some(stamp.posting.clone());
        row.split = Some(stamp.split);
        let invoice = row.invoice;
        self.invoice_row(invoice)?.credit_seq = stamp.split.credit_seq;
        Ok(true)
    }
    fn mark_credit_void(&mut self, stamp: &CreditVoidStamp) -> Result<bool> {
        self.call("mark_credit_void");
        let row = self.credit_row(stamp.credit_note)?;
        if row.status != "issued" {
            return Ok(false);
        }
        row.status = "void".to_owned();
        row.void = Some(stamp.void.clone());
        Ok(true)
    }
    fn bump_credit(&mut self, id: CreditNoteId, expected: i64) -> Result<bool> {
        self.call("bump_credit");
        let row = self.credit_row(id)?;
        let current = row.revision == expected;
        row.revision += i64::from(current);
        Ok(current)
    }
}

impl FakeTx {
    fn cash_rows(&mut self, movement: CashRef) -> &mut Vec<StoredCash> {
        match movement {
            CashRef::Payment(_) => &mut self.data.payments,
            CashRef::Refund(_) => &mut self.data.refunds,
        }
    }

    fn cash_row(&mut self, movement: CashRef) -> Result<&mut StoredCash> {
        self.cash_rows(movement)
            .iter_mut()
            .find(|row| row.movement == movement)
            .ok_or(BackendError::Storage)
    }

    fn cash_of(&mut self, movement: CashRef) -> Option<StoredCash> {
        let rows = self.cash_rows(movement);
        rows.iter().find(|row| row.movement == movement).cloned()
    }
}

impl CashTx for FakeTx {
    fn payment(&mut self, id: PaymentId) -> Result<Option<StoredCash>> {
        Ok(self.cash_of(CashRef::Payment(id)))
    }
    fn refund(&mut self, id: RefundId) -> Result<Option<StoredCash>> {
        Ok(self.cash_of(CashRef::Refund(id)))
    }
    fn list_cash(
        &mut self,
        kind: CashKind,
        filter: &CashQuery,
        after: Option<&Keyset>,
        limit: u16,
    ) -> Result<Vec<StoredCash>> {
        let rows = match kind {
            CashKind::Payment => &self.data.payments,
            CashKind::Refund => &self.data.refunds,
        };
        let rows = rows
            .iter()
            .filter(|row| filter.client.is_none_or(|client| row.client == client));
        Ok(page(
            rows.cloned(),
            |row| {
                let (CashRef::Payment(PaymentId(id)) | CashRef::Refund(RefundId(id))) =
                    row.movement;
                (row.created_at, id)
            },
            after,
            limit,
        ))
    }
    fn insert_payment(&mut self, payment: &StoredCash) -> Result<()> {
        self.call("insert_payment");
        self.data.payments.push(payment.clone());
        Ok(())
    }
    fn insert_refund(&mut self, refund: &StoredCash) -> Result<()> {
        self.call("insert_refund");
        self.data.refunds.push(refund.clone());
        Ok(())
    }
    fn insert_fee(&mut self, fee: &StoredFee) -> Result<()> {
        self.call("insert_fee");
        self.data.fees.push(fee.clone());
        Ok(())
    }
    fn fee_of(&mut self, movement: CashRef) -> Result<Option<StoredFee>> {
        let mut fees = self.data.fees.iter();
        Ok(fees.find(|fee| fee.movement == movement).cloned())
    }
    fn insert_cash_reversal(&mut self, reversal: &StoredCashReversal) -> Result<()> {
        self.call("insert_cash_reversal");
        require(self.cash_reversal_of(reversal.movement)?.is_none())?;
        self.data.cash_reversals.push(reversal.clone());
        Ok(())
    }
    fn cash_reversal_of(&mut self, movement: CashRef) -> Result<Option<StoredCashReversal>> {
        let mut rows = self.data.cash_reversals.iter();
        Ok(rows.find(|row| row.movement == movement).cloned())
    }
    fn bump_cash(&mut self, movement: CashRef, expected: i64) -> Result<bool> {
        self.call("bump_cash");
        let row = self.cash_row(movement)?;
        let current = row.revision == expected;
        row.revision += i64::from(current);
        Ok(current)
    }
}

/// Native currency, base currency, total and base total of a ledger.
type Totals = (String, String, i64, Option<i64>);

fn document_totals((currency, posting): (String, StoredPosting)) -> Totals {
    (
        currency,
        posting.base_currency,
        posting.total_minor,
        Some(posting.base_total_minor),
    )
}

fn cash_totals(row: StoredCash) -> Totals {
    let total = row.gross_minor.or(row.observed_net_minor);
    (
        row.currency,
        row.base_currency,
        total.expect("a movement has an amount"),
        row.base_gross_minor,
    )
}

impl LedgerTx for FakeTx {
    fn ledger(&mut self, owner: LedgerRef) -> Result<Option<StoredLedger>> {
        let posted = match owner {
            LedgerRef::Invoice(id) => self
                .invoice(id)?
                .and_then(|row| row.posting.map(|posting| (row.currency, posting)))
                .map(document_totals),
            LedgerRef::CreditNote(id) => self
                .credit_note(id)?
                .and_then(|row| row.posting.map(|posting| (row.currency, posting)))
                .map(document_totals),
            LedgerRef::Payment(id) => self.cash_of(CashRef::Payment(id)).map(cash_totals),
            LedgerRef::Refund(id) => self.cash_of(CashRef::Refund(id)).map(cash_totals),
        };
        let Some((currency, base_currency, total_minor, base_total_minor)) = posted else {
            return Ok(None);
        };
        let mut legs = Vec::new();
        for settlement in &self.data.settlements {
            for leg in settlement.legs.iter().filter(|leg| leg.record == owner) {
                let reversal = self
                    .data
                    .reversals
                    .iter()
                    .find(|reversal| reversal.settlement == settlement.id);
                let adjustments = self.data.adjustments.iter().filter(|row| row.leg == leg.id);
                legs.push(StoredLedgerLeg {
                    leg: leg.clone(),
                    settlement: settlement.id,
                    kind: settlement.kind.clone(),
                    effective_on: settlement.effective_on,
                    reversal: reversal.cloned(),
                    adjustments: adjustments.cloned().collect(),
                });
            }
        }
        legs.sort_by_key(|leg| leg.leg.seq);
        Ok(Some(StoredLedger {
            owner,
            currency,
            base_currency,
            total_minor,
            base_total_minor,
            legs,
        }))
    }
    fn settlement(&mut self, id: SettlementId) -> Result<Option<StoredSettlement>> {
        Ok(self
            .data
            .settlements
            .iter()
            .find(|row| row.id == id)
            .cloned())
    }
    fn next_seq(&mut self, owner: LedgerRef) -> Result<i64> {
        let legs = self.data.settlements.iter().flat_map(|row| &row.legs);
        let last = legs
            .filter(|leg| leg.record == owner)
            .map(|leg| leg.seq)
            .max();
        Ok(last.unwrap_or(0) + 1)
    }
    fn insert_settlement(&mut self, settlement: &StoredSettlement) -> Result<()> {
        self.call("insert_settlement");
        for leg in &settlement.legs {
            match leg.record {
                LedgerRef::Invoice(id) => self.invoice_row(id)?.ledger_seq = leg.seq,
                LedgerRef::CreditNote(id) => self.credit_row(id)?.ledger_seq = leg.seq,
                LedgerRef::Payment(id) => {
                    self.cash_row(CashRef::Payment(id))?.ledger_seq = leg.seq;
                }
                LedgerRef::Refund(id) => {
                    self.cash_row(CashRef::Refund(id))?.ledger_seq = leg.seq;
                }
            }
        }
        self.data.settlements.push(settlement.clone());
        Ok(())
    }
    fn insert_reversal(&mut self, reversal: &StoredReversal) -> Result<()> {
        self.call("insert_reversal");
        self.data.reversals.push(reversal.clone());
        Ok(())
    }
    fn insert_share_adjustments(&mut self, rows: &[StoredShareAdjustment]) -> Result<()> {
        self.data.adjustments.extend_from_slice(rows);
        Ok(())
    }
}

impl NumberingTx for FakeTx {
    fn active_sequence(
        &mut self,
        kind: DocumentKind,
        client: Option<ClientId>,
    ) -> Result<Option<StoredSequence>> {
        let found = self.data.sequences.iter().find(|row| {
            row.kind == wl_domain::CodeSet::code(kind)
                && row.client == client
                && row.archived_at.is_none()
        });
        Ok(found.cloned())
    }
    fn sequences(&mut self) -> Result<Vec<StoredSequence>> {
        Ok(self.data.sequences.clone())
    }
    fn insert_sequence(&mut self, sequence: &StoredSequence) -> Result<()> {
        self.call("insert_sequence");
        self.data.sequences.push(sequence.clone());
        Ok(())
    }
    fn update_sequence(&mut self, sequence: &StoredSequence) -> Result<()> {
        self.call("update_sequence");
        let row = self
            .data
            .sequences
            .iter_mut()
            .find(|row| row.id == sequence.id);
        *row.ok_or(BackendError::Storage)? = sequence.clone();
        Ok(())
    }
    fn counter(&mut self, id: NumberingId, period: &str) -> Result<Option<StoredCounter>> {
        let found = self
            .data
            .counters
            .iter()
            .find(|row| row.sequence == id && row.period == period);
        Ok(found.cloned())
    }
    fn take_number(&mut self, id: NumberingId, period: &str) -> Result<u64> {
        let value = self.counter(id, period)?.map_or(1, |row| row.next_value);
        self.set_counter(id, period, value + 1)?;
        Ok(value)
    }
    fn set_counter(&mut self, id: NumberingId, period: &str, next_value: u64) -> Result<()> {
        self.call("set_counter");
        self.data
            .counters
            .retain(|row| row.sequence != id || row.period != period);
        self.data.counters.push(StoredCounter {
            sequence: id,
            period: period.to_owned(),
            next_value,
            revision: 0,
        });
        Ok(())
    }
    fn max_used(&mut self, id: NumberingId, period: &str) -> Result<Option<u64>> {
        let used = self
            .data
            .numbers
            .iter()
            .filter(|row| row.sequence == Some(id) && row.period.as_deref() == Some(period));
        Ok(used.filter_map(|row| row.value).max())
    }
    fn number_taken(&mut self, kind: DocumentKind, number: &str) -> Result<bool> {
        Ok(self
            .data
            .numbers
            .iter()
            .any(|row| row.kind == wl_domain::CodeSet::code(kind) && row.number == number))
    }
    fn code_exists(&mut self, text: &str) -> Result<bool> {
        let mut codes = self.data.jobs.iter().map(|job| job.code.as_str());
        Ok(codes.any(|code| code == text))
    }
    fn insert_document_number(&mut self, number: &StoredDocumentNumber) -> Result<()> {
        self.call("insert_document_number");
        self.data.numbers.push(number.clone());
        Ok(())
    }
}

impl RateTx for FakeTx {
    fn insert_snapshot(&mut self, snapshot: &StoredRateSnapshot) -> Result<()> {
        self.call("insert_snapshot");
        self.data.snapshots.push(snapshot.clone());
        Ok(())
    }
    fn snapshot(&mut self, id: RecordId) -> Result<Option<StoredRateSnapshot>> {
        Ok(self.data.snapshots.iter().find(|row| row.id == id).cloned())
    }
    fn rate(&mut self, id: ExchangeRateId) -> Result<Option<StoredRate>> {
        Ok(self.data.rates.iter().find(|row| row.id == id).cloned())
    }
    fn list_rates(
        &mut self,
        filter: &RateQuery,
        after: Option<&Keyset>,
        limit: u16,
    ) -> Result<Vec<StoredRate>> {
        let rows = self.data.rates.iter().filter(|row| {
            let wanted = filter.currency.as_ref();
            wanted.is_none_or(|currency| row.currency == *currency)
        });
        Ok(page(
            rows.cloned(),
            |row| (row.created_at, row.id.0),
            after,
            limit,
        ))
    }
    fn latest_rate(
        &mut self,
        currency: &str,
        base_currency: &str,
        on_or_before: CivilDate,
    ) -> Result<Option<StoredRate>> {
        let active = self.data.rates.iter().filter(|row| {
            row.currency == currency
                && row.base_currency == base_currency
                && row.superseded_at.is_none()
                && row.rate_on <= on_or_before
        });
        Ok(active.max_by_key(|row| row.rate_on).cloned())
    }
    fn insert_rate(&mut self, rate: &StoredRate) -> Result<()> {
        self.call("insert_rate");
        let taken = self.latest_rate(&rate.currency, &rate.base_currency, rate.rate_on)?;
        require(taken.is_none_or(|row| row.rate_on != rate.rate_on))?;
        self.data.rates.push(rate.clone());
        Ok(())
    }
    fn mark_superseded(
        &mut self,
        id: ExchangeRateId,
        _: ExchangeRateId,
        at: UtcTimestamp,
    ) -> Result<bool> {
        self.call("mark_superseded");
        let row = self.data.rates.iter_mut().find(|row| row.id == id);
        let row = row.ok_or(BackendError::Storage)?;
        let active = row.superseded_at.is_none();
        row.superseded_at = Some(at);
        row.revision += i64::from(active);
        Ok(active)
    }
}

/// A document with its client, status, issue date and void date.
type Dated = (
    ClientId,
    String,
    Option<CivilDate>,
    Option<CivilDate>,
    StoredDocument,
);

impl FakeTx {
    /// The invoices, then the credit notes, that `keep` selects.
    fn documents(
        &self,
        client: Option<ClientId>,
        keep: impl Fn(&str, CivilDate, Option<CivilDate>) -> bool,
    ) -> Vec<StoredDocument> {
        let invoices = self.data.invoices.iter().map(|row| -> Dated {
            let issued = row.posting.as_ref().map(|posting| posting.issue_on);
            let voided = row.void.as_ref().map(|void| void.voided_on);
            let document = StoredDocument::Invoice(Box::new(row.clone()));
            (row.client, row.status.clone(), issued, voided, document)
        });
        let notes = self.data.credits.iter().map(|row| -> Dated {
            let issued = row.posting.as_ref().map(|posting| posting.issue_on);
            let voided = row.void.as_ref().map(|void| void.voided_on);
            let document = StoredDocument::CreditNote(Box::new(row.clone()));
            (row.client, row.status.clone(), issued, voided, document)
        });
        invoices
            .chain(notes)
            .filter(|(owner, status, issued, voided, _)| {
                client.is_none_or(|client| *owner == client)
                    && issued.is_some_and(|issued| keep(status, issued, *voided))
            })
            .map(|row| row.4)
            .collect()
    }
}

impl FinanceReportTx for FakeTx {
    fn documents_in(
        &mut self,
        from: CivilDate,
        to: CivilDate,
        client: Option<ClientId>,
    ) -> Result<Vec<StoredDocument>> {
        Ok(self.documents(client, |_, issued, _| from <= issued && issued <= to))
    }
    fn movements_in(
        &mut self,
        from: CivilDate,
        to: CivilDate,
        client: Option<ClientId>,
    ) -> Result<Vec<StoredCash>> {
        let within = |date: CivilDate| from <= date && date <= to;
        let data = &self.data;
        let rows = data.payments.iter().chain(&data.refunds);
        Ok(rows
            .filter(|row| client.is_none_or(|client| row.client == client))
            .filter(|row| {
                let movement = row.movement;
                within(row.date)
                    || data
                        .fees
                        .iter()
                        .any(|fee| fee.movement == movement && within(fee.fee_on))
                    || data
                        .cash_reversals
                        .iter()
                        .any(|gone| gone.movement == movement && within(gone.effective_on))
            })
            .cloned()
            .collect())
    }
    fn settlement_rows_in(
        &mut self,
        from: CivilDate,
        to: CivilDate,
        client: Option<ClientId>,
    ) -> Result<Vec<StoredSettlementRow>> {
        let within = |date: CivilDate| from <= date && date <= to;
        let data = &self.data;
        let wanted = |row: &&StoredSettlement| client.is_none_or(|client| row.client == client);
        let postings = data
            .settlements
            .iter()
            .filter(wanted)
            .filter(|row| within(row.effective_on))
            .map(|row| StoredSettlementRow::Posting(row.clone()));
        let reversals = data
            .reversals
            .iter()
            .filter(|row| within(row.effective_on))
            .filter_map(|reversal| {
                let mut settlements = data.settlements.iter().filter(wanted);
                let of = settlements.find(|row| row.id == reversal.settlement)?;
                Some(StoredSettlementRow::Reversal {
                    reversal: reversal.clone(),
                    of: of.clone(),
                })
            });
        let adjustments = data
            .adjustments
            .iter()
            .filter(|row| within(row.effective_on))
            .filter_map(|adjustment| {
                let mut settlements = data.settlements.iter().filter(wanted);
                let of =
                    settlements.find(|row| row.legs.iter().any(|leg| leg.id == adjustment.leg))?;
                Some(StoredSettlementRow::Adjustment {
                    adjustment: adjustment.clone(),
                    of: of.clone(),
                })
            });
        Ok(postings.chain(reversals).chain(adjustments).collect())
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
        let rows = self.settlement_rows_in(from, to, client)?;
        let mut found = BTreeSet::new();
        for row in &rows {
            match row {
                StoredSettlementRow::Posting(of) if of.difference_kind == kind => {
                    found.insert(DifferencePosition {
                        effective_on: of.effective_on,
                        audit_seq: of.audit_seq,
                        settlement: of.id,
                        reversal: None,
                    });
                }
                StoredSettlementRow::Adjustment { adjustment, of }
                    if of.difference_kind == kind
                        && adjustment.difference_delta_minor.is_some() =>
                {
                    found.insert(DifferencePosition {
                        effective_on: adjustment.effective_on,
                        audit_seq: adjustment.audit_seq,
                        settlement: of.id,
                        reversal: Some(adjustment.reversal),
                    });
                }
                _ => {}
            }
        }
        Ok(found
            .into_iter()
            .filter(|at| after.is_none_or(|last| at > last))
            .take(limit.into())
            .collect())
    }
    fn difference_rows(&mut self, at: &DifferencePosition) -> Result<Vec<StoredSettlementRow>> {
        let (first, last) = (
            CivilDate::parse("0001-01-01"),
            CivilDate::parse("9999-12-31"),
        );
        let rows = self.settlement_rows_in(first.unwrap(), last.unwrap(), None)?;
        Ok(rows
            .into_iter()
            .filter(|row| match (row, at.reversal) {
                (StoredSettlementRow::Posting(of), None) => of.id == at.settlement,
                (StoredSettlementRow::Reversal { reversal, .. }, Some(id)) => reversal.id == id,
                (StoredSettlementRow::Adjustment { adjustment, of }, Some(id)) => {
                    adjustment.reversal == id && of.id == at.settlement
                }
                _ => false,
            })
            .collect())
    }
    fn open_documents(
        &mut self,
        as_of: CivilDate,
        client: Option<ClientId>,
    ) -> Result<Vec<StoredDocument>> {
        Ok(self.documents(client, |status, issued, voided| {
            issued <= as_of && (status == "issued" || voided.is_some_and(|voided| voided > as_of))
        }))
    }
}

impl FakeTx {
    fn batch_row(&mut self, id: BatchId) -> Result<&mut StoredBatch> {
        self.data
            .batches
            .iter_mut()
            .find(|batch| batch.run.id == id)
            .ok_or(BackendError::Storage)
    }
}

impl BatchTx for FakeTx {
    fn insert_run(&mut self, run: &StoredBatchRun) -> Result<()> {
        self.call("insert_run");
        self.data.batches.push(StoredBatch {
            run: run.clone(),
            items: Vec::new(),
        });
        Ok(())
    }
    fn insert_items(&mut self, items: &[StoredBatchItem]) -> Result<()> {
        self.call("insert_items");
        for item in items {
            self.batch_row(item.run)?.items.push(item.clone());
        }
        Ok(())
    }
    fn run(&mut self, id: BatchId) -> Result<Option<StoredBatch>> {
        Ok(self
            .data
            .batches
            .iter()
            .find(|batch| batch.run.id == id)
            .cloned())
    }
    fn pending_items(&mut self, id: BatchId) -> Result<Vec<StoredBatchItem>> {
        let items = self.batch_row(id)?.items.iter();
        Ok(items
            .filter(|item| item.status == "pending")
            .cloned()
            .collect())
    }
    fn mark_item(&mut self, item: &StoredBatchItem) -> Result<()> {
        self.call("mark_item");
        let mut items = self.batch_row(item.run)?.items.iter_mut();
        let row = items.find(|row| row.position == item.position);
        *row.ok_or(BackendError::Storage)? = item.clone();
        Ok(())
    }
    fn finish_run(&mut self, id: BatchId, at: UtcTimestamp) -> Result<()> {
        self.call("finish_run");
        let run = &mut self.batch_row(id)?.run;
        run.status = "finished".to_owned();
        run.finished_at = Some(at);
        run.revision += 1;
        Ok(())
    }
}

impl LegacyFinanceTx for FakeTx {
    fn legacy_invoice(&mut self, id: LegacyInvoiceId) -> Result<Option<StoredLegacyInvoice>> {
        Ok(self
            .data
            .legacy_invoices
            .iter()
            .find(|row| row.id == id)
            .cloned())
    }
    fn legacy_lines(&mut self, id: LegacyInvoiceId) -> Result<Vec<StoredLegacyLine>> {
        let lines = self.data.legacy_lines.iter().filter(|row| row.0 == id);
        Ok(lines.map(|row| row.1.clone()).collect())
    }
    fn legacy_allocations(&mut self, owner: LegacyOwner) -> Result<Vec<StoredLegacyAllocation>> {
        let rows = self.data.legacy_allocations.iter();
        Ok(rows
            .filter(|row| match owner {
                LegacyOwner::Invoice(id) => row.invoice == id,
                LegacyOwner::Payment(id) => row.payment == id,
            })
            .cloned()
            .collect())
    }
    fn legacy_payment(&mut self, id: LegacyPaymentId) -> Result<Option<StoredLegacyPayment>> {
        let mut rows = self.data.legacy_payments.iter();
        Ok(rows.find(|row| row.id == id).cloned())
    }
    fn list_legacy_invoices(
        &mut self,
        client: Option<ClientId>,
        after: Option<&Keyset>,
        limit: u16,
    ) -> Result<Vec<StoredLegacyInvoice>> {
        let rows = self.data.legacy_invoices.iter();
        let rows = rows.filter(|row| client.is_none_or(|client| row.client == client));
        Ok(page(
            rows.cloned(),
            |row| (row.created_at, row.id.0),
            after,
            limit,
        ))
    }
    fn list_legacy_payments(
        &mut self,
        client: Option<ClientId>,
        after: Option<&Keyset>,
        limit: u16,
    ) -> Result<Vec<StoredLegacyPayment>> {
        let rows = self.data.legacy_payments.iter();
        let rows = rows.filter(|row| client.is_none_or(|client| row.client == client));
        Ok(page(
            rows.cloned(),
            |row| (row.created_at, row.id.0),
            after,
            limit,
        ))
    }
    fn legacy_billing(&mut self, job: JobId) -> Result<Vec<LegacyInvoiceId>> {
        let found = self.data.legacy_billing.iter().filter(|row| row.0 == job);
        Ok(found.map(|row| row.1).collect())
    }
    fn duplicate_billed_jobs(
        &mut self,
        _: Option<JobId>,
        _: u16,
    ) -> Result<Vec<(JobId, Vec<LegacyInvoiceId>)>> {
        unreachable!("no use case under test reaches it")
    }
}
