//! Atomicity of every financial write (FR-14, FR-42, FR-48, NFR-04; EC-11 to
//! EC-15). Each operation is interrupted at every write step: the step fails
//! with a storage error or a full disk, or the process is killed there. Nothing
//! of it may remain: no row, counter, number or audit entry. The use cases run
//! over the real store wrapped by `FailingStore` (OQ-51). All data is synthetic.

#[path = "support/failing_store.rs"]
mod failing_store;
#[allow(dead_code)]
#[path = "support/profile.rs"]
mod profile;

use std::{
    collections::BTreeSet,
    env, fs,
    io::Write as _,
    path::{Path, PathBuf},
    process::{Child, Command, Output, Stdio},
    sync::{Arc, Mutex, OnceLock},
    thread,
    time::{Duration, Instant},
};

use failing_store::{FailingStore, Fault, Schedule};
use profile::isolated;
use wl_application::{
    AccessGate, AuditActor, Grant, HeldLock, LockKind, ProfileCatalog, ProfileLock,
    finance::{batch, cash, credits, invoices, settlement},
    runner::UseCase,
};
use wl_backend_api::{
    AccessMode, AdjustmentKind, AllocationInput, BackendError, BatchSelection, CashAmounts,
    CivilDate, CivilDateTime, ClientId, CreditNoteId, CreditScope, CrmBackend, DocumentTarget,
    Execution, ExternalInterface, FeeInput, FieldId, FinanceBackend, IdempotencyKey,
    InvoiceBatchRequest, InvoiceDetail, InvoiceId, IssueCreditNote, IssueInvoice, ItemPricing,
    JobId, NewAdjustment, NewCashMovement, NewCashMovementDraft, NewClient, NewCreditNoteDraft,
    NewInvoiceDraft, NewJob, OperationId, Outcome, PartyKind, PaymentBatchItem,
    PaymentBatchRequest, PaymentId, PlanToken, PricingMode, RateChoice, RateInput, Result,
    Reversal, SettlementId, VoidDocument, WorkBackend,
};
use wl_backend_local::GuiBackend;
use wl_domain::RecordId;
use wl_persistence::{
    JsonFinanceCodec, Sha256Fingerprinter, SqliteBusinessStore, SqliteLocalCalendar,
    SqliteProfileCatalog,
};
use wl_platform::{RandomIdSource, SystemClock};

const ISSUE_ON: &str = "2026-01-10";
const PAID_ON: &str = "2026-02-01";
const CREDITED_ON: &str = "2026-03-01";
const UNDONE_ON: &str = "2026-04-01";
/// No operation here has this many write steps.
const STEP_LIMIT: usize = 200;

const KILL_OP: &str = "WL_KILL_OP";
const KILL_STEP: &str = "WL_KILL_STEP";
const KILL_TOKEN: &str = "WL_KILL_TOKEN";
const KILL_MARKER: &str = "WL_KILL_MARKER";

// The use cases over a store that can be interrupted.

/// The profile is used by this test alone.
struct Unlocked;

impl ProfileLock for Unlocked {
    fn acquire(&self, _: LockKind) -> Result<HeldLock> {
        Ok(HeldLock::new(()))
    }
}

/// The owner, as the graphical interface is admitted.
struct Owner;

impl AccessGate for Owner {
    fn guarded<T>(
        &self,
        _: OperationId,
        _: &[FieldId],
        action: impl FnOnce(Grant) -> Result<T>,
    ) -> Result<T> {
        action(Grant {
            policy_revision: None,
        })
    }
}

type Runner = UseCase<FailingStore<SqliteBusinessStore>, Unlocked, Owner, Sha256Fingerprinter>;

fn runner(root: &Path, schedule: &Arc<Schedule>) -> Runner {
    let store = SqliteBusinessStore::registered(SqliteProfileCatalog::new(root));
    UseCase::new(
        FailingStore::new(store, Arc::clone(schedule)),
        Unlocked,
        Owner,
        Sha256Fingerprinter,
        Box::new(SystemClock),
        Box::new(SqliteLocalCalendar),
        Box::new(RandomIdSource),
        AuditActor::Gui,
    )
}

/// One financial operation over records that exist. It is rebuilt from its
/// text in the process that is killed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    IssueInvoice,
    VoidInvoice,
    IssueCredit,
    VoidCredit,
    PaymentWithFee,
    Allocate,
    ReverseAllocation,
    ReversePayment,
    Adjust,
    PaymentBatch,
    InvoiceBatch,
}

impl Kind {
    /// Whether the operation commits one transaction per item.
    fn is_batch(self) -> bool {
        matches!(self, Self::PaymentBatch | Self::InvoiceBatch)
    }
}

const KINDS: [Kind; 11] = [
    Kind::IssueInvoice,
    Kind::VoidInvoice,
    Kind::IssueCredit,
    Kind::VoidCredit,
    Kind::PaymentWithFee,
    Kind::Allocate,
    Kind::ReverseAllocation,
    Kind::ReversePayment,
    Kind::Adjust,
    Kind::PaymentBatch,
    Kind::InvoiceBatch,
];

struct Op {
    kind: Kind,
    ids: Vec<RecordId>,
    revision: i64,
}

fn day(text: &str) -> CivilDate {
    CivilDate::parse(text).unwrap()
}

fn rate(rate: &str, on: &str) -> RateInput {
    RateInput {
        rate: rate.into(),
        rate_on: day(on),
        catalogue_rate: None,
    }
}

fn allocation(invoice: RecordId, amount: &str) -> AllocationInput {
    AllocationInput {
        document: DocumentTarget::Invoice(InvoiceId(invoice)),
        document_amount: amount.into(),
        cash_amount: None,
        effective_on: None,
    }
}

fn fee() -> FeeInput {
    FeeInput {
        currency: "EUR".into(),
        amount: "1.50".into(),
        rate: None,
        fee_on: day(PAID_ON),
    }
}

fn movement(
    client: ClientId,
    currency: &str,
    amount: &str,
    allocations: Vec<AllocationInput>,
) -> NewCashMovement {
    NewCashMovement {
        client,
        currency: currency.into(),
        date: day(PAID_ON),
        amounts: CashAmounts::Gross(amount.into()),
        rate: (currency != "EUR").then(|| rate("0.5", PAID_ON)),
        fee: None,
        method: None,
        reference: None,
        notes: None,
        allocations,
    }
}

/// One payment with a fee for each invoice of `ids`, after the client.
fn batch_request(ids: &[RecordId]) -> PaymentBatchRequest {
    let item = |invoice: &RecordId| PaymentBatchItem::New {
        movement: Box::new(NewCashMovementDraft {
            client: ClientId(ids[0]),
            currency: "EUR".into(),
            date: day(PAID_ON),
            amounts: Some(CashAmounts::Gross("100.00".into())),
            rate: None,
            fee: Some(fee()),
            method: None,
            reference: None,
            allocations: vec![allocation(*invoice, "100.00")],
        }),
    };
    PaymentBatchRequest {
        items: ids[1..].iter().map(item).collect(),
    }
}

/// One draft for each client of the jobs of `ids`.
fn draft_request(ids: &[RecordId]) -> InvoiceBatchRequest {
    InvoiceBatchRequest {
        selection: BatchSelection {
            clients: Vec::new(),
            projects: Vec::new(),
            jobs: ids.iter().map(|&id| JobId(id)).collect(),
        },
        components: Vec::new(),
    }
}

fn shown<T: std::fmt::Debug>(outcome: Outcome<T>) -> Outcome<String> {
    match outcome {
        Outcome::Planned(plan) => Outcome::Planned(plan),
        Outcome::Applied(value) => Outcome::Applied(format!("{value:?}")),
    }
}

impl Op {
    fn new(kind: Kind, ids: &[RecordId], revision: i64) -> Self {
        Self {
            kind,
            ids: ids.to_vec(),
            revision,
        }
    }

    fn encode(&self) -> String {
        let ids: Vec<String> = self.ids.iter().map(RecordId::to_string).collect();
        format!("{:?};{};{}", self.kind, self.revision, ids.join(","))
    }

    fn decode(text: &str) -> Self {
        let mut parts = text.split(';');
        let name = parts.next().unwrap();
        let kind = KINDS.into_iter().find(|kind| format!("{kind:?}") == name);
        let revision = parts.next().unwrap().parse().unwrap();
        let ids = parts.next().unwrap().split(',');
        Self {
            kind: kind.unwrap(),
            ids: ids.map(|id| RecordId::parse(id).unwrap()).collect(),
            revision,
        }
    }

    /// Whether repeating the request with its key replays the first result.
    /// Voids and reversals take no key.
    fn keyed(&self) -> bool {
        !matches!(
            self.kind,
            Kind::VoidInvoice | Kind::VoidCredit | Kind::ReverseAllocation | Kind::ReversePayment
        )
    }

    fn run(&self, run: &Runner, execution: Execution) -> Result<Outcome<String>> {
        let id = self.ids[0];
        let at = self.revision;
        let own_key = IdempotencyKey(format!("synthetic-{:?}", self.kind));
        let key = Some(&own_key);
        let void = VoidDocument {
            voided_on: day(UNDONE_ON),
            reason: "Synthetic".into(),
        };
        let undo = Reversal {
            effective_on: day(UNDONE_ON),
            reason: "Synthetic".into(),
        };
        match self.kind {
            Kind::IssueInvoice => {
                let request = IssueInvoice {
                    document: profile::issuing::options(),
                    issue_on: day(ISSUE_ON),
                    due_on: None,
                    rate: Some(rate("0.3333", ISSUE_ON)),
                };
                invoices::issue(run, InvoiceId(id), at, &request, key, execution).map(shown)
            }
            Kind::VoidInvoice => {
                invoices::void(run, InvoiceId(id), at, &void, execution).map(shown)
            }
            Kind::IssueCredit => {
                let request = IssueCreditNote {
                    document: profile::issuing::options(),
                    issue_on: day(CREDITED_ON),
                };
                credits::issue(run, CreditNoteId(id), at, &request, key, execution).map(shown)
            }
            Kind::VoidCredit => {
                credits::void(run, CreditNoteId(id), at, &void, execution).map(shown)
            }
            Kind::PaymentWithFee => {
                let invoices = self.ids[1..].iter();
                let allocations = invoices.map(|&invoice| allocation(invoice, "100.00"));
                let mut request = movement(ClientId(id), "EUR", "200.00", allocations.collect());
                request.fee = Some(fee());
                cash::record_payment(run, &request, key, execution).map(shown)
            }
            Kind::Allocate => {
                let allocations = [allocation(self.ids[1], "100.00")];
                let payment = PaymentId(id);
                settlement::allocate_payment(run, payment, at, &allocations, key, execution)
                    .map(shown)
            }
            Kind::ReverseAllocation => {
                settlement::reverse(run, SettlementId(id), at, &undo, execution).map(shown)
            }
            Kind::ReversePayment => {
                cash::reverse_payment(run, PaymentId(id), at, &undo, execution).map(shown)
            }
            Kind::Adjust => {
                let request = NewAdjustment {
                    invoice: InvoiceId(id),
                    kind: AdjustmentKind::WriteOff,
                    amount: "100.00".into(),
                    effective_on: day(PAID_ON),
                    reason: "Synthetic".into(),
                };
                settlement::adjust(run, &request, key, execution).map(shown)
            }
            Kind::PaymentBatch => {
                let request = batch_request(&self.ids);
                batch::commit_payments(run, &JsonFinanceCodec, &request, &own_key, execution)
                    .map(shown)
            }
            Kind::InvoiceBatch => {
                let request = draft_request(&self.ids);
                batch::commit_invoices(run, &JsonFinanceCodec, &request, &own_key, execution)
                    .map(shown)
            }
        }
    }
}

// The stored dataset.

fn database(root: &Path) -> PathBuf {
    let active = SqliteProfileCatalog::new(root).active().unwrap();
    active.expect("an active dataset").location.database()
}

/// What the `sqlite3` tool prints for `query` over the profile.
fn sqlite(root: &Path, query: &str) -> String {
    let output = Command::new("sqlite3")
        .args(["-bail", "-cmd", ".timeout 3000"])
        .arg(database(root))
        .arg(query)
        .output()
        .expect("sqlite3 is missing");
    assert!(output.status.success(), "sqlite3: {output:?}");
    String::from_utf8(output.stdout)
        .unwrap()
        .trim_end()
        .to_owned()
}

/// Every row of every table, counters and audit trail included.
fn dump(root: &Path) -> String {
    sqlite(root, ".dump")
}

fn count(root: &Path, from: &str) -> usize {
    sqlite(root, &format!("SELECT count(*) FROM {from};"))
        .parse()
        .unwrap()
}

/// A batch item is wholly there or not at all: its payment, fee, allocation and
/// status go together.
fn whole_items(root: &Path) {
    let applied = count(root, "fin_batch_item WHERE status = 'applied'");
    assert_eq!(count(root, "fin_payment"), applied, "payments");
    assert_eq!(count(root, "fin_bank_fee"), applied, "fees");
    assert_eq!(count(root, "fin_settlement"), applied, "settlements");
    assert_eq!(count(root, "fin_batch_item WHERE status = 'failed'"), 0);
}

// Interruptions.

#[derive(Debug, Clone, Copy)]
enum Interruption {
    Fail(BackendError),
    Kill,
}

const INTERRUPTIONS: [Interruption; 3] = [
    Interruption::Fail(BackendError::Storage),
    Interruption::Fail(BackendError::DiskFull),
    Interruption::Kill,
];

/// A spawned process that does not outlive the test.
struct Spawned(Child);

impl Drop for Spawned {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn wait_for(mut reached: impl FnMut() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(20);
    while !reached() {
        assert!(Instant::now() < deadline, "timed out");
        thread::sleep(Duration::from_millis(2));
    }
}

/// Runs `op` in another process and kills it on reaching write step `step`.
fn kill_at(op: &Op, token: &PlanToken, step: usize) {
    let scratch = tempfile::tempdir().unwrap();
    let marker = scratch.path().join("reached");
    let child = Command::new(env::current_exe().unwrap())
        .args(["--exact", "killed_process", "--nocapture"])
        .env(KILL_OP, op.encode())
        .env(KILL_STEP, step.to_string())
        .env(KILL_TOKEN, &token.0)
        .env(KILL_MARKER, &marker)
        .stdout(Stdio::null())
        .spawn()
        .unwrap();
    let mut child = Spawned(child);
    wait_for(|| {
        let ended = child.0.try_wait().unwrap();
        assert!(ended.is_none(), "step {step} was not reached: {ended:?}");
        marker.exists()
    });
    child.0.kill().unwrap();
    let status = child.0.wait().unwrap();
    assert!(!status.success(), "the process was not killed");
}

/// The process [`kill_at`] kills. It does nothing when the suite runs it.
#[test]
fn killed_process() {
    let Ok(op) = env::var(KILL_OP) else {
        return;
    };
    let name = env::var(wl_platform::DEVELOPMENT_PROFILE_ENV).unwrap();
    let root = wl_platform::development_profile_dir(&name).unwrap();
    let step = env::var(KILL_STEP).unwrap().parse().unwrap();
    let marker = env::var_os(KILL_MARKER).unwrap().into();
    let schedule = Schedule::new(step, Fault::Hang(marker));
    let token = PlanToken(env::var(KILL_TOKEN).unwrap());
    let run = runner(&root, &Arc::new(schedule));
    let outcome = Op::decode(&op).run(&run, Execution::Confirm(token));
    panic!("the process was not stopped: {outcome:?}");
}

/// The operation as it finally ran, after every interruption.
struct Swept {
    /// The write steps reached by any run.
    steps: BTreeSet<&'static str>,
    /// The provisional numbers of the plan made before the first interruption.
    provisional: Vec<String>,
    token: PlanToken,
    result: String,
}

/// One run of `op` interrupted at `step`, or the completed run if it has no
/// such step. An interrupted run leaves the store as its last commit did, and
/// only a batch commits more than once.
fn attempt(
    root: &Path,
    op: &Op,
    token: &PlanToken,
    step: usize,
    interruption: Interruption,
    steps: &mut BTreeSet<&'static str>,
) -> Option<String> {
    let before = dump(root);
    let batch = op.kind.is_batch();
    let Interruption::Fail(error) = interruption else {
        kill_at(op, token, step);
        if !batch {
            assert_eq!(dump(root), before, "{:?} killed at {step}", op.kind);
        }
        return None;
    };
    let committed = Arc::new(Mutex::new(before.clone()));
    let observer = {
        let (committed, root) = (Arc::clone(&committed), root.to_owned());
        move || *committed.lock().unwrap() = dump(&root)
    };
    let schedule = Schedule::new(step, Fault::Error(error)).after_commit(observer);
    let schedule = Arc::new(schedule);
    let outcome = op.run(&runner(root, &schedule), Execution::Confirm(token.clone()));
    steps.extend(schedule.steps());
    match outcome {
        Ok(Outcome::Applied(result)) => Some(result),
        Ok(Outcome::Planned(_)) => panic!("a confirmation planned"),
        Err(found) => {
            let at = schedule.steps();
            assert_eq!(found, error, "{:?} at {step}: {at:?}", op.kind);
            let kept = committed.lock().unwrap().clone();
            assert_eq!(dump(root), kept, "{:?} failed at {at:?}", op.kind);
            if !batch {
                assert_eq!(kept, before, "{:?} committed part of itself", op.kind);
            }
            None
        }
    }
}

/// Interrupts `op` at each of its write steps in each way, retrying with the
/// same token and key, until a run has no step left to interrupt. A batch that
/// got further starts again from the first step of what is left. `invariant`
/// is checked after every interruption.
fn sweep(root: &Path, op: &Op, invariant: impl Fn()) -> Swept {
    let unchanged = dump(root);
    let planner = runner(root, &Arc::new(Schedule::never()));
    let plan = match op.run(&planner, Execution::DryRun) {
        Ok(Outcome::Planned(plan)) => plan,
        other => panic!("{:?}: no plan: {other:?}", op.kind),
    };
    assert_eq!(dump(root), unchanged, "the plan wrote something");
    let mut steps = BTreeSet::new();
    let mut step = 1;
    'steps: loop {
        assert!(step < STEP_LIMIT, "{:?} never completed", op.kind);
        let reached = dump(root);
        for interruption in INTERRUPTIONS {
            let done = attempt(root, op, &plan.token, step, interruption, &mut steps);
            if let Some(result) = done {
                let numbers = plan.provisional.into_iter().map(|number| number.number);
                return Swept {
                    steps,
                    provisional: numbers.collect(),
                    token: plan.token,
                    result,
                };
            }
            invariant();
            if dump(root) != reached {
                step = 1;
                continue 'steps;
            }
        }
        step += 1;
    }
}

/// Sweeps `op`, checks that the completed run took the expected write steps,
/// and that sending it again has no further effect.
fn atomic(root: &Path, op: &Op, expected_steps: &[&str], invariant: impl Fn()) -> Swept {
    let swept = sweep(root, op, &invariant);
    println!("{:?} write steps: {:?}", op.kind, swept.steps);
    for step in expected_steps {
        assert!(swept.steps.contains(step), "{step}: {:?}", swept.steps);
    }
    invariant();

    let applied = dump(root);
    let again = runner(root, &Arc::new(Schedule::never()));
    let repeated = op.run(&again, Execution::Confirm(swept.token.clone()));
    if op.keyed() {
        let first = Outcome::Applied(swept.result.clone());
        assert_eq!(repeated, Ok(first), "{:?} was not replayed", op.kind);
    } else {
        assert!(repeated.is_err(), "{:?} ran twice: {repeated:?}", op.kind);
    }
    assert_eq!(dump(root), applied, "{:?} had a second effect", op.kind);
    swept
}

// Records made through the graphical backend.

fn confirmed<T: std::fmt::Debug>(run: impl Fn(Execution) -> Result<Outcome<T>>) -> T {
    let Ok(Outcome::Planned(plan)) = run(Execution::DryRun) else {
        panic!("no plan");
    };
    match run(Execution::Confirm(plan.token)) {
        Ok(Outcome::Applied(value)) => value,
        other => panic!("not applied: {other:?}"),
    }
}

fn client(gui: &GuiBackend, currency: &str) -> ClientId {
    let client = NewClient {
        kind: PartyKind::Client,
        name: "Synthetic client".into(),
        company: None,
        salutation: None,
        address: None,
        country: None,
        website: None,
        application_info: None,
        vat_id: None,
        tax_code: None,
        categories: Vec::new(),
        notes: None,
        locale: None,
        emails: Vec::new(),
        phones: Vec::new(),
        currency: Some(currency.into()),
        minimum_fee: None,
        invoice_threshold: None,
        invoice_period: None,
        payment_terms_days: None,
    };
    gui.create_client(&client, None).unwrap().id
}

/// A completed job of 100.00.
fn job(gui: &GuiBackend, client: ClientId) -> JobId {
    let job = NewJob {
        client,
        project: None,
        contact: None,
        name: "Synthetic job".into(),
        client_reference: None,
        po_number: None,
        service_group: None,
        service: None,
        currency: None,
        pricing: ItemPricing {
            mode: PricingMode::Flat,
            unit: None,
            quantity: None,
            conversion: None,
            rate: RateChoice::Manual("100.00".into()),
        },
        assigned_at: None,
        deadline_at: None,
        work_notes: None,
        instructions: None,
        special_statuses: Vec::new(),
    };
    let job = gui.create_job(&job, None).unwrap();
    let at = CivilDateTime::parse("2025-12-15T09:00").unwrap();
    gui.complete_job(job.id, job.revision, at).unwrap().id
}

fn draft(gui: &GuiBackend, client: ClientId, currency: &str) -> InvoiceDetail {
    let draft = NewInvoiceDraft {
        client,
        currency: currency.into(),
        jobs: vec![job(gui, client)],
        components: Vec::new(),
        notes: None,
        due_on: None,
    };
    gui.create_invoice_draft(&draft, None).unwrap()
}

/// An issued invoice of 100.00.
fn invoice(gui: &GuiBackend, client: ClientId, currency: &str) -> RecordId {
    let draft = draft(gui, client, currency);
    let request = IssueInvoice {
        document: profile::issuing::options(),
        issue_on: day(ISSUE_ON),
        due_on: None,
        rate: (currency != "EUR").then(|| rate("0.3333", ISSUE_ON)),
    };
    let issued = confirmed(|ex| {
        gui.issue_invoice(
            draft.id,
            draft.revision,
            &request,
            None,
            ex,
            &wl_backend_api::CancelToken::default(),
        )
    });
    issued.id.0
}

fn revision(gui: &GuiBackend, invoice: RecordId) -> i64 {
    gui.invoice(InvoiceId(invoice)).unwrap().revision
}

/// A payment, returned with its revision and first settlement.
fn pay(gui: &GuiBackend, request: &NewCashMovement) -> (RecordId, i64, Option<SettlementId>) {
    let paid = confirmed(|ex| gui.record_payment(request, None, ex));
    let settlement = paid
        .settlements
        .first()
        .and_then(|settlement| settlement.id);
    (paid.row.id.id, paid.row.revision, settlement)
}

/// A draft credit note of all of an invoice of which 40.00 was paid, so that
/// its issue both reduces the invoice and grants credit.
fn credit_draft(gui: &GuiBackend) -> (RecordId, i64) {
    let client = client(gui, "EUR");
    let invoice = invoice(gui, client, "EUR");
    pay(
        gui,
        &movement(client, "EUR", "40.00", vec![allocation(invoice, "40.00")]),
    );
    let request = NewCreditNoteDraft {
        invoice: InvoiceId(invoice),
        scope: CreditScope::Remainder,
        notes: None,
    };
    let draft = gui.create_credit_note_draft(&request, None).unwrap();
    (draft.row.id.id, draft.row.revision)
}

// Every write step of every operation.

#[test]
fn an_interrupted_issue_takes_no_number() {
    isolated("an_interrupted_issue_takes_no_number", |profile| {
        let (gui, root) = (&profile.gui, &profile.root);
        let draft = draft(gui, client(gui, "USD"), "USD");
        let op = Op::new(Kind::IssueInvoice, &[draft.id.0], draft.revision);
        let steps = [
            "insert_snapshot",
            "take_number",
            "insert_document_number",
            "mark_issued",
        ];

        let swept = atomic(root, &op, &steps, || {});

        let numbers = sqlite(
            root,
            "SELECT group_concat(number) FROM fin_document_number;",
        );
        assert_eq!(vec![numbers], swept.provisional);
    });
}

#[test]
fn an_interrupted_void_keeps_the_invoice_issued() {
    isolated("an_interrupted_void_keeps_the_invoice_issued", |profile| {
        let (gui, root) = (&profile.gui, &profile.root);
        let invoice = invoice(gui, client(gui, "EUR"), "EUR");
        let op = Op::new(Kind::VoidInvoice, &[invoice], revision(gui, invoice));

        atomic(root, &op, &["mark_void", "delete_job_billing"], || {});

        assert_eq!(count(root, "fin_invoice WHERE status = 'void'"), 1);
    });
}

#[test]
fn an_interrupted_credit_issue_takes_no_number() {
    isolated("an_interrupted_credit_issue_takes_no_number", |profile| {
        let (gui, root) = (&profile.gui, &profile.root);
        let (credit, at) = credit_draft(gui);
        let op = Op::new(Kind::IssueCredit, &[credit], at);
        let steps = ["take_number", "mark_credit_issued", "insert_settlement"];

        let swept = atomic(root, &op, &steps, || {});

        let number = "SELECT n.number FROM fin_credit_note c \
                      JOIN fin_document_number n ON n.id = c.number_id;";
        assert_eq!(vec![sqlite(root, number)], swept.provisional);
    });
}

#[test]
fn an_interrupted_credit_void_keeps_the_credit() {
    isolated("an_interrupted_credit_void_keeps_the_credit", |profile| {
        let (gui, root) = (&profile.gui, &profile.root);
        let (credit, at) = credit_draft(gui);
        let id = CreditNoteId(credit);
        let request = IssueCreditNote {
            document: profile::issuing::options(),
            issue_on: day(CREDITED_ON),
        };
        confirmed(|ex| {
            gui.issue_credit_note(
                id,
                at,
                &request,
                None,
                ex,
                &wl_backend_api::CancelToken::default(),
            )
        });
        let at = gui.credit_note(id).unwrap().row.revision;
        let op = Op::new(Kind::VoidCredit, &[credit], at);

        atomic(root, &op, &["mark_credit_void", "insert_reversal"], || {});

        assert_eq!(count(root, "fin_credit_note WHERE status = 'void'"), 1);
    });
}

#[test]
fn an_interrupted_payment_leaves_no_fee_or_allocation() {
    isolated(
        "an_interrupted_payment_leaves_no_fee_or_allocation",
        |profile| {
            let (gui, root) = (&profile.gui, &profile.root);
            let client = client(gui, "EUR");
            let [first, second] = [(); 2].map(|()| invoice(gui, client, "EUR"));
            let op = Op::new(Kind::PaymentWithFee, &[client.0, first, second], 0);
            let steps = ["insert_payment", "insert_fee", "insert_settlement"];

            atomic(root, &op, &steps, || {});

            let rows =
                ["fin_payment", "fin_bank_fee", "fin_settlement"].map(|table| count(root, table));
            assert_eq!(rows, [1, 1, 2]);
        },
    );
}

#[test]
fn an_interrupted_allocation_settles_nothing() {
    isolated("an_interrupted_allocation_settles_nothing", |profile| {
        let (gui, root) = (&profile.gui, &profile.root);
        let client = client(gui, "EUR");
        let invoice = invoice(gui, client, "EUR");
        let (payment, at, _) = pay(gui, &movement(client, "EUR", "100.00", Vec::new()));
        let op = Op::new(Kind::Allocate, &[payment, invoice], at);

        atomic(
            root,
            &op,
            &["next_seq", "insert_settlement", "bump_cash"],
            || {},
        );

        assert_eq!(count(root, "fin_settlement"), 1);
    });
}

#[test]
fn an_interrupted_reversal_adjusts_no_share() {
    isolated("an_interrupted_reversal_adjusts_no_share", |profile| {
        let (gui, root) = (&profile.gui, &profile.root);
        let client = client(gui, "USD");
        let invoice = invoice(gui, client, "USD");
        // Two equal parts whose base shares round differently: reversing the
        // first changes the share of the second.
        let part = || movement(client, "USD", "10.00", vec![allocation(invoice, "10.00")]);
        let (_, _, first) = pay(gui, &part());
        pay(gui, &part());
        let first = first.expect("a posted settlement");
        let op = Op::new(Kind::ReverseAllocation, &[first.0], revision(gui, invoice));
        let steps = ["insert_reversal", "insert_share_adjustments"];

        atomic(root, &op, &steps, || {});

        assert_eq!(count(root, "fin_reversal"), 1);
    });
}

#[test]
fn an_interrupted_payment_reversal_keeps_the_payment() {
    isolated(
        "an_interrupted_payment_reversal_keeps_the_payment",
        |profile| {
            let (gui, root) = (&profile.gui, &profile.root);
            let client = client(gui, "EUR");
            // Only a payment that settles nothing can be reversed.
            let mut request = movement(client, "EUR", "100.00", Vec::new());
            request.fee = Some(fee());
            let (payment, at, _) = pay(gui, &request);
            let op = Op::new(Kind::ReversePayment, &[payment], at);

            atomic(root, &op, &["insert_cash_reversal", "bump_cash"], || {});

            assert_eq!(count(root, "fin_cash_reversal"), 1);
        },
    );
}

#[test]
fn an_interrupted_adjustment_reduces_nothing() {
    isolated("an_interrupted_adjustment_reduces_nothing", |profile| {
        let (gui, root) = (&profile.gui, &profile.root);
        let invoice = invoice(gui, client(gui, "EUR"), "EUR");
        let op = Op::new(Kind::Adjust, &[invoice], 0);

        atomic(root, &op, &["insert_settlement"], || {});

        assert_eq!(count(root, "fin_settlement"), 1);
    });
}

#[test]
fn fr_fin_13_an_interrupted_batch_keeps_whole_items_and_resumes_without_duplicates() {
    isolated(
        "fr_fin_13_an_interrupted_batch_keeps_whole_items_and_resumes_without_duplicates",
        |profile| {
            let (gui, root) = (&profile.gui, &profile.root);
            let client = client(gui, "EUR");
            let [first, second, third] = [(); 3].map(|()| invoice(gui, client, "EUR"));
            let op = Op::new(Kind::PaymentBatch, &[client.0, first, second, third], 0);
            let tables = || {
                let tables = [
                    "fin_payment",
                    "fin_bank_fee",
                    "fin_settlement",
                    "fin_batch_run",
                ];
                tables.map(|table| count(root, table))
            };

            atomic(root, &op, &["finish_run"], || whole_items(root));

            assert_eq!(tables(), [3, 3, 3, 1]);
        },
    );
}

#[test]
fn fr_fin_13_an_interrupted_invoice_batch_resumes_without_duplicate_drafts() {
    isolated(
        "fr_fin_13_an_interrupted_invoice_batch_resumes_without_duplicate_drafts",
        |profile| {
            let (gui, root) = (&profile.gui, &profile.root);
            let jobs = [(); 2].map(|()| job(gui, client(gui, "EUR")).0);
            let op = Op::new(Kind::InvoiceBatch, &jobs, 0);
            let whole = || {
                let applied = count(root, "fin_batch_item WHERE status = 'applied'");
                let tables = ["fin_invoice", "fin_invoice_line", "fin_job_billing"];
                assert_eq!(tables.map(|table| count(root, table)), [applied; 3]);
                assert_eq!(count(root, "fin_batch_item WHERE status = 'failed'"), 0);
            };
            let steps = ["insert_invoice_draft", "insert_job_billing", "mark_item"];

            atomic(root, &op, &steps, whole);

            assert_eq!(count(root, "fin_invoice"), 2);
        },
    );
}

// A busy store.

/// A `sqlite3` session that holds the write lock until it is dropped.
struct Held(Child);

impl Held {
    fn writer(root: &Path) -> Self {
        let scratch = tempfile::tempdir().unwrap();
        let ready = scratch.path().join("ready");
        let mut child = Command::new("sqlite3")
            .arg("-bail")
            .arg(database(root))
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .spawn()
            .expect("sqlite3 is missing");
        let input = child.stdin.as_mut().unwrap();
        let script = format!(
            ".timeout 3000\nBEGIN IMMEDIATE;\n.shell touch '{}'",
            ready.display()
        );
        writeln!(input, "{script}").unwrap();
        input.flush().unwrap();
        wait_for(|| ready.exists());
        Self(child)
    }
}

impl Drop for Held {
    fn drop(&mut self) {
        // Closing the input ends the session, which rolls back.
        drop(self.0.stdin.take());
        let _ = self.0.wait();
    }
}

#[test]
fn a_busy_store_refuses_and_the_retry_with_the_same_key_applies_once() {
    isolated(
        "a_busy_store_refuses_and_the_retry_with_the_same_key_applies_once",
        |profile| {
            let (gui, root) = (&profile.gui, &profile.root);
            let client = client(gui, "EUR");
            let invoice = invoice(gui, client, "EUR");
            let mut request =
                movement(client, "EUR", "100.00", vec![allocation(invoice, "100.00")]);
            request.fee = Some(fee());
            let key = IdempotencyKey("synthetic-busy".into());
            let run = runner(root, &Arc::new(Schedule::never()));
            let record = |ex| cash::record_payment(&run, &request, Some(&key), ex);
            let Ok(Outcome::Planned(plan)) = record(Execution::DryRun) else {
                panic!("no plan");
            };
            let before = dump(root);

            let held = Held::writer(root);
            let refused = record(Execution::Confirm(plan.token.clone()));
            drop(held);

            assert_eq!(
                refused.map_err(|error| error.code()),
                Err("MAINTENANCE_BUSY")
            );
            assert_eq!(dump(root), before);
            let applied = record(Execution::Confirm(plan.token.clone()));
            let replayed = record(Execution::Confirm(plan.token));
            assert_eq!(replayed, applied);
            assert_eq!(count(root, "fin_payment"), 1);
        },
    );
}

// The command line.

/// The real command line. It belongs to another package, so it is built here to
/// rule out a stale or missing binary. The build is serialized and the binary is
/// run through a second link that is only ever replaced atomically.
fn cli_binary() -> &'static Path {
    static BINARY: OnceLock<PathBuf> = OnceLock::new();
    BINARY.get_or_init(|| {
        let test = env::current_exe().unwrap();
        let profile = test
            .ancestors()
            .find(|path| path.ends_with("debug") || path.ends_with("release"))
            .expect("a Cargo profile directory");
        let lock = fs::File::create(profile.join("m4-cli.lock")).unwrap();
        lock.lock().unwrap();
        let mut build = Command::new(env!("CARGO"));
        build
            .args(["build", "--locked", "-p", "wordlegger-cli", "--target-dir"])
            .arg(profile.parent().unwrap());
        if profile.ends_with("release") {
            build.arg("--release");
        }
        assert!(build.status().unwrap().success(), "the CLI did not build");
        let name = |stem: &str| profile.join(format!("{stem}{}", env::consts::EXE_SUFFIX));
        let next = name("m4-cli-next");
        let linked = name("m4-cli");
        let _ = fs::remove_file(&next);
        fs::hard_link(name("wordlegger-cli"), &next).unwrap();
        fs::rename(next, &linked).unwrap();
        linked
    })
}

fn cli(args: &[String]) -> Command {
    let mut command = Command::new(cli_binary());
    command
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    command
}

/// Plans `args` and returns the arguments that confirm the plan.
fn planned(args: &[&str]) -> Vec<String> {
    let mut args: Vec<String> = args.iter().map(|&arg| arg.to_owned()).collect();
    let output = cli(&args).arg("--dry-run").output().unwrap();
    assert!(output.status.success(), "{args:?} {output:?}");
    let answer = String::from_utf8(output.stdout).unwrap();
    let (_, after) = answer.split_once("\"token\":\"").expect("a plan token");
    args.extend(["--confirm".to_owned(), after[..64].to_owned()]);
    args
}

fn succeeded(output: &Output) {
    assert!(output.status.success(), "{output:?}");
}

/// Payments of the batch of the command line; enough to still be running when
/// it is killed.
const BATCH: usize = 100;

#[test]
fn a_killed_command_line_batch_resumes_without_duplicates() {
    isolated(
        "a_killed_command_line_batch_resumes_without_duplicates",
        |profile| {
            profile.set_mode(ExternalInterface::Cli, AccessMode::ReadWrite);
            let root = &profile.root;
            let client = client(&profile.gui, "EUR").0;
            let item = format!(
                r#"{{"new":{{"movement":{{"client":"{client}","currency":"EUR","date":"{PAID_ON}","amounts":{{"gross":"100.00"}},"allocations":[]}}}}}}"#
            );
            let inputs = tempfile::tempdir().unwrap();
            let input = inputs.path().join("batch.json");
            let request = format!(r#"{{"items":[{}]}}"#, vec![item; BATCH].join(","));
            fs::write(&input, request).unwrap();
            let confirm = planned(&[
                "batch",
                "payments",
                "commit",
                "--input",
                input.to_str().unwrap(),
                "--idempotency-key",
                "synthetic-kill",
            ]);
            let payments = || count(root, "fin_payment");
            let mut child = Spawned(cli(&confirm).spawn().unwrap());
            wait_for(|| payments() > 0);
            child.0.kill().unwrap();
            child.0.wait().unwrap();
            assert!(payments() < BATCH, "the batch ended before the kill");

            succeeded(&cli(&confirm).output().unwrap());

            assert_eq!(payments(), BATCH);
            let applied = "fin_batch_item WHERE status = 'applied'";
            assert_eq!(count(root, applied), BATCH);
            assert_eq!(count(root, "fin_batch_run"), 1);
        },
    );
}

#[test]
fn the_command_line_reports_a_busy_store_and_the_retry_records_once() {
    isolated(
        "the_command_line_reports_a_busy_store_and_the_retry_records_once",
        |profile| {
            profile.set_mode(ExternalInterface::Cli, AccessMode::ReadWrite);
            let root = &profile.root;
            let client = client(&profile.gui, "EUR").0;
            let inputs = tempfile::tempdir().unwrap();
            let input = inputs.path().join("payment.json");
            let request = format!(
                r#"{{"client":"{client}","currency":"EUR","date":"{PAID_ON}","amounts":{{"gross":"100.00"}},"allocations":[]}}"#
            );
            fs::write(&input, request).unwrap();
            let confirm = planned(&[
                "payments",
                "record",
                "--input",
                input.to_str().unwrap(),
                "--idempotency-key",
                "synthetic-busy",
            ]);
            let before = dump(root);

            let held = Held::writer(root);
            let refused = cli(&confirm).output().unwrap();
            drop(held);

            assert_eq!(refused.status.code(), Some(7), "{refused:?}");
            let error = String::from_utf8_lossy(&refused.stderr);
            assert!(error.contains("MAINTENANCE_BUSY"), "{error}");
            assert_eq!(dump(root), before);
            succeeded(&cli(&confirm).output().unwrap());
            succeeded(&cli(&confirm).output().unwrap());
            assert_eq!(count(root, "fin_payment"), 1);
        },
    );
}
