//! Drafts, review and issue, void and correction: every commit follows a shown
//! plan, a retry keeps its idempotency key and a refusal keeps what was typed
//! (V19, V63, V90).

use wl_backend_api::*;

use super::invoices_tests::{Desk, day, detail, id, money, page, reference, row, settlement};

pub(super) fn draft() -> InvoiceDetail {
    InvoiceDetail {
        number: None,
        status: DocumentStatus::Draft,
        settlement: None,
        overdue: false,
        issue_on: None,
        due_on: None,
        base_total: None,
        rate: None,
        balance: None,
        settlements: Vec::new(),
        ..detail()
    }
}

fn voided() -> InvoiceDetail {
    InvoiceDetail {
        status: DocumentStatus::Void,
        settlement: None,
        overdue: false,
        balance: None,
        settlements: Vec::new(),
        void: Some(VoidView {
            voided_on: day("2026-05-02"),
            voided_at: UtcTimestamp::from_unix_millis(0).expect("a time"),
            reason: "Wrong client".to_owned(),
        }),
        ..detail()
    }
}

fn discounted() -> InvoiceDetail {
    let mut found = draft();
    found.totals.components = vec![ComponentView {
        position: 1,
        kind: ComponentKindView::Discount,
        label: "Loyalty".to_owned(),
        percent: None,
        fixed: Some(money("2000.00", "USD")),
        taxable: false,
        basis: money("1000.00", "USD"),
        amount: money("-2000.00", "USD"),
    }];
    found
}

fn plan(operation: OperationId, financial: FinancialPreview) -> Plan {
    Plan {
        operation,
        affected: Vec::new(),
        consequences: vec![Consequence {
            code: ConsequenceCode::JobsReleased,
            count: 1,
        }],
        financial: Some(Box::new(financial)),
        provisional: vec![ProvisionalNumber {
            document: reference(RecordKind::Invoice, 5, ""),
            number: "2026-0006".to_owned(),
        }],
        token: PlanToken("a".repeat(64)),
    }
}

pub(super) fn issue_plan() -> Result<Outcome<InvoiceDetail>> {
    let preview = IssuePreview {
        document: Default::default(),
        totals: detail().totals,
        base_total: money("920.00", "EUR"),
        rate: detail().rate,
        issue_on: day("2026-03-02"),
        due_on: day("2026-04-01"),
        client_snapshot: ClientSnapshot {
            name: "Aster Ltd".to_owned(),
            company: None,
            address: None,
            country: None,
            vat_id: None,
            tax_code: None,
            payment_terms_days: Some(30),
        },
        warnings: Vec::new(),
    };
    Ok(Outcome::Planned(plan(
        OperationId::InvoiceIssue,
        FinancialPreview::InvoiceIssue(Box::new(preview)),
    )))
}

fn void_plan() -> Result<Outcome<InvoiceDetail>> {
    let preview = VoidPreview {
        released_jobs: vec![JobId(id(3))],
        turnover_removed: money("1000.00", "USD"),
        base_removed: money("920.00", "EUR"),
    };
    Ok(Outcome::Planned(plan(
        OperationId::InvoiceVoid,
        FinancialPreview::InvoiceVoid(preview),
    )))
}

pub(super) fn applied() -> Result<Outcome<InvoiceDetail>> {
    Ok(Outcome::Applied(detail()))
}

fn refused(error: BackendError) -> Result<Outcome<InvoiceDetail>> {
    Err(error)
}

/// The record of `found` open over the list.
pub(super) fn opened(language: Language, found: InvoiceDetail) -> Desk {
    let mut desk = Desk::with_rows(language, vec![row()]);
    desk.backend.queue("invoice", Ok(found));
    desk.open("2026-0005");
    desk
}

pub(super) fn reviewing(language: Language) -> Desk {
    let mut desk = opened(language, draft());
    desk.backend
        .queue("finance_today", Ok::<_, BackendError>(day("2026-03-02")));
    desk.press("invoices.review");
    desk
}

pub(super) fn asked(desk: &Desk, method: &str) -> Vec<String> {
    desk.backend
        .calls()
        .into_iter()
        .filter(|call| call.method == method)
        .map(|call| call.arguments)
        .collect()
}

pub(super) fn key_in(arguments: &str) -> &str {
    let (_, rest) = arguments.split_once("IdempotencyKey(").expect("a key");
    rest.split_once(')').expect("a key").0
}

fn enter(desk: &mut Desk, context: &'static str, text: &str) {
    let name = desk.screen.tr(context);
    desk.sync();
    desk.screen.enter(&mut desk.model, &name, text);
    desk.sync();
}

#[test]
fn commit_waits_for_the_plan_and_sends_dry_run_then_confirm() {
    let mut desk = reviewing(Language::En);
    let issue = desk.screen.tr("invoices.issue");
    assert!(!desk.controls().contains(&issue), "no plan, no commit");
    assert!(asked(&desk, "issue_invoice").is_empty());

    desk.backend.queue("issue_invoice", issue_plan());
    let frame = desk.press("invoices.review.plan");
    assert!(frame.shows("2026-0006"), "{:?}", frame.texts);
    assert!(frame.shows("Aster Ltd"));
    assert!(frame.shows("920.00 EUR"));
    assert!(desk.shows(&frame, "invoices.field.number_provisional"));
    assert!(desk.controls().contains(&issue));

    desk.backend.queue("issue_invoice", applied());
    desk.backend.queue("invoice", Ok(detail()));
    desk.backend.queue("settlement", Ok(settlement()));
    let frame = desk.press("invoices.issue");
    assert!(frame.shows("2026-0005"), "back on the record");

    let calls = asked(&desk, "issue_invoice");
    assert_eq!(calls.len(), 2, "{calls:?}");
    assert!(calls[0].contains("DryRun"), "{calls:?}");
    assert!(calls[1].contains("Confirm(PlanToken("), "{calls:?}");
    assert!(calls.iter().all(|call| !call.contains("Owner")));
    assert_eq!(key_in(&calls[0]), key_in(&calls[1]));
}

#[test]
fn changing_an_entry_withdraws_the_plan() {
    let mut desk = reviewing(Language::En);
    desk.backend.queue("issue_invoice", issue_plan());
    desk.press("invoices.review.plan");
    enter(&mut desk, "invoices.field.rate", "0.92");
    let issue = desk.screen.tr("invoices.issue");
    assert!(!desk.controls().contains(&issue));
}

#[test]
fn a_stale_plan_opens_the_conflict_and_keeps_the_entries() {
    let mut desk = reviewing(Language::It);
    enter(&mut desk, "invoices.field.rate", "0,92");
    desk.backend.queue("issue_invoice", issue_plan());
    desk.press("invoices.review.plan");
    desk.backend
        .queue("issue_invoice", refused(BackendError::PlanStale));
    let changed = InvoiceDetail {
        revision: 3,
        ..draft()
    };
    desk.backend.queue("invoice", Ok(changed));
    let frame = desk.press("invoices.issue");
    assert!(
        desk.shows(&frame, "shell.conflict.title"),
        "{:?}",
        frame.texts
    );
    assert!(frame.shows("0,92"));
    let issue = desk.screen.tr("invoices.issue");
    assert!(!desk.controls().contains(&issue), "the old plan is gone");

    desk.press("shell.conflict.keep");
    desk.backend.queue("issue_invoice", issue_plan());
    let frame = desk.press("invoices.review.plan");
    assert!(frame.shows("0,92"));
    let last = asked(&desk, "issue_invoice").pop().expect("a call");
    assert!(last.contains("rate: \"0.92\""), "{last}");
    assert!(last.contains(", 3, IssueInvoice"), "{last}");
}

#[test]
fn a_retry_reuses_the_idempotency_key_and_the_token() {
    let mut desk = reviewing(Language::En);
    desk.backend.queue("issue_invoice", issue_plan());
    desk.press("invoices.review.plan");
    desk.backend
        .queue("issue_invoice", refused(BackendError::Busy));
    let frame = desk.press("invoices.issue");
    assert!(desk.shows(&frame, "failure.busy"), "{:?}", frame.texts);

    desk.backend.queue("issue_invoice", applied());
    desk.backend.queue("invoice", Ok(detail()));
    desk.backend.queue("settlement", Ok(settlement()));
    desk.press("invoices.issue");
    let calls = asked(&desk, "issue_invoice");
    assert_eq!(calls.len(), 3, "{calls:?}");
    assert_eq!(calls[1], calls[2], "the same commit");
}

#[test]
fn a_missing_rate_is_told_on_the_rate_field() {
    let mut desk = reviewing(Language::En);
    desk.backend.queue(
        "issue_invoice",
        refused(BackendError::Rule(RuleViolation::RateRequired)),
    );
    let frame = desk.press("invoices.review.plan");
    assert!(
        desk.shows(&frame, "rule.rate_required"),
        "{:?}",
        frame.texts
    );
    assert_eq!(frame.focused, desk.screen.tr("invoices.field.rate"));
}

#[test]
fn a_negative_net_names_the_component() {
    let mut desk = opened(Language::En, discounted());
    desk.press("invoices.edit");
    desk.backend.queue::<InvoiceDetail>(
        "update_invoice_draft",
        Err(BackendError::Rule(RuleViolation::NegativeNet)),
    );
    enter(&mut desk, "invoices.field.notes", "Urgent");
    let frame = desk.press("shell.commit.save");
    assert!(desk.shows(&frame, "rule.negative_net"), "{:?}", frame.texts);
    assert!(frame.shows("1. Loyalty"), "{:?}", frame.texts);
    assert!(frame.shows("Urgent"), "the entry stays");

    let call = asked(&desk, "update_invoice_draft").remove(0);
    assert!(call.contains("notes: Set(\"Urgent\")"), "{call}");
    assert!(call.contains("components: None"), "unchanged: {call}");
}

#[test]
fn an_empty_list_offers_one_action_that_creates_a_draft() {
    let mut desk = Desk::with_rows(Language::En, Vec::new());
    let client = desk
        .backend
        .create_client(&new_client(), None)
        .expect("a client");
    let frame = desk.sync();
    assert!(desk.shows(&frame, "shell.state.no_data"));
    desk.press("invoices.new");
    desk.press("invoices.client.choose");
    desk.backend.queue("billable_jobs", Ok(billable(client.id)));
    desk.press_named(&format!("Aster · {}", client.code));
    let frame = desk.sync();
    assert!(frame.shows("JB-4"), "{:?}", frame.texts);
    assert!(desk.shows(&frame, "invoices.exclusion.job_not_completed"));
    desk.press_named("JB-3 · 1,000.00 EUR");

    desk.backend
        .queue::<InvoiceDetail>("create_invoice_draft", Err(BackendError::Busy));
    let frame = desk.press("shell.commit.save");
    assert!(desk.shows(&frame, "failure.busy"), "{:?}", frame.texts);
    desk.backend.queue("create_invoice_draft", Ok(draft()));
    desk.backend.queue("invoice", Ok(draft()));
    let frame = desk.press("shell.commit.save");
    assert!(desk.shows(&frame, "invoices.value.not_numbered"));

    let calls = asked(&desk, "create_invoice_draft");
    assert_eq!(calls.len(), 2);
    assert_eq!(key_in(&calls[0]), key_in(&calls[1]));
    assert!(calls[0].contains("currency: \"EUR\""), "{}", calls[0]);
}

fn new_client() -> NewClient {
    NewClient {
        kind: PartyKind::Client,
        name: "Aster".to_owned(),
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
        currency: Some("EUR".to_owned()),
        minimum_fee: None,
        invoice_threshold: None,
        invoice_period: None,
        payment_terms_days: None,
    }
}

fn billable(client: ClientId) -> Page<BillableJob> {
    let job = |n: u8, reason: Option<ExclusionReason>| BillableJob {
        job: JobId(id(n)),
        code: format!("JB-{n}"),
        client,
        client_name: "Aster".to_owned(),
        project: None,
        currency: "EUR".to_owned(),
        amount: Some(money("1000.00", "EUR")),
        eligible: reason.is_none(),
        reason,
        billing: JobBilling::Unbilled,
    };
    Page {
        rows: vec![job(3, None), job(4, Some(ExclusionReason::NotCompleted))],
        next: None,
        total: None,
    }
}

#[test]
fn voiding_needs_a_reason_and_a_plan() {
    let mut desk = opened(
        Language::En,
        InvoiceDetail {
            settlements: Vec::new(),
            ..detail()
        },
    );
    desk.backend
        .queue("finance_today", Ok::<_, BackendError>(day("2026-05-02")));
    desk.press("invoices.void");
    let confirm = desk.screen.tr("invoices.void.confirm");
    assert!(!desk.controls().contains(&confirm), "no plan, no commit");
    let frame = desk.press("invoices.void.plan");
    assert!(
        desk.shows(&frame, "field_reason.required"),
        "{:?}",
        frame.texts
    );
    assert!(asked(&desk, "void_invoice").is_empty());

    let reason = desk.screen.required("invoices.field.reason");
    desk.screen.enter(&mut desk.model, &reason, "Wrong client");
    desk.backend.queue("void_invoice", void_plan());
    let frame = desk.press("invoices.void.plan");
    assert!(frame.shows("1,000.00 USD"), "{:?}", frame.texts);
    desk.backend.queue("void_invoice", applied());
    desk.backend.queue("invoice", Ok(voided()));
    desk.backend.queue("list_invoices", page(Vec::new()));
    let frame = desk.press("invoices.void.confirm");
    assert!(
        desk.shows(&frame, "invoices.field.voided_on"),
        "{:?}",
        frame.texts
    );

    let calls = asked(&desk, "void_invoice");
    assert_eq!(calls.len(), 2, "{calls:?}");
    assert!(calls[0].contains("DryRun"), "{calls:?}");
    assert!(calls[1].contains("Confirm(PlanToken("), "{calls:?}");
    assert!(calls[1].contains("reason: \"Wrong client\""), "{calls:?}");
}

#[test]
fn what_blocks_a_void_is_named_and_the_action_is_off() {
    let found = InvoiceDetail {
        settlements: Vec::new(),
        void_blockers: vec![reference(RecordKind::CreditNote, 6, "CN-0001")],
        ..detail()
    };
    let mut desk = opened(Language::En, found);
    let frame = desk.sync();
    assert!(
        desk.shows(&frame, "invoices.void.blocked"),
        "{:?}",
        frame.texts
    );
    assert!(frame.shows("CN-0001"));
    let void = desk.screen.tr("invoices.void");
    assert!(!desk.controls().contains(&void));
}

#[test]
fn a_void_invoice_is_corrected_into_a_draft_naming_the_jobs_left_out() {
    let mut desk = opened(Language::En, voided());
    desk.backend
        .queue::<InvoiceDetail>("correct_invoice", Err(BackendError::Busy));
    let frame = desk.press("invoices.correct");
    assert!(desk.shows(&frame, "failure.busy"), "{:?}", frame.texts);

    let correction = InvoiceDetail {
        excluded_jobs: vec![(JobId(id(4)), ExclusionReason::AlreadyBilled)],
        ..draft()
    };
    desk.backend
        .queue("correct_invoice", Ok(correction.clone()));
    desk.backend.queue("invoice", Ok(correction));
    let frame = desk.press("invoices.correct");
    assert!(
        desk.shows(&frame, "invoices.excluded_jobs"),
        "{:?}",
        frame.texts
    );
    assert!(desk.shows(&frame, "invoices.exclusion.job_already_billed"));

    let calls = asked(&desk, "correct_invoice");
    assert_eq!(calls.len(), 2);
    assert_eq!(key_in(&calls[0]), key_in(&calls[1]));
}

#[test]
fn discarding_a_draft_is_confirmed_and_returns_to_the_list() {
    let mut desk = opened(Language::En, draft());
    desk.press("invoices.discard");
    assert!(asked(&desk, "discard_invoice_draft").is_empty());
    desk.backend.queue(
        "discard_invoice_draft",
        Ok(DiscardedDraft {
            id: reference(RecordKind::Invoice, 5, ""),
            released_jobs: vec![JobId(id(3))],
        }),
    );
    desk.backend.queue("list_invoices", page(Vec::new()));
    let frame = desk.press("invoices.discard.confirm");
    assert!(
        desk.shows(&frame, "shell.state.no_data"),
        "{:?}",
        frame.texts
    );
}
