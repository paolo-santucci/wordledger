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
        self.screen.press(&mut self.model, name);
        self.sync()
    }

    fn type_into(&mut self, name: &str, text: &str) {
        self.sync();
        self.screen.enter(&mut self.model, name, text);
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
            self.screen.frame(&mut self.model, vec![tab.clone()]);
            seen.insert(self.screen.settle(&mut self.model).focused);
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
    desk.press_named("RF-4");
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
    desk.press_named("RF-4");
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

#[test]
fn a_credit_note_offers_to_record_its_refund() {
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
    screen.press(&mut notes, &name);
    assert_eq!(screen.left, Some(Leave::To(Route::Refunds)));

    let mut desk = Desk::with_rows(Language::En, Vec::new());
    desk.model
        .start_for(notes.refund_asked.take().expect("a request"));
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
