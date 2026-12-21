//! Allocation and bank fee: a cross-currency allocation takes both amounts, the
//! review shows what the backend derived, and a reversal shows before and after
//! (V110, V111, V113; FIN-FX-T13 and T15).

use super::*;

fn choices() -> Result<Page<InvoiceRow>> {
    Ok(Page {
        rows: vec![InvoiceRow {
            id: reference(RecordKind::Invoice, 5, "IV-5"),
            client: ClientId(id(1)),
            client_name: "Aster".to_owned(),
            status: DocumentStatus::Issued,
            settlement: None,
            overdue: false,
            currency: "USD".to_owned(),
            issue_on: Some(day("2026-03-01")),
            due_on: None,
            total: Some(money("1000.00", "USD")),
            outstanding: Some(money("1000.00", "USD")),
            flags: Vec::new(),
            revision: 3,
        }],
        next: None,
        total: None,
    })
}

/// The record form in `currency` with the invoice IV-5 (USD) to settle.
pub(super) fn settling(language: Language, currency: &str, amount: &str) -> Desk {
    let mut desk = Desk::with_rows(language, vec![row()]);
    let client = desk
        .backend
        .create_client(&new_client(), None)
        .expect("a client");
    desk.backend
        .queue("finance_today", Ok::<_, BackendError>(day("2026-12-06")));
    desk.press("payments.record");
    desk.press("payments.client.choose");
    desk.press_named(&format!("Aster · {}", client.code));
    desk.enter_required("payments.field.currency", currency);
    desk.enter_required("payments.field.amount", amount);
    add_invoice(&mut desk);
    desk
}

pub(super) fn add_invoice(desk: &mut Desk) {
    desk.backend.queue("list_invoices", choices());
    desk.press("payments.allocation.add");
    let shown = match desk.screen.language {
        Language::It => "IV-5 · 1.000,00 USD",
        Language::En => "IV-5 · 1,000.00 USD",
    };
    desk.press_named(shown);
}

fn settlement(cash: &str, currency: &str, implied: Option<&str>) -> SettlementView {
    let leg = |role, record, amount, base: &str| LegView {
        role,
        record,
        seq: 1,
        amount,
        posted_share: known(base, "EUR"),
        effective_share: known(base, "EUR"),
    };
    SettlementView {
        id: None,
        legs: vec![
            leg(
                LegRole::Target,
                reference(RecordKind::Invoice, 5, "IV-5"),
                money("1000.00", "USD"),
                "920.00",
            ),
            leg(
                LegRole::Source,
                reference(RecordKind::Payment, 4, "PY-4"),
                money(cash, currency),
                "950.00",
            ),
        ],
        implied_rate: implied.map(str::to_owned),
        ..allocation()
    }
}

fn settled_plan(row: CashRow, settlement: SettlementView, fee: Option<FeeView>) -> CashPlan {
    let preview = CashPreview {
        base_gross: known("950.00", "EUR"),
        movement: row,
        fee,
        settlements: SettlementPreview {
            settlements: vec![settlement],
            adjustments: Vec::new(),
            balances: Vec::new(),
            unallocated_before: None,
            unallocated_after: None,
        },
    };
    Ok(Outcome::Planned(plan(
        OperationId::PaymentRecord,
        FinancialPreview::Cash(Box::new(preview)),
    )))
}

type CashPlan = Result<Outcome<CashView>>;

fn can(desk: &mut Desk, context: &'static str) -> bool {
    let name = desk.screen.tr(context);
    desk.controls().contains(&name)
}

#[test]
fn a_cross_currency_allocation_needs_both_amounts_and_reviews_the_derived_figures() {
    for (language, implied, gain) in [
        (Language::En, "1.25 USD/GBP", "+30.00 EUR (gain)"),
        (Language::It, "1,25 USD/GBP", "+30,00 EUR (utile)"),
    ] {
        let mut desk = settling(language, "gbp", "800");
        desk.enter_required("payments.field.allocation_amount", "1000");
        let frame = desk.press("payments.review");
        assert!(desk.shows(&frame, "field_reason.required"));
        assert!(desk.asked("record_payment").is_empty(), "one amount only");
        assert!(!can(&mut desk, "payments.record.confirm"));

        desk.enter_required("payments.field.allocation_cash", "800");
        let gbp = CashRow {
            currency: "GBP".to_owned(),
            gross: known("800.00", "GBP"),
            net: known("800.00", "GBP"),
            unallocated: money("0.00", "GBP"),
            ..row()
        };
        let found = settlement("800.00", "GBP", Some("1.25"));
        desk.backend
            .queue("record_payment", settled_plan(gbp.clone(), found, None));
        let frame = desk.press("payments.review");
        assert!(frame.shows(implied), "{:?}", frame.texts);
        assert!(frame.shows(gain), "{:?}", frame.texts);
        assert!(can(&mut desk, "payments.record.confirm"));
        let calls = desk.asked("record_payment");
        assert!(calls[0].contains("document_amount: \"1000\""), "{calls:?}");
        assert!(calls[0].contains("cash_amount: Some(\"800\")"), "{calls:?}");

        desk.backend.queue("record_payment", applied(gbp.clone()));
        desk.backend.queue("payment", Ok(view(gbp)));
        desk.press("payments.record.confirm");
        let calls = desk.asked("record_payment");
        assert!(calls[1].contains("Confirm(PlanToken("), "{calls:?}");
        assert!(calls[1].contains("cash_amount: Some(\"800\")"), "{calls:?}");
    }
}

#[test]
fn a_changed_amount_withdraws_the_plan() {
    let mut desk = settling(Language::En, "gbp", "800");
    desk.enter_required("payments.field.allocation_amount", "1000");
    desk.enter_required("payments.field.allocation_cash", "800");
    let found = settlement("800.00", "GBP", Some("1.25"));
    desk.backend
        .queue("record_payment", settled_plan(row(), found, None));
    desk.press("payments.review");
    desk.press("payments.review.edit");
    assert!(!can(&mut desk, "payments.record.confirm"));
}

#[test]
fn a_bank_fee_is_reviewed_as_gross_fee_and_net_received() {
    let mut desk = settling(Language::En, "eur", "950");
    desk.enter_required("payments.field.allocation_amount", "1000");
    desk.enter_required("payments.field.allocation_cash", "950");
    desk.enter("payments.field.fee_amount", "5");
    let eur = CashRow {
        currency: "EUR".to_owned(),
        gross: known("950.00", "EUR"),
        fee: Some(money("5.00", "EUR")),
        net: known("945.00", "EUR"),
        unallocated: money("0.00", "EUR"),
        ..row()
    };
    let fee = FeeView {
        amount: money("5.00", "EUR"),
        base: money("5.00", "EUR"),
        rate: None,
        fee_on: day("2026-12-06"),
    };
    let found = settlement("950.00", "EUR", Some("1.052631578947"));
    desk.backend
        .queue("record_payment", settled_plan(eur, found, Some(fee)));
    let frame = desk.press("payments.review");
    for (context, value) in [
        ("payments.field.gross", "950.00 EUR"),
        ("payments.field.fee", "5.00 EUR"),
        ("payments.field.net", "945.00 EUR"),
        ("payments.field.historical_base", "920.00 EUR"),
        ("payments.field.realized_fx", "+30.00 EUR (gain)"),
    ] {
        assert!(desk.shows(&frame, context), "{context}");
        assert!(frame.shows(value), "{value}: {:?}", frame.texts);
    }
    let calls = desk.asked("record_payment");
    assert!(
        calls[0].contains("fee: Some(FeeInput { currency: \"EUR\", amount: \"5\""),
        "{calls:?}"
    );
}

fn balance(outstanding: &str, paid: &str) -> BalanceView {
    let usd = |amount: &str| money(amount, "USD");
    BalanceView {
        as_of: day("2026-12-13"),
        outstanding: usd(outstanding),
        paid: usd(paid),
        credited_reduction: usd("0.00"),
        adjusted: usd("0.00"),
        refundable_credit: usd("0.00"),
        historical_base_remaining: money("0.00", "EUR"),
        cash_received: usd(paid),
        refundable_capacity: usd("0.00"),
    }
}

pub(super) fn invoice() -> InvoiceDetail {
    let zero = || money("0.00", "USD");
    InvoiceDetail {
        original: None,
        id: InvoiceId(id(5)),
        code: "IV-5".to_owned(),
        number: None,
        client: ClientId(id(1)),
        client_snapshot: None,
        status: DocumentStatus::Issued,
        settlement: None,
        overdue: false,
        currency: "USD".to_owned(),
        issue_on: Some(day("2026-03-01")),
        due_on: None,
        lines: Vec::new(),
        totals: InvoiceTotalsView {
            lines_total: zero(),
            components: Vec::new(),
            net: zero(),
            tax_basis: zero(),
            tax_total: zero(),
            total: zero(),
            calc_policy: "v1".to_owned(),
        },
        base_total: None,
        rate: None,
        balance: None,
        credit_notes: Vec::new(),
        settlements: Vec::new(),
        void_blockers: Vec::new(),
        void: None,
        corrects: None,
        corrected_by: Vec::new(),
        excluded_jobs: Vec::new(),
        flags: Vec::new(),
        revision: 7,
    }
}

fn undo_preview() -> SettlementPreview {
    SettlementPreview {
        settlements: Vec::new(),
        adjustments: vec![ShareAdjustmentView {
            leg: LegRole::Target,
            settlement: SettlementId(id(9)),
            base_delta: money("0.01", "EUR"),
            difference_delta: known("-0.01", "EUR"),
            effective_on: day("2026-12-13"),
            cause: SettlementId(id(8)),
        }],
        balances: vec![BalanceChange {
            record: reference(RecordKind::Invoice, 5, "IV-5"),
            before: balance("50.00", "950.00"),
            after: balance("1000.00", "0.00"),
        }],
        unallocated_before: Some(money("10.00", "USD")),
        unallocated_after: Some(money("960.00", "USD")),
    }
}

#[test]
fn an_allocation_reversal_shows_before_and_after_and_needs_a_reason() {
    let mut desk = opened(
        Language::En,
        CashView {
            settlements: vec![allocation()],
            ..view(row())
        },
    );
    desk.backend
        .queue("finance_today", Ok::<_, BackendError>(day("2026-12-13")));
    desk.backend.queue("invoice", Ok(invoice()));
    let undo = desk.screen.tr("payments.allocation.reverse");
    desk.press_named(&format!("{undo} · IV-5"));
    desk.press("payments.allocation.reversal.review");
    assert!(desk.asked("reverse_settlement").is_empty(), "no reason");

    desk.enter_required("payments.field.reason", "Wrong invoice");
    let planned = plan(
        OperationId::SettlementReverse,
        FinancialPreview::Settlement(undo_preview()),
    );
    desk.backend.queue(
        "reverse_settlement",
        Ok::<_, BackendError>(Outcome::<SettlementView>::Planned(planned)),
    );
    let frame = desk.press("payments.allocation.reversal.review");
    for value in [
        "50.00 USD",
        "1,000.00 USD",
        "950.00 USD",
        "0.00 USD",
        "10.00 USD",
        "960.00 USD",
        "0.01 EUR",
    ] {
        assert!(frame.shows(value), "{value}: {:?}", frame.texts);
    }
    for context in [
        "payments.field.outstanding_before",
        "payments.field.outstanding_after",
        "payments.field.unallocated_before",
        "payments.field.unallocated_after",
    ] {
        assert!(desk.shows(&frame, context), "{context}");
    }

    desk.backend.queue(
        "reverse_settlement",
        Ok::<_, BackendError>(Outcome::Applied(allocation())),
    );
    desk.backend.queue("payment", Ok(view(row())));
    desk.press("payments.allocation.reversal.confirm");
    let calls = desk.asked("reverse_settlement");
    assert_eq!(calls.len(), 2, "{calls:?}");
    assert!(calls[0].contains("DryRun"), "{calls:?}");
    assert!(calls[1].contains("Confirm(PlanToken("), "{calls:?}");
    assert!(calls[1].contains(", 7, Reversal"), "{calls:?}");
    assert_eq!(desk.asked("payment").len(), 2, "read again");
}

#[test]
fn a_recorded_payment_is_allocated_after_a_plan() {
    let mut desk = opened(Language::En, view(row()));
    desk.press("payments.allocate");
    add_invoice(&mut desk);
    desk.enter_required("payments.field.allocation_amount", "950");
    let planned = plan(
        OperationId::PaymentAllocate,
        FinancialPreview::Settlement(SettlementPreview {
            settlements: vec![settlement("950.00", "USD", None)],
            ..undo_preview()
        }),
    );
    desk.backend.queue(
        "allocate_payment",
        Ok::<_, BackendError>(Outcome::<Vec<SettlementView>>::Planned(planned)),
    );
    let frame = desk.press("payments.allocate.review");
    assert!(frame.shows("+30.00 EUR (gain)"), "{:?}", frame.texts);
    desk.backend.queue(
        "allocate_payment",
        Ok::<_, BackendError>(Outcome::Applied(vec![allocation()])),
    );
    desk.backend.queue("payment", Ok(view(row())));
    desk.press("payments.allocate.confirm");
    let calls = desk.asked("allocate_payment");
    assert_eq!(calls.len(), 2, "{calls:?}");
    assert!(calls[0].contains("cash_amount: None"), "{calls:?}");
    assert!(calls[1].contains("Confirm(PlanToken("), "{calls:?}");
    assert_eq!(desk.asked("payment").len(), 2, "read again");
}
