//! The use-case runner and the keyset cursor, against fake ports.
//!
//! The fake fingerprinter cannot see the content it is given: this crate has no
//! serializer. A change of content is therefore simulated by `World::digest`.

#[path = "support/no_documents.rs"]
mod no_documents;

use std::sync::{Arc, Mutex};
#[macro_use]
#[path = "support/unused_ports.rs"]
mod unused_ports;

use wl_application::query::{Keyset, decode_cursor, encode_cursor};
use wl_application::runner::{Audited, BatchCommand, BatchEntry, Ctx, PlanBody, UseCase};
use wl_application::work;
use wl_application::{
    AccessGate, AuditAction, AuditActor, AuditCategory, AuditEntry, AuditOutcome, AuditSeq,
    AuditSubject, BatchTx, BusinessStore, BusinessTx, ChannelOwner, CodeSeries, CrmTx,
    Fingerprinter, Grant, HeldLock, IdempotencyTx, InvoiceTx, IssueStamp, LegacyFinanceTx,
    LegacyOwner, LocalCalendar, LockKind, PartyRef, PricingRef, PricingTx, ProfileLock, QuoteTx,
    RatioRef, ReferenceTx, ServiceRef, SettingsTx, SpecialStatusRef, StatusOwner, StoredBatch,
    StoredBatchItem, StoredBatchRun, StoredChannel, StoredClient, StoredComponent, StoredContact,
    StoredConversion, StoredDemo, StoredHistoryEntry, StoredIdempotency, StoredInvoice,
    StoredInvoiceLine, StoredJob, StoredJobBilling, StoredJobPricing, StoredLegacyAllocation,
    StoredLegacyInvoice, StoredLegacyLine, StoredLegacyPayment, StoredMembershipChange,
    StoredNumberRef, StoredPosting, StoredPrice, StoredPriceKey, StoredProject, StoredQuote,
    StoredQuoteItem, StoredService, StoredServiceGroup, StoredSettings, StoredSpecialStatus,
    StoredUnit, StoredUnitRatio, UnitRef, VoidStamp, WorkTx,
};
use wl_backend_api::{
    BackendError, BatchId, BatchKind, BillableQuery, CapabilityClass, CatalogQuery, ClientId,
    ClientQuery, ContactId, ContactQuery, Cursor, DocumentTarget, Execution, FieldId,
    HistoryEntryId, HistoryQuery, IdempotencyKey, InvoiceId, InvoiceLineId, InvoiceQuery,
    ItemPricing, JobBilling, JobId, JobPatch, JobQuery, LegacyInvoiceId, LegacyPaymentId,
    Membership, OperationId, Outcome, Patch, Plan, PlanToken, PlannedRecord, PriceId, PriceQuery,
    PricingMode, ProjectId, ProjectQuery, QuoteId, QuoteQuery, RateChoice, RecordKind,
    RequestProblem, Result, RuleViolation, Serialize, ServiceGroupId, ServiceId, ServiceQuery,
    SpecialStatusId, UnitId, UnitRatioId, UserConfirmed,
};
use wl_domain::{ChannelKind, CivilDate, FixedClock, HumanCode, IdSource, RecordId, UtcTimestamp};

/// The sequence the fake gives every audit row.
const AUDIT_SEQ: i64 = 7;

/// What a commit makes durable.
#[derive(Clone, Default)]
struct Data {
    writes: i64,
    audits: Vec<AuditEntry>,
    keys: Vec<StoredIdempotency>,
    batch: Option<StoredBatch>,
}

#[derive(Default)]
struct World {
    log: Vec<&'static str>,
    committed: Data,
    deny: bool,
    fail_work: bool,
    fail_audit: bool,
    policy_revision: Option<i64>,
    epoch: u32,
    lineage: u8,
    revision: i64,
    digest: u64,
    job: Option<StoredJob>,
    billing: Billing,
    /// The batch item that breaks a rule.
    refused: Option<u32>,
    /// The batch item at which the storage fails.
    broken: Option<u32>,
}

/// What holds the job of the fake.
#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum Billing {
    #[default]
    None,
    Draft,
    Issued,
    Legacy,
}

#[derive(Clone, Default)]
struct Fake(Arc<Mutex<World>>);

impl Fake {
    fn with<T>(&self, change: impl FnOnce(&mut World) -> T) -> T {
        change(&mut self.0.lock().unwrap())
    }
    fn record(&self, event: &'static str) {
        self.with(|world| world.log.push(event));
    }
    fn take_log(&self) -> Vec<&'static str> {
        self.with(|world| std::mem::take(&mut world.log))
    }
    fn committed(&self) -> Data {
        self.with(|world| world.committed.clone())
    }
    fn runner(&self, actor: AuditActor) -> UseCase<Fake, Fake, Fake, Fake> {
        UseCase::new(
            self.clone(),
            self.clone(),
            self.clone(),
            self.clone(),
            Box::new(FixedClock::new(now())),
            Box::new(self.clone()),
            Box::new(self.clone()),
            actor,
        )
    }
}

fn now() -> UtcTimestamp {
    UtcTimestamp::parse_rfc3339("2026-12-12T10:00:00.000Z").unwrap()
}

fn id(byte: u8) -> RecordId {
    RecordId::from_bytes([byte; 16])
}

struct FakeTx {
    fake: Fake,
    staged: Data,
}

no_documents::no_document_store!(FakeTx);

impl BusinessTx for FakeTx {
    fn epoch(&mut self) -> Result<u32> {
        Ok(self.fake.with(|world| world.epoch))
    }
    fn demo(&mut self) -> Result<StoredDemo> {
        unreachable!("no runner path reads the demo row")
    }
    fn store_demo(&mut self, _: StoredDemo) -> Result<()> {
        self.staged.writes += 1;
        Ok(())
    }
    fn allocate_code(
        &mut self,
        series: CodeSeries,
        _: UtcTimestamp,
        _: AuditActor,
    ) -> Result<HumanCode> {
        assert_eq!(series, CodeSeries::Batch);
        Ok(HumanCode::parse("BT-000001").unwrap())
    }
    fn append_audit(&mut self, entry: AuditEntry) -> Result<AuditSeq> {
        self.fake.record("audit");
        if self.fake.with(|world| world.fail_audit) {
            return Err(BackendError::DiskFull);
        }
        self.staged.audits.push(entry);
        Ok(AuditSeq(AUDIT_SEQ))
    }
}

/// The ports the runner never reaches, apart from the items given first.
macro_rules! unused {
    ($port:ident { $($real:item)* } $(fn $name:ident($($argument:ty),*) -> $output:ty;)*) => {
        impl $port for FakeTx {
            $($real)*
            $(fn $name(&mut self, $(_: $argument),*) -> Result<$output> {
                unreachable!("the runner does not reach this port")
            })*
        }
    };
}

unused! { ReferenceTx {
        fn lineage_id(&mut self) -> Result<RecordId> {
            Ok(id(self.fake.with(|world| world.lineage)))
        }
    }
    fn party(ClientId) -> Option<PartyRef>;
    fn contact_owner(ContactId) -> Option<(ClientId, bool)>;
    fn project_owner(ProjectId) -> Option<(ClientId, String)>;
    fn service_ref(ServiceId) -> Option<ServiceRef>;
    fn unit_ref(UnitId) -> Option<UnitRef>;
    fn ratio_ref(UnitRatioId) -> Option<RatioRef>;
    fn special_status_ref(SpecialStatusId) -> Option<SpecialStatusRef>;
}

unused! { IdempotencyTx {
        fn idempotency(
            &mut self,
            actor: AuditActor,
            operation: OperationId,
            key: &IdempotencyKey,
        ) -> Result<Option<StoredIdempotency>> {
            self.fake.record("lookup");
            let found = self.staged.keys.iter().find(|stored| {
                stored.actor == actor && stored.operation == operation && &stored.key == key
            });
            Ok(found.cloned())
        }
        fn insert_idempotency(&mut self, record: &StoredIdempotency) -> Result<()> {
            self.staged.keys.push(record.clone());
            Ok(())
        }
    }
}

unused! { CrmTx {}
    fn client(ClientId) -> Option<StoredClient>;
    fn list_clients(&ClientQuery, Option<&Keyset>, u16) -> Vec<StoredClient>;
    fn insert_client(&StoredClient) -> ();
    fn update_client(&StoredClient) -> ();
    fn contact(ContactId) -> Option<StoredContact>;
    fn list_contacts(&ContactQuery, Option<&Keyset>, u16) -> Vec<StoredContact>;
    fn insert_contact(&StoredContact) -> ();
    fn update_contact(&StoredContact) -> ();
    fn history_entry(HistoryEntryId) -> Option<StoredHistoryEntry>;
    fn list_history(&HistoryQuery, Option<&Keyset>, u16) -> Vec<StoredHistoryEntry>;
    fn insert_history_entry(&StoredHistoryEntry) -> ();
    fn update_history_entry(&StoredHistoryEntry) -> ();
    fn channels(ChannelOwner, ChannelKind) -> Vec<StoredChannel>;
    fn replace_channels(ChannelOwner, ChannelKind, &[StoredChannel]) -> ();
    fn categories(ClientId) -> Vec<String>;
    fn replace_categories(ClientId, &[String]) -> ();
}

unused! { PricingTx {}
    fn service_group(ServiceGroupId) -> Option<StoredServiceGroup>;
    fn list_service_groups(&CatalogQuery, Option<&Keyset>, u16) -> Vec<StoredServiceGroup>;
    fn insert_service_group(&StoredServiceGroup) -> ();
    fn update_service_group(&StoredServiceGroup) -> ();
    fn group_ancestors(ServiceGroupId) -> Vec<StoredServiceGroup>;
    fn service(ServiceId) -> Option<StoredService>;
    fn list_services(&ServiceQuery, Option<&Keyset>, u16) -> Vec<StoredService>;
    fn insert_service(&StoredService) -> ();
    fn update_service(&StoredService) -> ();
    fn unit(UnitId) -> Option<StoredUnit>;
    fn list_units(&CatalogQuery, Option<&Keyset>, u16) -> Vec<StoredUnit>;
    fn insert_unit(&StoredUnit) -> ();
    fn update_unit(&StoredUnit) -> ();
    fn unit_ratio(UnitRatioId) -> Option<StoredUnitRatio>;
    fn list_unit_ratios(&CatalogQuery, Option<&Keyset>, u16) -> Vec<StoredUnitRatio>;
    fn insert_unit_ratio(&StoredUnitRatio) -> ();
    fn update_unit_ratio(&StoredUnitRatio) -> ();
    fn active_ratio(UnitId, UnitId) -> Option<StoredUnitRatio>;
    fn price(PriceId) -> Option<StoredPrice>;
    fn list_prices(&PriceQuery, Option<&Keyset>, u16) -> Vec<StoredPrice>;
    fn insert_price(&StoredPrice) -> ();
    fn update_price(&StoredPrice) -> ();
    fn active_price(&StoredPriceKey) -> Option<StoredPrice>;
    fn open_items_referencing(PricingRef) -> u32;
}

unused! { WorkTx {
        fn job(&mut self, _: JobId) -> Result<Option<StoredJob>> {
            Ok(self.fake.with(|world| world.job.clone()))
        }
        fn update_job(&mut self, job: &StoredJob) -> Result<()> {
            self.staged.writes += 1;
            self.fake.with(|world| world.job = Some(job.clone()));
            Ok(())
        }
        fn special_statuses_of(&mut self, _: StatusOwner) -> Result<Vec<SpecialStatusId>> {
            Ok(Vec::new())
        }
    }
    fn project(ProjectId) -> Option<StoredProject>;
    fn list_projects(&ProjectQuery, Option<&Keyset>, u16) -> Vec<StoredProject>;
    fn insert_project(&StoredProject) -> ();
    fn update_project(&StoredProject) -> ();
    fn count_projects() -> u64;
    fn list_jobs(&JobQuery, Option<&Keyset>, u16) -> Vec<StoredJob>;
    fn list_jobs_sorted(&JobQuery, Option<&wl_application::query::ListAfter>, u16) -> wl_application::query::Listing<StoredJob>;
    fn insert_job(&StoredJob) -> ();
    fn count_jobs() -> u64;
    fn insert_membership_change(&StoredMembershipChange) -> ();
    fn special_status(SpecialStatusId) -> Option<StoredSpecialStatus>;
    fn list_special_statuses(&CatalogQuery, Option<&Keyset>, u16) -> Vec<StoredSpecialStatus>;
    fn insert_special_status(&StoredSpecialStatus) -> ();
    fn update_special_status(&StoredSpecialStatus) -> ();
    fn replace_special_statuses(StatusOwner, &[SpecialStatusId]) -> ();
}

unused! { QuoteTx {}
    fn quote(QuoteId) -> Option<StoredQuote>;
    fn list_quotes(&QuoteQuery, Option<&Keyset>, u16) -> Vec<StoredQuote>;
    fn insert_quote(&StoredQuote) -> ();
    fn update_quote(&StoredQuote) -> ();
    fn items(QuoteId) -> Vec<StoredQuoteItem>;
    fn replace_items(QuoteId, &[StoredQuoteItem]) -> ();
    fn mark_converted(QuoteId, &StoredConversion) -> bool;
    fn converted_jobs(QuoteId) -> Vec<JobId>;
}

unused! { SettingsTx {
        fn business_settings(&mut self) -> Result<StoredSettings> {
            Ok(StoredSettings {
                workflow_mode: "mixed".to_owned(),
                default_currency: "EUR".to_owned(),
                revision: 0,
            })
        }
    }
    fn update_business_settings(&StoredSettings) -> ();
}

unused! { InvoiceTx {
        fn job_billing(&mut self, job: JobId) -> Result<Option<StoredJobBilling>> {
            let billing = self.fake.with(|world| world.billing);
            Ok(matches!(billing, Billing::Draft | Billing::Issued).then(|| StoredJobBilling {
                job,
                invoice: InvoiceId(id(20)),
                line: InvoiceLineId(id(21)),
                since: now(),
            }))
        }
        fn invoice(&mut self, invoice: InvoiceId) -> Result<Option<StoredInvoice>> {
            let issued = self.fake.with(|world| world.billing) == Billing::Issued;
            Ok(Some(stored_invoice(invoice, issued)))
        }
    }
    fn invoice_lines(InvoiceId) -> Vec<StoredInvoiceLine>;
    fn components(DocumentTarget) -> Vec<StoredComponent>;
    fn list_invoices(&InvoiceQuery, Option<&Keyset>, u16) -> Vec<StoredInvoice>;
    fn list_invoices_sorted(&InvoiceQuery, Option<&wl_application::query::ListAfter>, u16) -> wl_application::query::Listing<wl_application::finance::ListedInvoice>;
    fn insert_invoice_draft(&StoredInvoice) -> ();
    fn replace_draft_lines(InvoiceId, &[StoredInvoiceLine]) -> ();
    fn replace_components(DocumentTarget, &[StoredComponent]) -> ();
    fn update_draft_header(&StoredInvoice) -> ();
    fn delete_draft(InvoiceId) -> ();
    fn mark_issued(&IssueStamp) -> bool;
    fn mark_void(&VoidStamp) -> bool;
    fn bump_invoice(InvoiceId, i64) -> bool;
    fn insert_job_billing(&StoredJobBilling) -> ();
    fn delete_job_billing(JobId) -> ();
    fn billable_candidates(&BillableQuery, Option<&Keyset>, u16) -> Vec<StoredJob>;
    fn open_billable_candidates(&BillableQuery, Option<&Keyset>, u16) -> Vec<StoredJob>;
}

unused! { LegacyFinanceTx {
        fn legacy_billing(&mut self, _: JobId) -> Result<Vec<LegacyInvoiceId>> {
            let legacy = self.fake.with(|world| world.billing) == Billing::Legacy;
            Ok(legacy.then(|| LegacyInvoiceId(id(30))).into_iter().collect())
        }
        fn legacy_invoice(
            &mut self,
            invoice: LegacyInvoiceId,
        ) -> Result<Option<StoredLegacyInvoice>> {
            Ok(Some(legacy_invoice(invoice)))
        }
    }
    fn legacy_lines(LegacyInvoiceId) -> Vec<StoredLegacyLine>;
    fn legacy_allocations(LegacyOwner) -> Vec<StoredLegacyAllocation>;
    fn legacy_payment(LegacyPaymentId) -> Option<StoredLegacyPayment>;
    fn list_legacy_invoices(Option<ClientId>, Option<&Keyset>, u16) -> Vec<StoredLegacyInvoice>;
    fn list_legacy_payments(Option<ClientId>, Option<&Keyset>, u16) -> Vec<StoredLegacyPayment>;
    fn duplicate_billed_jobs(Option<JobId>, u16) -> Vec<(JobId, Vec<LegacyInvoiceId>)>;
}

/// One run at most, with the write-once rules of the repository.
impl BatchTx for FakeTx {
    fn insert_run(&mut self, run: &StoredBatchRun) -> Result<()> {
        assert!(self.staged.batch.is_none(), "a second run");
        self.staged.batch = Some(StoredBatch {
            run: run.clone(),
            items: Vec::new(),
        });
        Ok(())
    }
    fn insert_items(&mut self, items: &[StoredBatchItem]) -> Result<()> {
        let batch = self.staged.batch.as_mut().unwrap();
        batch.items.extend_from_slice(items);
        Ok(())
    }
    fn run(&mut self, id: BatchId) -> Result<Option<StoredBatch>> {
        Ok(self.staged.batch.clone().filter(|batch| batch.run.id == id))
    }
    fn pending_items(&mut self, id: BatchId) -> Result<Vec<StoredBatchItem>> {
        let items = self.run(id)?.map(|batch| batch.items).unwrap_or_default();
        Ok(items
            .into_iter()
            .filter(|item| item.status == "pending")
            .collect())
    }
    fn mark_item(&mut self, item: &StoredBatchItem) -> Result<()> {
        let batch = self.staged.batch.as_mut().unwrap();
        let stored = batch
            .items
            .iter_mut()
            .find(|stored| stored.position == item.position && stored.status == "pending")
            .ok_or(BackendError::Conflict)?;
        *stored = item.clone();
        Ok(())
    }
    fn finish_run(&mut self, _: BatchId, at: UtcTimestamp) -> Result<()> {
        let run = &mut self.staged.batch.as_mut().unwrap().run;
        if run.status != "running" {
            return Err(BackendError::Conflict);
        }
        run.status = "finished".to_owned();
        run.finished_at = Some(at);
        Ok(())
    }
}

fn stored_invoice(invoice: InvoiceId, issued: bool) -> StoredInvoice {
    let posting = issued.then(|| StoredPosting {
        number: StoredNumberRef {
            id: id(22),
            text: "2027-0001".to_owned(),
        },
        issue_on: day("2027-01-10"),
        issued_at: now(),
        scale: 2,
        base_currency: "EUR".to_owned(),
        base_scale: 2,
        fx_snapshot: None,
        lines_total_minor: 100,
        net_minor: 100,
        tax_basis_minor: 100,
        tax_total_minor: 0,
        total_minor: 100,
        base_total_minor: 100,
        calc_policy: "v1".to_owned(),
    });
    StoredInvoice {
        id: invoice,
        code: HumanCode::parse("IV-000001").unwrap(),
        client: ClientId(id(1)),
        status: if issued { "issued" } else { "draft" }.to_owned(),
        currency: "EUR".to_owned(),
        corrects: None,
        notes: None,
        due_on: None,
        posting,
        client_facts: None,
        void: None,
        ledger_seq: 0,
        credit_seq: 0,
        created_at: now(),
        revision: 0,
    }
}

fn legacy_invoice(invoice: LegacyInvoiceId) -> StoredLegacyInvoice {
    StoredLegacyInvoice {
        id: invoice,
        code: HumanCode::parse("IV-000002").unwrap(),
        client: ClientId(id(1)),
        status: "paid".to_owned(),
        currency: "EUR".to_owned(),
        issue_on: day("2026-01-10"),
        total_minor: 100,
        base_currency: "EUR".to_owned(),
        base_total_minor: 100,
        fx_rate: None,
        created_at: now(),
        revision: 0,
    }
}

fn day(text: &str) -> CivilDate {
    CivilDate::parse(text).unwrap()
}

impl BusinessStore for Fake {
    type Tx<'a> = FakeTx;

    fn read<T>(&self, work: impl FnOnce(&mut FakeTx) -> Result<T>) -> Result<T> {
        self.record("begin_read");
        work(&mut FakeTx {
            fake: self.clone(),
            staged: self.committed(),
        })
    }
    fn write<T>(&self, work: impl FnOnce(&mut FakeTx) -> Result<T>) -> Result<T> {
        self.record("begin");
        let mut tx = FakeTx {
            fake: self.clone(),
            staged: self.committed(),
        };
        let output = work(&mut tx)?;
        self.record("commit");
        self.with(|world| world.committed = tx.staged);
        Ok(output)
    }
}

struct Release(Fake);
impl Drop for Release {
    fn drop(&mut self) {
        self.0.record("release");
    }
}

impl ProfileLock for Fake {
    fn acquire(&self, kind: LockKind) -> Result<HeldLock> {
        assert_eq!(kind, LockKind::DatasetShared);
        self.record("lock");
        Ok(HeldLock::new(Release(self.clone())))
    }
}

impl AccessGate for Fake {
    fn guarded<T>(
        &self,
        _: OperationId,
        _: &[FieldId],
        action: impl FnOnce(Grant) -> Result<T>,
    ) -> Result<T> {
        self.record("gate");
        if self.with(|world| world.deny) {
            return Err(BackendError::AccessDenied);
        }
        action(Grant {
            policy_revision: self.with(|world| world.policy_revision),
        })
    }
}

impl Fingerprinter for Fake {
    fn of<T: Serialize + ?Sized>(&self, _: &T) -> Result<String> {
        Ok(format!("{:064x}", self.with(|world| world.digest)))
    }
}

/// Not the date of `now`, so only the injected calendar can answer it.
const LOCAL_TODAY: &str = "2027-03-01";

impl LocalCalendar for Fake {
    fn local_date(&self, at: UtcTimestamp) -> Result<CivilDate> {
        assert_eq!(at, now());
        CivilDate::parse(LOCAL_TODAY).map_err(|_| BackendError::InvalidValue)
    }
}

#[test]
fn an_operation_is_told_the_local_date_by_the_injected_calendar() {
    let fake = Fake::default();

    let today = fake
        .runner(AuditActor::Cli)
        .read(OperationId::ClientList, |_, ctx| Ok(ctx.today));

    assert_eq!(today, Ok(CivilDate::parse(LOCAL_TODAY).unwrap()));
}

unused_ledger_ports!(FakeTx);

impl IdSource for Fake {
    fn next_id(&self) -> RecordId {
        id(9)
    }
}

#[derive(Debug, PartialEq)]
struct Made {
    record: RecordId,
    detail: Option<&'static str>,
}

impl Audited for Made {
    fn subject(&self) -> AuditSubject {
        AuditSubject {
            kind: RecordKind::Client.code(),
            id: self.record,
        }
    }
    fn result_ids(&self) -> Vec<RecordId> {
        vec![self.record]
    }
    fn detail_code(&self) -> Option<&'static str> {
        self.detail
    }
}

fn create(tx: &mut FakeTx, ctx: &Ctx) -> Result<Made> {
    tx.fake.record("work");
    tx.store_demo(StoredDemo {
        value: 0,
        revision: 0,
    })?;
    if tx.fake.with(|world| world.fail_work) {
        return Err(BackendError::Storage);
    }
    Ok(Made {
        record: ctx.ids.next_id(),
        detail: None,
    })
}

fn replay(tx: &mut FakeTx, ids: &[RecordId]) -> Result<Made> {
    tx.fake.record("replay");
    Ok(Made {
        record: ids[0],
        detail: None,
    })
}

fn affected(tx: &mut FakeTx, _: &Ctx) -> Result<PlanBody> {
    tx.fake.record("plan");
    Ok(PlanBody {
        affected: vec![PlannedRecord {
            kind: RecordKind::Client,
            id: id(1),
            code: None,
            revision: tx.fake.with(|world| world.revision),
        }],
        consequences: Vec::new(),
        financial: None,
        provisional: Vec::new(),
    })
}

fn key(text: &str) -> IdempotencyKey {
    IdempotencyKey(text.to_owned())
}

fn archive(fake: &Fake, actor: AuditActor, execution: Execution) -> Result<Outcome<Made>> {
    fake.runner(actor).sensitive(
        OperationId::ClientArchive,
        &[],
        execution,
        &"payload",
        affected,
        create,
    )
}

fn keyed_create(fake: &Fake, key_text: &str) -> Result<Made> {
    fake.runner(AuditActor::Cli).write_keyed(
        OperationId::ClientCreate,
        &[],
        Some(&key(key_text)),
        &"payload",
        create,
        replay,
    )
}

fn keyed_confirm(fake: &Fake, execution: Execution) -> Result<Outcome<Made>> {
    fake.runner(AuditActor::Cli).sensitive_keyed(
        OperationId::UnitCreate,
        &[],
        Some(&key("k1")),
        execution,
        &"payload",
        affected,
        create,
        replay,
    )
}

fn planned(outcome: Result<Outcome<Made>>) -> Plan {
    match outcome.unwrap() {
        Outcome::Planned(plan) => plan,
        Outcome::Applied(made) => panic!("applied {made:?}"),
    }
}

fn token(fake: &Fake) -> PlanToken {
    let token = planned(archive(fake, AuditActor::Cli, Execution::DryRun)).token;
    fake.take_log();
    token
}

fn assert_nothing_committed(fake: &Fake) {
    let data = fake.committed();
    assert_eq!(data.writes, 0);
    assert!(data.audits.is_empty());
    assert!(data.keys.is_empty());
    assert!(data.batch.is_none());
}

#[test]
fn a_write_locks_gates_transacts_and_audits_in_order() {
    let fake = Fake::default();
    let made = fake
        .runner(AuditActor::Gui)
        .write(OperationId::ClientCreate, &[], create)
        .unwrap();

    assert_eq!(made.record, id(9));
    assert_eq!(
        fake.take_log(),
        [
            "lock", "gate", "begin", "work", "audit", "commit", "release"
        ]
    );
    assert_eq!(
        fake.committed().audits,
        [AuditEntry {
            occurred_at: now(),
            actor: AuditActor::Gui,
            action: AuditAction::Business(OperationId::ClientCreate),
            subject: Some(made.subject()),
            outcome: AuditOutcome::Succeeded,
            detail_code: None,
        }]
    );
}

#[test]
fn a_result_names_its_own_audit_detail() {
    let fake = Fake::default();
    fake.runner(AuditActor::Gui)
        .write(OperationId::JobReassign, &[], |_, _| {
            Ok(Made {
                record: id(2),
                detail: Some("move"),
            })
        })
        .unwrap();

    assert_eq!(fake.committed().audits[0].detail_code, Some("move"));
}

fn recorded_create(fake: &Fake, outcome: Result<()>) -> Result<Made> {
    fake.runner(AuditActor::Gui).write_recorded(
        OperationId::JobReassign,
        &[],
        create,
        |tx, _, made, seq| {
            assert_eq!((made.record, seq), (id(9), AuditSeq(AUDIT_SEQ)));
            tx.fake.record("record");
            tx.staged.writes += 1;
            outcome
        },
    )
}

#[test]
fn a_recorded_write_names_its_audit_row_in_the_same_transaction() {
    let fake = Fake::default();

    recorded_create(&fake, Ok(())).unwrap();

    assert_eq!(
        fake.take_log(),
        [
            "lock", "gate", "begin", "work", "audit", "record", "commit", "release"
        ]
    );
    assert_eq!(fake.committed().audits.len(), 1);
    assert_eq!(fake.committed().writes, 2);
}

#[test]
fn a_failing_record_commits_neither_the_work_nor_the_audit_row() {
    let fake = Fake::default();

    assert_eq!(
        recorded_create(&fake, Err(BackendError::DiskFull)),
        Err(BackendError::DiskFull)
    );
    assert_nothing_committed(&fake);
}

#[test]
fn a_read_runs_in_a_read_transaction_without_audit() {
    let fake = Fake::default();
    let epoch = fake
        .runner(AuditActor::Cli)
        .read(OperationId::ClientList, |tx, ctx| {
            assert_eq!((ctx.actor, ctx.now), (AuditActor::Cli, now()));
            tx.epoch()
        });

    assert_eq!(epoch, Ok(0));
    assert_eq!(fake.take_log(), ["lock", "gate", "begin_read", "release"]);
    assert_nothing_committed(&fake);
}

#[test]
fn a_denying_gate_opens_no_transaction() {
    let fake = Fake::default();
    fake.with(|world| world.deny = true);
    let runner = fake.runner(AuditActor::Cli);
    let denied = Err(BackendError::AccessDenied);

    assert_eq!(runner.read(OperationId::ClientList, |_, _| Ok(())), denied);
    assert_eq!(
        runner.write(OperationId::ClientCreate, &[], create),
        Err(BackendError::AccessDenied)
    );
    assert_eq!(
        keyed_confirm(&fake, Execution::DryRun),
        Err(BackendError::AccessDenied)
    );
    assert_eq!(fake.take_log(), ["lock", "gate", "release"].repeat(3));
}

#[test]
fn failing_work_or_audit_commits_nothing() {
    for (fail_work, error) in [
        (true, BackendError::Storage),
        (false, BackendError::DiskFull),
    ] {
        let fake = Fake::default();
        fake.with(|world| (world.fail_work, world.fail_audit) = (fail_work, !fail_work));

        assert_eq!(keyed_create(&fake, "k1"), Err(error));
        assert!(!fake.take_log().contains(&"commit"));
        assert_nothing_committed(&fake);
    }
}

#[test]
fn unconfirmed_checks_the_records_then_requires_confirmation() {
    let fake = Fake::default();

    assert_eq!(
        archive(&fake, AuditActor::Cli, Execution::Unconfirmed),
        Err(BackendError::ConfirmationRequired)
    );
    assert_eq!(
        fake.take_log(),
        ["lock", "gate", "begin_read", "plan", "release"]
    );
    let missing = fake.runner(AuditActor::Cli).sensitive(
        OperationId::ClientArchive,
        &[],
        Execution::Unconfirmed,
        &(),
        |_, _| Err(BackendError::NotFound),
        create,
    );
    assert_eq!(missing, Err(BackendError::NotFound));
}

#[test]
fn a_dry_run_returns_the_plan_and_writes_nothing() {
    let fake = Fake::default();
    fake.with(|world| (world.revision, world.digest) = (4, 0xab));

    let plan = planned(archive(&fake, AuditActor::Cli, Execution::DryRun));

    assert_eq!(plan.operation, OperationId::ClientArchive);
    assert_eq!(plan.affected[0].revision, 4);
    assert_eq!(plan.token, PlanToken(format!("{:064x}", 0xab)));
    assert_eq!(
        fake.take_log(),
        ["lock", "gate", "begin_read", "plan", "release"]
    );
    assert_nothing_committed(&fake);
}

#[test]
fn a_confirmed_plan_is_recomputed_applied_and_audited_as_confirmed() {
    let fake = Fake::default();
    let shown = token(&fake);

    let outcome = archive(&fake, AuditActor::Cli, Execution::Confirm(shown));

    assert!(matches!(outcome, Ok(Outcome::Applied(_))));
    assert_eq!(
        fake.take_log(),
        [
            "lock", "gate", "begin", "plan", "work", "audit", "commit", "release"
        ]
    );
    assert_eq!(fake.committed().audits[0].detail_code, Some("confirmed"));
}

#[test]
fn a_token_that_no_longer_matches_is_stale() {
    let fake = Fake::default();
    let shown = token(&fake);
    fake.with(|world| world.digest += 1);

    assert_eq!(
        archive(&fake, AuditActor::Cli, Execution::Confirm(shown)),
        Err(BackendError::PlanStale)
    );
    assert_nothing_committed(&fake);
}

#[test]
fn only_the_owner_interface_confirms_without_a_token() {
    for actor in [AuditActor::Cli, AuditActor::Mcp, AuditActor::System] {
        let fake = Fake::default();
        let owner = Execution::Owner(UserConfirmed::by_owner());

        assert_eq!(
            archive(&fake, actor, owner),
            Err(BackendError::AccessDenied)
        );
        assert_eq!(fake.take_log(), ["lock", "gate", "release"]);
    }
    let fake = Fake::default();
    let owner = Execution::Owner(UserConfirmed::by_owner());

    assert!(matches!(
        archive(&fake, AuditActor::Gui, owner),
        Ok(Outcome::Applied(_))
    ));
    assert_eq!(fake.committed().audits[0].detail_code, Some("confirmed"));
}

#[test]
fn a_replay_calls_no_work_and_writes_no_audit() {
    let fake = Fake::default();
    let first = keyed_create(&fake, "k1").unwrap();
    fake.take_log();

    assert_eq!(keyed_create(&fake, "k1"), Ok(first));
    assert_eq!(
        fake.take_log(),
        [
            "lock", "gate", "begin", "lookup", "replay", "commit", "release"
        ]
    );
    let data = fake.committed();
    assert_eq!((data.writes, data.audits.len(), data.keys.len()), (1, 1, 1));
    assert_eq!(data.keys[0].result_ids, [id(9)]);
}

#[test]
fn a_reused_key_with_another_payload_is_refused() {
    let fake = Fake::default();
    keyed_create(&fake, "k1").unwrap();
    fake.with(|world| world.digest += 1);

    assert_eq!(
        keyed_create(&fake, "k1"),
        Err(BackendError::IdempotencyMismatch)
    );
    assert_eq!(fake.committed().writes, 1);
}

#[test]
fn a_retried_keyed_confirmation_replays_before_the_plan_is_recomputed() {
    let fake = Fake::default();
    let shown = planned(keyed_confirm(&fake, Execution::DryRun)).token;
    keyed_confirm(&fake, Execution::Confirm(shown.clone())).unwrap();
    fake.with(|world| world.revision += 1);
    fake.take_log();

    let retried = keyed_confirm(&fake, Execution::Confirm(shown));

    assert!(matches!(retried, Ok(Outcome::Applied(_))));
    assert_eq!(
        fake.take_log(),
        [
            "lock", "gate", "begin", "lookup", "replay", "commit", "release"
        ]
    );
    assert_eq!(fake.committed().audits.len(), 1);
}

#[test]
fn a_malformed_key_or_token_is_refused_before_any_transaction() {
    let fake = Fake::default();

    assert_eq!(
        keyed_create(&fake, "no spaces"),
        Err(BackendError::InvalidRequest(RequestProblem::IdempotencyKey))
    );
    assert_eq!(
        archive(
            &fake,
            AuditActor::Cli,
            Execution::Confirm(PlanToken("abc".to_owned()))
        ),
        Err(BackendError::InvalidRequest(RequestProblem::PlanToken))
    );
    assert_eq!(fake.take_log(), ["lock", "gate", "release"].repeat(2));
}

const BAD_CURSOR: BackendError = BackendError::InvalidRequest(RequestProblem::Cursor);

fn position(key: &str) -> Keyset {
    Keyset {
        key: key.to_owned(),
        id: id(0xfe),
    }
}

#[test]
fn a_cursor_round_trips_any_order_key_as_ascii() {
    for key in ["", "2026-12-12T10:00:00.000Z", "Società ~ 100% 翻訳\0\r\n"] {
        let cursor = encode_cursor(OperationId::ClientList, &position(key)).unwrap();

        assert_eq!(cursor.validate(), Ok(()), "{key}");
        assert_eq!(
            decode_cursor(OperationId::ClientList, &cursor),
            Ok(position(key))
        );
    }
}

#[test]
fn a_cursor_of_another_operation_is_refused() {
    let cursor = encode_cursor(OperationId::ClientList, &position("a")).unwrap();

    assert_eq!(
        decode_cursor(OperationId::JobList, &cursor),
        Err(BAD_CURSOR)
    );
}

#[test]
fn a_tampered_non_ascii_or_oversized_cursor_is_refused() {
    let good = encode_cursor(OperationId::ClientList, &position("name")).unwrap();
    let mut bad: Vec<String> = (0..good.0.len())
        .map(|at| {
            let mut text = good.0.clone().into_bytes();
            text[at] = if text[at] == b'0' { b'1' } else { b'0' };
            String::from_utf8(text).unwrap()
        })
        .collect();
    bad.extend([
        String::new(),
        "not a cursor".to_owned(),
        format!("{}0", good.0),
        good.0[..good.0.len() - 1].to_owned(),
        good.0.to_uppercase(),
        format!("{}é", good.0),
        "a".repeat(513),
    ]);

    for text in bad {
        let cursor = Cursor(text);
        assert_eq!(
            decode_cursor(OperationId::ClientList, &cursor),
            Err(BAD_CURSOR),
            "{cursor:?}"
        );
    }
}

#[test]
fn an_order_key_too_long_for_a_cursor_is_not_issued() {
    let oversized = position(&"n".repeat(512));

    assert_eq!(
        encode_cursor(OperationId::ClientList, &oversized),
        Err(BackendError::InvalidValue)
    );
}

/// An open job of the fake, in a project.
fn job_in(billing: Billing, status: &str) -> Fake {
    let fake = Fake::default();
    let job = StoredJob {
        id: JobId(id(5)),
        code: HumanCode::parse("JB-000001").unwrap(),
        client: ClientId(id(1)),
        project: Some(ProjectId(id(2))),
        contact: None,
        name: "Synthetic".to_owned(),
        client_reference: None,
        po_number: None,
        service_group: None,
        service: None,
        currency: "EUR".to_owned(),
        pricing: StoredJobPricing::Legacy {
            quantity: "1".to_owned(),
            unit_price_minor: 100,
            amount_minor: 100,
        },
        assigned_at: None,
        deadline_at: None,
        completed_at: None,
        cancelled_at: None,
        status: status.to_owned(),
        work_notes: None,
        instructions: None,
        origin_quote: None,
        origin_quote_item: None,
        created_at: now(),
        revision: 0,
    };
    fake.with(|world| {
        world.job = Some(job);
        world.billing = billing;
    });
    fake
}

/// The revision a caller of epoch 0 reads for a job never changed.
fn job_revision(fake: &Fake) -> i64 {
    work::job(&fake.runner(AuditActor::Cli), JobId(id(5)))
        .unwrap()
        .revision
}

const BILLED: [Billing; 3] = [Billing::Draft, Billing::Issued, Billing::Legacy];

fn job_billed() -> BackendError {
    BackendError::Rule(RuleViolation::JobBilled)
}

#[test]
fn a_billed_job_cannot_be_cancelled_reopened_reassigned_or_repriced() {
    for billing in BILLED {
        let fake = job_in(billing, "delivered");
        let runner = fake.runner(AuditActor::Cli);
        let (job, revision) = (JobId(id(5)), job_revision(&fake));
        let repriced = JobPatch {
            pricing: Some(ItemPricing {
                mode: PricingMode::Free,
                unit: None,
                quantity: None,
                conversion: None,
                rate: RateChoice::default(),
            }),
            ..JobPatch::default()
        };

        let cancelled = work::cancel_job(&runner, job, revision, Execution::DryRun);
        assert_eq!(cancelled.unwrap_err(), job_billed());
        assert_eq!(work::reopen_job(&runner, job, revision), Err(job_billed()));
        assert_eq!(
            work::reassign_job(&runner, job, revision, Membership::Independent),
            Err(job_billed())
        );
        assert_eq!(
            work::update_job(&runner, job, revision, &repriced),
            Err(job_billed())
        );
        assert_nothing_committed(&fake);
    }
}

#[test]
fn the_notes_of_a_billed_job_stay_editable() {
    for billing in BILLED {
        let fake = job_in(billing, "delivered");
        let revision = job_revision(&fake);
        let notes = JobPatch {
            work_notes: Patch::Set("synthetic note".to_owned()),
            ..JobPatch::default()
        };

        let view = work::update_job(
            &fake.runner(AuditActor::Cli),
            JobId(id(5)),
            revision,
            &notes,
        );

        assert_eq!(view.unwrap().work_notes.as_deref(), Some("synthetic note"));
        assert_eq!(fake.committed().audits.len(), 1);
    }
}

#[test]
fn a_job_view_names_the_document_that_bills_it() {
    let invoice = InvoiceId(id(20));
    for (billing, expected) in [
        (Billing::None, JobBilling::Unbilled),
        (Billing::Draft, JobBilling::Draft { invoice }),
        (
            Billing::Issued,
            JobBilling::Issued {
                invoice,
                number: "2027-0001".to_owned(),
            },
        ),
        (
            Billing::Legacy,
            JobBilling::Legacy {
                invoice: LegacyInvoiceId(id(30)),
                code: "IV-000002".to_owned(),
            },
        ),
    ] {
        let fake = job_in(billing, "delivered");

        let view = work::job(&fake.runner(AuditActor::Cli), JobId(id(5))).unwrap();

        assert_eq!(view.billing, expected);
    }
}

/// The catalogue price changes are financial, but their M3 screens still speak
/// for the owner.
const M3_PRICES: [OperationId; 5] = [
    OperationId::PriceCreate,
    OperationId::PriceUpdate,
    OperationId::PriceArchive,
    OperationId::PriceUnarchive,
    OperationId::PriceCopyToClient,
];

fn by_owner(fake: &Fake, op: OperationId) -> Result<Outcome<Made>> {
    fake.runner(AuditActor::Gui).sensitive(
        op,
        &[],
        Execution::Owner(UserConfirmed::by_owner()),
        &"payload",
        affected,
        create,
    )
}

#[test]
fn the_owner_confirms_no_financial_operation_without_a_token() {
    let planned_only: Vec<_> = OperationId::ALL
        .iter()
        .copied()
        .filter(|op| op.spec().capability == CapabilityClass::Financial)
        .filter(|op| !M3_PRICES.contains(op))
        .chain([OperationId::BatchInvoiceCommit])
        .collect();
    assert!(planned_only.contains(&OperationId::InvoiceIssue));
    for op in planned_only {
        let fake = Fake::default();

        assert_eq!(
            by_owner(&fake, op).unwrap_err(),
            BackendError::InvalidRequest(RequestProblem::Confirmation),
            "{op:?}"
        );
        assert_nothing_committed(&fake);
    }
}

#[test]
fn the_owner_still_confirms_an_earlier_price_change() {
    for op in M3_PRICES {
        let outcome = by_owner(&Fake::default(), op);

        assert!(matches!(outcome, Ok(Outcome::Applied(_))), "{op:?}");
    }
}

/// A result that names further changed records.
struct Touched {
    made: Made,
    also: Vec<AuditSubject>,
}

impl Audited for Touched {
    fn subject(&self) -> AuditSubject {
        self.made.subject()
    }
    fn result_ids(&self) -> Vec<RecordId> {
        self.made.result_ids()
    }
    fn also_affected(&self) -> Vec<AuditSubject> {
        self.also.clone()
    }
}

fn subject_of(kind: RecordKind, byte: u8) -> AuditSubject {
    AuditSubject {
        kind: kind.code(),
        id: id(byte),
    }
}

#[test]
fn every_further_record_gets_its_own_affected_row() {
    let fake = Fake::default();

    fake.runner(AuditActor::Gui)
        .write(OperationId::ClientCreate, &[], |tx, ctx| {
            Ok(Touched {
                made: create(tx, ctx)?,
                also: vec![
                    subject_of(RecordKind::Job, 2),
                    subject_of(RecordKind::Job, 3),
                ],
            })
        })
        .unwrap();

    let rows: Vec<_> = fake
        .committed()
        .audits
        .iter()
        .map(|row| (row.action, row.subject.unwrap().id, row.detail_code))
        .collect();
    let action = AuditAction::Business(OperationId::ClientCreate);
    assert_eq!(
        rows,
        [
            (action, id(9), None),
            (action, id(2), Some("affected")),
            (action, id(3), Some("affected")),
        ]
    );
}

#[test]
fn an_operation_can_learn_the_number_of_its_audit_row_before_writing() {
    let fake = Fake::default();

    fake.runner(AuditActor::Gui)
        .write_recorded(
            OperationId::ClientCreate,
            &[],
            |tx, ctx| {
                let made = create(tx, ctx)?;
                for _ in 0..2 {
                    let seq = ctx.audit_operation(tx, made.subject())?;
                    assert_eq!(seq, AuditSeq(AUDIT_SEQ));
                }
                Ok(made)
            },
            |_, _, _, seq| {
                assert_eq!(seq, AuditSeq(AUDIT_SEQ));
                Ok(())
            },
        )
        .unwrap();

    assert_eq!(fake.committed().audits.len(), 1);
    assert_eq!(fake.committed().audits[0].subject.unwrap().id, id(9));
}

#[test]
fn an_early_audit_row_keeps_the_confirmation_detail() {
    let fake = Fake::default();
    let shown = token(&fake);

    fake.runner(AuditActor::Cli)
        .sensitive(
            OperationId::ClientArchive,
            &[],
            Execution::Confirm(shown),
            &"payload",
            affected,
            |tx, ctx| {
                let made = create(tx, ctx)?;
                ctx.audit_operation(tx, made.subject())?;
                Ok(made)
            },
        )
        .unwrap();

    let audits = fake.committed().audits;
    assert_eq!(audits.len(), 1);
    assert_eq!(audits[0].detail_code, Some("confirmed"));
}

#[test]
fn an_early_audit_row_that_the_result_contradicts_commits_nothing() {
    for (early, detail) in [
        (subject_of(RecordKind::Job, 1), None),
        (subject_of(RecordKind::Client, 9), Some("move")),
    ] {
        let fake = Fake::default();

        let done = fake
            .runner(AuditActor::Gui)
            .write(OperationId::ClientCreate, &[], |tx, ctx| {
                ctx.audit_operation(tx, early)?;
                Ok(Made {
                    detail,
                    ..create(tx, ctx)?
                })
            });

        assert_eq!(done, Err(BackendError::Storage));
        assert_nothing_committed(&fake);
    }
}

#[test]
fn a_number_allocation_is_a_business_action_of_its_own() {
    let action = AuditAction::NumberAllocate;

    assert_eq!(action.code(), "number.allocate");
    assert_eq!(action.category(), AuditCategory::Business);
}

fn ready(count: usize) -> Vec<BatchEntry> {
    vec![BatchEntry::Pending("{}".to_owned()); count]
}

fn excluded() -> BatchEntry {
    BatchEntry::Excluded {
        request: "{}".to_owned(),
        reason: "AMOUNT_REQUIRED",
    }
}

/// Commits a payment batch of `entries` under one key.
fn commit(
    fake: &Fake,
    execution: Execution,
    entries: Vec<BatchEntry>,
) -> Result<Outcome<StoredBatch>> {
    fake.runner(AuditActor::Cli).batched(
        BatchCommand {
            op: OperationId::BatchPaymentCommit,
            kind: BatchKind::Payments,
            fields: &[],
            key: &key("b1"),
            execution,
        },
        &"payload",
        affected,
        |_, _| Ok(entries),
        |tx, ctx, item| {
            tx.fake.record("item");
            tx.store_demo(StoredDemo {
                value: 0,
                revision: 0,
            })?;
            let (refused, broken) = tx.fake.with(|world| (world.refused, world.broken));
            if refused == Some(item.position) {
                return Err(job_billed());
            }
            if broken == Some(item.position) {
                return Err(BackendError::Storage);
            }
            let made = Made {
                record: id(100 + u8::try_from(item.position).unwrap()),
                detail: None,
            };
            assert_eq!(
                ctx.audit_operation(tx, made.subject())?,
                AuditSeq(AUDIT_SEQ)
            );
            Ok(made)
        },
        |_, batch| Ok(batch),
    )
}

fn batch_token(fake: &Fake) -> PlanToken {
    let outcome = commit(fake, Execution::DryRun, ready(3)).unwrap();
    fake.take_log();
    match outcome {
        Outcome::Planned(plan) => plan.token,
        Outcome::Applied(batch) => panic!("applied {batch:?}"),
    }
}

/// A well formed token that no plan of the fake gives.
fn other_token() -> PlanToken {
    PlanToken("f".repeat(64))
}

fn applied(outcome: Result<Outcome<StoredBatch>>) -> StoredBatch {
    match outcome.unwrap() {
        Outcome::Applied(batch) => batch,
        Outcome::Planned(plan) => panic!("planned {plan:?}"),
    }
}

fn statuses(batch: &StoredBatch) -> Vec<&str> {
    batch
        .items
        .iter()
        .map(|item| item.status.as_str())
        .collect()
}

fn item_runs(fake: &Fake) -> usize {
    let log = fake.take_log();
    log.iter().filter(|event| **event == "item").count()
}

#[test]
fn a_batch_applies_each_item_in_its_own_transaction() {
    let fake = Fake::default();
    let shown = batch_token(&fake);

    let batch = applied(commit(&fake, Execution::Confirm(shown.clone()), ready(3)));

    assert_eq!(statuses(&batch), ["applied"; 3]);
    assert_eq!(batch.items[1].result_ids, Some(vec![id(102)]));
    assert_eq!(batch.items[1].finished_at, Some(now()));
    let run = &batch.run;
    assert_eq!(
        (run.status.as_str(), run.finished_at),
        ("finished", Some(now()))
    );
    assert_eq!(
        (run.kind.as_str(), run.item_count, &run.plan_token),
        ("payments", 3, &shown.0)
    );
    let log = fake.take_log();
    assert_eq!(log.iter().filter(|event| **event == "lock").count(), 1);
    // The run, three items, the look that finds no more and the closing.
    assert_eq!(log.iter().filter(|event| **event == "commit").count(), 6);
    let data = fake.committed();
    let rows: Vec<_> = data
        .audits
        .iter()
        .map(|row| (row.subject.unwrap().id, row.detail_code))
        .collect();
    let confirmed = Some("confirmed");
    assert_eq!(
        rows,
        [id(9), id(101), id(102), id(103)].map(|record| (record, confirmed))
    );
    assert_eq!(data.keys[0].result_ids, [id(9)]);
}

#[test]
fn a_refused_item_is_rolled_back_and_recorded_and_the_others_apply() {
    let fake = Fake::default();
    let shown = batch_token(&fake);
    fake.with(|world| world.refused = Some(2));

    let batch = applied(commit(&fake, Execution::Confirm(shown), ready(3)));

    assert_eq!(statuses(&batch), ["applied", "failed", "applied"]);
    assert_eq!(batch.items[1].outcome_code.as_deref(), Some("JOB_BILLED"));
    assert_eq!(batch.items[1].result_ids, None);
    assert_eq!(batch.run.status, "finished");
    assert_eq!(fake.committed().writes, 2);
    assert_eq!(fake.committed().audits.len(), 3);
}

#[test]
fn a_storage_failure_leaves_the_rest_pending_for_a_retry_of_the_same_key() {
    let fake = Fake::default();
    let shown = batch_token(&fake);
    fake.with(|world| world.broken = Some(2));

    let stopped = commit(&fake, Execution::Confirm(shown.clone()), ready(3));

    assert_eq!(stopped.unwrap_err(), BackendError::Storage);
    let kept = fake.committed().batch.unwrap();
    assert_eq!(statuses(&kept), ["applied", "pending", "pending"]);
    assert_eq!(kept.run.status, "running");

    fake.with(|world| world.broken = None);
    fake.take_log();
    // A token compared again would refuse this one.
    let batch = applied(commit(&fake, Execution::Confirm(other_token()), ready(3)));

    assert_eq!(statuses(&batch), ["applied"; 3]);
    let log = fake.take_log();
    assert!(!log.contains(&"plan"), "{log:?}");
    assert_eq!(log.iter().filter(|event| **event == "item").count(), 2);
    assert_eq!(fake.committed().writes, 3);

    let again = applied(commit(&fake, Execution::Confirm(shown), ready(3)));

    assert_eq!(again, batch);
    assert_eq!(item_runs(&fake), 0);
}

#[test]
fn a_batch_key_reused_with_another_payload_is_refused() {
    let fake = Fake::default();
    let shown = batch_token(&fake);
    applied(commit(&fake, Execution::Confirm(shown.clone()), ready(1)));
    fake.with(|world| world.digest += 1);

    let reused = commit(&fake, Execution::Confirm(shown), ready(1));

    assert_eq!(reused.unwrap_err(), BackendError::IdempotencyMismatch);
}

#[test]
fn an_excluded_item_is_reported_and_never_applied() {
    let fake = Fake::default();
    let shown = batch_token(&fake);
    let mut entries = ready(2);
    entries.insert(1, excluded());

    let batch = applied(commit(&fake, Execution::Confirm(shown), entries));

    assert_eq!(statuses(&batch), ["applied", "excluded", "applied"]);
    assert_eq!(
        batch.items[1].outcome_code.as_deref(),
        Some("AMOUNT_REQUIRED")
    );
    assert_eq!(item_runs(&fake), 2);
}

#[test]
fn a_batch_without_work_or_over_the_limit_writes_nothing() {
    for (entries, refusal) in [
        (Vec::new(), RuleViolation::BatchEmpty),
        (vec![excluded()], RuleViolation::BatchEmpty),
        (ready(501), RuleViolation::BatchTooLarge),
    ] {
        let fake = Fake::default();
        let shown = batch_token(&fake);

        let refused = commit(&fake, Execution::Confirm(shown), entries);

        assert_eq!(refused.unwrap_err(), BackendError::Rule(refusal));
        assert_nothing_committed(&fake);
    }
}

#[test]
fn a_batch_needs_a_current_token() {
    let fake = Fake::default();
    let shown = batch_token(&fake);
    assert_nothing_committed(&fake);
    assert_ne!(shown, other_token());

    for (execution, refusal) in [
        (Execution::Unconfirmed, BackendError::ConfirmationRequired),
        (Execution::Confirm(other_token()), BackendError::PlanStale),
        (
            Execution::Owner(UserConfirmed::by_owner()),
            BackendError::AccessDenied,
        ),
    ] {
        let refused = commit(&fake, execution, ready(3));

        assert_eq!(refused.unwrap_err(), refusal);
        assert_nothing_committed(&fake);
    }
}
