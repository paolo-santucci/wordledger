//! The use-case runner and the keyset cursor, against fake ports.
//!
//! The fake fingerprinter cannot see the content it is given: this crate has no
//! serializer. A change of content is therefore simulated by `World::digest`.

use std::sync::{Arc, Mutex};
use wl_application::query::{Keyset, decode_cursor, encode_cursor};
use wl_application::runner::{Audited, Ctx, PlanBody, UseCase};
use wl_application::{
    AccessGate, AuditAction, AuditActor, AuditEntry, AuditOutcome, AuditSeq, AuditSubject,
    BusinessStore, BusinessTx, ChannelOwner, CrmTx, Fingerprinter, Grant, HeldLock, IdempotencyTx,
    LockKind, PartyRef, PricingRef, PricingTx, ProfileLock, QuoteTx, RatioRef, ReferenceTx,
    ServiceRef, SettingsTx, SpecialStatusRef, StatusOwner, StoredChannel, StoredClient,
    StoredContact, StoredConversion, StoredDemo, StoredHistoryEntry, StoredIdempotency, StoredJob,
    StoredMembershipChange, StoredPrice, StoredPriceKey, StoredProject, StoredQuote,
    StoredQuoteItem, StoredService, StoredServiceGroup, StoredSettings, StoredSpecialStatus,
    StoredUnit, StoredUnitRatio, UnitRef, WorkTx,
};
use wl_backend_api::{
    BackendError, CatalogQuery, ClientId, ClientQuery, ContactId, ContactQuery, Cursor, Execution,
    FieldId, HistoryEntryId, HistoryQuery, IdempotencyKey, JobId, JobQuery, OperationId, Outcome,
    Plan, PlanToken, PlannedRecord, PriceId, PriceQuery, ProjectId, ProjectQuery, QuoteId,
    QuoteQuery, RecordKind, RequestProblem, Result, Serialize, ServiceGroupId, ServiceId,
    ServiceQuery, SpecialStatusId, UnitId, UnitRatioId, UserConfirmed,
};
use wl_domain::{ChannelKind, FixedClock, IdSource, RecordId, UtcTimestamp};

/// The sequence the fake gives every audit row.
const AUDIT_SEQ: i64 = 7;

/// What a commit makes durable.
#[derive(Clone, Default)]
struct Data {
    writes: i64,
    audits: Vec<AuditEntry>,
    keys: Vec<StoredIdempotency>,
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

unused! { WorkTx {}
    fn project(ProjectId) -> Option<StoredProject>;
    fn list_projects(&ProjectQuery, Option<&Keyset>, u16) -> Vec<StoredProject>;
    fn insert_project(&StoredProject) -> ();
    fn update_project(&StoredProject) -> ();
    fn count_projects() -> u64;
    fn job(JobId) -> Option<StoredJob>;
    fn list_jobs(&JobQuery, Option<&Keyset>, u16) -> Vec<StoredJob>;
    fn insert_job(&StoredJob) -> ();
    fn update_job(&StoredJob) -> ();
    fn count_jobs() -> u64;
    fn insert_membership_change(&StoredMembershipChange) -> ();
    fn special_status(SpecialStatusId) -> Option<StoredSpecialStatus>;
    fn list_special_statuses(&CatalogQuery, Option<&Keyset>, u16) -> Vec<StoredSpecialStatus>;
    fn insert_special_status(&StoredSpecialStatus) -> ();
    fn update_special_status(&StoredSpecialStatus) -> ();
    fn special_statuses_of(StatusOwner) -> Vec<SpecialStatusId>;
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

unused! { SettingsTx {}
    fn business_settings() -> StoredSettings;
    fn update_business_settings(&StoredSettings) -> ();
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
