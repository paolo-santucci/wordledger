//! The invoice, credit-note and numbering use cases over an in-memory dataset.

#[path = "support/finance_fake.rs"]
mod finance_fake;

use finance_fake::{Data, Fake, now};
use wl_application::finance::{
    LedgerRef, StoredLeg, StoredLegacyInvoice, StoredSettlement, credits, eligibility, invoices,
    numbering,
};
use wl_application::{AuditAction, AuditSeq, StoredClient, StoredJob, StoredJobPricing};
use wl_backend_api::*;
use wl_domain::{CivilDate, HumanCode, RecordId};

fn id(byte: u8) -> RecordId {
    RecordId::from_bytes([byte; 16])
}

fn acme() -> ClientId {
    ClientId(id(1))
}

fn other() -> ClientId {
    ClientId(id(2))
}

fn job_id(n: u8) -> JobId {
    JobId(id(0x60 + n))
}

fn date(text: &str) -> CivilDate {
    CivilDate::parse(text).unwrap()
}

fn code(text: &str) -> HumanCode {
    HumanCode::parse(text).unwrap()
}

fn client(id: ClientId, number: u32) -> StoredClient {
    StoredClient {
        id,
        code: code(&format!("CL-{number:06}")),
        kind: "client".to_owned(),
        name: format!("Synthetic client {number}"),
        company: None,
        salutation: None,
        address: None,
        country: None,
        website: None,
        application_info: None,
        vat_id: None,
        tax_code: None,
        notes: None,
        locale: None,
        currency: "EUR".to_owned(),
        minimum_fee_minor: None,
        minimum_fee_scope: None,
        invoice_threshold_minor: None,
        invoice_period: None,
        payment_terms_days: Some(60),
        pm_contact: None,
        converted_at: None,
        archived_at: None,
        created_at: now(),
        revision: 0,
    }
}

fn job(n: u8, currency: &str, amount_minor: i64) -> StoredJob {
    StoredJob {
        id: job_id(n),
        code: code(&format!("JB-{n:06}")),
        client: acme(),
        project: None,
        contact: None,
        name: format!("Synthetic job {n}"),
        client_reference: None,
        po_number: None,
        service_group: None,
        service: None,
        currency: currency.to_owned(),
        pricing: StoredJobPricing::Legacy {
            quantity: "1".to_owned(),
            unit_price_minor: amount_minor,
            amount_minor,
        },
        assigned_at: None,
        deadline_at: None,
        completed_at: None,
        cancelled_at: None,
        status: "delivered".to_owned(),
        work_notes: None,
        instructions: None,
        origin_quote: None,
        origin_quote_item: None,
        created_at: now(),
        revision: 0,
    }
}

/// Base currency EUR, two clients, jobs 1 and 2 in EUR and job 3 in USD.
fn world() -> Fake {
    let fake = Fake::default();
    fake.edit(|data| {
        data.clients = vec![client(acme(), 1), client(other(), 2)];
        data.jobs = vec![
            job(1, "EUR", 100_000),
            job(2, "EUR", 50_000),
            job(3, "USD", 100_000),
        ];
    });
    fake
}

fn component(kind: ComponentKind, value: ComponentValue) -> ComponentInput {
    ComponentInput {
        kind,
        label: "Synthetic component".to_owned(),
        value,
        taxable: false,
    }
}

fn fixed(text: &str) -> ComponentValue {
    ComponentValue::Fixed(text.to_owned())
}

fn proposal(currency: &str, jobs: &[u8], components: Vec<ComponentInput>) -> NewInvoiceDraft {
    NewInvoiceDraft {
        client: acme(),
        currency: currency.to_owned(),
        jobs: jobs.iter().map(|n| job_id(*n)).collect(),
        components,
        notes: None,
        due_on: None,
    }
}

fn draft(fake: &Fake, currency: &str, jobs: &[u8]) -> InvoiceDetail {
    draft_with(fake, currency, jobs, Vec::new())
}

fn draft_with(
    fake: &Fake,
    currency: &str,
    jobs: &[u8],
    components: Vec<ComponentInput>,
) -> InvoiceDetail {
    let request = proposal(currency, jobs, components);
    invoices::create_draft(&fake.runner(), &request, None).unwrap()
}

fn issue_request(issue_on: &str) -> IssueInvoice {
    IssueInvoice {
        document: Default::default(),
        issue_on: date(issue_on),
        due_on: None,
        rate: None,
    }
}

fn usd_rate() -> Option<RateInput> {
    Some(RateInput {
        rate: "0.92".to_owned(),
        rate_on: date("2027-01-10"),
        catalogue_rate: None,
    })
}

/// Shows the plan of a sensitive operation and confirms it.
fn confirmed<T>(run: impl Fn(Execution) -> Result<Outcome<T>>) -> Result<T> {
    let Outcome::Planned(plan) = run(Execution::DryRun)? else {
        panic!("a dry run applies nothing");
    };
    match run(Execution::Confirm(plan.token))? {
        Outcome::Applied(value) => Ok(value),
        Outcome::Planned(_) => panic!("a confirmed operation is applied"),
    }
}

fn planned<T>(outcome: Result<Outcome<T>>) -> Plan {
    match outcome {
        Ok(Outcome::Planned(plan)) => plan,
        Ok(Outcome::Applied(_)) => panic!("a dry run applies nothing"),
        Err(error) => panic!("{error:?}"),
    }
}

fn try_issue(fake: &Fake, draft: &InvoiceDetail, request: &IssueInvoice) -> Result<InvoiceDetail> {
    confirmed(|execution| {
        invoices::issue(
            &fake.runner(),
            draft.id,
            draft.revision,
            request,
            None,
            execution,
        )
    })
}

fn issued(fake: &Fake, currency: &str, jobs: &[u8]) -> InvoiceDetail {
    let draft = draft(fake, currency, jobs);
    let request = IssueInvoice {
        rate: if currency == "USD" { usd_rate() } else { None },
        ..issue_request("2027-01-10")
    };
    try_issue(fake, &draft, &request).unwrap()
}

fn invoice(fake: &Fake, id: InvoiceId) -> InvoiceDetail {
    invoices::get(&fake.runner(), id).unwrap()
}

fn void_request(on: &str) -> VoidDocument {
    VoidDocument {
        voided_on: date(on),
        reason: "Synthetic reason".to_owned(),
    }
}

fn try_void(fake: &Fake, invoice: &InvoiceDetail, on: &str) -> Result<InvoiceDetail> {
    let request = void_request(on);
    confirmed(|execution| {
        invoices::void(
            &fake.runner(),
            invoice.id,
            invoice.revision,
            &request,
            execution,
        )
    })
}

fn credit_draft(fake: &Fake, invoice: InvoiceId, scope: CreditScope) -> Result<CreditNoteView> {
    let request = NewCreditNoteDraft {
        invoice,
        scope,
        notes: None,
    };
    credits::create_draft(&fake.runner(), &request, None)
}

fn line_credit(invoice: &InvoiceDetail, line: usize, amount: &str) -> CreditScope {
    CreditScope::Lines(vec![CreditLineInput {
        invoice_line: invoice.lines[line].id,
        amount: amount.to_owned(),
    }])
}

fn note_id(note: &CreditNoteView) -> CreditNoteId {
    CreditNoteId(note.row.id.id)
}

fn try_credit_issue(fake: &Fake, note: &CreditNoteView) -> Result<CreditNoteView> {
    let request = IssueCreditNote {
        document: Default::default(),
        issue_on: date("2027-01-10"),
    };
    confirmed(|execution| {
        let run = fake.runner();
        credits::issue(
            &run,
            note_id(note),
            note.row.revision,
            &request,
            None,
            execution,
        )
    })
}

fn issued_credit(fake: &Fake, invoice: InvoiceId, scope: CreditScope) -> CreditNoteView {
    let note = credit_draft(fake, invoice, scope).unwrap();
    try_credit_issue(fake, &note).unwrap()
}

fn try_credit_void(fake: &Fake, note: &CreditNoteView) -> Result<CreditNoteView> {
    let request = void_request("2027-01-10");
    confirmed(|execution| {
        let run = fake.runner();
        credits::void(&run, note_id(note), note.row.revision, &request, execution)
    })
}

/// Posts a settlement of `amount_minor` on an invoice that nothing settled yet.
fn settle(fake: &Fake, invoice: InvoiceId, kind: &str, amount_minor: i64, base_minor: i64) {
    fake.edit(|data: &mut Data| {
        let currency = data.invoices[0].currency.clone();
        data.settlements.push(StoredSettlement {
            id: SettlementId(id(0x99)),
            kind: kind.to_owned(),
            client: acme(),
            effective_on: date("2027-01-10"),
            base_currency: "EUR".to_owned(),
            difference_kind: "none".to_owned(),
            difference_minor: None,
            implied_rate: None,
            policy: "fin-alloc/1".to_owned(),
            reason: None,
            created_at: now(),
            audit_seq: AuditSeq(1),
            legs: vec![StoredLeg {
                id: id(0x98),
                role: "target".to_owned(),
                record: LedgerRef::Invoice(invoice),
                seq: 1,
                currency,
                amount_minor,
                base_minor: Some(base_minor),
            }],
        });
    });
}

fn pay(fake: &Fake, invoice: InvoiceId, amount_minor: i64, base_minor: i64) {
    settle(
        fake,
        invoice,
        "payment_allocation",
        amount_minor,
        base_minor,
    );
}

fn text(amount: &Amount) -> String {
    format!("{} {}", amount.amount, amount.currency)
}

fn rule<T: std::fmt::Debug>(result: Result<T>, violation: RuleViolation) {
    assert_eq!(result.unwrap_err(), BackendError::Rule(violation));
}

fn input(prefix: &str, client: Option<ClientId>) -> NumberingInput {
    NumberingInput {
        kind: DocumentKind::Invoice,
        client,
        prefix: prefix.to_owned(),
        suffix: String::new(),
        min_digits: 4,
        reset: ResetPeriod::Yearly,
    }
}

// Eligibility.

type Spoil = fn(&mut Data);

#[test]
fn fr_fin_05_an_issue_rate_is_normalized_before_it_is_parsed() {
    let fake = world();
    let proposed = draft(&fake, "USD", &[3]);
    let mut request = issue_request("2027-01-10");
    request.rate = usd_rate().map(|rate| RateInput {
        rate: "1.20".to_owned(),
        ..rate
    });

    let issued = try_issue(&fake, &proposed, &request).unwrap();

    assert_eq!(issued.rate.unwrap().rate, "1.2");
}

#[test]
fn fr_fin_01_jobs_that_cannot_be_billed_are_listed_with_their_reason() {
    let fake = world();
    fake.edit(|data| {
        data.jobs[0].status = "open".to_owned();
        data.jobs[2].status = "cancelled".to_owned();
        data.jobs[2].cancelled_at = Some(now());
    });
    draft(&fake, "EUR", &[2]);
    let mut query = BillableQuery {
        include_excluded: true,
        ..BillableQuery::default()
    };

    let page = PageRequest::default();
    let listed = eligibility::billable_jobs(&fake.runner(), &query, &page).unwrap();

    let reasons: Vec<_> = listed
        .rows
        .iter()
        .map(|row| (row.job, row.reason))
        .collect();
    assert_eq!(
        reasons,
        [
            (job_id(1), Some(ExclusionReason::NotCompleted)),
            (job_id(2), Some(ExclusionReason::AlreadyBilled)),
            (job_id(3), Some(ExclusionReason::Cancelled)),
        ]
    );
    assert!(matches!(listed.rows[1].billing, JobBilling::Draft { .. }));
    query.include_excluded = false;
    let eligible = eligibility::billable_jobs(&fake.runner(), &query, &page).unwrap();
    assert!(eligible.rows.is_empty());
}

#[test]
fn fr_fin_02_a_job_that_cannot_be_billed_is_refused_by_a_draft() {
    let cases: [(Spoil, BackendError); 7] = [
        (
            |data| data.jobs[0].status = "open".to_owned(),
            BackendError::Rule(RuleViolation::JobNotCompleted),
        ),
        (
            |data| data.jobs[0].cancelled_at = Some(now()),
            BackendError::Rule(RuleViolation::RecordCancelled),
        ),
        (
            |data| {
                data.legacy_billing
                    .push((job_id(1), LegacyInvoiceId(id(0x71))))
            },
            BackendError::Rule(RuleViolation::JobLegacyBilled),
        ),
        (
            |data| data.jobs[0] = job(1, "EUR", -1),
            BackendError::Rule(RuleViolation::JobHasNoAmount),
        ),
        (
            |data| data.jobs[0].client = other(),
            BackendError::Rule(RuleViolation::ClientMismatch),
        ),
        (
            |data| data.jobs[0].currency = "USD".to_owned(),
            BackendError::CurrencyMismatch,
        ),
        (
            |data| data.jobs[0].currency = "ZZZ".to_owned(),
            BackendError::UnknownCurrency,
        ),
    ];
    for (spoil, refused) in cases {
        let fake = world();
        fake.edit(spoil);
        let request = proposal("EUR", &[1], Vec::new());

        let result = invoices::create_draft(&fake.runner(), &request, None);

        assert_eq!(result.unwrap_err(), refused);
        assert!(fake.data().invoices.is_empty());
    }
}

#[test]
fn fr_fin_03_a_reserved_job_is_released_when_its_line_or_draft_is_removed() {
    let fake = world();
    let first = draft(&fake, "EUR", &[1, 2]);
    rule(
        invoices::create_draft(&fake.runner(), &proposal("EUR", &[1], Vec::new()), None),
        RuleViolation::JobAlreadyBilled,
    );

    let patch = InvoiceDraftPatch {
        remove_jobs: vec![job_id(1)],
        ..InvoiceDraftPatch::default()
    };
    let edited = invoices::update_draft(&fake.runner(), first.id, first.revision, &patch).unwrap();

    assert_eq!(text(&edited.totals.total), "500.00 EUR");
    assert_eq!(fake.data().billing.len(), 1);
    let gone = invoices::discard_draft(&fake.runner(), first.id, edited.revision).unwrap();
    assert_eq!(gone.released_jobs, [job_id(2)]);
    assert!(fake.data().billing.is_empty());
    assert!(fake.data().numbers.is_empty());
}

#[test]
fn fr_fin_04_drafts_and_calculations_take_no_number() {
    let fake = world();
    let proposed = CalculateInvoice::Proposed {
        client: acme(),
        currency: "EUR".to_owned(),
        jobs: vec![job_id(1)],
        components: vec![component(
            ComponentKind::Tax,
            ComponentValue::Percent("22".to_owned()),
        )],
    };

    let totals = invoices::calculate(&fake.runner(), &proposed).unwrap();

    assert_eq!(text(&totals.total), "1220.00 EUR");
    assert!(fake.take_calls().is_empty());
    let saved = draft(&fake, "EUR", &[1]);
    assert_eq!(saved.number, None);
    assert!(!fake.take_calls().contains(&"set_counter"));
}

#[test]
fn fr_fin_04_a_repeated_create_returns_the_same_draft() {
    let fake = world();
    let request = proposal("EUR", &[1], Vec::new());
    let key = IdempotencyKey("synthetic-key-1".to_owned());

    let first = invoices::create_draft(&fake.runner(), &request, Some(&key)).unwrap();
    let again = invoices::create_draft(&fake.runner(), &request, Some(&key)).unwrap();

    assert_eq!(first.id, again.id);
    assert_eq!(fake.data().invoices.len(), 1);
}

// Issue.

#[test]
fn fr_fin_05_a_foreign_currency_needs_a_rate_and_writes_nothing_without_it() {
    let fake = world();
    let saved = draft(&fake, "USD", &[3]);
    fake.take_calls();

    let request = issue_request("2027-01-10");
    let result = try_issue(&fake, &saved, &request);

    rule(result, RuleViolation::RateRequired);
    assert!(fake.take_calls().is_empty());
}

#[test]
fn fr_fin_05_the_base_currency_takes_no_rate() {
    let fake = world();
    let saved = draft(&fake, "EUR", &[1]);
    let request = IssueInvoice {
        rate: usd_rate(),
        ..issue_request("2027-01-10")
    };

    rule(
        try_issue(&fake, &saved, &request),
        RuleViolation::RateNotAllowed,
    );
}

#[test]
fn fr_fin_06_the_due_date_follows_the_client_terms() {
    let fake = world();
    let saved = draft(&fake, "EUR", &[1]);

    let posted = try_issue(&fake, &saved, &issue_request("2027-01-10")).unwrap();

    assert_eq!(posted.status, DocumentStatus::Issued);
    assert_eq!(posted.due_on, Some(date("2027-03-11")));
}

#[test]
fn fr_fin_06_a_due_date_before_the_issue_date_is_refused() {
    let fake = world();
    let saved = draft(&fake, "EUR", &[1]);
    let request = IssueInvoice {
        due_on: Some(date("2027-01-09")),
        ..issue_request("2027-01-10")
    };

    rule(
        try_issue(&fake, &saved, &request),
        RuleViolation::DueBeforeIssue,
    );
}

#[test]
fn fr_fin_14_a_dry_run_shows_a_provisional_number_and_takes_none() {
    let fake = world();
    let saved = draft(&fake, "EUR", &[1]);
    let request = issue_request("2027-01-10");
    let dry_run = || {
        planned(invoices::issue(
            &fake.runner(),
            saved.id,
            saved.revision,
            &request,
            None,
            Execution::DryRun,
        ))
    };
    fake.take_calls();

    let (first, second) = (dry_run(), dry_run());

    assert_eq!(first.provisional[0].number, "2027-0001");
    assert_eq!(first.provisional, second.provisional);
    assert!(fake.take_calls().is_empty());

    let posted = try_issue(&fake, &saved, &request).unwrap();

    assert_eq!(posted.number.as_deref(), Some("2027-0001"));
    let data = fake.data();
    let numbered: Vec<_> = data
        .audit
        .iter()
        .enumerate()
        .filter(|(_, entry)| entry.action == AuditAction::NumberAllocate)
        .collect();
    assert_eq!(numbered.len(), 1);
    assert_eq!(
        data.numbers[0].audit_seq,
        AuditSeq(numbered[0].0 as i64 + 1)
    );
}

#[test]
fn fr_fin_19_a_foreign_invoice_freezes_its_rate_and_base_total() {
    let fake = world();

    let posted = issued(&fake, "USD", &[3]);

    assert_eq!(
        posted.base_total.as_ref().map(text).as_deref(),
        Some("920.00 EUR")
    );
    assert_eq!(fake.data().snapshots.len(), 1);
}

#[test]
fn fr_fin_05_an_empty_or_zero_draft_is_not_issued() {
    let fake = world();
    let saved = draft_with(
        &fake,
        "EUR",
        &[1],
        vec![component(ComponentKind::Adjustment, fixed("-1000.00"))],
    );
    let request = issue_request("2027-01-10");
    rule(
        try_issue(&fake, &saved, &request),
        RuleViolation::TotalNotPositive,
    );
    let patch = InvoiceDraftPatch {
        remove_jobs: vec![job_id(1)],
        components: Some(Vec::new()),
        ..InvoiceDraftPatch::default()
    };

    let empty = invoices::update_draft(&fake.runner(), saved.id, saved.revision, &patch).unwrap();

    rule(
        try_issue(&fake, &empty, &request),
        RuleViolation::DraftEmpty,
    );
}

#[test]
fn fr_fin_17_components_that_make_an_amount_negative_are_refused_at_save() {
    let below_zero = vec![component(ComponentKind::Discount, fixed("1000.01"))];
    let mut deduction = component(ComponentKind::Adjustment, fixed("-1200.00"));
    deduction.taxable = true;
    let taxed = vec![
        component(ComponentKind::Adjustment, fixed("500.00")),
        deduction,
        component(ComponentKind::Tax, ComponentValue::Percent("22".to_owned())),
    ];
    for (components, violation) in [
        (below_zero, RuleViolation::NegativeNet),
        (taxed, RuleViolation::NegativeTaxBasis),
    ] {
        let fake = world();
        let request = proposal("EUR", &[1], components);

        rule(
            invoices::create_draft(&fake.runner(), &request, None),
            violation,
        );
    }
}

#[test]
fn fr_fin_08_a_posted_invoice_is_not_a_draft() {
    let fake = world();
    let posted = issued(&fake, "EUR", &[1]);
    let run = fake.runner();

    rule(
        invoices::discard_draft(&run, posted.id, posted.revision),
        RuleViolation::NotADraft,
    );
    rule(
        invoices::correct(&run, posted.id, posted.revision, None),
        RuleViolation::NotVoided,
    );
}

#[test]
fn fr_fin_50_a_legacy_invoice_is_read_only() {
    let fake = world();
    fake.edit(|data| {
        data.legacy_invoices.push(StoredLegacyInvoice {
            id: LegacyInvoiceId(id(0x72)),
            code: code("IV-000900"),
            client: acme(),
            status: "issued".to_owned(),
            currency: "EUR".to_owned(),
            issue_on: date("2026-01-01"),
            total_minor: 100,
            base_currency: "EUR".to_owned(),
            base_total_minor: 100,
            fx_rate: None,
            created_at: now(),
            revision: 0,
        });
    });

    let result = invoices::discard_draft(&fake.runner(), InvoiceId(id(0x72)), 0);

    rule(result, RuleViolation::LegacyReadOnly);
}

#[test]
fn fr_fin_14_a_backdated_issue_is_warned_about() {
    let fake = world();
    issued(&fake, "EUR", &[1]);
    let saved = draft(&fake, "EUR", &[2]);
    let request = issue_request("2027-01-05");

    let plan = planned(invoices::issue(
        &fake.runner(),
        saved.id,
        saved.revision,
        &request,
        None,
        Execution::DryRun,
    ));

    let Some(FinancialPreview::InvoiceIssue(preview)) = plan.financial.map(|preview| *preview)
    else {
        panic!("an issue shows its figures");
    };
    assert_eq!(preview.warnings, [IssueWarning::IssueDateBeforeLastNumber]);
    assert_eq!(plan.provisional[0].number, "2027-0002");
}

// Void and correction.

#[test]
fn fr_fin_10_a_void_is_refused_while_money_is_allocated() {
    let fake = world();
    let posted = issued(&fake, "EUR", &[1]);
    pay(&fake, posted.id, 100, 100);

    rule(
        try_void(&fake, &posted, "2027-01-11"),
        RuleViolation::VoidBlocked,
    );
}

#[test]
fn fr_fin_10_a_draft_and_a_void_invoice_cannot_be_voided() {
    let fake = world();
    let saved = draft(&fake, "EUR", &[1]);
    rule(
        try_void(&fake, &saved, "2027-01-11"),
        RuleViolation::DocumentNotIssued,
    );
    let posted = try_issue(&fake, &saved, &issue_request("2027-01-10")).unwrap();

    let voided = try_void(&fake, &posted, "2027-01-11").unwrap();

    rule(
        try_void(&fake, &voided, "2027-01-11"),
        RuleViolation::DocumentVoid,
    );
}

#[test]
fn fr_fin_11_a_voided_invoice_is_corrected_by_a_new_draft() {
    let fake = world();
    let posted = issued(&fake, "EUR", &[1, 2]);
    let voided = try_void(&fake, &posted, "2027-01-11").unwrap();
    assert_eq!(voided.number, posted.number);
    assert!(fake.data().billing.is_empty());
    fake.edit(|data| data.jobs[1].status = "open".to_owned());

    let corrected = invoices::correct(&fake.runner(), voided.id, voided.revision, None).unwrap();

    assert_eq!(corrected.status, DocumentStatus::Draft);
    assert_eq!(
        corrected.corrects.map(|record| record.id),
        Some(posted.id.0)
    );
    assert_eq!(corrected.lines.len(), 1);
    assert_eq!(
        corrected.excluded_jobs,
        [(job_id(2), ExclusionReason::NotCompleted)]
    );
}

// Credit notes.

#[test]
fn fr_fin_31_fin_fx_t12_a_credit_reduces_the_balance_before_it_refunds() {
    let fake = world();
    let posted = issued(&fake, "USD", &[3]);
    pay(&fake, posted.id, 70_000, 64_400);
    let note = credit_draft(&fake, posted.id, line_credit(&posted, 0, "400.00")).unwrap();
    let request = IssueCreditNote {
        document: Default::default(),
        issue_on: date("2027-01-10"),
    };

    let plan = planned(credits::issue(
        &fake.runner(),
        note_id(&note),
        note.row.revision,
        &request,
        None,
        Execution::DryRun,
    ));

    let Some(FinancialPreview::CreditIssue(preview)) = plan.financial.map(|preview| *preview)
    else {
        panic!("a credit issue shows its split");
    };
    assert_eq!(text(&preview.reduction), "300.00 USD");
    assert_eq!(text(&preview.refundable), "100.00 USD");
    assert_eq!(text(&preview.base_total), "368.00 EUR");
    assert_eq!(text(&preview.invoice_after.outstanding), "0.00 USD");
    assert_eq!(plan.provisional[0].number, "NC-2027-0001");

    let posted_note = try_credit_issue(&fake, &note).unwrap();

    assert_eq!(
        posted_note.base_total.as_ref().map(text).as_deref(),
        Some("368.00 EUR")
    );
    assert!(posted_note.reduction_settlement.is_some());
    let after = invoice(&fake, posted.id).balance.unwrap();
    assert_eq!(text(&after.outstanding), "0.00 USD");
    assert_eq!(text(&after.refundable_credit), "100.00 USD");
    rule(
        try_void(&fake, &invoice(&fake, posted.id), "2027-01-12"),
        RuleViolation::VoidBlocked,
    );
}

#[test]
fn fr_fin_33_voiding_a_credit_note_restores_the_balance() {
    let fake = world();
    let posted = issued(&fake, "USD", &[3]);
    let note = issued_credit(&fake, posted.id, CreditScope::Remainder);
    assert_eq!(
        text(&invoice(&fake, posted.id).balance.unwrap().outstanding),
        "0.00 USD"
    );

    let voided = try_credit_void(&fake, &note).unwrap();

    assert_eq!(voided.row.status, DocumentStatus::Void);
    assert_eq!(voided.number, note.number);
    let after = invoice(&fake, posted.id).balance.unwrap();
    assert_eq!(text(&after.outstanding), "1000.00 USD");
    assert_eq!(text(&after.historical_base_remaining), "920.00 EUR");
    rule(try_credit_void(&fake, &voided), RuleViolation::DocumentVoid);
}

#[test]
fn fr_fin_33_credit_notes_are_voided_latest_first() {
    let fake = world();
    let posted = issued(&fake, "EUR", &[1]);
    let first = issued_credit(&fake, posted.id, line_credit(&posted, 0, "100.00"));
    issued_credit(&fake, posted.id, line_credit(&posted, 0, "100.00"));
    let first = credits::get(&fake.runner(), note_id(&first)).unwrap();

    rule(
        try_credit_void(&fake, &first),
        RuleViolation::CreditVoidOrder,
    );
}

#[test]
fn fr_fin_31_a_credit_needs_an_issued_invoice_and_something_left() {
    let fake = world();
    let saved = draft(&fake, "EUR", &[1]);
    rule(
        credit_draft(&fake, saved.id, CreditScope::Remainder),
        RuleViolation::DocumentNotIssued,
    );
    let posted = try_issue(&fake, &saved, &issue_request("2027-01-10")).unwrap();
    rule(
        credit_draft(&fake, posted.id, line_credit(&posted, 0, "1000.01")),
        RuleViolation::CreditLineExceeded,
    );
    rule(
        credit_draft(&fake, posted.id, CreditScope::Lines(Vec::new())),
        RuleViolation::DraftEmpty,
    );
    issued_credit(&fake, posted.id, CreditScope::Remainder);

    rule(
        credit_draft(&fake, posted.id, CreditScope::Remainder),
        RuleViolation::CreditNothingLeft,
    );
}

#[test]
fn fr_fin_32_a_credit_never_exceeds_the_invoice() {
    let fake = world();
    let discount = vec![component(ComponentKind::Discount, fixed("900.00"))];
    let saved = draft_with(&fake, "EUR", &[1], discount);
    let posted = try_issue(&fake, &saved, &issue_request("2027-01-10")).unwrap();

    rule(
        credit_draft(&fake, posted.id, line_credit(&posted, 0, "1000.00")),
        RuleViolation::CreditExceedsInvoice,
    );
}

#[test]
fn fr_fin_32_a_credit_never_refunds_more_than_was_paid() {
    let fake = world();
    let posted = issued(&fake, "EUR", &[1]);
    settle(&fake, posted.id, "write_off", 100_000, 100_000);
    let note = credit_draft(&fake, posted.id, CreditScope::Remainder).unwrap();

    rule(
        try_credit_issue(&fake, &note),
        RuleViolation::CreditExceedsRefundable,
    );
}

#[test]
fn fr_fin_17_a_percentage_expense_is_refused() {
    let fake = world();
    let percent = ComponentValue::Percent("10".to_owned());
    let request = proposal(
        "EUR",
        &[1],
        vec![component(ComponentKind::Expense, percent)],
    );

    let result = invoices::create_draft(&fake.runner(), &request, None);

    assert_eq!(
        result.unwrap_err(),
        BackendError::Validation(FieldError {
            field: FieldId::InvoiceComponents,
            reason: FieldReason::PercentNotAllowed,
        })
    );
}

#[test]
fn fr_fin_33_a_refunded_credit_note_cannot_be_voided() {
    let fake = world();
    let posted = issued(&fake, "EUR", &[1]);
    pay(&fake, posted.id, 100_000, 100_000);
    let note = issued_credit(&fake, posted.id, CreditScope::Remainder);
    fake.edit(|data| {
        let mut refund = data.settlements[0].clone();
        refund.id = SettlementId(id(0x97));
        refund.kind = "refund_allocation".to_owned();
        refund.legs[0].id = id(0x96);
        refund.legs[0].role = "target".to_owned();
        refund.legs[0].record = LedgerRef::CreditNote(note_id(&note));
        data.settlements.push(refund);
    });
    let note = credits::get(&fake.runner(), note_id(&note)).unwrap();

    assert_eq!(note.void_blockers.len(), 1);
    rule(try_credit_void(&fake, &note), RuleViolation::VoidBlocked);
}

#[test]
fn fr_fin_31_documents_are_not_dated_before_what_they_act_on() {
    let fake = world();
    let posted = issued(&fake, "EUR", &[1]);
    let order = |field| {
        BackendError::Validation(FieldError {
            field,
            reason: FieldReason::DateOrder,
        })
    };
    let note = credit_draft(&fake, posted.id, CreditScope::Remainder).unwrap();
    let early = IssueCreditNote {
        document: Default::default(),
        issue_on: date("2027-01-09"),
    };

    let credit = credits::issue(
        &fake.runner(),
        note_id(&note),
        note.row.revision,
        &early,
        None,
        Execution::DryRun,
    );
    let void = try_void(&fake, &posted, "2027-01-09");

    assert_eq!(credit.unwrap_err(), order(FieldId::CreditNoteIssueOn));
    assert_eq!(void.unwrap_err(), order(FieldId::DocumentVoidedOn));
}

// Numbering and the base currency.

#[test]
fn fr_fin_12_an_archived_global_sequence_is_not_replaced() {
    let fake = world();
    let run = fake.runner();
    let saved = numbering::define(&run, &input("A-{YYYY}-", None)).unwrap();
    numbering::archive(&run, saved.id.unwrap(), saved.revision.unwrap()).unwrap();
    let draft = draft(&fake, "EUR", &[1]);

    let result = try_issue(&fake, &draft, &issue_request("2027-01-10"));

    rule(result, RuleViolation::NumberingNotConfigured);
}

#[test]
fn fr_fin_12_a_client_sequence_takes_precedence() {
    let fake = world();
    numbering::define(&fake.runner(), &input("ACME-{YYYY}-", Some(acme()))).unwrap();

    let posted = issued(&fake, "EUR", &[1]);

    assert_eq!(posted.number.as_deref(), Some("ACME-2027-0001"));
}

#[test]
fn fr_fin_13_sequences_refuse_overlaps_bad_formats_and_used_values() {
    let fake = world();
    let run = fake.runner();
    let posted = issued(&fake, "EUR", &[1]);
    assert!(posted.number.is_some());
    let stored = numbering::list(&run).unwrap().remove(0);
    let (id, rev) = (stored.id.unwrap(), stored.revision.unwrap());

    rule(
        numbering::define(&run, &input("B-{YYYY}-", None)),
        RuleViolation::SequenceOverlap,
    );
    rule(
        numbering::define(&run, &input("{YYYY}-", Some(acme()))),
        RuleViolation::SequenceOverlap,
    );
    rule(
        numbering::define(&run, &input("no year-", Some(acme()))),
        RuleViolation::SequenceFormat,
    );
    rule(
        numbering::set_next(&run, id, rev, "2027", 1),
        RuleViolation::NextValueUsed,
    );
    rule(
        numbering::set_next(&run, id, rev, "2027-01", 9),
        RuleViolation::SequenceFormat,
    );
    let moved = numbering::set_next(&run, id, rev, "2027", 40).unwrap();
    assert_eq!(moved.counters[0].next_value, 40);
    let next = issued(&fake, "EUR", &[2]);
    assert_eq!(next.number.as_deref(), Some("2027-0040"));
}

#[test]
fn fr_fin_14_a_number_already_in_use_is_refused() {
    let fake = world();
    fake.edit(|data| data.jobs[1].code = code("JB-000001"));
    let like_job_codes = NumberingInput {
        min_digits: 6,
        reset: ResetPeriod::Never,
        ..input("JB-", None)
    };
    numbering::define(&fake.runner(), &like_job_codes).unwrap();
    let saved = draft(&fake, "EUR", &[1]);

    let result = try_issue(&fake, &saved, &issue_request("2027-01-10"));

    rule(result, RuleViolation::NumberCollision);
}

#[test]
fn fr_fin_39_the_base_currency_is_locked_by_a_posted_record() {
    let fake = world();
    let run = fake.runner();
    let revision = 1_i64 << 32;

    let changed = numbering::set_base_currency(&run, "CHF", revision).unwrap();

    assert_eq!(changed.currency, "CHF");
    numbering::set_base_currency(&run, "EUR", changed.revision).unwrap();
    issued(&fake, "EUR", &[1]);
    rule(
        numbering::set_base_currency(&run, "CHF", revision + 2),
        RuleViolation::BaseCurrencyLocked,
    );
}

#[test]
fn ec_40_the_base_currency_is_read_with_its_lock_state_and_revision() {
    let fake = world();
    let run = fake.runner();

    let open = numbering::base_currency(&run).unwrap();
    let changed = numbering::set_base_currency(&run, "CHF", open.revision).unwrap();
    let reread = numbering::base_currency(&run).unwrap();
    numbering::set_base_currency(&run, "EUR", reread.revision).unwrap();
    issued(&fake, "EUR", &[1]);
    let locked = numbering::base_currency(&run).unwrap();

    assert_eq!((open.currency.as_str(), open.locked), ("EUR", false));
    assert_eq!(reread, changed);
    assert_eq!((locked.currency.as_str(), locked.locked), ("EUR", true));
}
