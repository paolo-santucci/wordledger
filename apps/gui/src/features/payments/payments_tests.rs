//! Payments: a net-only receipt never reads as zero, a commit follows a shown
//! plan and a retry keeps its key, a reversal needs a reason and a recorded
//! payment has no edit action (V23, V24, V64, V140).

use std::collections::BTreeSet;

use eframe::egui;
use wl_backend_api::mock::MockBackend;
use wl_backend_api::*;

use super::model::Model;
use super::worker::handle;

#[path = "allocation_tests.rs"]
mod allocation_tests;
#[path = "list_tests.rs"]
mod list_tests;
use crate::features::catalog::harness::{Frame, Screen};
use crate::worker::Command;

fn id(n: u8) -> RecordId {
    RecordId::from_bytes([n; 16])
}

fn money(amount: &str, currency: &str) -> Amount {
    Amount {
        currency: currency.to_owned(),
        amount: amount.to_owned(),
    }
}

fn day(text: &str) -> CivilDate {
    CivilDate::parse(text).expect("a date")
}

fn reference(kind: RecordKind, n: u8, code: &str) -> RecordRef {
    RecordRef {
        kind,
        id: id(n),
        code: Some(code.to_owned()),
        number: None,
    }
}

fn unknown() -> Availability<Amount> {
    Availability::Unavailable(UnavailableReason::NetOnlyMovement)
}

fn known(amount: &str, currency: &str) -> Availability<Amount> {
    Availability::Available(money(amount, currency))
}

fn row() -> CashRow {
    CashRow {
        id: reference(RecordKind::Payment, 4, "PY-4"),
        kind: CashKind::Payment,
        client: ClientId(id(1)),
        currency: "USD".to_owned(),
        date: day("2026-03-20"),
        gross: known("950.00", "USD"),
        fee: None,
        net: known("950.00", "USD"),
        unallocated: money("950.00", "USD"),
        reversed: false,
        flags: Vec::new(),
        revision: 1,
    }
}

fn net_only_row() -> CashRow {
    CashRow {
        gross: unknown(),
        net: known("945.00", "USD"),
        unallocated: money("945.00", "USD"),
        flags: vec![FinanceFlag::IncompleteMovement],
        ..row()
    }
}

fn view(row: CashRow) -> CashView {
    let base_gross = match row.gross {
        Availability::Available(_) => known("874.00", "EUR"),
        Availability::Unavailable(reason) => Availability::Unavailable(reason),
    };
    CashView {
        observed_net: match &row.net {
            Availability::Available(net) => Some(net.clone()),
            Availability::Unavailable(_) => None,
        },
        row,
        code: "PY-4".to_owned(),
        base_gross,
        rate: None,
        fee: None,
        method: Some("Bank transfer".to_owned()),
        reference: Some("TRN-77".to_owned()),
        notes: None,
        settlements: Vec::new(),
        reversal: None,
    }
}

fn allocation() -> SettlementView {
    let gain = known("30.00", "EUR");
    SettlementView {
        id: Some(SettlementId(id(8))),
        kind: SettlementKindView::PaymentAllocation,
        client: ClientId(id(1)),
        effective_on: day("2026-03-20"),
        legs: vec![LegView {
            role: LegRole::Target,
            record: reference(RecordKind::Invoice, 5, "IV-5"),
            seq: 1,
            amount: money("950.00", "USD"),
            posted_share: known("844.00", "EUR"),
            effective_share: known("844.00", "EUR"),
        }],
        difference_kind: DifferenceKind::RealizedFx,
        posted_difference: gain.clone(),
        effective_difference: gain,
        implied_rate: None,
        rates: Vec::new(),
        policy: "v1".to_owned(),
        reason: None,
        reversal: None,
        adjustments: Vec::new(),
    }
}

fn plan(operation: OperationId, financial: FinancialPreview) -> Plan {
    Plan {
        operation,
        affected: Vec::new(),
        consequences: Vec::new(),
        financial: Some(Box::new(financial)),
        provisional: Vec::new(),
        token: PlanToken("a".repeat(64)),
    }
}

fn record_plan(row: CashRow) -> Result<Outcome<CashView>> {
    let preview = CashPreview {
        base_gross: view(row.clone()).base_gross,
        movement: row,
        fee: None,
        settlements: SettlementPreview {
            settlements: Vec::new(),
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

fn reversal_plan() -> Result<Outcome<CashView>> {
    let preview = CashReversalPreview {
        movement: row(),
        excluded_from: day("2026-04-02"),
    };
    Ok(Outcome::Planned(plan(
        OperationId::PaymentReverse,
        FinancialPreview::CashReversal(preview),
    )))
}

fn applied(row: CashRow) -> Result<Outcome<CashView>> {
    Ok(Outcome::Applied(view(row)))
}

fn refused(error: BackendError) -> Result<Outcome<CashView>> {
    Err(error)
}

fn page(rows: Vec<CashRow>) -> Result<Page<CashRow>> {
    Ok(Page {
        rows,
        next: None,
        total: None,
    })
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
        currency: Some("USD".to_owned()),
        minimum_fee: None,
        invoice_threshold: None,
        invoice_period: None,
        payment_terms_days: None,
    }
}

/// The window over the module and the scripted mock behind its worker.
struct Desk {
    screen: Screen,
    model: Model,
    backend: MockBackend,
}

impl Desk {
    fn with_rows(language: Language, rows: Vec<CashRow>) -> Self {
        let desk = Self {
            screen: Screen::windowed(language, 900.0, 640.0),
            model: Model::default(),
            backend: MockBackend::new(),
        };
        desk.backend.queue("list_payments", page(rows));
        desk
    }

    /// Answers what was asked for until nothing more is.
    fn sync(&mut self) -> Frame {
        loop {
            let frame = self.screen.settle(&mut self.model);
            let commands = std::mem::take(&mut self.screen.commands);
            if commands.is_empty() {
                return frame;
            }
            for command in commands {
                let Command::Payments(tag, request) = command else {
                    panic!("only payment commands");
                };
                self.model.apply(tag, handle(&self.backend, request));
            }
        }
    }

    fn press(&mut self, context: &'static str) -> Frame {
        let name = self.screen.tr(context);
        self.press_named(&name)
    }

    fn press_named(&mut self, name: &str) -> Frame {
        self.sync();
        self.screen.press(&mut self.model, name);
        self.sync()
    }

    /// Selects the first row of the list: the grid is one Tab stop, in which
    /// the arrows move the cursor and Space selects.
    fn select_first(&mut self) {
        self.sync();
        let title = self.screen.tr("payments.title");
        self.screen.tab_to(&mut self.model, &title);
        for key in [egui::Key::ArrowDown, egui::Key::Space] {
            let pressed = egui::Event::Key {
                key,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::default(),
            };
            self.screen.frame(&mut self.model, vec![pressed]);
        }
        self.sync();
    }

    fn type_into(&mut self, name: &str, text: &str) {
        self.sync();
        self.screen.enter(&mut self.model, name, text);
        self.sync();
    }

    fn enter(&mut self, context: &'static str, text: &str) {
        let name = self.screen.tr(context);
        self.type_into(&name, text);
    }

    fn enter_required(&mut self, context: &'static str, text: &str) {
        let name = self.screen.required(context);
        self.type_into(&name, text);
    }

    fn shows(&self, frame: &Frame, context: &'static str) -> bool {
        frame.shows(&self.screen.tr(context))
    }

    /// The names of every control Tab stops on.
    fn controls(&mut self) -> BTreeSet<String> {
        let tab = egui::Event::Key {
            key: egui::Key::Tab,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::default(),
        };
        let mut seen = BTreeSet::new();
        for _ in 0..60 {
            self.screen.frame(&mut self.model, vec![tab.clone()]);
            seen.insert(self.screen.settle(&mut self.model).focused);
        }
        seen.remove("");
        seen
    }

    fn asked(&self, method: &str) -> Vec<String> {
        self.backend
            .calls()
            .into_iter()
            .filter(|call| call.method == method)
            .map(|call| call.arguments)
            .collect()
    }
}

/// The record of `found` open over the list.
fn opened(language: Language, found: CashView) -> Desk {
    let mut desk = Desk::with_rows(language, vec![found.row.clone()]);
    desk.backend.queue("payment", Ok(found));
    desk.select_first();
    desk.press("payments.open");
    desk
}

/// The record form with a client, today's date, a currency and an amount.
fn recording(language: Language) -> Desk {
    let mut desk = Desk::with_rows(language, vec![row()]);
    let client = desk
        .backend
        .create_client(&new_client(), None)
        .expect("a client");
    desk.backend
        .queue("finance_today", Ok::<_, BackendError>(day("2026-03-20")));
    desk.press("payments.record");
    desk.press("payments.client.choose");
    desk.press_named(&format!("Aster · {}", client.code));
    desk.enter_required("payments.field.currency", "usd");
    desk.enter_required("payments.field.amount", "950");
    desk
}

#[test]
fn fin_fx_t01_the_record_shows_the_realized_gain_apart_from_the_amounts() {
    for (language, gain, receipt, invoiced) in [
        (
            Language::En,
            "+30.00 EUR (gain)",
            "950.00 EUR",
            "920.00 EUR",
        ),
        (
            Language::It,
            "+30,00 EUR (utile)",
            "950,00 EUR",
            "920,00 EUR",
        ),
    ] {
        let mut settlement = allocation();
        settlement.legs[0].amount = money("1000.00", "USD");
        settlement.legs[0].posted_share = known("920.00", "EUR");
        settlement.legs[0].effective_share = known("920.00", "EUR");
        let mut found = view(row());
        found.base_gross = known("950.00", "EUR");
        found.settlements = vec![settlement];

        let mut desk = opened(language, found);
        let frame = desk.sync();

        let label = desk.screen.tr("payments.field.realized_fx");
        let field = |text: &str| frame.texts.iter().any(|found| found == text);
        assert!(field(&label), "{:?}", frame.texts);
        for value in [gain, receipt, invoiced] {
            assert!(field(value), "{value}: {:?}", frame.texts);
        }
    }
}

#[test]
fn a_net_only_receipt_reads_gross_and_exchange_difference_as_not_available() {
    for language in [Language::It, Language::En] {
        let mut desk = Desk::with_rows(language, vec![net_only_row()]);
        let unavailable = desk.screen.tr("shell.value.unavailable");
        let frame = desk.sync();
        assert!(frame.shows(&unavailable), "{:?}", frame.texts);
        desk.backend.queue("payment", Ok(view(net_only_row())));
        desk.select_first();
        let frame = desk.press("payments.open");
        for context in [
            "payments.field.gross",
            "payments.field.base_gross",
            "payments.field.realized_fx",
            "payments.field.fee",
        ] {
            let label = desk.screen.tr(context);
            let at = frame.texts.iter().position(|text| *text == label);
            assert!(at.is_some(), "{context}: {:?}", frame.texts);
        }
        let values = frame.texts.iter().filter(|text| **text == unavailable);
        assert!(values.count() >= 4, "{:?}", frame.texts);
        assert!(desk.shows(&frame, "payments.net_only.notice"));
        assert!(!frame.shows("0.00") && !frame.shows("0,00"), "never zero");
    }
}

#[test]
fn a_recorded_payment_has_no_edit_action() {
    let mut desk = opened(
        Language::En,
        CashView {
            settlements: vec![allocation()],
            ..view(row())
        },
    );
    let frame = desk.sync();
    for text in ["PY-4", "TRN-77", "Bank transfer", "IV-5", "950.00 USD"] {
        assert!(frame.shows(text), "{text}: {:?}", frame.texts);
    }
    assert!(frame.shows("+30.00 EUR (gain)"), "{:?}", frame.texts);
    let mut expected: BTreeSet<String> = ["payments.back", "payments.reverse", "payments.allocate"]
        .map(|context| desk.screen.tr(context))
        .into();
    // A recorded allocation is only reversed, never changed.
    let undo = desk.screen.tr("payments.allocation.reverse");
    expected.insert(format!("{undo} · IV-5"));
    assert_eq!(desk.controls(), expected);
    let methods: BTreeSet<_> = desk.backend.calls().iter().map(|c| c.method).collect();
    assert_eq!(methods, ["list_payments", "payment"].into());
}

#[test]
fn a_busy_commit_keeps_the_values_and_retries_with_the_same_key() {
    let mut desk = recording(Language::En);
    let commit = desk.screen.tr("payments.record.confirm");
    assert!(!desk.controls().contains(&commit), "no plan, no commit");

    desk.backend.queue("record_payment", record_plan(row()));
    desk.press("payments.review");
    assert!(desk.controls().contains(&commit));

    desk.backend
        .queue("record_payment", refused(BackendError::Busy));
    let frame = desk.press("payments.record.confirm");
    assert!(desk.shows(&frame, "failure.busy"), "{:?}", frame.texts);
    assert!(frame.shows("950.00 USD") && frame.shows("Aster"), "kept");

    desk.backend.queue("record_payment", applied(row()));
    desk.backend.queue("payment", Ok(view(row())));
    let frame = desk.press("payments.record.confirm");
    assert!(frame.shows("TRN-77"), "lands on the record");

    let calls = desk.asked("record_payment");
    assert_eq!(calls.len(), 3, "{calls:?}");
    assert!(calls[0].contains("DryRun"), "{calls:?}");
    assert!(calls[1].contains("Confirm(PlanToken("), "{calls:?}");
    assert_eq!(calls[1], calls[2], "one commit, one key");
    assert!(calls.iter().all(|call| !call.contains("Owner")));
    let key = |call: &str| {
        let (_, rest) = call.split_once("IdempotencyKey(").expect("a key");
        rest.split_once(')').expect("a key").0.to_owned()
    };
    assert_eq!(key(&calls[0]), key(&calls[1]));
    assert!(calls[0].contains("amounts: Gross(\"950\")"), "{}", calls[0]);
    assert!(calls[0].contains("currency: \"USD\""), "{}", calls[0]);
    assert!(calls[0].contains("allocations: []"), "{}", calls[0]);
}

#[test]
fn a_net_only_entry_is_sent_as_observed_and_reviewed_without_a_gross() {
    let mut desk = recording(Language::En);
    desk.press("payments.amounts.net_only");
    desk.backend
        .queue("record_payment", record_plan(net_only_row()));
    let frame = desk.press("payments.review");
    assert!(desk.shows(&frame, "shell.value.unavailable"));
    assert!(desk.shows(&frame, "payments.net_only.notice"));
    let calls = desk.asked("record_payment");
    assert!(calls[0].contains("NetOnly(\"950\")"), "{}", calls[0]);
}

#[test]
fn going_back_to_the_entries_withdraws_the_plan() {
    let mut desk = recording(Language::En);
    desk.backend.queue("record_payment", record_plan(row()));
    desk.press("payments.review");
    desk.press("payments.review.edit");
    let commit = desk.screen.tr("payments.record.confirm");
    assert!(!desk.controls().contains(&commit));
}

#[test]
fn missing_values_are_named_and_nothing_is_sent() {
    let mut desk = Desk::with_rows(Language::En, vec![row()]);
    desk.backend
        .queue("finance_today", Ok::<_, BackendError>(day("2026-03-20")));
    desk.press("payments.record");
    let frame = desk.press("payments.review");
    assert!(
        desk.shows(&frame, "field_reason.required"),
        "{:?}",
        frame.texts
    );
    assert!(desk.asked("record_payment").is_empty());
}

#[test]
fn a_missing_rate_is_told_on_the_rate_field() {
    let mut desk = recording(Language::En);
    desk.backend.queue(
        "record_payment",
        refused(BackendError::Rule(RuleViolation::RateRequired)),
    );
    let frame = desk.press("payments.review");
    assert!(
        desk.shows(&frame, "rule.rate_required"),
        "{:?}",
        frame.texts
    );
    assert_eq!(frame.focused, desk.screen.tr("payments.field.rate"));
}

#[test]
fn a_reversal_requires_a_reason_and_follows_a_plan() {
    let mut desk = opened(Language::En, view(row()));
    desk.backend
        .queue("finance_today", Ok::<_, BackendError>(day("2026-04-02")));
    desk.press("payments.reverse");
    let frame = desk.press("payments.reversal.review");
    assert!(
        desk.shows(&frame, "field_reason.required"),
        "{:?}",
        frame.texts
    );
    assert!(desk.asked("reverse_payment").is_empty());

    desk.enter_required("payments.field.reason", "Entered twice");
    desk.backend.queue("reverse_payment", reversal_plan());
    let frame = desk.press("payments.reversal.review");
    assert!(frame.shows("02/04/2026"), "{:?}", frame.texts);

    let reversed = CashView {
        row: CashRow {
            reversed: true,
            revision: 2,
            ..row()
        },
        reversal: Some(ReversalView {
            effective_on: day("2026-04-02"),
            reason: "Entered twice".to_owned(),
            at: UtcTimestamp::from_unix_millis(0).expect("a time"),
        }),
        ..view(row())
    };
    desk.backend
        .queue("reverse_payment", Ok(Outcome::Applied(reversed.clone())));
    desk.backend.queue("payment", Ok(reversed));
    let frame = desk.press("payments.reversal.confirm");
    assert!(desk.shows(&frame, "payments.status.reversed"));
    assert!(frame.shows("Entered twice"));
    assert!(
        !desk
            .controls()
            .contains(&desk.screen.tr("payments.reverse"))
    );

    let calls = desk.asked("reverse_payment");
    assert_eq!(calls.len(), 2, "{calls:?}");
    assert!(calls[0].contains("DryRun"), "{calls:?}");
    assert!(calls[1].contains("Confirm(PlanToken("), "{calls:?}");
    assert!(calls[1].contains("reason: \"Entered twice\""), "{calls:?}");
}

#[test]
fn a_reversal_refused_for_its_allocations_lists_them() {
    let mut desk = opened(
        Language::En,
        CashView {
            settlements: vec![allocation()],
            ..view(row())
        },
    );
    desk.backend
        .queue("finance_today", Ok::<_, BackendError>(day("2026-04-02")));
    desk.press("payments.reverse");
    desk.enter_required("payments.field.reason", "Entered twice");
    desk.backend.queue(
        "reverse_payment",
        refused(BackendError::Rule(RuleViolation::ActiveAllocations)),
    );
    let frame = desk.press("payments.reversal.review");
    assert!(
        desk.shows(&frame, "rule.active_allocations"),
        "{:?}",
        frame.texts
    );
    assert!(frame.shows("IV-5 · 950.00 USD"), "{:?}", frame.texts);
}

#[test]
fn a_stale_reversal_keeps_the_reason_and_drops_the_plan() {
    let mut desk = opened(Language::En, view(row()));
    desk.backend
        .queue("finance_today", Ok::<_, BackendError>(day("2026-04-02")));
    desk.press("payments.reverse");
    desk.enter_required("payments.field.reason", "Entered twice");
    desk.backend.queue("reverse_payment", reversal_plan());
    desk.press("payments.reversal.review");
    desk.backend
        .queue("reverse_payment", refused(BackendError::PlanStale));
    desk.backend.queue("payment", Ok(view(row())));
    let frame = desk.press("payments.reversal.confirm");
    assert!(
        desk.shows(&frame, "shell.conflict.title"),
        "{:?}",
        frame.texts
    );
    assert!(frame.shows("Entered twice"));
    let commit = desk.screen.tr("payments.reversal.confirm");
    assert!(!desk.controls().contains(&commit));
}

#[test]
fn an_empty_list_and_a_load_error_are_told_apart() {
    let mut desk = Desk::with_rows(Language::En, Vec::new());
    let frame = desk.sync();
    assert!(desk.shows(&frame, "shell.state.no_data"));

    let mut desk = Desk::with_rows(Language::En, Vec::new());
    desk.model = Model::default();
    desk.backend = MockBackend::new();
    desk.backend
        .queue::<Page<CashRow>>("list_payments", Err(BackendError::Busy));
    let frame = desk.sync();
    assert!(desk.shows(&frame, "failure.busy"), "{:?}", frame.texts);
    assert!(!desk.shows(&frame, "shell.state.no_data"));
}

#[test]
fn a_legacy_row_states_no_unallocated_amount() {
    let legacy = CashRow {
        id: reference(RecordKind::LegacyPayment, 6, "PY-6"),
        unallocated: money("77.77", "USD"),
        flags: vec![FinanceFlag::LegacyRecord],
        ..row()
    };
    let mut desk = Desk::with_rows(Language::En, vec![legacy]);
    let frame = desk.sync();
    assert!(!frame.shows("77.77 USD"), "{:?}", frame.texts);
    assert!(
        desk.shows(&frame, "shell.value.unavailable"),
        "{:?}",
        frame.texts
    );
}

#[test]
fn a_stale_recording_is_a_conflict_and_the_commit_is_off() {
    let mut desk = recording(Language::En);
    desk.backend.queue("record_payment", record_plan(row()));
    desk.press("payments.review");
    desk.backend
        .queue("record_payment", refused(BackendError::PlanStale));
    let frame = desk.press("payments.record.confirm");
    assert!(
        desk.shows(&frame, "shell.conflict.title"),
        "{:?}",
        frame.texts
    );
    let commit = desk.screen.tr("payments.record.confirm");
    assert!(!desk.controls().contains(&commit));
    desk.press("shell.conflict.keep");
    desk.backend.queue("record_payment", record_plan(row()));
    desk.press("payments.review");
    assert!(desk.controls().contains(&commit));
}

#[test]
fn a_legacy_payment_is_read_only() {
    let legacy = CashRow {
        id: reference(RecordKind::LegacyPayment, 6, "PY-6"),
        flags: vec![FinanceFlag::LegacyRecord],
        ..row()
    };
    let mut desk = Desk::with_rows(Language::En, vec![legacy]);
    desk.backend.queue(
        "legacy_payment",
        Ok(LegacyPaymentView {
            id: LegacyPaymentId(id(6)),
            code: "PY-6".to_owned(),
            client: ClientId(id(1)),
            currency: "USD".to_owned(),
            amount: known("50.00", "USD"),
            received_on: day("2025-02-01"),
            fee_kind: None,
            fee: None,
            allocations: Vec::new(),
            flags: vec![FinanceFlag::LegacyRecord],
            revision: 1,
        }),
    );
    desk.select_first();
    let frame = desk.press("payments.open");
    assert!(frame.shows("50.00 USD"), "{:?}", frame.texts);
    let expected: BTreeSet<String> = [desk.screen.tr("payments.back")].into();
    assert_eq!(desk.controls(), expected);
}

// --- TASK-15: fixed commit bar for the payment forms (FR-17, FR-18, FR-30) ---

use crate::features::{Feature, PageLayout};
use crate::forms::flow::window::{Window, assert_fixed_bar};
use crate::shell::Leave;
use allocation_tests::{add_invoice, settling};

/// Every payment editor, with the names of its action and of Cancel.
fn editors() -> Vec<(&'static str, Desk, &'static str)> {
    let mut all = vec![("record", recording(Language::En), "payments.review")];

    let mut desk = settling(Language::En, "USD", "950");
    desk.enter_required("payments.field.allocation_amount", "950");
    all.push(("record with an allocation", desk, "payments.review"));

    let mut desk = opened(Language::En, view(row()));
    desk.press("payments.allocate");
    add_invoice(&mut desk);
    all.push(("allocate", desk, "payments.allocate.review"));

    let mut desk = opened(Language::En, view(row()));
    desk.backend
        .queue("finance_today", Ok::<_, BackendError>(day("2026-04-02")));
    desk.press("payments.reverse");
    all.push(("reversal", desk, "payments.reversal.review"));

    let found = CashView {
        settlements: vec![allocation()],
        ..view(row())
    };
    let mut desk = opened(Language::En, found);
    desk.backend
        .queue("finance_today", Ok::<_, BackendError>(day("2026-12-13")));
    desk.backend
        .queue("invoice", Ok(allocation_tests::invoice()));
    let undo = desk.screen.tr("payments.allocation.reverse");
    desk.press_named(&format!("{undo} · IV-5"));
    all.push((
        "allocation reversal",
        desk,
        "payments.allocation.reversal.review",
    ));
    all
}

#[test]
fn the_payment_commit_bar_is_fixed_in_every_editor() {
    for (label, mut desk, action) in editors() {
        let layout = Feature::page_layout(&desk.model);
        assert_eq!(layout, PageLayout::OwnScroll, "{label}");
        let names = (
            desk.screen.tr(action),
            desk.screen.tr("shell.commit.cancel"),
        );
        let names = (names.0.as_str(), names.1.as_str());
        assert_fixed_bar(&mut desk.model, Language::En, names, label);
        desk.press("shell.commit.cancel");
        assert_eq!(
            desk.screen.left,
            Some(Leave::Editor),
            "{label}: Cancel leaves"
        );
        desk.model.close_editor();
        let layout = Feature::page_layout(&desk.model);
        assert_eq!(layout, PageLayout::ShellScroll, "{label} closed");
    }
}

#[test]
fn ctrl_s_behind_a_modal_sends_nothing_on_a_payment_form() {
    let mut desk = recording(Language::En);
    let mut window = Window::new(Language::En, 900.0, 640.0);
    window.settle(&mut desk.model);
    window.commands.clear();
    window.modal(true);
    let save = egui::Event::Key {
        key: egui::Key::S,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: egui::Modifiers::COMMAND,
    };
    window.frame(&mut desk.model, vec![save]);
    window.settle(&mut desk.model);
    assert!(window.commands.is_empty());
    assert!(Feature::is_dirty(&desk.model), "the draft stays");
}

// --- TASK-19: the destructive roles of the payment actions (BUG-009, FR-27, C12, C51) ---

use crate::forms::flow::window::assert_roles;

fn named(desk: &Desk, keys: &[&'static str]) -> Vec<String> {
    keys.iter().map(|key| desk.screen.tr(key)).collect()
}

#[test]
fn reversing_a_payment_or_an_allocation_is_destructive_and_allocating_is_not() {
    let found = CashView {
        settlements: vec![allocation()],
        ..view(row())
    };
    let mut desk = opened(Language::En, found);
    desk.sync();
    let undo = desk.screen.tr("payments.allocation.reverse");
    let mut destructive = named(&desk, &["payments.reverse"]);
    destructive.push(format!("{undo} · IV-5"));
    let other = named(&desk, &["payments.allocate", "payments.back"]);
    assert_roles(
        &mut desk.model,
        Language::En,
        (&destructive, &other),
        "record",
    );
}

#[test]
fn the_accept_of_a_payment_reversal_is_destructive_and_the_one_of_a_payment_is_not() {
    let mut desk = opened(Language::En, view(row()));
    desk.backend
        .queue("finance_today", Ok::<_, BackendError>(day("2026-04-02")));
    desk.press("payments.reverse");
    desk.enter_required("payments.field.reason", "Entered twice");
    desk.backend.queue("reverse_payment", reversal_plan());
    desk.press("payments.reversal.review");
    let roles = (
        named(&desk, &["payments.reversal.confirm"]),
        named(&desk, &["shell.commit.cancel"]),
    );
    assert_roles(
        &mut desk.model,
        Language::En,
        (&roles.0, &roles.1),
        "reversal",
    );

    let mut desk = recording(Language::En);
    desk.backend.queue("record_payment", record_plan(row()));
    desk.press("payments.review");
    let roles = (Vec::new(), named(&desk, &["payments.record.confirm"]));
    assert_roles(
        &mut desk.model,
        Language::En,
        (&roles.0, &roles.1),
        "record",
    );
}

#[test]
fn the_accept_of_an_allocation_reversal_is_destructive() {
    let found = CashView {
        settlements: vec![allocation()],
        ..view(row())
    };
    let mut desk = opened(Language::En, found);
    desk.backend
        .queue("finance_today", Ok::<_, BackendError>(day("2026-12-13")));
    desk.backend
        .queue("invoice", Ok(allocation_tests::invoice()));
    let undo = desk.screen.tr("payments.allocation.reverse");
    desk.press_named(&format!("{undo} · IV-5"));
    desk.enter_required("payments.field.reason", "Wrong invoice");
    let preview = SettlementPreview {
        settlements: Vec::new(),
        adjustments: Vec::new(),
        balances: Vec::new(),
        unallocated_before: None,
        unallocated_after: None,
    };
    let planned = plan(
        OperationId::SettlementReverse,
        FinancialPreview::Settlement(preview),
    );
    desk.backend.queue(
        "reverse_settlement",
        Ok::<_, BackendError>(Outcome::<SettlementView>::Planned(planned)),
    );
    desk.press("payments.allocation.reversal.review");
    let roles = (
        named(&desk, &["payments.allocation.reversal.confirm"]),
        named(&desk, &["shell.commit.cancel"]),
    );
    assert_roles(
        &mut desk.model,
        Language::En,
        (&roles.0, &roles.1),
        "allocation reversal",
    );
}
