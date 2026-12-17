//! Invariants of the ledger over random operation sequences against the real
//! database, and the application rules the domain model only imitates: a
//! payment that granted credit depends on, the order credit notes are voided in,
//! and numbering without gaps (FR-03, FR-14, FR-22, FR-47, NFR-03). All data is
//! synthetic.

#[allow(dead_code)]
#[path = "support/profile.rs"]
mod profile;

use std::{cell::RefCell, fs, path::Path, process::Command};

use profile::{Profile, isolated};
use proptest::{
    collection::vec,
    test_runner::{Config, RngAlgorithm, TestRng, TestRunner},
};
use wl_application::ProfileCatalog;
use wl_backend_api::{
    AdjustmentKind, AllocationInput, BackendError, CashAmounts, CashQuery, CashView, CivilDate,
    CivilDateTime, ClientId, CreditLineInput, CreditNoteId, CreditNoteQuery, CreditNoteRow,
    CreditNoteView, CreditScope, CrmBackend, DocumentStatus, DocumentTarget, Execution,
    FinanceBackend, InvoiceDetail, InvoiceId, InvoiceQuery, IssueCreditNote, IssueInvoice,
    ItemPricing, JobId, NewAdjustment, NewCashMovement, NewClient, NewCreditNoteDraft,
    NewInvoiceDraft, NewJob, Outcome, PageRequest, PartyKind, PaymentId, PricingMode, RateChoice,
    RefundId, Result, Reversal, RuleViolation, SettlementId, VoidDocument, WorkBackend,
};
use wl_backend_local::GuiBackend;
use wl_persistence::SqliteProfileCatalog;

/// Random sequences, and the longest of them.
const SEQUENCES: u32 = 100;
const STEPS: usize = 16;
/// The kinds of step a sequence is made of.
const KINDS: u8 = 14;

const ISSUE_ON: &str = "2026-01-10";
const PAID_ON: &str = "2026-02-01";
const CREDITED_ON: &str = "2026-03-01";
const REFUNDED_ON: &str = "2026-03-10";
const UNDONE_ON: &str = "2026-04-01";

/// Every job costs this much, in minor units.
const JOB_MINOR: i64 = 10_000;

fn day(text: &str) -> CivilDate {
    CivilDate::parse(text).unwrap()
}

/// An amount of a two-decimal currency in minor units.
fn minor(amount: &str) -> i64 {
    amount.replace('.', "").parse().unwrap()
}

fn decimal(minor: i64) -> String {
    format!("{}.{:02}", minor / 100, minor % 100)
}

// The stored dataset.

/// What the `sqlite3` tool prints for `query` over the profile.
fn sqlite(root: &Path, query: &str) -> String {
    let active = SqliteProfileCatalog::new(root).active().unwrap();
    let database = active.expect("an active dataset").location.database();
    let output = Command::new("sqlite3")
        .args(["-bail", "-cmd", ".timeout 3000"])
        .arg(database)
        .arg(query)
        .output()
        .expect("sqlite3 is missing");
    assert!(output.status.success(), "sqlite3: {output:?}");
    String::from_utf8(output.stdout)
        .unwrap()
        .trim_end()
        .to_owned()
}

/// Every table as SQL text, to tell that nothing was written.
fn dump(root: &Path) -> String {
    sqlite(root, ".dump")
}

/// The bytes of the database and of its journal. Cheaper than a dump, which
/// every step of every sequence would pay for.
fn bytes(root: &Path) -> Vec<Vec<u8>> {
    let active = SqliteProfileCatalog::new(root).active().unwrap();
    let database = active.expect("an active dataset").location.database();
    let mut journal = database.clone().into_os_string();
    journal.push("-wal");
    [database, journal.into()]
        .map(|path| fs::read(path).unwrap_or_default())
        .to_vec()
}

/// Rows that must never exist: a number sequence with a repeat or a gap, a
/// number without a document or a document without one, and a job on two
/// documents or reserved otherwise than by its document.
const VIOLATIONS: &str = "
SELECT 'numbers ' || document_kind FROM fin_document_number
  GROUP BY document_kind, sequence_id, period_key
  HAVING count(DISTINCT value) <> count(*) OR min(value) <> 1 OR max(value) <> count(*)
UNION ALL
SELECT 'duplicate ' || number FROM fin_document_number
  GROUP BY document_kind, number HAVING count(*) > 1
UNION ALL
SELECT 'unused number ' || number FROM fin_document_number n
  WHERE NOT EXISTS (SELECT 1 FROM fin_invoice WHERE number_id = n.id)
    AND NOT EXISTS (SELECT 1 FROM fin_credit_note WHERE number_id = n.id)
UNION ALL
SELECT 'unnumbered ' || id FROM fin_invoice WHERE (status = 'draft') <> (number_id IS NULL)
UNION ALL
SELECT 'billed twice ' || job_id FROM fin_invoice_line l
  JOIN fin_invoice i ON i.id = l.invoice_id WHERE i.status <> 'void'
  GROUP BY job_id HAVING count(*) > 1
UNION ALL
SELECT 'unreserved ' || l.job_id FROM fin_invoice_line l
  JOIN fin_invoice i ON i.id = l.invoice_id WHERE i.status <> 'void'
    AND NOT EXISTS (SELECT 1 FROM fin_job_billing b WHERE b.line_id = l.id)
UNION ALL
SELECT 'stale reservation ' || b.job_id FROM fin_job_billing b
  JOIN fin_invoice i ON i.id = b.invoice_id WHERE i.status = 'void';
";

// Records made through the graphical backend.

/// Plans, then confirms what the plan showed. The plan writes nothing.
fn attempt<T>(run: impl Fn(Execution) -> Result<Outcome<T>>) -> Result<T> {
    let Outcome::Planned(plan) = run(Execution::DryRun)? else {
        panic!("a dry run applied");
    };
    match run(Execution::Confirm(plan.token))? {
        Outcome::Applied(value) => Ok(value),
        Outcome::Planned(_) => panic!("a confirmation planned"),
    }
}

fn confirmed<T>(run: impl Fn(Execution) -> Result<Outcome<T>>) -> T {
    attempt(run).unwrap_or_else(|error| panic!("refused: {error:?}"))
}

fn client(gui: &GuiBackend) -> ClientId {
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
        currency: Some("EUR".into()),
        minimum_fee: None,
        invoice_threshold: None,
        invoice_period: None,
        payment_terms_days: None,
    };
    gui.create_client(&client, None).unwrap().id
}

/// A completed job of [`JOB_MINOR`].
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
            rate: RateChoice::Manual(decimal(JOB_MINOR)),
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

fn draft(gui: &GuiBackend, client: ClientId, jobs: Vec<JobId>) -> Result<InvoiceDetail> {
    let draft = NewInvoiceDraft {
        client,
        currency: "EUR".into(),
        jobs,
        components: Vec::new(),
        notes: None,
        due_on: None,
    };
    gui.create_invoice_draft(&draft, None)
}

fn issue(gui: &GuiBackend, id: InvoiceId) -> Result<InvoiceDetail> {
    let revision = gui.invoice(id)?.revision;
    let request = IssueInvoice {
        document: profile::issuing::options(),
        issue_on: day(ISSUE_ON),
        due_on: None,
        rate: None,
    };
    attempt(|ex| {
        gui.issue_invoice(
            id,
            revision,
            &request,
            None,
            ex,
            &wl_backend_api::CancelToken::default(),
        )
    })
}

/// An issued invoice of one job.
fn invoice(gui: &GuiBackend, client: ClientId) -> InvoiceDetail {
    let draft = draft(gui, client, vec![job(gui, client)]).unwrap();
    issue(gui, draft.id).unwrap()
}

fn allocation(document: DocumentTarget, amount: i64) -> AllocationInput {
    AllocationInput {
        document,
        document_amount: decimal(amount),
        cash_amount: None,
        effective_on: None,
    }
}

fn movement(
    client: ClientId,
    date: &str,
    amount: i64,
    allocations: Vec<AllocationInput>,
) -> NewCashMovement {
    NewCashMovement {
        client,
        currency: "EUR".into(),
        date: day(date),
        amounts: CashAmounts::Gross(decimal(amount)),
        rate: None,
        fee: None,
        method: None,
        reference: None,
        notes: None,
        allocations,
    }
}

/// A payment of `amount` that puts it all on `invoice`.
fn pay(gui: &GuiBackend, invoice: &InvoiceDetail, amount: i64) -> CashView {
    let on = vec![allocation(DocumentTarget::Invoice(invoice.id), amount)];
    let request = movement(invoice.client, PAID_ON, amount, on);
    confirmed(|ex| gui.record_payment(&request, None, ex))
}

fn credit_draft(gui: &GuiBackend, invoice: InvoiceId, amount: i64) -> Result<CreditNoteView> {
    let line = gui.invoice(invoice)?.lines[0].id;
    let request = NewCreditNoteDraft {
        invoice,
        scope: CreditScope::Lines(vec![CreditLineInput {
            invoice_line: line,
            amount: decimal(amount),
        }]),
        notes: None,
    };
    gui.create_credit_note_draft(&request, None)
}

/// Takes the revision: a draft its invoice can no longer take is listed, but it
/// cannot be read on its own.
fn issue_credit(gui: &GuiBackend, id: CreditNoteId, revision: i64) -> Result<CreditNoteView> {
    let request = IssueCreditNote {
        document: profile::issuing::options(),
        issue_on: day(CREDITED_ON),
    };
    attempt(|ex| {
        gui.issue_credit_note(
            id,
            revision,
            &request,
            None,
            ex,
            &wl_backend_api::CancelToken::default(),
        )
    })
}

/// An issued credit note of `amount` on `invoice`.
fn credit(gui: &GuiBackend, invoice: &InvoiceDetail, amount: i64) -> CreditNoteView {
    let draft = credit_draft(gui, invoice.id, amount).unwrap();
    let id = CreditNoteId(draft.row.id.id);
    issue_credit(gui, id, draft.row.revision).unwrap()
}

fn void_credit(gui: &GuiBackend, id: CreditNoteId) -> Result<CreditNoteView> {
    let revision = gui.credit_note(id)?.row.revision;
    let request = VoidDocument {
        voided_on: day(UNDONE_ON),
        reason: "Synthetic".into(),
    };
    attempt(|ex| gui.void_credit_note(id, revision, &request, ex))
}

fn undo() -> Reversal {
    Reversal {
        effective_on: day(UNDONE_ON),
        reason: "Synthetic".into(),
    }
}

/// Reverses a settlement, stating the revision of the document it settles.
fn reverse(gui: &GuiBackend, id: SettlementId, target_revision: i64) -> Result<()> {
    attempt(|ex| gui.reverse_settlement(id, target_revision, &undo(), ex)).map(drop)
}

/// The one active settlement of `payment`.
fn settlement(payment: &CashView) -> SettlementId {
    payment.settlements[0].id.expect("a posted settlement")
}

fn refused<T: std::fmt::Debug>(outcome: Result<T>, rule: RuleViolation) {
    match outcome {
        Err(BackendError::Rule(found)) => assert_eq!(found, rule),
        other => panic!("not refused as {rule:?}: {other:?}"),
    }
}

/// Runs `action`, which must be refused by `rule` and write nothing.
fn refused_untouched<T: std::fmt::Debug>(
    root: &Path,
    rule: RuleViolation,
    action: impl FnOnce() -> Result<T>,
) {
    let before = dump(root);
    refused(action(), rule);
    assert_eq!(dump(root), before, "{rule:?} wrote something");
}

// The rules.

#[test]
fn a_payment_that_granted_credit_depends_on_cannot_be_reversed() {
    isolated(
        "a_payment_that_granted_credit_depends_on_cannot_be_reversed",
        |profile| {
            let gui = &profile.gui;
            let invoice = invoice(gui, client(gui));
            let payment = pay(gui, &invoice, JOB_MINOR);
            let note = credit(gui, &invoice, 4_000);
            assert_eq!(note.row.refundable.expect("a split").amount, "40.00");
            let revision = gui.invoice(invoice.id).unwrap().revision;

            refused_untouched(&profile.root, RuleViolation::CreditDependsOnPayment, || {
                reverse(gui, settlement(&payment), revision)
            });

            // Once the credit is gone the same reversal is accepted.
            void_credit(gui, CreditNoteId(note.row.id.id)).unwrap();
            let revision = gui.invoice(invoice.id).unwrap().revision;
            reverse(gui, settlement(&payment), revision).unwrap();
        },
    );
}

#[test]
fn only_the_latest_credit_note_without_refunds_can_be_voided() {
    isolated(
        "only_the_latest_credit_note_without_refunds_can_be_voided",
        |profile| {
            let gui = &profile.gui;
            let invoice = invoice(gui, client(gui));
            pay(gui, &invoice, JOB_MINOR);
            let [first, latest] =
                [(); 2].map(|()| CreditNoteId(credit(gui, &invoice, 3_000).row.id.id));
            let target = DocumentTarget::CreditNote(latest);
            let request = movement(
                invoice.client,
                REFUNDED_ON,
                1_000,
                vec![allocation(target, 1_000)],
            );
            let refund = confirmed(|ex| gui.record_refund(&request, None, ex));

            refused_untouched(&profile.root, RuleViolation::CreditVoidOrder, || {
                void_credit(gui, first)
            });
            refused_untouched(&profile.root, RuleViolation::VoidBlocked, || {
                void_credit(gui, latest)
            });

            let revision = gui.credit_note(latest).unwrap().row.revision;
            reverse(gui, settlement(&refund), revision).unwrap();
            void_credit(gui, latest).unwrap();
            void_credit(gui, first).unwrap();
        },
    );
}

#[test]
fn numbers_have_no_gap_after_plans_refusals_and_voids() {
    isolated(
        "numbers_have_no_gap_after_plans_refusals_and_voids",
        |profile| {
            let gui = &profile.gui;
            let client = client(gui);
            let first = invoice(gui, client);
            let second = draft(gui, client, vec![job(gui, client)]).unwrap();
            let request = IssueInvoice {
                document: profile::issuing::options(),
                issue_on: day(ISSUE_ON),
                due_on: None,
                rate: None,
            };
            // A plan that is never confirmed, and a confirmation refused as
            // stale after another issue.
            let run = |ex| {
                gui.issue_invoice(
                    second.id,
                    second.revision,
                    &request,
                    None,
                    ex,
                    &wl_backend_api::CancelToken::default(),
                )
            };
            let Ok(Outcome::Planned(_)) = run(Execution::DryRun) else {
                panic!("no plan");
            };
            let stale = gui.issue_invoice(
                second.id,
                second.revision + 1,
                &request,
                None,
                Execution::DryRun,
                &wl_backend_api::CancelToken::default(),
            );
            assert!(stale.is_err(), "{stale:?}");
            let revision = gui.invoice(first.id).unwrap().revision;
            let void = VoidDocument {
                voided_on: day(UNDONE_ON),
                reason: "Synthetic".into(),
            };
            confirmed(|ex| gui.void_invoice(first.id, revision, &void, ex));

            let second = issue(gui, second.id).unwrap();

            assert_eq!(first.number.as_deref(), Some("2026-0001"));
            assert_eq!(second.number.as_deref(), Some("2026-0002"));
            assert_eq!(sqlite(&profile.root, VIOLATIONS), "");
        },
    );
}

// Random sequences.

/// The records one sequence has made, all of one client.
struct Books<'a> {
    gui: &'a GuiBackend,
    client: ClientId,
    jobs: Vec<JobId>,
}

impl Books<'_> {
    fn invoices(&self) -> Vec<InvoiceDetail> {
        let query = InvoiceQuery {
            client: Some(self.client),
            status: None,
            overdue_only: false,
            ..Default::default()
        };
        let page = self.gui.list_invoices(&query, &PageRequest::default());
        let rows = page.unwrap().rows;
        rows.iter()
            .map(|row| self.gui.invoice(InvoiceId(row.id.id)).unwrap())
            .collect()
    }

    fn payments(&self) -> Vec<CashView> {
        let query = CashQuery {
            client: Some(self.client),
        };
        let page = self.gui.list_payments(&query, &PageRequest::default());
        let rows = page.unwrap().rows;
        rows.iter()
            .map(|row| self.gui.payment(PaymentId(row.id.id)).unwrap())
            .collect()
    }

    fn refunds(&self) -> Vec<CashView> {
        let query = CashQuery {
            client: Some(self.client),
        };
        let page = self.gui.list_refunds(&query, &PageRequest::default());
        let rows = page.unwrap().rows;
        rows.iter()
            .map(|row| self.gui.refund(RefundId(row.id.id)).unwrap())
            .collect()
    }

    fn credits(&self) -> Vec<CreditNoteRow> {
        let query = CreditNoteQuery {
            client: Some(self.client),
            ..CreditNoteQuery::default()
        };
        let page = self.gui.list_credit_notes(&query, &PageRequest::default());
        page.unwrap().rows
    }

    /// Applies one step to records picked by `pick`. `None` if there is no
    /// record the step could name.
    fn apply(&mut self, kind: u8, pick: usize, amount: i64) -> Option<Result<()>> {
        let gui = self.gui;
        let one = |found: Vec<InvoiceDetail>| {
            let at = pick.checked_rem(found.len())?;
            found.into_iter().nth(at)
        };
        let with = |status: DocumentStatus| {
            let mut found = self.invoices();
            found.retain(|invoice| invoice.status == status);
            one(found)
        };
        let cash = |mut found: Vec<CashView>| {
            found.retain(|cash| !cash.row.reversed);
            let at = pick.checked_rem(found.len())?;
            found.into_iter().nth(at)
        };
        let note = |status: DocumentStatus| {
            let mut found = self.credits();
            found.retain(|note| note.status == status);
            let at = pick.checked_rem(found.len())?;
            found.into_iter().nth(at)
        };
        Some(match kind {
            // A new draft, sometimes of a job that may already be billed.
            0 => {
                let reused = self.jobs.get(pick % (self.jobs.len() + 2)).copied();
                let chosen = reused.unwrap_or_else(|| {
                    let new = job(gui, self.client);
                    self.jobs.push(new);
                    new
                });
                draft(gui, self.client, vec![chosen]).map(drop)
            }
            1 => {
                let draft = with(DocumentStatus::Draft)?;
                gui.discard_invoice_draft(draft.id, draft.revision)
                    .map(drop)
            }
            2 => issue(gui, with(DocumentStatus::Draft)?.id).map(drop),
            3 => {
                let invoice = with(DocumentStatus::Issued)?;
                let void = VoidDocument {
                    voided_on: day(UNDONE_ON),
                    reason: "Synthetic".into(),
                };
                attempt(|ex| gui.void_invoice(invoice.id, invoice.revision, &void, ex)).map(drop)
            }
            4 => {
                let void = with(DocumentStatus::Void)?;
                gui.correct_invoice(void.id, void.revision, None).map(drop)
            }
            5 => {
                let invoice = with(DocumentStatus::Issued)?;
                // Some payments keep money to allocate or to reverse.
                let on = vec![allocation(DocumentTarget::Invoice(invoice.id), amount)];
                let (gross, on) = match pick % 3 {
                    0 => (amount, Vec::new()),
                    1 => (amount + JOB_MINOR, on),
                    _ => (amount, on),
                };
                let request = movement(self.client, PAID_ON, gross, on);
                attempt(|ex| gui.record_payment(&request, None, ex)).map(drop)
            }
            6 => {
                let invoice = with(DocumentStatus::Issued)?;
                let payment = cash(self.payments())?;
                let id = PaymentId(payment.row.id.id);
                let on = [allocation(DocumentTarget::Invoice(invoice.id), amount)];
                let revision = payment.row.revision;
                attempt(|ex| gui.allocate_payment(id, revision, &on, None, ex)).map(drop)
            }
            // A settlement of a payment, or of a refund, is reversed.
            7 => {
                let mut movements = self.payments();
                movements.extend(self.refunds());
                let settlements: Vec<_> = movements
                    .iter()
                    .flat_map(|cash| &cash.settlements)
                    .filter(|settlement| settlement.reversal.is_none())
                    .collect();
                let chosen = settlements.get(pick.checked_rem(settlements.len())?)?;
                let target = chosen.legs.iter().find_map(|leg| {
                    let id = leg.record.id;
                    let invoice = gui.invoice(InvoiceId(id)).map(|found| found.revision);
                    let note = || gui.credit_note(CreditNoteId(id)).map(|n| n.row.revision);
                    invoice.or_else(|_| note()).ok()
                });
                reverse(gui, chosen.id?, target.expect("a settled document"))
            }
            8 => {
                let payment = cash(self.payments())?;
                let id = PaymentId(payment.row.id.id);
                let revision = payment.row.revision;
                attempt(|ex| gui.reverse_payment(id, revision, &undo(), ex)).map(drop)
            }
            9 => credit_draft(gui, with(DocumentStatus::Issued)?.id, amount).map(drop),
            10 => {
                let draft = note(DocumentStatus::Draft)?;
                issue_credit(gui, CreditNoteId(draft.id.id), draft.revision).map(drop)
            }
            11 => {
                let issued = note(DocumentStatus::Issued)?;
                void_credit(gui, CreditNoteId(issued.id.id)).map(drop)
            }
            // Mostly within the credit still to refund, sometimes beyond it.
            12 => {
                let mut found = self.credits();
                found.retain(|note| note.status == DocumentStatus::Issued);
                let open = |note: &CreditNoteRow| {
                    let left = note.unrefunded.as_ref();
                    left.map_or(0, |left| minor(&left.amount))
                };
                if !pick.is_multiple_of(4) {
                    found.retain(|note| open(note) > 0);
                }
                let at = pick.checked_rem(found.len())?;
                let issued = found.swap_remove(at);
                let amount = if pick.is_multiple_of(4) {
                    amount
                } else {
                    amount.min(open(&issued))
                };
                let target = DocumentTarget::CreditNote(CreditNoteId(issued.id.id));
                let request = movement(
                    self.client,
                    REFUNDED_ON,
                    amount,
                    vec![allocation(target, amount)],
                );
                attempt(|ex| gui.record_refund(&request, None, ex)).map(drop)
            }
            _ => {
                let request = NewAdjustment {
                    invoice: with(DocumentStatus::Issued)?.id,
                    kind: AdjustmentKind::WriteOff,
                    amount: decimal(amount),
                    effective_on: day(PAID_ON),
                    reason: "Synthetic".into(),
                };
                attempt(|ex| gui.record_adjustment(&request, None, ex)).map(drop)
            }
        })
    }

    /// What the later steps need to act on from the start: an open invoice, one
    /// paid in part, a void one, a paid one with credit to refund and money to allocate.
    fn seed(&self) {
        let gui = self.gui;
        invoice(gui, self.client);
        let part_paid = invoice(gui, self.client);
        pay(gui, &part_paid, 2_500);
        let void = invoice(gui, self.client);
        let request = VoidDocument {
            voided_on: day(UNDONE_ON),
            reason: "Synthetic".into(),
        };
        confirmed(|ex| gui.void_invoice(void.id, void.revision, &request, ex));
        let paid = invoice(gui, self.client);
        pay(gui, &paid, JOB_MINOR);
        credit(gui, &paid, 4_000);
        let unallocated = movement(self.client, PAID_ON, JOB_MINOR, Vec::new());
        confirmed(|ex| gui.record_payment(&unallocated, None, ex));
    }

    /// No balance is negative and every one adds up.
    fn check_balances(&self) {
        for invoice in self.invoices() {
            if invoice.status != DocumentStatus::Issued {
                continue;
            }
            let balance = invoice.balance.expect("a balance");
            let parts = [
                &balance.outstanding,
                &balance.paid,
                &balance.credited_reduction,
                &balance.adjusted,
            ]
            .map(|part| minor(&part.amount));
            assert!(parts.iter().all(|part| *part >= 0), "{parts:?}");
            assert_eq!(
                parts.iter().sum::<i64>(),
                minor(&invoice.totals.total.amount)
            );
            // Credit never exceeds the money it could be refunded from.
            assert!(minor(&balance.refundable_capacity.amount) >= 0);
        }
        for payment in self.payments() {
            assert!(minor(&payment.row.unallocated.amount) >= 0, "{payment:?}");
        }
        for refund in self.refunds() {
            assert!(minor(&refund.row.unallocated.amount) >= 0, "{refund:?}");
        }
        for note in self.credits() {
            if let Some(unrefunded) = &note.unrefunded {
                assert!(minor(&unrefunded.amount) >= 0, "{note:?}");
            }
        }
    }
}

/// Runs one sequence for a new client and counts the steps of each kind that
/// were applied. A refused step writes nothing, and every invariant holds after
/// each step.
fn run_sequence(
    profile: &Profile,
    steps: &[(u8, usize, i64)],
    applied: &mut [u32; KINDS as usize],
) {
    let mut books = Books {
        gui: &profile.gui,
        client: client(&profile.gui),
        jobs: Vec::new(),
    };
    books.seed();
    for (at, &(kind, pick, amount)) in steps.iter().enumerate() {
        // Jobs a draft will need are made before the dump.
        let before = (kind != 0).then(|| bytes(&profile.root));
        match books.apply(kind, pick, amount) {
            Some(Ok(())) => {
                applied[usize::from(kind)] += 1;
                let violations = sqlite(&profile.root, VIOLATIONS);
                assert_eq!(violations, "", "step {at} of {steps:?}");
                books.check_balances();
            }
            // Unchanged, so what held after the last step still holds.
            Some(Err(error)) => {
                assert!(
                    matches!(error, BackendError::Rule(_) | BackendError::Validation(_)),
                    "step {at} of {steps:?}: {error:?}"
                );
                if let Some(before) = before {
                    let unchanged = bytes(&profile.root) == before;
                    assert!(unchanged, "step {at} wrote: {error:?}");
                }
            }
            None => {}
        }
    }
}

#[test]
fn random_operation_sequences_keep_every_invariant() {
    isolated(
        "random_operation_sequences_keep_every_invariant",
        |profile| {
            let config = Config {
                cases: SEQUENCES,
                failure_persistence: None,
                // Every case adds to one dataset, so a shrunk case is not the
                // same run; the failure prints the steps.
                max_shrink_iters: 0,
                ..Config::default()
            };
            let rng = TestRng::deterministic_rng(RngAlgorithm::ChaCha);
            let mut runner = TestRunner::new_with_rng(config, rng);
            // Creating, issuing and paying come up more often, so that the later
            // steps have records to act on.
            let kind = proptest::prop_oneof![
                3 => proptest::strategy::Just(0_u8),
                3 => proptest::strategy::Just(2_u8),
                2 => proptest::strategy::Just(5_u8),
                2 => proptest::strategy::Just(9_u8),
                2 => proptest::strategy::Just(10_u8),
                1 => proptest::strategy::Just(6_u8),
                1 => proptest::strategy::Just(8_u8),
                2 => proptest::strategy::Just(12_u8),
                10 => 0..KINDS,
            ];
            // Parts of a job's amount, the whole of it and more than it.
            let amount =
                proptest::sample::select(vec![2_500, 4_000, 5_000, JOB_MINOR, JOB_MINOR + 1]);
            let steps = vec((kind, 0_usize..1_000, amount), 1..=STEPS);
            let applied = RefCell::new([0_u32; KINDS as usize]);

            runner
                .run(&steps, |steps| {
                    run_sequence(profile, &steps, &mut applied.borrow_mut());
                    Ok(())
                })
                .unwrap();

            // A step that never succeeds would leave its invariants untested.
            let applied = applied.into_inner();
            println!("steps applied by kind: {applied:?}");
            assert!(applied.iter().all(|&count| count > 0), "{applied:?}");
        },
    );
}
