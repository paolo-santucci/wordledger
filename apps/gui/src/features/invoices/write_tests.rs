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

// FR-19: every record that blocks voiding is labelled.

fn settlement_ref(n: u8) -> RecordRef {
    RecordRef {
        kind: RecordKind::Settlement,
        id: id(n),
        code: None,
        number: None,
    }
}

fn other_leg(kind: RecordKind, n: u8, code: &str) -> LegView {
    LegView {
        role: LegRole::Target,
        record: RecordRef {
            kind,
            id: id(n),
            code: Some(code.to_owned()),
            number: None,
        },
        seq: 2,
        amount: money("600.00", "USD"),
        posted_share: Availability::Available(money("552.00", "EUR")),
        effective_share: Availability::Available(money("552.00", "EUR")),
    }
}

/// A settlement of the invoice, with the other leg where there is one.
fn blocker(kind: SettlementKindView, n: u8, other: Option<LegView>) -> SettlementView {
    let mut view = settlement();
    view.id = Some(SettlementId(id(n)));
    view.kind = kind;
    view.legs.extend(other);
    view
}

fn blocked(refs: Vec<RecordRef>, views: Vec<SettlementView>) -> super::worker::Invoice {
    super::worker::Invoice {
        detail: InvoiceDetail {
            void_blockers: refs,
            ..detail()
        },
        settlements: views,
        excluded: Vec::new(),
    }
}

fn labels(language: Language, invoice: &super::worker::Invoice) -> Vec<String> {
    let texts = crate::i18n::catalog(language);
    super::view_record::blocker_labels(invoice, &super::view_record::Page { language, texts })
}

#[test]
fn a_payment_and_a_refund_blocker_show_kind_date_and_code() {
    let invoice = blocked(
        vec![settlement_ref(8), settlement_ref(9)],
        vec![
            blocker(
                SettlementKindView::PaymentAllocation,
                8,
                Some(other_leg(RecordKind::Payment, 11, "PAY-11")),
            ),
            blocker(
                SettlementKindView::RefundAllocation,
                9,
                Some(other_leg(RecordKind::Refund, 12, "RFD-12")),
            ),
        ],
    );
    let texts = crate::i18n::catalog(Language::En);
    let on = super::view::date(Some(day("2026-03-20")), Language::En, texts);
    let found = labels(Language::En, &invoice);
    assert_eq!(found.len(), 2, "{found:?}");
    for (label, kind, code) in [
        (
            &found[0],
            "invoices.settlement_kind.payment_allocation",
            "PAY-11",
        ),
        (
            &found[1],
            "invoices.settlement_kind.refund_allocation",
            "RFD-12",
        ),
    ] {
        assert!(label.contains(texts.tr(kind)), "{label}");
        assert!(label.contains(&on), "{label}");
        assert!(label.contains(code), "{label}");
    }
}

#[test]
fn write_off_rounding_and_legacy_blockers_show_kind_and_date() {
    let kinds = [
        (
            SettlementKindView::WriteOff,
            "invoices.settlement_kind.write_off",
        ),
        (
            SettlementKindView::Rounding,
            "invoices.settlement_kind.rounding",
        ),
        (
            SettlementKindView::LegacyPhantom,
            "invoices.settlement_kind.legacy_phantom",
        ),
    ];
    let texts = crate::i18n::catalog(Language::It);
    let on = super::view::date(Some(day("2026-03-20")), Language::It, texts);
    for (n, (kind, word)) in (20..).zip(kinds) {
        let invoice = blocked(vec![settlement_ref(n)], vec![blocker(kind, n, None)]);
        let found = labels(Language::It, &invoice);
        assert_eq!(found.len(), 1, "{found:?}");
        assert!(found[0].contains(texts.tr(word)), "{found:?}");
        assert!(found[0].contains(&on), "{found:?}");
    }
}

#[test]
fn a_mixed_list_keeps_every_entry_in_order() {
    let invoice = blocked(
        vec![
            reference(RecordKind::CreditNote, 6, "CN-0001"),
            settlement_ref(8),
            settlement_ref(21),
        ],
        vec![
            blocker(
                SettlementKindView::PaymentAllocation,
                8,
                Some(other_leg(RecordKind::Payment, 11, "PAY-11")),
            ),
            blocker(SettlementKindView::WriteOff, 21, None),
        ],
    );
    let found = labels(Language::En, &invoice);
    assert_eq!(found.len(), 3, "{found:?}");
    assert_eq!(found[0], "CN-0001");
    assert!(found[1].contains("PAY-11"), "{found:?}");
    assert!(found.iter().all(|label| !label.is_empty()));
}

#[test]
fn a_settlement_without_its_view_still_gets_a_label() {
    for language in [Language::En, Language::It] {
        let invoice = blocked(vec![settlement_ref(8)], Vec::new());
        let found = labels(language, &invoice);
        let word = crate::i18n::catalog(language).tr("invoices.settlement_kind.unknown");
        assert_eq!(found, [word.to_owned()]);
        assert!(!word.is_empty() && word != "invoices.settlement_kind.unknown");
    }
}

#[test]
fn no_blockers_give_no_labels_and_no_field() {
    let invoice = blocked(Vec::new(), Vec::new());
    assert!(labels(Language::En, &invoice).is_empty());
    let mut desk = opened(Language::En, detail());
    let frame = desk.sync();
    assert!(!desk.shows(&frame, "invoices.field.blockers"));
}

/// FR-19 end to end: the records a real backend reports as blocking, in the
/// view. Linux only: the test runs again in a child of the test binary whose
/// `XDG_DATA_HOME` is its own, as the search tests do.
#[cfg(target_os = "linux")]
mod real_backend {
    use std::path::PathBuf;
    use std::process::Command as Process;
    use std::{env, fs};

    use wl_backend_api::*;
    use wl_backend_local::GuiBackend;

    use super::{Desk, row};

    const CHILD: &str = "WL_BLOCKERS_CHILD";
    const PROFILE: &str = "blockers-build";

    fn isolated(test: &str, body: impl FnOnce(&PathBuf)) {
        if let Some(work) = env::var_os(CHILD) {
            let work = PathBuf::from(work);
            body(&work);
            fs::write(work.join("ran"), "").unwrap();
            return;
        }
        let work = env::temp_dir().join(format!("wl-blockers-{}-{test}", std::process::id()));
        fs::create_dir_all(&work).unwrap();
        let module = module_path!().split_once("::").unwrap().1;
        let status = Process::new(env::current_exe().unwrap())
            .args(["--exact", &format!("{module}::{test}"), "--nocapture"])
            .env(CHILD, &work)
            .env("XDG_DATA_HOME", work.join("data"))
            .status()
            .unwrap();
        let ran = work.join("ran").exists();
        let _ = fs::remove_dir_all(&work);
        assert!(
            status.success() && ran,
            "{test} failed in its child process"
        );
    }

    fn day(text: &str) -> CivilDate {
        CivilDate::parse(text).unwrap()
    }

    /// Plans, then confirms what the plan showed.
    fn confirmed<T>(run: impl Fn(Execution) -> Result<Outcome<T>>) -> T {
        let Ok(Outcome::Planned(plan)) = run(Execution::DryRun) else {
            panic!("a dry run did not plan");
        };
        match run(Execution::Confirm(plan.token)) {
            Ok(Outcome::Applied(value)) => value,
            other => panic!("not applied: {:?}", other.err()),
        }
    }

    fn client(gui: &GuiBackend) -> ClientId {
        let client = NewClient {
            kind: PartyKind::Client,
            name: "Zephyr Studio".to_owned(),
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
        };
        gui.create_client(&client, None).unwrap().id
    }

    fn job(gui: &GuiBackend, client: ClientId) -> JobId {
        let job = NewJob {
            client,
            project: None,
            contact: None,
            name: "Synthetic job".to_owned(),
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
                rate: RateChoice::Manual("100.00".to_owned()),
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

    fn issued_invoice(gui: &GuiBackend, client: ClientId) -> InvoiceDetail {
        let revision = gui.issuer_get().unwrap().revision;
        let issuer = IssuerInput {
            legal_name: "Synthetic Studio".to_owned(),
            address: "1 Test Street".to_owned(),
            country: Some("IT".to_owned()),
            vat_id: None,
            tax_code: None,
            email: None,
            phone: None,
            payment_details: None,
            logo: Default::default(),
        };
        gui.issuer_save(revision, &issuer).unwrap();
        let draft = NewInvoiceDraft {
            client,
            currency: "EUR".to_owned(),
            jobs: vec![job(gui, client)],
            components: Vec::new(),
            notes: None,
            due_on: None,
        };
        let draft = gui.create_invoice_draft(&draft, None).unwrap();
        let request = IssueInvoice {
            document: IssueDocumentOptions {
                template: None,
                language: Some(Language::En),
                format: ArchiveChoice::OrdinaryConfirmed,
            },
            issue_on: day("2026-01-10"),
            due_on: None,
            rate: None,
        };
        confirmed(|ex| {
            gui.issue_invoice(
                draft.id,
                draft.revision,
                &request,
                None,
                ex,
                &CancelToken::default(),
            )
        })
    }

    fn allocation(invoice: InvoiceId, amount: &str) -> AllocationInput {
        AllocationInput {
            document: DocumentTarget::Invoice(invoice),
            document_amount: amount.to_owned(),
            cash_amount: None,
            effective_on: None,
        }
    }

    /// A payment recorded without allocations, then allocated to the invoice.
    fn paid(gui: &GuiBackend, invoice: &InvoiceDetail) {
        let request = NewCashMovement {
            client: invoice.client,
            currency: "EUR".to_owned(),
            date: day("2026-02-01"),
            amounts: CashAmounts::Gross("30.00".to_owned()),
            rate: None,
            fee: None,
            method: None,
            reference: None,
            notes: None,
            allocations: Vec::new(),
        };
        let payment = confirmed(|ex| gui.record_payment(&request, None, ex));
        let (id, revision) = (PaymentId(payment.row.id.id), payment.row.revision);
        let on = [allocation(invoice.id, "30.00")];
        confirmed(|ex| gui.allocate_payment(id, revision, &on, None, ex));
    }

    fn written_off(gui: &GuiBackend, invoice: &InvoiceDetail) {
        let request = NewAdjustment {
            invoice: invoice.id,
            kind: AdjustmentKind::WriteOff,
            amount: "10.00".to_owned(),
            effective_on: day("2026-02-10"),
            reason: "Synthetic".to_owned(),
        };
        confirmed(|ex| gui.record_adjustment(&request, None, ex));
    }

    fn credited(gui: &GuiBackend, invoice: &InvoiceDetail) {
        let line = gui.invoice(invoice.id).unwrap().lines[0].id;
        let request = NewCreditNoteDraft {
            invoice: invoice.id,
            scope: CreditScope::Lines(vec![CreditLineInput {
                invoice_line: line,
                amount: "20.00".to_owned(),
            }]),
            notes: None,
        };
        let draft = gui.create_credit_note_draft(&request, None).unwrap();
        let issue = IssueCreditNote {
            document: IssueDocumentOptions {
                template: None,
                language: Some(Language::En),
                format: ArchiveChoice::OrdinaryConfirmed,
            },
            issue_on: day("2026-03-01"),
        };
        let (id, revision) = (CreditNoteId(draft.row.id.id), draft.row.revision);
        confirmed(|ex| {
            gui.issue_credit_note(id, revision, &issue, None, ex, &CancelToken::default())
        });
    }

    #[test]
    fn a_real_backend_blockers_are_all_listed_and_void_is_off() {
        isolated(
            "a_real_backend_blockers_are_all_listed_and_void_is_off",
            |_| {
                let gui = GuiBackend::open_profile(PROFILE).unwrap();
                gui.create_dataset(UserConfirmed::by_owner()).unwrap();
                let client = client(&gui);
                let issued = issued_invoice(&gui, client);
                paid(&gui, &issued);
                written_off(&gui, &issued);
                credited(&gui, &issued);

                let found = gui.invoice(issued.id).unwrap();
                assert_eq!(found.void_blockers.len(), 3, "{:?}", found.void_blockers);
                let views: Vec<SettlementView> = found
                    .settlements
                    .iter()
                    .map(|record| gui.settlement(SettlementId(record.id)).unwrap())
                    .collect();

                let mut desk = Desk::with_rows(Language::En, vec![row()]);
                desk.backend.queue("invoice", Ok(found.clone()));
                for view in views {
                    desk.backend.queue("settlement", Ok(view));
                }
                desk.open("2026-0005");
                let frame = desk.sync();
                assert!(
                    desk.shows(&frame, "invoices.void.blocked"),
                    "{:?}",
                    frame.texts
                );
                let void = desk.screen.tr("invoices.void");
                assert!(!desk.controls().contains(&void));
                let shown = frame.texts.join("\n");
                for word in [
                    "invoices.settlement_kind.payment_allocation",
                    "invoices.settlement_kind.write_off",
                ] {
                    assert!(shown.contains(&desk.screen.tr(word)), "{word}: {shown}");
                }
                let credit = found
                    .void_blockers
                    .iter()
                    .find(|record| record.kind == RecordKind::CreditNote);
                let credit = credit.expect("the credit note blocks");
                let name = credit.number.as_deref().or(credit.code.as_deref()).unwrap();
                assert!(shown.contains(name), "{name}: {shown}");
            },
        );
    }
}

// --- TASK-19: the destructive roles of the invoice actions (BUG-009, FR-27, C12, C51) ---

use eframe::egui;

use crate::forms::flow::window::assert_roles;

fn named(desk: &Desk, keys: &[&'static str]) -> Vec<String> {
    keys.iter().map(|key| desk.screen.tr(key)).collect()
}

#[test]
fn discarding_a_draft_and_voiding_an_invoice_are_destructive_and_the_rest_is_not() {
    let mut desk = opened(Language::En, draft());
    desk.sync();
    let roles = (
        named(&desk, &["invoices.discard"]),
        named(&desk, &["invoices.review", "invoices.edit"]),
    );
    assert_roles(&mut desk.model, Language::En, (&roles.0, &roles.1), "draft");

    let found = InvoiceDetail {
        settlements: Vec::new(),
        ..detail()
    };
    let mut desk = opened(Language::En, found);
    desk.sync();
    let roles = (named(&desk, &["invoices.void"]), Vec::new());
    assert_roles(
        &mut desk.model,
        Language::En,
        (&roles.0, &roles.1),
        "issued",
    );
}

#[test]
fn the_accepts_of_a_void_and_a_discard_are_destructive_and_cancel_has_the_focus() {
    let mut desk = opened(Language::En, draft());
    let frame = desk.press("invoices.discard");
    let cancel = desk.screen.tr("shell.commit.cancel");
    assert_eq!(frame.focused, cancel);
    let roles = (
        named(&desk, &["invoices.discard.confirm"]),
        vec![cancel.clone()],
    );
    assert_roles(
        &mut desk.model,
        Language::En,
        (&roles.0, &roles.1),
        "discard",
    );
    let enter = egui::Event::Key {
        key: egui::Key::Enter,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: egui::Modifiers::default(),
    };
    desk.screen.frame(&mut desk.model, vec![enter]);
    desk.sync();
    assert!(
        asked(&desk, "discard_invoice_draft").is_empty(),
        "Enter accepts nothing"
    );

    let found = InvoiceDetail {
        settlements: Vec::new(),
        ..detail()
    };
    let mut desk = opened(Language::En, found);
    desk.backend
        .queue("finance_today", Ok::<_, BackendError>(day("2026-05-02")));
    let frame = desk.press("invoices.void");
    assert_eq!(frame.focused, desk.screen.tr("shell.commit.cancel"));
    let reason = desk.screen.required("invoices.field.reason");
    desk.screen.enter(&mut desk.model, &reason, "Wrong client");
    desk.backend.queue("void_invoice", void_plan());
    desk.press("invoices.void.plan");
    let roles = (
        named(&desk, &["invoices.void.confirm"]),
        named(&desk, &["invoices.void.plan"]),
    );
    assert_roles(&mut desk.model, Language::En, (&roles.0, &roles.1), "void");
}

#[test]
fn the_accept_of_an_issue_review_is_not_destructive() {
    let mut desk = reviewing(Language::En);
    desk.sync();
    let roles = (
        Vec::new(),
        named(&desk, &["invoices.issue", "shell.commit.cancel"]),
    );
    assert_roles(&mut desk.model, Language::En, (&roles.0, &roles.1), "issue");
}
