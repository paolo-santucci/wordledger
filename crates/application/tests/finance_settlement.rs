//! The cash, settlement and rate use cases over an in-memory dataset.

#[path = "support/finance_fake.rs"]
mod finance_fake;

use finance_fake::{Fake, now};
use wl_application::finance::{StoredLegacyInvoice, cash, credits, invoices, rates, settlement};
use wl_application::{StoredClient, StoredJob, StoredJobPricing};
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
        payment_terms_days: None,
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

fn world() -> Fake {
    let fake = Fake::default();
    fake.edit(|data| data.clients = vec![client(acme(), 1), client(other(), 2)]);
    fake
}

/// An invoice of one job, issued on 2027-01-10; `rate` for a foreign one.
fn issued(fake: &Fake, currency: &str, amount_minor: i64, rate: Option<&str>) -> InvoiceDetail {
    let n = u8::try_from(fake.data().jobs.len()).unwrap() + 1;
    fake.edit(|data| data.jobs.push(job(n, currency, amount_minor)));
    let draft = draft(fake, currency, n);
    let request = IssueInvoice {
        document: Default::default(),
        issue_on: date("2027-01-10"),
        due_on: None,
        rate: rate.map(rate_input),
    };
    confirmed(|execution| {
        let run = fake.runner();
        invoices::issue(&run, draft.id, draft.revision, &request, None, execution)
    })
    .unwrap()
}

fn draft(fake: &Fake, currency: &str, n: u8) -> InvoiceDetail {
    let request = NewInvoiceDraft {
        client: acme(),
        currency: currency.to_owned(),
        jobs: vec![job_id(n)],
        components: Vec::new(),
        notes: None,
        due_on: None,
    };
    invoices::create_draft(&fake.runner(), &request, None).unwrap()
}

fn rate_input(rate: &str) -> RateInput {
    RateInput {
        rate: rate.to_owned(),
        rate_on: date("2027-01-10"),
        catalogue_rate: None,
    }
}

fn confirmed<T>(run: impl Fn(Execution) -> Result<Outcome<T>>) -> Result<T> {
    let Outcome::Planned(plan) = run(Execution::DryRun)? else {
        panic!("a dry run applies nothing");
    };
    match run(Execution::Confirm(plan.token))? {
        Outcome::Applied(value) => Ok(value),
        Outcome::Planned(_) => panic!("a confirmed operation is applied"),
    }
}

fn movement(currency: &str, gross: &str, rate: Option<&str>) -> NewCashMovement {
    NewCashMovement {
        client: acme(),
        currency: currency.to_owned(),
        date: date("2027-01-10"),
        amounts: CashAmounts::Gross(gross.to_owned()),
        rate: rate.map(rate_input),
        fee: None,
        method: None,
        reference: None,
        notes: None,
        allocations: Vec::new(),
    }
}

fn net_only(currency: &str, net: &str) -> NewCashMovement {
    NewCashMovement {
        amounts: CashAmounts::NetOnly(net.to_owned()),
        ..movement(currency, "1", None)
    }
}

fn fee(currency: &str, amount: &str) -> FeeInput {
    FeeInput {
        currency: currency.to_owned(),
        amount: amount.to_owned(),
        rate: None,
        fee_on: date("2027-01-10"),
    }
}

fn to(document: DocumentTarget, amount: &str) -> AllocationInput {
    AllocationInput {
        document,
        document_amount: amount.to_owned(),
        cash_amount: None,
        effective_on: None,
    }
}

fn on_invoice(invoice: &InvoiceDetail, amount: &str) -> AllocationInput {
    to(DocumentTarget::Invoice(invoice.id), amount)
}

fn with_cash(allocation: AllocationInput, cash_amount: &str) -> AllocationInput {
    AllocationInput {
        cash_amount: Some(cash_amount.to_owned()),
        ..allocation
    }
}

fn pay(fake: &Fake, request: &NewCashMovement) -> Result<CashView> {
    confirmed(|execution| cash::record_payment(&fake.runner(), request, None, execution))
}

fn refund(fake: &Fake, request: &NewCashMovement) -> Result<CashView> {
    confirmed(|execution| cash::record_refund(&fake.runner(), request, None, execution))
}

fn paid(fake: &Fake, mut request: NewCashMovement, allocations: Vec<AllocationInput>) -> CashView {
    request.allocations = allocations;
    pay(fake, &request).unwrap()
}

fn payment_id(view: &CashView) -> PaymentId {
    PaymentId(view.row.id.id)
}

fn payment(fake: &Fake, view: &CashView) -> CashView {
    cash::payment(&fake.runner(), payment_id(view)).unwrap()
}

fn invoice(fake: &Fake, invoice: &InvoiceDetail) -> InvoiceDetail {
    invoices::get(&fake.runner(), invoice.id).unwrap()
}

fn allocate(
    fake: &Fake,
    view: &CashView,
    allocations: &[AllocationInput],
) -> Result<Vec<SettlementView>> {
    let (id, rev) = (payment_id(view), payment(fake, view).row.revision);
    confirmed(|execution| {
        let run = fake.runner();
        settlement::allocate_payment(&run, id, rev, allocations, None, execution)
    })
}

fn adjustment(invoice: &InvoiceDetail, amount: &str) -> NewAdjustment {
    NewAdjustment {
        invoice: invoice.id,
        kind: AdjustmentKind::WriteOff,
        amount: amount.to_owned(),
        effective_on: date("2027-01-10"),
        reason: "Synthetic reason".to_owned(),
    }
}

fn adjust(fake: &Fake, request: &NewAdjustment) -> Result<SettlementView> {
    confirmed(|execution| settlement::adjust(&fake.runner(), request, None, execution))
}

fn reversal(on: &str) -> Reversal {
    Reversal {
        effective_on: date(on),
        reason: "Synthetic reason".to_owned(),
    }
}

/// The revision of the document a stored settlement targets.
fn target_revision(fake: &Fake, view: &SettlementView) -> i64 {
    let target = view.legs.iter().find(|leg| leg.role == LegRole::Target);
    let target = &target.unwrap().record;
    match target.kind {
        RecordKind::Invoice => {
            let id = InvoiceId(target.id);
            invoices::get(&fake.runner(), id).unwrap().revision
        }
        _ => {
            let id = CreditNoteId(target.id);
            credits::get(&fake.runner(), id).unwrap().row.revision
        }
    }
}

fn reverse(fake: &Fake, view: &SettlementView, on: &str) -> Result<SettlementView> {
    let (id, rev) = (view.id.unwrap(), target_revision(fake, view));
    let request = reversal(on);
    confirmed(|execution| settlement::reverse(&fake.runner(), id, rev, &request, execution))
}

fn reverse_payment(fake: &Fake, view: &CashView, on: &str) -> Result<CashView> {
    let (id, rev) = (payment_id(view), payment(fake, view).row.revision);
    let request = reversal(on);
    confirmed(|execution| cash::reverse_payment(&fake.runner(), id, rev, &request, execution))
}

fn simulate(fake: &Fake, proposal: &SettlementProposal) -> SettlementPreview {
    settlement::simulate(&fake.runner(), proposal).unwrap()
}

/// A USD 1000 invoice at 0.92 with USD 700 paid and USD 400 credited, which
/// leaves USD 100 refundable.
fn refundable() -> (Fake, InvoiceDetail, CashView, CreditNoteView) {
    let fake = world();
    let billed = issued(&fake, "USD", 100_000, Some("0.92"));
    let receipt = paid(
        &fake,
        movement("USD", "700", Some("0.92")),
        vec![on_invoice(&billed, "700")],
    );
    let request = NewCreditNoteDraft {
        invoice: billed.id,
        scope: CreditScope::Lines(vec![CreditLineInput {
            invoice_line: billed.lines[0].id,
            amount: "400".to_owned(),
        }]),
        notes: None,
    };
    let note = credits::create_draft(&fake.runner(), &request, None).unwrap();
    let issue = IssueCreditNote {
        document: Default::default(),
        issue_on: date("2027-01-10"),
    };
    let note = confirmed(|execution| {
        let run = fake.runner();
        let id = CreditNoteId(note.row.id.id);
        credits::issue(&run, id, note.row.revision, &issue, None, execution)
    })
    .unwrap();
    (fake, billed, receipt, note)
}

fn on_note(note: &CreditNoteView, amount: &str) -> AllocationInput {
    to(
        DocumentTarget::CreditNote(CreditNoteId(note.row.id.id)),
        amount,
    )
}

fn text(amount: &Amount) -> String {
    format!("{} {}", amount.amount, amount.currency)
}

fn value(amount: &Availability<Amount>) -> String {
    match amount {
        Availability::Available(amount) => text(amount),
        Availability::Unavailable(reason) => format!("{reason:?}"),
    }
}

fn outstanding(fake: &Fake, billed: &InvoiceDetail) -> String {
    text(&invoice(fake, billed).balance.unwrap().outstanding)
}

/// Asserts that `run` is refused with `violation` and writes nothing.
fn refused<T: std::fmt::Debug>(
    fake: &Fake,
    violation: RuleViolation,
    run: impl FnOnce() -> Result<T>,
) {
    fake.take_calls();
    assert_eq!(run().unwrap_err(), BackendError::Rule(violation));
    assert!(fake.take_calls().is_empty());
}

#[test]
fn fr_fin_24_fin_fx_t01_a_payment_allocation_posts_the_realized_fx() {
    let fake = world();
    let billed = issued(&fake, "USD", 100_000, Some("0.92"));
    let receipt = paid(
        &fake,
        movement("USD", "1000", Some("0.95")),
        vec![on_invoice(&billed, "1000")],
    );

    let posted = &receipt.settlements[0];
    assert_eq!(posted.difference_kind, DifferenceKind::RealizedFx);
    assert_eq!(value(&posted.posted_difference), "30.00 EUR");
    assert_eq!(value(&receipt.base_gross), "950.00 EUR");
    assert_eq!(text(&receipt.row.unallocated), "0.00 USD");
    assert_eq!(outstanding(&fake, &billed), "0.00 USD");
    let stored = settlement::get(&fake.runner(), posted.id.unwrap()).unwrap();
    assert_eq!(&stored, posted);
}

#[test]
fn fr_fin_23_fin_fx_t13_two_currencies_need_both_amounts() {
    let fake = world();
    let billed = issued(&fake, "USD", 100_000, Some("0.92"));
    let receipt = paid(&fake, movement("GBP", "800", Some("1.1875")), Vec::new());
    let one = on_invoice(&billed, "1000");

    refused(&fake, RuleViolation::AmountsRequired, || {
        allocate(&fake, &receipt, std::slice::from_ref(&one))
    });
    let posted = allocate(&fake, &receipt, &[with_cash(one, "800")]).unwrap();

    assert_eq!(value(&posted[0].posted_difference), "30.00 EUR");
    assert_eq!(posted[0].implied_rate.as_deref(), Some("1.25"));
    assert_eq!(posted[0].rates.len(), 2);
}

#[test]
fn fr_fin_26_fin_fx_t08_reversing_the_middle_allocation_adjusts_the_later_share() {
    let fake = world();
    let billed = issued(&fake, "USD", 100, Some("0.92"));
    let parts = ["0.33", "0.33", "0.34"].map(|part| on_invoice(&billed, part));
    let receipt = paid(&fake, movement("USD", "1", Some("0.92")), parts.to_vec());
    let middle = &receipt.settlements[1];
    let proposal = SettlementProposal::Reverse {
        settlement: middle.id.unwrap(),
        effective_on: date("2027-01-10"),
    };
    let preview = simulate(&fake, &proposal);

    let posted = reverse(&fake, middle, "2027-01-10").unwrap();

    let on_the_invoice: Vec<_> = posted
        .adjustments
        .iter()
        .filter(|row| row.leg == LegRole::Target)
        .map(|row| text(&row.base_delta))
        .collect();
    assert_eq!(on_the_invoice, ["-0.31 EUR", "0.01 EUR"]);
    assert_eq!(preview.adjustments, posted.adjustments);
    assert_eq!(value(&posted.legs[0].effective_share), "0.00 EUR");
    assert!(posted.reversal.is_some());
    assert_eq!(outstanding(&fake, &billed), "0.33 USD");
    assert_eq!(text(&payment(&fake, &receipt).row.unallocated), "0.33 USD");
    refused(&fake, RuleViolation::AlreadyReversed, || {
        reverse(&fake, &posted, "2027-01-10")
    });
}

#[test]
fn fr_fin_22_neither_the_document_nor_the_movement_can_be_over_allocated() {
    let fake = world();
    let billed = issued(&fake, "EUR", 10_000, None);
    let large = paid(&fake, movement("EUR", "200", None), Vec::new());
    let small = paid(&fake, movement("EUR", "50", None), Vec::new());

    refused(&fake, RuleViolation::OverAllocatedDocument, || {
        allocate(&fake, &large, &[on_invoice(&billed, "100.01")])
    });
    refused(&fake, RuleViolation::OverAllocatedCash, || {
        allocate(&fake, &small, &[on_invoice(&billed, "50.01")])
    });
    let halves = [on_invoice(&billed, "60"), on_invoice(&billed, "40.01")];
    refused(&fake, RuleViolation::OverAllocatedDocument, || {
        allocate(&fake, &large, &halves)
    });
}

#[test]
fn fr_fin_29_a_net_only_receipt_settles_at_most_what_was_observed() {
    let fake = world();
    let billed = issued(&fake, "EUR", 95_000, None);
    let mut request = net_only("EUR", "945");
    request.allocations = vec![on_invoice(&billed, "950")];

    refused(&fake, RuleViolation::OverAllocatedCash, || {
        pay(&fake, &request)
    });
    let receipt = paid(&fake, request, vec![on_invoice(&billed, "945")]);

    assert_eq!(outstanding(&fake, &billed), "5.00 EUR");
    assert_eq!(value(&receipt.row.gross), "NetOnlyMovement");
    assert_eq!(value(&receipt.row.net), "945.00 EUR");
    assert_eq!(value(&receipt.base_gross), "NetOnlyMovement");
    assert!(receipt.row.fee.is_none() && receipt.fee.is_none());
    assert_eq!(receipt.row.flags, [FinanceFlag::IncompleteMovement]);
    let posted = &receipt.settlements[0];
    assert_eq!(value(&posted.posted_difference), "NetOnlyMovement");
    assert!(fake.data().fees.is_empty());

    let with_fee = NewCashMovement {
        fee: Some(fee("EUR", "5")),
        ..net_only("EUR", "945")
    };
    refused(&fake, RuleViolation::NetOnlyNotAllowed, || {
        pay(&fake, &with_fee)
    });
}

#[test]
fn fr_fin_28_a_fee_is_apart_from_the_gross_that_earns_the_fx() {
    let fake = world();
    let billed = issued(&fake, "USD", 100_000, Some("0.92"));
    let request = NewCashMovement {
        fee: Some(fee("EUR", "5")),
        ..movement("EUR", "950", None)
    };

    let receipt = paid(
        &fake,
        request,
        vec![with_cash(on_invoice(&billed, "1000"), "950")],
    );

    let posted = &receipt.settlements[0];
    assert_eq!(value(&posted.posted_difference), "30.00 EUR");
    assert_eq!(value(&receipt.row.gross), "950.00 EUR");
    assert_eq!(value(&receipt.row.net), "945.00 EUR");
    assert_eq!(text(&receipt.fee.unwrap().base), "5.00 EUR");
}

#[test]
fn fr_fin_05_a_rate_is_required_for_a_foreign_amount_only() {
    let fake = world();
    refused(&fake, RuleViolation::RateRequired, || {
        pay(&fake, &movement("USD", "1", None))
    });
    refused(&fake, RuleViolation::RateNotAllowed, || {
        pay(&fake, &movement("EUR", "1", Some("0.92")))
    });
    let foreign_fee = NewCashMovement {
        fee: Some(fee("USD", "1")),
        ..movement("EUR", "10", None)
    };
    refused(&fake, RuleViolation::RateRequired, || {
        pay(&fake, &foreign_fee)
    });
    assert_eq!(
        pay(&fake, &movement("EUR", "0", None)).unwrap_err(),
        BackendError::Validation(FieldError {
            field: FieldId::CashAmounts,
            reason: FieldReason::NotPositive,
        })
    );
}

#[test]
fn fr_fin_22_an_allocation_needs_an_issued_document_of_the_same_client() {
    let fake = world();
    let billed = issued(&fake, "EUR", 10_000, None);
    let foreign = NewCashMovement {
        client: other(),
        ..movement("EUR", "100", None)
    };
    let foreign = paid(&fake, foreign, Vec::new());
    let receipt = paid(&fake, movement("EUR", "100", None), Vec::new());

    refused(&fake, RuleViolation::ClientMismatch, || {
        allocate(&fake, &foreign, &[on_invoice(&billed, "1")])
    });
    refused(&fake, RuleViolation::SameCurrencyAmountsDiffer, || {
        let differing = with_cash(on_invoice(&billed, "1"), "2");
        allocate(&fake, &receipt, &[differing])
    });
    refused(&fake, RuleViolation::AllocationBeforePosting, || {
        let early = AllocationInput {
            effective_on: Some(date("2027-01-09")),
            ..on_invoice(&billed, "1")
        };
        allocate(&fake, &receipt, &[early])
    });

    let n = u8::try_from(fake.data().jobs.len()).unwrap() + 1;
    fake.edit(|data| data.jobs.push(job(n, "EUR", 100)));
    let pending = draft(&fake, "EUR", n);
    refused(&fake, RuleViolation::DocumentNotIssued, || {
        allocate(&fake, &receipt, &[on_invoice(&pending, "1")])
    });
    fake.edit(|data| data.invoices[0].status = "void".to_owned());
    refused(&fake, RuleViolation::DocumentVoid, || {
        allocate(&fake, &receipt, &[on_invoice(&billed, "1")])
    });

    fake.edit(|data| {
        data.legacy_invoices.push(StoredLegacyInvoice {
            id: LegacyInvoiceId(id(0x71)),
            code: code("IV-000900"),
            client: acme(),
            status: "issued".to_owned(),
            currency: "EUR".to_owned(),
            issue_on: date("2027-01-01"),
            total_minor: 100,
            base_currency: "EUR".to_owned(),
            base_total_minor: 100,
            fx_rate: None,
            created_at: now(),
            revision: 0,
        });
    });
    refused(&fake, RuleViolation::LegacyReadOnly, || {
        let legacy = DocumentTarget::Invoice(InvoiceId(id(0x71)));
        allocate(&fake, &receipt, &[to(legacy, "1")])
    });
}

#[test]
fn fr_fin_30_an_adjustment_reduces_the_balance_without_cash_and_can_be_undone() {
    let fake = world();
    let billed = issued(&fake, "EUR", 100_000, None);
    paid(
        &fake,
        movement("EUR", "997", None),
        vec![on_invoice(&billed, "997")],
    );
    refused(&fake, RuleViolation::OverAllocatedDocument, || {
        adjust(&fake, &adjustment(&billed, "3.01"))
    });
    let request = adjustment(&billed, "3");
    let preview = simulate(&fake, &SettlementProposal::Adjust(request.clone()));

    let posted = adjust(&fake, &request).unwrap();

    assert_eq!(posted.kind, SettlementKindView::WriteOff);
    assert_eq!(posted.difference_kind, DifferenceKind::NoDifference);
    assert_eq!(preview.settlements[0].legs, posted.legs);
    let balance = invoice(&fake, &billed).balance.unwrap();
    assert_eq!(text(&balance.adjusted), "3.00 EUR");
    assert_eq!(text(&balance.paid), "997.00 EUR");
    assert_eq!(preview.balances[0].after, balance);
    reverse(&fake, &posted, "2027-01-10").unwrap();
    assert_eq!(outstanding(&fake, &billed), "3.00 EUR");
}

#[test]
fn fr_fin_46_a_simulation_equals_the_later_posting_and_writes_nothing() {
    let fake = world();
    let billed = issued(&fake, "USD", 100_000, Some("0.92"));
    let mut request = movement("USD", "400", Some("0.95"));
    request.allocations = vec![on_invoice(&billed, "300")];
    fake.take_calls();

    let preview = simulate(
        &fake,
        &SettlementProposal::Allocate {
            cash: CashSource::ProposedPayment(Box::new(request.clone())),
            allocations: Vec::new(),
        },
    );
    assert!(fake.take_calls().is_empty());
    let Outcome::Planned(plan) =
        cash::record_payment(&fake.runner(), &request, None, Execution::DryRun).unwrap()
    else {
        panic!("a dry run applies nothing");
    };
    let Some(FinancialPreview::Cash(shown)) = plan.financial.as_deref() else {
        panic!("a payment plan previews the cash");
    };
    assert_eq!(shown.settlements, preview);

    let receipt = pay(&fake, &request).unwrap();

    let unposted = SettlementView {
        id: None,
        legs: receipt.settlements[0]
            .legs
            .iter()
            .map(|leg| match leg.role {
                LegRole::Target => leg.clone(),
                LegRole::Source => LegView {
                    record: preview.settlements[0].legs[1].record.clone(),
                    ..leg.clone()
                },
            })
            .collect(),
        ..receipt.settlements[0].clone()
    };
    assert_eq!(preview.settlements, [unposted]);
    assert_eq!(
        preview.balances[0].after,
        invoice(&fake, &billed).balance.unwrap()
    );
    assert_eq!(preview.unallocated_after, Some(receipt.row.unallocated));
}

#[test]
fn fr_fin_26_a_payment_that_backs_refundable_credit_cannot_be_reversed() {
    let (fake, _, receipt, _) = refundable();

    refused(&fake, RuleViolation::CreditDependsOnPayment, || {
        reverse(&fake, &receipt.settlements[0], "2027-01-11")
    });
    let proposal = SettlementProposal::Reverse {
        settlement: receipt.settlements[0].id.unwrap(),
        effective_on: date("2027-01-11"),
    };
    refused(&fake, RuleViolation::CreditDependsOnPayment, || {
        settlement::simulate(&fake.runner(), &proposal)
    });
}

#[test]
fn fr_fin_35_fin_fx_t12_refunds_realize_fx_against_the_credit() {
    let (fake, billed, _, note) = refundable();
    let mut request = movement("USD", "40", Some("0.90"));
    request.allocations = vec![on_note(&note, "40")];

    let first = refund(&fake, &request).unwrap();
    let mut request = movement("USD", "60.01", Some("0.95"));
    request.allocations = vec![on_note(&note, "60.01")];
    refused(&fake, RuleViolation::RefundExceedsCredit, || {
        refund(&fake, &request)
    });
    let second = movement("USD", "60", Some("0.95"));
    let second = refund(&fake, &second).unwrap();
    let preview = simulate(
        &fake,
        &SettlementProposal::Allocate {
            cash: CashSource::Refund(RefundId(second.row.id.id)),
            allocations: vec![on_note(&note, "60")],
        },
    );
    let posted = confirmed(|execution| {
        let run = fake.runner();
        let id = RefundId(second.row.id.id);
        let allocations = [on_note(&note, "60")];
        settlement::allocate_refund(&run, id, second.row.revision, &allocations, None, execution)
    })
    .unwrap();

    assert_eq!(value(&first.settlements[0].posted_difference), "0.80 EUR");
    assert_eq!(value(&posted[0].posted_difference), "-1.80 EUR");
    let after = invoice(&fake, &billed).balance.unwrap();
    assert_eq!(text(&after.refundable_credit), "0.00 USD");
    assert_eq!(preview.balances[0].after, after);
}

#[test]
fn fr_fin_26_a_credit_reduction_is_reversed_only_by_voiding_its_note() {
    let (fake, _, _, note) = refundable();
    let reduction = note.reduction_settlement.unwrap().id;
    let reduction = settlement::get(&fake.runner(), SettlementId(reduction)).unwrap();

    refused(&fake, RuleViolation::AlreadyReversed, || {
        reverse(&fake, &reduction, "2027-01-11")
    });
}

#[test]
fn fr_fin_27_a_movement_is_reversed_only_once_and_after_its_allocations() {
    let fake = world();
    let billed = issued(&fake, "EUR", 10_000, None);
    let receipt = paid(
        &fake,
        movement("EUR", "100", None),
        vec![on_invoice(&billed, "100")],
    );

    refused(&fake, RuleViolation::ActiveAllocations, || {
        reverse_payment(&fake, &receipt, "2027-01-11")
    });
    refused(&fake, RuleViolation::ReversalBeforePosting, || {
        reverse(&fake, &receipt.settlements[0], "2027-01-09")
    });
    reverse(&fake, &receipt.settlements[0], "2027-01-11").unwrap();
    refused(&fake, RuleViolation::ReversalBeforePosting, || {
        reverse_payment(&fake, &receipt, "2027-01-09")
    });
    let reversed = reverse_payment(&fake, &receipt, "2027-01-11").unwrap();

    assert!(reversed.row.reversed);
    assert_eq!(reversed.code, receipt.code);
    assert_eq!(reversed.reversal.unwrap().effective_on, date("2027-01-11"));
    refused(&fake, RuleViolation::AlreadyReversed, || {
        reverse_payment(&fake, &receipt, "2027-01-11")
    });
    refused(&fake, RuleViolation::AlreadyReversed, || {
        allocate(&fake, &receipt, &[on_invoice(&billed, "1")])
    });
    let page = PageRequest::default();
    let listed = cash::list_payments(&fake.runner(), &CashQuery::default(), &page).unwrap();
    assert_eq!(listed.rows.len(), 1);
}

#[test]
fn fr_fin_21_a_keyed_payment_is_recorded_once_and_audited_with_what_it_settled() {
    let fake = world();
    let billed = issued(&fake, "EUR", 10_000, None);
    let mut request = movement("EUR", "100", None);
    request.allocations = vec![on_invoice(&billed, "100")];
    let key = IdempotencyKey("synthetic-key-1".to_owned());
    let audited = fake.data().audit.len();
    let run = |execution| cash::record_payment(&fake.runner(), &request, Some(&key), execution);

    let Outcome::Planned(plan) = run(Execution::DryRun).unwrap() else {
        panic!("a dry run applies nothing");
    };
    let confirm = || match run(Execution::Confirm(plan.token.clone())).unwrap() {
        Outcome::Applied(view) => view,
        Outcome::Planned(_) => panic!("a confirmed operation is applied"),
    };
    let first = confirm();
    let replayed = confirm();

    assert_eq!(replayed, first);
    assert_eq!(fake.data().payments.len(), 1);
    let subjects: Vec<_> = fake.data().audit[audited..]
        .iter()
        .map(|entry| entry.subject.unwrap().id)
        .collect();
    assert_eq!(
        subjects,
        [
            first.row.id.id,
            first.settlements[0].id.unwrap().0,
            billed.id.0
        ]
    );
}

#[test]
fn fr_fin_47_a_plan_of_a_payment_allocated_meanwhile_is_stale() {
    let fake = world();
    let billed = issued(&fake, "EUR", 10_000, None);
    let receipt = paid(&fake, movement("EUR", "100", None), Vec::new());
    let allocations = [on_invoice(&billed, "10")];
    let run = |execution| {
        let (id, rev) = (payment_id(&receipt), receipt.row.revision);
        settlement::allocate_payment(&fake.runner(), id, rev, &allocations, None, execution)
    };
    let Outcome::Planned(plan) = run(Execution::DryRun).unwrap() else {
        panic!("a dry run applies nothing");
    };
    allocate(&fake, &receipt, &allocations).unwrap();

    let stale = run(Execution::Confirm(plan.token));

    assert!(matches!(
        stale,
        Err(BackendError::Conflict | BackendError::PlanStale)
    ));
    assert_eq!(fake.data().settlements.len(), 1);
}

fn new_rate(rate: &str, on: &str) -> NewExchangeRate {
    NewExchangeRate {
        currency: "USD".to_owned(),
        rate: rate.to_owned(),
        rate_on: date(on),
        note: None,
    }
}

#[test]
fn fr_fin_36_a_rate_is_added_once_per_date_and_superseded_without_being_edited() {
    let fake = world();
    let add = |request: &NewExchangeRate| {
        confirmed(|execution| rates::add(&fake.runner(), request, None, execution))
    };
    let first = add(&new_rate("0.92", "2027-01-05")).unwrap();
    assert_eq!(
        add(&new_rate("0.93", "2027-01-05")).unwrap_err(),
        BackendError::Validation(FieldError {
            field: FieldId::RateOn,
            reason: FieldReason::Duplicate,
        })
    );
    let request = new_rate("0.93", "2027-01-05");
    let replace = |execution| {
        rates::supersede(
            &fake.runner(),
            first.id,
            first.revision,
            &request,
            execution,
        )
    };

    let second = confirmed(replace).unwrap();

    assert_eq!(second.superseded, Some(first.id));
    assert_eq!(confirmed(replace).unwrap_err(), BackendError::Conflict);
    assert_eq!(fake.data().rates[0].rate, "0.92");
    let key = RateKey {
        currency: "USD".to_owned(),
        on: date("2027-01-10"),
    };
    let suggested = rates::suggest(&fake.runner(), &key).unwrap().unwrap();
    assert_eq!(suggested.rate, "0.93");
    let page = PageRequest::default();
    let listed = rates::list(&fake.runner(), &RateQuery::default(), &page).unwrap();
    assert_eq!(listed.rows.len(), 2);
    let base = NewExchangeRate {
        currency: "EUR".to_owned(),
        ..new_rate("1", "2027-01-06")
    };
    refused(&fake, RuleViolation::RateNotAllowed, || add(&base));
}

#[test]
fn fr_fin_34_a_refund_settles_only_credit_and_can_be_reversed_once_free() {
    let (fake, billed, _, note) = refundable();
    let mut wrong = movement("USD", "1", Some("0.92"));
    wrong.allocations = vec![on_invoice(&billed, "1")];
    assert_eq!(
        refund(&fake, &wrong).unwrap_err(),
        BackendError::Validation(FieldError {
            field: FieldId::AllocationDocument,
            reason: FieldReason::Malformed,
        })
    );
    let mut unconfirmed = net_only("USD", "40");
    unconfirmed.allocations = vec![on_note(&note, "40")];
    refused(&fake, RuleViolation::NetOnlyNotAllowed, || {
        refund(&fake, &unconfirmed)
    });

    let paid_out = refund(&fake, &movement("USD", "40", Some("0.92"))).unwrap();
    let id = RefundId(paid_out.row.id.id);
    let request = reversal("2027-01-11");
    let reversed = confirmed(|execution| {
        let run = fake.runner();
        cash::reverse_refund(&run, id, paid_out.row.revision, &request, execution)
    })
    .unwrap();

    assert!(reversed.row.reversed);
    assert_eq!(cash::refund(&fake.runner(), id).unwrap(), reversed);
    let page = PageRequest::default();
    let listed = cash::list_refunds(&fake.runner(), &CashQuery::default(), &page).unwrap();
    assert_eq!(listed.rows, [reversed.row]);
}
