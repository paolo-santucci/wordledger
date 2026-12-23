//! Refunds: T12 shows +0.80 and -1.80 with sign and word, an amount above the
//! remaining credit is refused beside the allocation with the commit off, and a
//! stale plan is C53 (V25, V26, V66, V112, V141).

use std::collections::BTreeSet;

use eframe::egui;
use wl_backend_api::mock::MockBackend;
use wl_backend_api::*;

use super::model::Model;
use super::worker::handle;
use crate::features::Feature;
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

fn usd(amount: &str) -> Amount {
    money(amount, "USD")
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

fn known(amount: &str) -> Availability<Amount> {
    Availability::Available(money(amount, "EUR"))
}

fn row() -> CashRow {
    CashRow {
        id: reference(RecordKind::Refund, 4, "RF-4"),
        kind: CashKind::Refund,
        client: ClientId(id(1)),
        currency: "USD".to_owned(),
        date: day("2026-04-10"),
        gross: Availability::Available(usd("100.00")),
        fee: None,
        net: Availability::Available(usd("100.00")),
        unallocated: usd("0.00"),
        reversed: false,
        flags: Vec::new(),
        revision: 1,
    }
}

fn view(row: CashRow, settlements: Vec<SettlementView>) -> CashView {
    CashView {
        row,
        code: "RF-4".to_owned(),
        base_gross: known("93.00"),
        rate: None,
        fee: None,
        observed_net: None,
        method: Some("Bank transfer".to_owned()),
        reference: Some("TRN-90".to_owned()),
        notes: None,
        settlements,
        reversal: None,
    }
}

/// One refund allocation to CN-1: the historical credit value, the refund
/// value and their difference, as the backend sends them.
fn refunded(n: u8, amount: &str, historical: &str, paid: &str, fx: &str) -> SettlementView {
    let leg = |role, record, base: &str| LegView {
        role,
        record,
        seq: 1,
        amount: usd(amount),
        posted_share: known(base),
        effective_share: known(base),
    };
    SettlementView {
        id: Some(SettlementId(id(n))),
        kind: SettlementKindView::RefundAllocation,
        client: ClientId(id(1)),
        effective_on: day("2026-04-10"),
        legs: vec![
            leg(
                LegRole::Target,
                reference(RecordKind::CreditNote, 6, "CN-1"),
                historical,
            ),
            leg(
                LegRole::Source,
                reference(RecordKind::Refund, 4, "RF-4"),
                paid,
            ),
        ],
        difference_kind: DifferenceKind::RealizedFx,
        posted_difference: known(fx),
        effective_difference: known(fx),
        implied_rate: None,
        rates: Vec::new(),
        policy: "v1".to_owned(),
        reason: None,
        reversal: None,
        adjustments: Vec::new(),
    }
}

/// FIN-FX-T12: USD 40 at 0.90 and USD 60 at 0.95 of a credit held at 0.92.
fn t12() -> Vec<SettlementView> {
    vec![
        refunded(8, "40.00", "36.80", "36.00", "0.80"),
        refunded(9, "60.00", "55.20", "57.00", "-1.80"),
    ]
}

/// USD 400 credited on an invoice with USD 700 paid: 300 off, 100 refundable.
fn note_row() -> CreditNoteRow {
    CreditNoteRow {
        id: reference(RecordKind::CreditNote, 6, "CN-1"),
        invoice: reference(RecordKind::Invoice, 5, "IV-5"),
        client: ClientId(id(1)),
        status: DocumentStatus::Issued,
        issue_on: Some(day("2026-04-01")),
        total: Some(usd("400.00")),
        reduction: Some(usd("300.00")),
        refundable: Some(usd("100.00")),
        unrefunded: Some(usd("100.00")),
        revision: 2,
    }
}

fn notes() -> Result<Page<CreditNoteRow>> {
    Ok(Page {
        rows: vec![note_row()],
        next: None,
        total: None,
    })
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

fn settlements(settlements: Vec<SettlementView>) -> SettlementPreview {
    SettlementPreview {
        settlements,
        adjustments: Vec::new(),
        balances: Vec::new(),
        unallocated_before: None,
        unallocated_after: None,
    }
}

type Cash = Result<Outcome<CashView>>;

fn record_plan() -> Cash {
    let preview = CashPreview {
        movement: row(),
        base_gross: known("93.00"),
        fee: None,
        settlements: settlements(t12()),
    };
    Ok(Outcome::Planned(plan(
        OperationId::RefundRecord,
        FinancialPreview::Cash(Box::new(preview)),
    )))
}

fn refused(error: BackendError) -> Cash {
    Err(error)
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
            screen: Screen::new(language),
            model: Model::default(),
            backend: MockBackend::new(),
        };
        desk.backend.queue(
            "list_refunds",
            Ok::<_, BackendError>(Page {
                rows,
                next: None,
                total: None,
            }),
        );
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
                let Command::Refunds(tag, request) = command else {
                    panic!("only refund commands");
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
        self.screen.press(&mut AsShell(&mut self.model), name);
        self.sync()
    }

    fn type_into(&mut self, name: &str, text: &str) {
        self.sync();
        self.screen.enter(&mut AsShell(&mut self.model), name, text);
        self.sync();
    }

    fn enter_required(&mut self, context: &'static str, text: &str) {
        let name = self.screen.required(context);
        self.type_into(&name, text);
    }

    fn shows(&self, frame: &Frame, context: &'static str) -> bool {
        frame.shows(&self.screen.tr(context))
    }

    /// The names of every control Tab stops on; a disabled one is not among them.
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
            self.screen
                .frame(&mut AsShell(&mut self.model), vec![tab.clone()]);
            seen.insert(self.screen.settle(&mut AsShell(&mut self.model)).focused);
        }
        seen.remove("");
        seen
    }

    fn can(&mut self, context: &'static str) -> bool {
        let name = self.screen.tr(context);
        self.controls().contains(&name)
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
    desk.backend.queue("refund", Ok::<_, BackendError>(found));
    desk.click_row("RF-4");
    desk.press("refunds.open");
    desk
}

fn add_credit(desk: &mut Desk) {
    desk.backend.queue("list_credit_notes", notes());
    desk.press("refunds.allocation.add");
    let shown = match desk.screen.language {
        Language::It => "CN-1 · 100,00 USD",
        Language::En => "CN-1 · 100.00 USD",
    };
    desk.press_named(shown);
}

/// The record form with a client, a currency, an amount and CN-1 to refund.
fn recording(language: Language, amount: &str) -> Desk {
    let mut desk = Desk::with_rows(language, vec![row()]);
    let client = desk
        .backend
        .create_client(&new_client(), None)
        .expect("a client");
    desk.backend
        .queue("finance_today", Ok::<_, BackendError>(day("2026-04-10")));
    desk.press("refunds.record");
    desk.press("refunds.client.choose");
    desk.press_named(&format!("Aster · {}", client.code));
    desk.enter_required("refunds.field.currency", "usd");
    desk.enter_required("refunds.field.amount", "100");
    add_credit(&mut desk);
    desk.enter_required("refunds.field.allocation_amount", amount);
    desk
}

#[test]
fn t12_refund_differences_carry_their_sign_and_word() {
    for (language, gain, loss) in [
        (Language::En, "+0.80 EUR (gain)", "\u{2212}1.80 EUR (loss)"),
        (
            Language::It,
            "+0,80 EUR (utile)",
            "\u{2212}1,80 EUR (perdita)",
        ),
    ] {
        let mut desk = opened(language, view(row(), t12()));
        let frame = desk.sync();
        assert!(frame.shows(gain) && frame.shows(loss), "{:?}", frame.texts);
        assert!(frame.shows("CN-1"), "{:?}", frame.texts);

        let mut desk = recording(language, "100");
        desk.backend.queue("record_refund", record_plan());
        let frame = desk.press("refunds.review");
        assert!(frame.shows(gain) && frame.shows(loss), "{:?}", frame.texts);
        assert!(desk.shows(&frame, "refunds.review.immutable"));
        assert!(desk.can("refunds.record.confirm"));
    }
}

#[test]
fn the_form_shows_the_split_of_each_credit_and_suggests_no_amount() {
    let mut desk = recording(Language::En, "40");
    let frame = desk.sync();
    for context in [
        "refunds.field.original_invoice",
        "refunds.field.reduction",
        "refunds.field.refundable",
        "refunds.field.unrefunded",
    ] {
        assert!(desk.shows(&frame, context), "{context}: {:?}", frame.texts);
    }
    for text in ["IV-5", "300.00 USD", "100.00 USD"] {
        assert!(frame.shows(text), "{text}: {:?}", frame.texts);
    }
    let asked = desk.asked("list_credit_notes");
    assert!(asked[0].contains("Issued"), "{asked:?}");
}

#[test]
fn an_amount_above_the_remaining_credit_is_refused_beside_its_allocation() {
    for (language, typed) in [(Language::It, "100,01"), (Language::En, "100.01")] {
        let mut desk = recording(language, typed);
        let over = BackendError::Rule(RuleViolation::RefundExceedsCredit);
        desk.backend.queue("record_refund", refused(over));
        let frame = desk.press("refunds.review");
        let message = desk.screen.tr("rule.refund_exceeds_credit");
        let shown: BTreeSet<&String> = frame
            .texts
            .iter()
            .filter(|text| text.contains(&message))
            .collect();
        assert_eq!(shown, [&format!("\u{26a0} {message}")].into());
        // The refused field has the focus, so the message is read with it.
        let field = desk.screen.required("refunds.field.allocation_amount");
        assert_eq!(frame.focused, field);
        assert!(!desk.can("refunds.record.confirm"), "no plan, no commit");
        assert!(desk.can("refunds.review"), "the entries are kept");
    }
}

#[test]
fn a_stale_plan_is_a_conflict_and_the_commit_is_off() {
    let mut desk = recording(Language::En, "100");
    desk.backend.queue("record_refund", record_plan());
    desk.press("refunds.review");
    desk.backend
        .queue("record_refund", refused(BackendError::PlanStale));
    let frame = desk.press("refunds.record.confirm");
    assert!(
        desk.shows(&frame, "shell.conflict.title"),
        "{:?}",
        frame.texts
    );
    assert!(!desk.can("refunds.record.confirm"));
    desk.press("shell.conflict.keep");
    desk.backend.queue("record_refund", record_plan());
    desk.press("refunds.review");
    assert!(desk.can("refunds.record.confirm"));
    let sent = desk.asked("record_refund");
    assert_eq!(sent.len(), 3, "{sent:?}");
    assert!(
        sent[0].contains("DryRun") && sent[1].contains("Confirm"),
        "{sent:?}"
    );
}

#[test]
fn a_confirmed_refund_is_sent_with_its_token_and_opened() {
    let mut desk = recording(Language::En, "100");
    desk.backend.queue("record_refund", record_plan());
    desk.press("refunds.review");
    desk.backend.queue(
        "record_refund",
        Ok::<_, BackendError>(Outcome::Applied(view(row(), t12()))),
    );
    desk.backend
        .queue("refund", Ok::<_, BackendError>(view(row(), t12())));
    desk.backend.queue(
        "list_refunds",
        Ok::<_, BackendError>(Page::<CashRow> {
            rows: vec![row()],
            next: None,
            total: None,
        }),
    );
    let frame = desk.press("refunds.record.confirm");
    assert!(frame.shows("TRN-90"), "{:?}", frame.texts);
    let sent = desk.asked("record_refund");
    assert!(sent[1].contains("Confirm"), "{sent:?}");
    assert!(sent[1].contains("CreditNote"), "{sent:?}");
    assert!(!desk.model.is_dirty());
}

#[test]
fn the_record_shows_the_payment_difference_of_the_original_invoice_apart() {
    let found = view(row(), t12());
    let mut desk = Desk::with_rows(Language::En, vec![row()]);
    desk.backend.queue("refund", Ok::<_, BackendError>(found));
    desk.backend
        .queue("credit_note", Ok::<_, BackendError>(note_view()));
    desk.backend
        .queue("invoice", Ok::<_, BackendError>(invoice()));
    desk.backend
        .queue("settlement", Ok::<_, BackendError>(payment()));
    desk.click_row("RF-4");
    let frame = desk.press("refunds.open");
    for text in ["IV-5", "+30.00 EUR (gain)", "+0.80 EUR (gain)"] {
        assert!(frame.shows(text), "{text}: {:?}", frame.texts);
    }
    assert!(desk.shows(&frame, "refunds.prior_fx"));
    // Never added up: 30.00 + 0.80 - 1.80 appears nowhere.
    assert!(!frame.shows("29.00"), "{:?}", frame.texts);
}

#[test]
fn a_net_only_refund_asks_for_the_amount_each_credit_takes_from_it() {
    let mut desk = recording(Language::En, "40");
    desk.press("refunds.amounts.net_only");
    desk.enter_required("refunds.field.allocation_cash", "39");
    desk.backend.queue("record_refund", record_plan());
    desk.press("refunds.review");
    let sent = desk.asked("record_refund");
    assert!(sent[0].contains("NetOnly"), "{sent:?}");
    assert!(sent[0].contains("cash_amount: Some(\"39\")"), "{sent:?}");
}

#[test]
fn a_reversal_needs_a_reason_and_follows_its_plan() {
    let mut desk = opened(Language::En, view(row(), Vec::new()));
    desk.backend
        .queue("finance_today", Ok::<_, BackendError>(day("2026-04-12")));
    desk.press("refunds.reverse");
    desk.press("refunds.reversal.review");
    assert!(desk.asked("reverse_refund").is_empty());
    desk.enter_required("refunds.field.reason", "Wrong account");
    let preview = CashReversalPreview {
        movement: row(),
        excluded_from: day("2026-04-12"),
    };
    desk.backend.queue(
        "reverse_refund",
        Ok::<_, BackendError>(Outcome::<CashView>::Planned(plan(
            OperationId::RefundReverse,
            FinancialPreview::CashReversal(preview),
        ))),
    );
    desk.press("refunds.reversal.review");
    assert!(desk.can("refunds.reversal.confirm"));
}

#[test]
fn an_allocation_is_reversed_against_the_revision_of_its_credit_note() {
    let mut desk = opened(Language::En, view(row(), t12()));
    desk.backend
        .queue("credit_note", Ok::<_, BackendError>(note_view()));
    desk.backend
        .queue("finance_today", Ok::<_, BackendError>(day("2026-04-12")));
    let reverse = desk.screen.tr("refunds.allocation.reverse");
    let undo = format!("{reverse} · CN-1 · 40.00 USD");
    desk.press_named(&undo);
    desk.enter_required("refunds.field.reason", "Wrong credit");
    desk.backend.queue(
        "reverse_settlement",
        Ok::<_, BackendError>(Outcome::<SettlementView>::Planned(plan(
            OperationId::SettlementReverse,
            FinancialPreview::Settlement(settlements(Vec::new())),
        ))),
    );
    desk.press("refunds.allocation.reversal.review");
    let sent = desk.asked("reverse_settlement");
    assert_eq!(sent.len(), 1, "{sent:?}");
    assert!(sent[0].contains(", 2, "), "{sent:?}");
    assert!(desk.can("refunds.allocation.reversal.confirm"));
}

#[test]
fn a_recorded_refund_has_no_edit_action_and_allocates_only_what_is_free() {
    let free = CashRow {
        unallocated: usd("60.00"),
        ..row()
    };
    let mut desk = opened(Language::En, view(free, Vec::new()));
    let expected: BTreeSet<String> = ["refunds.back", "refunds.reverse", "refunds.allocate"]
        .map(|context| desk.screen.tr(context))
        .into();
    assert_eq!(desk.controls(), expected);

    desk.press("refunds.allocate");
    add_credit(&mut desk);
    desk.enter_required("refunds.field.allocation_amount", "60");
    desk.backend.queue(
        "allocate_refund",
        Ok::<_, BackendError>(Outcome::<Vec<SettlementView>>::Planned(plan(
            OperationId::RefundAllocate,
            FinancialPreview::Settlement(settlements(t12())),
        ))),
    );
    let frame = desk.press("refunds.allocate.review");
    assert!(frame.shows("+0.80 EUR (gain)"), "{:?}", frame.texts);
    assert!(desk.can("refunds.allocate.confirm"));
}

fn note_view() -> CreditNoteView {
    CreditNoteView {
        original: None,
        row: note_row(),
        code: "CN-1".to_owned(),
        number: None,
        scope: CreditScopeView::Remainder,
        lines: Vec::new(),
        totals: InvoiceTotalsView {
            lines_total: usd("400.00"),
            components: Vec::new(),
            net: usd("400.00"),
            tax_basis: usd("400.00"),
            tax_total: usd("0.00"),
            total: usd("400.00"),
            calc_policy: "v1".to_owned(),
        },
        base_total: None,
        rate: None,
        reduction_settlement: None,
        refunds: Vec::new(),
        void: None,
        void_blockers: Vec::new(),
    }
}

fn invoice() -> InvoiceDetail {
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
        totals: note_view().totals,
        base_total: None,
        rate: None,
        balance: None,
        credit_notes: Vec::new(),
        settlements: vec![reference(RecordKind::Settlement, 7, "ST-7")],
        void_blockers: Vec::new(),
        void: None,
        flags: Vec::new(),
        corrects: None,
        corrected_by: Vec::new(),
        excluded_jobs: Vec::new(),
        revision: 3,
    }
}

fn payment() -> SettlementView {
    SettlementView {
        kind: SettlementKindView::PaymentAllocation,
        ..refunded(7, "700.00", "644.00", "674.00", "30.00")
    }
}

/// A module that keeps what it hands to another, which the shell would take.
struct Asking<'a, F> {
    inner: &'a mut F,
    handoff: Option<crate::features::handoff::Handoff>,
}

impl<F: crate::features::Feature> crate::features::Feature for Asking<'_, F> {
    fn show(&mut self, ui: &mut egui::Ui, cx: &mut crate::features::Context) {
        self.inner.show(ui, cx);
        if let Some(handoff) = cx.take_handoff() {
            self.handoff = Some(handoff);
        }
    }

    fn invalidate(&mut self) {
        self.inner.invalidate();
    }
}

#[test]
fn a_credit_note_offers_to_record_its_refund() {
    use crate::features::Feature;
    use crate::features::credit_notes::Model as Notes;
    use crate::features::credit_notes::worker::handle as notes_handle;
    use crate::shell::{Leave, Route};

    let mut screen = Screen::new(Language::En);
    let mut notes = Notes::default();
    let backend = MockBackend::new();
    backend.queue("credit_note", Ok::<_, BackendError>(note_view()));
    backend.queue("invoice", Ok::<_, BackendError>(invoice()));
    backend.queue("settlement", Ok::<_, BackendError>(payment()));
    notes.shown = Some(CreditNoteId(id(6)));
    loop {
        screen.settle(&mut notes);
        let commands = std::mem::take(&mut screen.commands);
        if commands.is_empty() {
            break;
        }
        for command in commands {
            let Command::CreditNotes(tag, request) = command else {
                panic!("only credit note commands");
            };
            notes.apply(tag, notes_handle(&backend, request));
        }
    }
    let name = screen.tr("refunds.from_credit_note");
    let mut asking = Asking {
        inner: &mut notes,
        handoff: None,
    };
    screen.press(&mut asking, &name);
    let handoff = asking.handoff.expect("a request");
    assert_eq!(screen.left, Some(Leave::Start(Route::Refunds)));

    let mut desk = Desk::with_rows(Language::En, Vec::new());
    desk.model.receive(handoff);
    let frame = desk.sync();
    for text in ["CN-1", "IV-5"] {
        assert!(frame.shows(text), "{text}: {:?}", frame.texts);
    }
    assert!(!desk.model.is_dirty(), "nothing has been typed yet");
}

// --- TASK-15: fixed commit bar for the refund forms (FR-17, FR-18, FR-30) ---

use crate::features::PageLayout;
use crate::forms::flow::window::{Window, assert_fixed_bar};
use crate::shell::Leave;

/// Every refund editor, with the name of its action.
fn editors() -> Vec<(&'static str, Desk, &'static str)> {
    let mut all = vec![("record", recording(Language::En, "100"), "refunds.review")];

    let free = CashRow {
        unallocated: usd("60.00"),
        ..row()
    };
    let mut desk = opened(Language::En, view(free, Vec::new()));
    desk.press("refunds.allocate");
    add_credit(&mut desk);
    all.push(("allocate", desk, "refunds.allocate.review"));

    let mut desk = opened(Language::En, view(row(), Vec::new()));
    desk.backend
        .queue("finance_today", Ok::<_, BackendError>(day("2026-04-12")));
    desk.press("refunds.reverse");
    all.push(("reversal", desk, "refunds.reversal.review"));

    let mut desk = opened(Language::En, view(row(), t12()));
    desk.backend
        .queue("credit_note", Ok::<_, BackendError>(note_view()));
    desk.backend
        .queue("finance_today", Ok::<_, BackendError>(day("2026-04-12")));
    let reverse = desk.screen.tr("refunds.allocation.reverse");
    desk.press_named(&format!("{reverse} · CN-1 · 40.00 USD"));
    all.push((
        "allocation reversal",
        desk,
        "refunds.allocation.reversal.review",
    ));
    all
}

#[test]
fn the_refund_commit_bar_is_fixed_in_every_editor() {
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
fn ctrl_s_behind_a_modal_sends_nothing_on_a_refund_form() {
    let mut desk = recording(Language::En, "100");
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

// --- TASK-19: the destructive roles of the refund actions (BUG-009, FR-27, C12, C51) ---

use crate::forms::flow::window::assert_roles;

fn named(desk: &Desk, keys: &[&'static str]) -> Vec<String> {
    keys.iter().map(|key| desk.screen.tr(key)).collect()
}

#[test]
fn reversing_a_refund_or_an_allocation_is_destructive() {
    let mut desk = opened(Language::En, view(row(), t12()));
    desk.sync();
    let reverse = desk.screen.tr("refunds.allocation.reverse");
    let mut destructive = named(&desk, &["refunds.reverse"]);
    destructive.push(format!("{reverse} · CN-1 · 40.00 USD"));
    assert_roles(&mut desk.model, Language::En, (&destructive, &[]), "record");
}

#[test]
fn the_accepts_of_the_reversals_are_destructive_and_the_one_of_a_refund_is_not() {
    let mut desk = opened(Language::En, view(row(), Vec::new()));
    desk.backend
        .queue("finance_today", Ok::<_, BackendError>(day("2026-04-12")));
    desk.press("refunds.reverse");
    desk.enter_required("refunds.field.reason", "Wrong account");
    let preview = CashReversalPreview {
        movement: row(),
        excluded_from: day("2026-04-12"),
    };
    desk.backend.queue(
        "reverse_refund",
        Ok::<_, BackendError>(Outcome::<CashView>::Planned(plan(
            OperationId::RefundReverse,
            FinancialPreview::CashReversal(preview),
        ))),
    );
    desk.press("refunds.reversal.review");
    let roles = (
        named(&desk, &["refunds.reversal.confirm"]),
        named(&desk, &["shell.commit.cancel"]),
    );
    assert_roles(
        &mut desk.model,
        Language::En,
        (&roles.0, &roles.1),
        "reversal",
    );

    let mut desk = opened(Language::En, view(row(), t12()));
    desk.backend
        .queue("credit_note", Ok::<_, BackendError>(note_view()));
    desk.backend
        .queue("finance_today", Ok::<_, BackendError>(day("2026-04-12")));
    let reverse = desk.screen.tr("refunds.allocation.reverse");
    desk.press_named(&format!("{reverse} · CN-1 · 40.00 USD"));
    desk.enter_required("refunds.field.reason", "Wrong credit");
    desk.backend.queue(
        "reverse_settlement",
        Ok::<_, BackendError>(Outcome::<SettlementView>::Planned(plan(
            OperationId::SettlementReverse,
            FinancialPreview::Settlement(settlements(Vec::new())),
        ))),
    );
    desk.press("refunds.allocation.reversal.review");
    let roles = (
        named(&desk, &["refunds.allocation.reversal.confirm"]),
        named(&desk, &["shell.commit.cancel"]),
    );
    assert_roles(
        &mut desk.model,
        Language::En,
        (&roles.0, &roles.1),
        "allocation reversal",
    );

    let mut desk = recording(Language::En, "100");
    desk.backend.queue("record_refund", record_plan());
    desk.press("refunds.review");
    let roles = (Vec::new(), named(&desk, &["refunds.record.confirm"]));
    assert_roles(
        &mut desk.model,
        Language::En,
        (&roles.0, &roles.1),
        "record",
    );
}

// --- TASK-19: the refund list is the canon grid, keyed by refund id (FR-05 to FR-07) ---

use crate::features::handoff::Handoff;
use crate::layout_tests::{Size, run_scene};
use crate::shell::{Route, keys};

/// The accessible names of the rows drawn, in order.
fn rows(frame: &Frame) -> Vec<&String> {
    let named = |text: &&String| text.starts_with("RF-") && text.contains(", ");
    frame.texts.iter().filter(named).collect()
}

fn pressed(key: egui::Key, modifiers: egui::Modifiers) -> egui::Event {
    egui::Event::Key {
        key,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers,
    }
}

impl Desk {
    /// Where the cell that names a refund is drawn.
    fn row_at(&mut self, code: &str) -> egui::Rect {
        // A scroll the grid asked for is animated.
        self.sync();
        for _ in 0..30 {
            self.screen.frame(&mut self.model, Vec::new());
        }
        let frame = self.sync();
        let found = frame.places.iter().find(|(name, ..)| name == code);
        found
            .unwrap_or_else(|| panic!("no row {code:?} in {:?}", frame.texts))
            .2
    }

    fn click_row(&mut self, code: &str) -> Frame {
        let pos = self.row_at(code).center();
        let button = |pressed| egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::default(),
        };
        let moved = egui::Event::PointerMoved(pos);
        self.screen.frame(&mut self.model, vec![moved]);
        let events = vec![button(true), button(false)];
        self.screen.frame(&mut self.model, events);
        self.sync()
    }

    fn keys(&mut self, list: &[egui::Key]) -> Frame {
        for &key in list {
            let event = pressed(key, egui::Modifiers::NONE);
            self.screen
                .frame(&mut AsShell(&mut self.model), vec![event]);
            self.sync();
        }
        self.sync()
    }

    fn focus_grid(&mut self) {
        let title = self.screen.tr("refunds.title");
        self.sync();
        self.screen.tab_to(&mut AsShell(&mut self.model), &title);
    }

    fn stops(&mut self) -> Vec<String> {
        let cycle = self.screen.tab_cycle(&mut AsShell(&mut self.model));
        cycle.into_iter().map(|(name, _)| name).collect()
    }

    fn stops_after_grid(&mut self) -> Vec<String> {
        let tab = || {
            vec![egui::Event::Key {
                key: egui::Key::Tab,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::NONE,
            }]
        };
        (0..30)
            .map(|_| {
                self.screen.frame(&mut AsShell(&mut self.model), tab());
                self.screen.settle(&mut AsShell(&mut self.model)).focused
            })
            .collect()
    }

    fn can_open(&mut self) -> bool {
        let name = self.screen.tr("refunds.open");
        self.sync();
        self.stops().contains(&name)
    }

    /// The refunds whose record was asked for.
    fn opened_ids(&self) -> Vec<String> {
        self.asked("refund")
    }

    fn page(&self, rows: Vec<CashRow>, next: Option<&str>) {
        self.backend.queue(
            "list_refunds",
            Ok::<_, BackendError>(Page {
                rows,
                next: next.map(|cursor| Cursor(cursor.to_owned())),
                total: None,
            }),
        );
    }

    fn refreshed(&mut self, rows: Vec<CashRow>) -> Frame {
        self.model.invalidate();
        self.page(rows, None);
        self.sync()
    }

    /// Whether the last record read was refund `n`.
    fn opened(&self, n: u8) -> bool {
        let wanted = format!("{:?}", RefundId(id(n)));
        self.opened_ids()
            .last()
            .is_some_and(|ids| ids.contains(&wanted))
    }

    /// Opens a row's record and says which refund was read.
    fn opens(&mut self, list: &[egui::Key], n: u8) {
        self.backend.queue(
            "refund",
            Ok::<_, BackendError>(view(numbered(n), Vec::new())),
        );
        self.keys(list);
        let asked = self.opened_ids();
        assert!(self.opened(n), "{asked:?}");
        self.press("refunds.back");
    }
}

fn numbered(n: u8) -> CashRow {
    CashRow {
        id: reference(RecordKind::Refund, n, &format!("RF-{n}")),
        ..row()
    }
}

fn numbers(range: std::ops::RangeInclusive<u8>) -> Vec<CashRow> {
    range.map(numbered).collect()
}

fn listed(language: Language, rows: Vec<CashRow>) -> Desk {
    let mut desk = Desk::with_rows(language, rows);
    desk.screen = Screen::windowed(language, 1440.0, 900.0);
    desk
}

#[test]
fn the_refund_list_is_the_canon_grid_and_a_click_selects_without_opening() {
    let mut desk = listed(Language::En, numbers(1..=2));
    let frame = desk.sync();
    let shown = rows(&frame);
    assert_eq!(shown.len(), 2, "{:?}", frame.texts);
    assert!(frame.shows("2 rows loaded"), "{:?}", frame.texts);
    let pitch = desk.row_at("RF-2").center().y - desk.row_at("RF-1").center().y;
    assert!((pitch - 36.0).abs() < 0.5, "one line per row: {pitch}");
    assert!(!desk.can_open(), "nothing is selected yet");

    desk.click_row("RF-2");
    assert!(desk.opened_ids().is_empty(), "one click opens nothing");
    assert!(desk.can_open());
    desk.backend.queue(
        "refund",
        Ok::<_, BackendError>(view(numbered(2), Vec::new())),
    );
    desk.press("refunds.open");
    assert!(desk.opened(2), "{:?}", desk.opened_ids());
}

#[test]
fn the_selected_refund_follows_its_id_through_a_refresh() {
    let mut desk = listed(Language::En, numbers(1..=3));
    desk.click_row("RF-2");
    let mut moved = numbers(1..=3);
    moved.rotate_left(2);
    desk.refreshed(moved);
    assert!(desk.can_open());
    desk.backend.queue(
        "refund",
        Ok::<_, BackendError>(view(numbered(2), Vec::new())),
    );
    desk.press("refunds.open");
    assert!(desk.opened(2), "{:?}", desk.opened_ids());
    desk.press("refunds.back");

    desk.refreshed(vec![numbered(1), numbered(3)]);
    assert!(!desk.can_open(), "no neighbour takes the selection");
}

#[test]
fn enter_and_double_click_open_the_refund_under_the_cursor() {
    let mut desk = listed(Language::En, numbers(1..=3));
    let title = desk.screen.tr("refunds.title");
    desk.focus_grid();
    let stops = desk.stops_after_grid();
    let back = stops
        .iter()
        .position(|name| *name == title)
        .expect("comes back");
    assert!(back > 0, "one press leaves the grid: {stops:?}");
    assert!(!stops.iter().any(|name| name.contains("RF-")), "{stops:?}");

    for (keys, n) in [
        (vec![egui::Key::End, egui::Key::Enter], 3),
        (vec![egui::Key::Home, egui::Key::Enter], 1),
        (vec![egui::Key::ArrowDown, egui::Key::Enter], 2),
    ] {
        desk.focus_grid();
        desk.opens(&keys, n);
    }

    desk.backend.queue(
        "refund",
        Ok::<_, BackendError>(view(numbered(3), Vec::new())),
    );
    let pos = desk.row_at("RF-3").center();
    let button = |pressed| egui::Event::PointerButton {
        pos,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: egui::Modifiers::default(),
    };
    let twice = vec![button(true), button(false), button(true), button(false)];
    let moved = egui::Event::PointerMoved(pos);
    desk.screen.frame(&mut desk.model, vec![moved]);
    desk.screen.frame(&mut desk.model, twice);
    desk.sync();
    assert!(desk.opened(3), "{:?}", desk.opened_ids());
    desk.press("refunds.back");

    desk.focus_grid();
    let frame = desk.keys(&[egui::Key::Tab]);
    assert_ne!(frame.focused, title, "one press leaves the grid");
}

#[test]
fn the_refund_list_states_never_look_alike() {
    let mut screen = Screen::windowed(Language::En, 1440.0, 900.0);
    let mut model = Model::default();
    let frame = screen.settle(&mut model);
    let loading = screen.tr("shell.state.loading");
    assert_eq!(
        frame
            .painted
            .iter()
            .filter(|text| **text == loading)
            .count(),
        1
    );
    assert!(rows(&frame).is_empty());

    let mut desk = listed(Language::En, Vec::new());
    let frame = desk.sync();
    assert!(
        desk.shows(&frame, "shell.state.no_data"),
        "{:?}",
        frame.texts
    );
    assert!(!frame.shows("rows loaded") && rows(&frame).is_empty());

    let mut desk = listed(Language::En, Vec::new());
    desk.backend = MockBackend::new();
    let busy: Result<Page<CashRow>> = Err(BackendError::Busy);
    desk.backend.queue("list_refunds", busy);
    let frame = desk.sync();
    assert!(desk.shows(&frame, "failure.busy"), "{:?}", frame.texts);
    assert!(desk.shows(&frame, "shell.state.retry"));
    assert!(!desk.shows(&frame, "shell.state.no_data"));
}

#[test]
fn a_failed_later_page_keeps_the_rows_and_the_selection() {
    let mut desk = listed(Language::En, Vec::new());
    desk.backend = MockBackend::new();
    desk.page(numbers(1..=2), Some("next"));
    desk.click_row("RF-2");
    let busy: Result<Page<CashRow>> = Err(BackendError::Busy);
    desk.backend.queue("list_refunds", busy);
    let frame = desk.press("grid.footer.more");
    assert!(desk.shows(&frame, "failure.busy"), "{:?}", frame.texts);
    assert_eq!(rows(&frame).len(), 2);
    assert!(desk.can_open());
    desk.page(numbers(3..=3), None);
    let frame = desk.press("shell.state.retry");
    assert_eq!(rows(&frame).len(), 3, "{:?}", frame.texts);
    assert!(frame.shows("3 rows loaded") && desk.can_open());
}

#[test]
fn back_restores_the_selection_and_the_scroll_of_the_list() {
    let mut desk = listed(Language::En, numbers(1..=60));
    desk.sync();
    desk.focus_grid();
    desk.keys(&[egui::Key::End]);
    let before = desk.row_at("RF-60");
    desk.backend.queue(
        "refund",
        Ok::<_, BackendError>(view(numbered(60), Vec::new())),
    );
    desk.keys(&[egui::Key::Enter]);
    desk.press("refunds.back");
    assert_eq!(desk.row_at("RF-60"), before);
    assert!(desk.can_open());

    // The record left the list meanwhile.
    desk.backend.queue(
        "refund",
        Ok::<_, BackendError>(view(numbered(60), Vec::new())),
    );
    desk.press("refunds.open");
    desk.refreshed(numbers(1..=59));
    let frame = desk.press("refunds.back");
    assert!(
        !desk.shows(&frame, "shell.state.retry"),
        "{:?}",
        frame.texts
    );
    assert!(!desk.can_open());
}

#[test]
fn a_new_refund_is_offered_only_while_the_module_can_start_one() {
    let mut desk = listed(Language::En, numbers(1..=1));
    desk.sync();
    assert!(desk.model.can_start_new());
    assert_eq!(desk.model.local_search(), None);
    assert!(!desk.model.escape());

    desk.backend
        .queue("finance_today", Ok::<_, BackendError>(day("2026-04-10")));
    desk.model.receive(Handoff::New);
    desk.sync();
    assert_eq!(desk.model.page_layout(), PageLayout::OwnScroll);
    assert!(desk.model.can_start_new(), "a clean form is replaced");

    let mut desk = recording(Language::En, "100");
    desk.backend.queue("record_refund", record_plan());
    desk.press("refunds.review");
    assert!(!desk.model.can_start_new(), "not during the review");

    let mut desk = opened(Language::En, view(row(), Vec::new()));
    assert!(!desk.model.can_start_new(), "a record has no New action");
    desk.backend
        .queue("finance_today", Ok::<_, BackendError>(day("2026-04-12")));
    desk.press("refunds.reverse");
    assert!(!desk.model.can_start_new(), "nor has a reversal");
}

#[test]
fn ctrl_n_opens_the_new_refund_through_the_shell() {
    let mut window = crate::acceptance_tests::Window::open(Language::En, 1.0, Size::Wide);
    window.world.finance.complete();
    window.show(Route::Refunds);
    window.key(egui::Key::N, egui::Modifiers::COMMAND);
    assert!(window.app.shell.features.refunds.recording.is_some());
}

#[test]
fn the_new_refund_button_says_its_shortcut() {
    for language in [Language::It, Language::En] {
        let mut desk = listed(language, numbers(1..=1));
        let name = desk.screen.tr("refunds.record");
        let at = desk.sync().button(&name).expect("the button").center();
        let over = vec![egui::Event::PointerMoved(at)];
        desk.screen.frame(&mut desk.model, over);
        for _ in 0..90 {
            desk.screen.frame(&mut desk.model, Vec::new());
        }
        let frame = desk.screen.frame(&mut desk.model, Vec::new());
        let texts = crate::i18n::catalog(language);
        let hint = keys::hint(keys::Shortcut::New, texts);
        assert!(frame.painted.contains(&hint), "{:?}", frame.painted);
    }
}

#[test]
fn the_refund_list_fits_both_window_sizes() {
    for size in [Size::Min, Size::Wide] {
        for language in [Language::It, Language::En] {
            let found = run_scene(Route::Refunds, "refunds", size, language);
            assert!(found.is_empty(), "{size:?} {language:?}: {found:?}");
        }
    }
}

#[test]
fn the_refund_sources_hold_no_position_and_no_legacy_table() {
    let sources = [
        include_str!("model.rs"),
        include_str!("view.rs"),
        include_str!("mod.rs"),
    ];
    let banned = [
        "Option<usize>",
        "Select(usize)",
        "Open(usize)",
        "Edit(usize)",
        "grid::show",
        "GridEvent",
    ];
    for source in sources {
        for text in banned {
            assert!(!source.contains(text), "{text}");
        }
    }
}

/// The module as the shell draws it: the keyboard passes over scroll bars.
struct AsShell<'a>(&'a mut Model);

impl Feature for AsShell<'_> {
    fn show(&mut self, ui: &mut egui::Ui, cx: &mut crate::features::Context) {
        crate::widgets::scroll::pass_over(ui.ctx());
        self.0.show(ui, cx);
    }

    fn invalidate(&mut self) {
        self.0.invalidate();
    }

    fn page_layout(&self) -> PageLayout {
        self.0.page_layout()
    }
}

/// FR-46, FR-47, NFR-02, NFR-03: every state of the module fits both window
/// sizes in both languages (bible 3.1, C31).
#[test]
fn refund_scenes_fit_both_window_sizes_in_both_languages() {
    for size in [
        crate::layout_tests::Size::Min,
        crate::layout_tests::Size::Wide,
    ] {
        for language in [Language::It, Language::En] {
            for scene in ["refunds", "refund record"] {
                let found = crate::layout_tests::run_scene(
                    crate::shell::Route::Refunds,
                    scene,
                    size,
                    language,
                );
                assert!(found.is_empty(), "{scene} {size:?} {language:?}: {found:?}");
            }
        }
    }
}

/// The page root has one scroll owner, no wrapped row holds a frame and no
/// control has a literal pixel width.
#[test]
fn refund_views_keep_the_layout_rules() {
    let sources: [(&str, &str); 3] = [
        ("view.rs", include_str!("view.rs")),
        ("view_record.rs", include_str!("view_record.rs")),
        ("view_form.rs", include_str!("view_form.rs")),
    ];
    for (name, source) in sources {
        let lines: Vec<&str> = source.lines().collect();
        for (at, line) in lines.iter().enumerate() {
            let wraps = line.contains("horizontal_wrapped");
            let framed = lines
                .iter()
                .skip(at)
                .take(8)
                .any(|next| next.contains("Frame"));
            assert!(!(wraps && framed), "{name}:{}: a wrapped frame", at + 1);
        }
        assert!(
            !source.contains("egui::ScrollArea"),
            "{name}: a scroll area beside the page's"
        );
        for width in [
            "desired_width(",
            "set_width(",
            "set_min_width(",
            "add_sized(",
        ] {
            for (at, _) in source.match_indices(width) {
                let next = source[at + width.len()..].chars().next();
                assert!(
                    !next.is_some_and(|c| c.is_ascii_digit()),
                    "{name}: a literal width"
                );
            }
        }
    }
}
