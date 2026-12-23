//! T12 and the void order: the review shows the split as the backend sent it,
//! a later credit note is named and a refundable excess shows both limits of
//! the invoice (V65, V142, V22).

use std::collections::BTreeSet;

use eframe::egui;
use wl_backend_api::mock::MockBackend;
use wl_backend_api::*;

use super::Model;
use super::worker::handle;
use crate::features::catalog::harness::{Frame, Screen};
use crate::features::documents::{self, Landed};
use crate::features::{Feature, PageLayout};
use crate::worker::Command;

pub(super) fn id(n: u8) -> RecordId {
    RecordId::from_bytes([n; 16])
}

fn money(amount: &str) -> Amount {
    Amount {
        currency: "USD".to_owned(),
        amount: amount.to_owned(),
    }
}

fn day(text: &str) -> CivilDate {
    CivilDate::parse(text).expect("a date")
}

fn reference(kind: RecordKind, n: u8, number: &str) -> RecordRef {
    RecordRef {
        kind,
        id: id(n),
        code: Some(format!("R-{n}")),
        number: Some(number.to_owned()).filter(|number| !number.is_empty()),
    }
}

pub(super) fn row(n: u8, number: &str, status: DocumentStatus) -> CreditNoteRow {
    let issued = status != DocumentStatus::Draft;
    CreditNoteRow {
        id: reference(RecordKind::CreditNote, n, number),
        invoice: reference(RecordKind::Invoice, 5, "2026-0005"),
        client: ClientId(id(1)),
        status,
        issue_on: issued.then(|| day("2026-04-02")),
        total: Some(money("400.00")),
        reduction: issued.then(|| money("300.00")),
        refundable: issued.then(|| money("100.00")),
        unrefunded: issued.then(|| money("100.00")),
        revision: 4,
    }
}

pub(super) fn totals() -> InvoiceTotalsView {
    InvoiceTotalsView {
        lines_total: money("400.00"),
        components: Vec::new(),
        net: money("400.00"),
        tax_basis: money("0.00"),
        tax_total: money("0.00"),
        total: money("400.00"),
        calc_policy: "v1".to_owned(),
    }
}

/// An issued credit note with the document it was issued with.
pub(super) fn view_with_original(n: u8, number: &str, original: IssuedDocument) -> CreditNoteView {
    CreditNoteView {
        original: Some(original),
        ..view(n, number, DocumentStatus::Issued)
    }
}

fn view(n: u8, number: &str, status: DocumentStatus) -> CreditNoteView {
    CreditNoteView {
        original: None,
        row: row(n, number, status),
        code: format!("R-{n}"),
        number: Some(number.to_owned()).filter(|number| !number.is_empty()),
        scope: CreditScopeView::Remainder,
        lines: Vec::new(),
        totals: totals(),
        base_total: None,
        rate: None,
        reduction_settlement: None,
        refunds: Vec::new(),
        void: None,
        void_blockers: Vec::new(),
    }
}

fn balance(outstanding: &str, capacity: &str) -> BalanceView {
    BalanceView {
        as_of: day("2026-04-02"),
        outstanding: money(outstanding),
        paid: money("700.00"),
        credited_reduction: money("0.00"),
        adjusted: money("0.00"),
        refundable_credit: money("0.00"),
        historical_base_remaining: money("276.00"),
        cash_received: money("700.00"),
        refundable_capacity: money(capacity),
    }
}

pub(super) fn invoice(outstanding: &str, capacity: &str) -> InvoiceDetail {
    InvoiceDetail {
        original: None,
        id: InvoiceId(id(5)),
        code: "R-5".to_owned(),
        number: Some("2026-0005".to_owned()),
        client: ClientId(id(1)),
        client_snapshot: Some(ClientSnapshot {
            name: "Aster Ltd".to_owned(),
            company: None,
            address: None,
            country: None,
            vat_id: None,
            tax_code: None,
            payment_terms_days: None,
        }),
        status: DocumentStatus::Issued,
        settlement: Some(SettlementState::PartiallySettled),
        overdue: false,
        currency: "USD".to_owned(),
        issue_on: Some(day("2026-03-02")),
        due_on: Some(day("2026-04-01")),
        lines: vec![InvoiceLineView {
            id: InvoiceLineId(id(9)),
            position: 1,
            job: JobId(id(3)),
            job_code: "JB-3".to_owned(),
            description: "Manual".to_owned(),
            pricing_mode: None,
            rate: None,
            quantity: "1".to_owned(),
            unit: None,
            price_source: PriceSource::Manual,
            amount: money("1000.00"),
            credited: money("0.00"),
        }],
        totals: InvoiceTotalsView {
            total: money("1000.00"),
            ..totals()
        },
        base_total: None,
        rate: None,
        balance: Some(balance(outstanding, capacity)),
        credit_notes: Vec::new(),
        settlements: Vec::new(),
        void_blockers: Vec::new(),
        void: None,
        corrects: None,
        corrected_by: Vec::new(),
        excluded_jobs: Vec::new(),
        flags: Vec::new(),
        revision: 2,
    }
}

fn client_view() -> NewClient {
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

fn plan(operation: OperationId, financial: FinancialPreview) -> Plan {
    Plan {
        operation,
        affected: Vec::new(),
        consequences: Vec::new(),
        financial: Some(Box::new(financial)),
        provisional: vec![ProvisionalNumber {
            document: reference(RecordKind::CreditNote, 6, ""),
            number: "2026-0007".to_owned(),
        }],
        token: PlanToken("a".repeat(64)),
    }
}

/// FIN-FX-T12: 400 credited, 700 of 1000 paid.
pub(super) fn issue_plan() -> Result<Outcome<CreditNoteView>> {
    let preview = CreditIssuePreview {
        document: Default::default(),
        totals: totals(),
        base_total: money("368.00"),
        reduction: money("300.00"),
        refundable: money("100.00"),
        reduction_settlement: SettlementView {
            id: None,
            kind: SettlementKindView::CreditReduction,
            client: ClientId(id(1)),
            effective_on: day("2026-04-02"),
            legs: Vec::new(),
            difference_kind: DifferenceKind::NoDifference,
            posted_difference: Availability::Unavailable(UnavailableReason::LegacyWithoutRate),
            effective_difference: Availability::Unavailable(UnavailableReason::LegacyWithoutRate),
            implied_rate: None,
            rates: Vec::new(),
            policy: "v1".to_owned(),
            reason: None,
            reversal: None,
            adjustments: Vec::new(),
        },
        invoice_after: balance("0.00", "0.00"),
    };
    Ok(Outcome::Planned(plan(
        OperationId::CreditNoteIssue,
        FinancialPreview::CreditIssue(Box::new(preview)),
    )))
}

fn refused(rule: RuleViolation) -> Result<Outcome<CreditNoteView>> {
    Err(BackendError::Rule(rule))
}

pub(super) struct Desk {
    pub(super) screen: Screen,
    model: Model,
    pub(super) backend: MockBackend,
    /// The calls the library lane served.
    pub(super) lane: usize,
}

impl Desk {
    pub(super) fn with_rows(language: Language, rows: Vec<CreditNoteRow>) -> Self {
        let backend = MockBackend::new();
        backend
            .create_client(&client_view(), None)
            .expect("a client");
        backend.queue(
            "list_credit_notes",
            Ok(Page {
                rows,
                next: None,
                total: None,
            }),
        );
        Self {
            screen: Screen::new(language),
            model: Model::default(),
            backend,
            lane: 0,
        }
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
                match command {
                    Command::CreditNotes(tag, request) => {
                        self.model.apply(tag, handle(&self.backend, request));
                    }
                    Command::Documents(tag, request) => {
                        if matches!(
                            request,
                            documents::worker::Request::IssueInvoice { .. }
                                | documents::worker::Request::IssueCreditNote { .. }
                        ) {
                            self.lane += 1;
                        }
                        let reply =
                            documents::worker::handle(&self.backend, &self.backend, request);
                        let Landed::CreditNotes(reply) = documents::land(tag, reply) else {
                            panic!("a reply for the credit notes");
                        };
                        self.model.apply(tag, reply);
                    }
                    _ => panic!("only credit note and document commands"),
                }
            }
        }
    }

    pub(super) fn press(&mut self, context: &'static str) -> Frame {
        let name = self.screen.tr(context);
        self.press_named(&name)
    }

    fn press_named(&mut self, name: &str) -> Frame {
        self.sync();
        self.screen.press(&mut self.model, name);
        self.sync()
    }

    pub(super) fn enter(&mut self, name: &str, text: &str) {
        self.sync();
        self.screen.enter(&mut self.model, name, text);
        self.sync();
    }

    pub(super) fn read(&self, note: CreditNoteView, found: InvoiceDetail) {
        self.backend.queue("credit_note", Ok(note));
        self.backend.queue("invoice", Ok(found));
    }

    pub(super) fn open(&mut self, number: &str, note: CreditNoteView) -> Frame {
        self.sync();
        self.read(note, invoice("300.00", "700.00"));
        self.backend
            .queue("finance_today", Ok::<_, BackendError>(day("2026-04-02")));
        self.select(number);
        self.press("credit_notes.open")
    }

    /// Selects a row of the list; its rows are not Tab stops.
    fn select(&mut self, number: &str) {
        self.sync();
        let rows = self.model.list.rows();
        let found = rows.iter().find(|line| {
            let id = &line.row.id;
            id.number.as_deref().or(id.code.as_deref()) == Some(number)
        });
        let id = CreditNoteId(found.expect("a row").row.id.id);
        self.model.grid.select(id).expect("a single selection");
    }

    pub(super) fn offers(&self, frame: &Frame, context: &'static str) -> bool {
        frame.shows(&self.screen.tr(context))
    }

    /// The names of every control Tab stops on.
    pub(super) fn controls(&mut self) -> BTreeSet<String> {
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
        seen
    }

    pub(super) fn calls(&self, method: &str) -> Vec<String> {
        self.backend
            .calls()
            .into_iter()
            .filter(|call| call.method == method)
            .map(|call| call.arguments)
            .collect()
    }
}

/// The review of the draft R-6, opened from its row.
pub(super) fn reviewing(language: Language) -> Desk {
    let draft = view(6, "", DocumentStatus::Draft);
    let mut desk = Desk::with_rows(language, vec![row(6, "", DocumentStatus::Draft)]);
    desk.open("R-6", draft);
    desk.backend
        .queue("finance_today", Ok::<_, BackendError>(day("2026-04-02")));
    desk.press("credit_notes.review");
    desk
}

pub(super) fn key_in(arguments: &str) -> &str {
    let (_, rest) = arguments.split_once("IdempotencyKey(").expect("a key");
    rest.split_once(')').expect("a key").0
}

#[test]
fn t12_the_review_shows_the_reduction_and_the_refundable_part_separately() {
    for (language, reduction, refundable) in [
        (Language::En, "300.00 USD", "100.00 USD"),
        (Language::It, "300,00 USD", "100,00 USD"),
    ] {
        let mut desk = reviewing(language);
        desk.backend.queue("issue_credit_note", issue_plan());
        let frame = desk.press("credit_notes.review.plan");

        for (label, figure) in [
            ("credit_notes.field.reduction", reduction),
            ("credit_notes.field.refundable", refundable),
        ] {
            assert!(desk.offers(&frame, label), "{:?}", frame.texts);
            assert!(frame.texts.iter().any(|t| t == figure), "{figure}");
        }
        assert!(desk.offers(&frame, "credit_notes.review.no_fx"));
        assert!(frame.shows("2026-0007"), "the provisional number");

        desk.backend.queue(
            "issue_credit_note",
            Ok(Outcome::Applied(view(
                6,
                "2026-0007",
                DocumentStatus::Issued,
            ))),
        );
        desk.read(
            view(6, "2026-0007", DocumentStatus::Issued),
            invoice("0.00", "600.00"),
        );
        let frame = desk.press("credit_notes.issue");
        assert!(frame.shows("2026-0007"));
        assert!(desk.offers(&frame, "credit_notes.void"), "on the record");

        let calls = desk.calls("issue_credit_note");
        assert_eq!(calls.len(), 2, "{calls:?}");
        assert!(calls[0].contains("DryRun"), "{calls:?}");
        assert!(calls[1].contains("Confirm(PlanToken("), "{calls:?}");
        assert_eq!(key_in(&calls[0]), key_in(&calls[1]));
    }
}

#[test]
fn a_stale_plan_is_a_conflict_and_nothing_can_be_committed() {
    let mut desk = reviewing(Language::En);
    desk.backend.queue("issue_credit_note", issue_plan());
    desk.press("credit_notes.review.plan");
    desk.backend
        .queue::<Outcome<CreditNoteView>>("issue_credit_note", Err(BackendError::PlanStale));
    desk.read(
        view(6, "", DocumentStatus::Draft),
        invoice("300.00", "700.00"),
    );
    let frame = desk.press("credit_notes.issue");

    assert!(
        desk.offers(&frame, "shell.conflict.title"),
        "{:?}",
        frame.texts
    );
    let commit = desk.screen.tr("credit_notes.issue");
    assert!(!desk.controls().contains(&commit), "the commit is off");
    let calls = desk.calls("issue_credit_note");
    assert_eq!(calls.len(), 2, "{calls:?}");
    assert!(calls.iter().all(|call| !call.contains("Owner")));
}

#[test]
fn a_refundable_excess_shows_both_limits_of_the_invoice() {
    let mut desk = reviewing(Language::En);
    desk.backend.queue(
        "issue_credit_note",
        refused(RuleViolation::CreditExceedsRefundable),
    );
    desk.backend
        .queue("invoice", Ok(invoice("250.00", "50.00")));
    let frame = desk.press("credit_notes.review.plan");

    assert!(desk.offers(&frame, "rule.credit_exceeds_refundable"));
    assert!(desk.offers(&frame, "credit_notes.field.outstanding"));
    assert!(desk.offers(&frame, "credit_notes.field.refundable_capacity"));
    assert!(frame.shows("250.00 USD"), "{:?}", frame.texts);
    assert!(frame.shows("50.00 USD"), "{:?}", frame.texts);
}

/// The void dialog of the issued note R-6, with a reason, before its plan.
fn voiding() -> Desk {
    let issued = view(6, "2026-0007", DocumentStatus::Issued);
    let mut desk = Desk::with_rows(
        Language::En,
        vec![row(6, "2026-0007", DocumentStatus::Issued)],
    );
    desk.open("2026-0007", issued);
    desk.backend
        .queue("finance_today", Ok::<_, BackendError>(day("2026-05-02")));
    desk.press("credit_notes.void");
    let reason = desk.screen.required("credit_notes.field.reason");
    desk.enter(&reason, "Wrong amount");
    desk
}

fn issued_rows(numbers: &[(u8, &str)]) -> Result<Page<CreditNoteRow>> {
    let rows = numbers
        .iter()
        .map(|&(n, number)| row(n, number, DocumentStatus::Issued))
        .collect();
    Ok(Page {
        rows,
        next: None,
        total: None,
    })
}

#[test]
fn a_void_out_of_order_names_the_later_note() {
    let mut desk = voiding();
    desk.backend
        .queue("void_credit_note", refused(RuleViolation::CreditVoidOrder));
    desk.backend.queue(
        "list_credit_notes",
        issued_rows(&[(6, "2026-0007"), (7, "2026-0008")]),
    );
    let frame = desk.press("credit_notes.void.plan");

    assert!(desk.offers(&frame, "rule.credit_void_order"));
    assert!(
        frame.shows("Void credit note 2026-0008 first."),
        "{:?}",
        frame.texts
    );
}

#[test]
fn of_several_later_notes_the_one_the_backend_would_void_is_named() {
    let mut desk = voiding();
    for _ in 0..2 {
        desk.backend
            .queue("void_credit_note", refused(RuleViolation::CreditVoidOrder));
    }
    desk.backend
        .queue("void_credit_note", refused(RuleViolation::VoidBlocked));
    desk.backend.queue(
        "list_credit_notes",
        issued_rows(&[(6, "2026-0007"), (7, "2026-0008"), (8, "2026-0009")]),
    );
    let frame = desk.press("credit_notes.void.plan");

    assert!(
        frame.shows("Void credit note 2026-0009 first."),
        "{:?}",
        frame.texts
    );
    let calls = desk.calls("void_credit_note");
    assert!(
        calls.iter().all(|call| call.contains("DryRun")),
        "{calls:?}"
    );
}

#[test]
fn a_void_is_confirmed_only_after_its_plan() {
    let mut desk = voiding();
    let confirm = desk.screen.tr("credit_notes.void.confirm");
    let preview = VoidPreview {
        released_jobs: Vec::new(),
        turnover_removed: money("400.00"),
        base_removed: money("368.00"),
    };
    let planned: Result<Outcome<CreditNoteView>> = Ok(Outcome::Planned(plan(
        OperationId::CreditNoteVoid,
        FinancialPreview::CreditVoid(preview),
    )));
    desk.backend.queue("void_credit_note", planned);
    let frame = desk.press("credit_notes.void.plan");
    assert!(frame.shows("368.00 USD"), "{:?}", frame.texts);

    desk.backend.queue(
        "void_credit_note",
        Ok(Outcome::Applied(view(6, "2026-0007", DocumentStatus::Void))),
    );
    desk.read(
        view(6, "2026-0007", DocumentStatus::Void),
        invoice("300.00", "700.00"),
    );
    desk.press_named(&confirm);
    let calls = desk.calls("void_credit_note");
    assert_eq!(calls.len(), 2, "{calls:?}");
    assert!(calls[1].contains("Confirm(PlanToken("), "{calls:?}");
    assert!(calls[1].contains("reason: \"Wrong amount\""), "{calls:?}");
}

#[test]
fn a_new_draft_credits_the_typed_amount_of_a_line() {
    let mut desk = Desk::with_rows(Language::It, Vec::new());
    desk.backend.queue(
        "list_invoices",
        Ok(Page {
            rows: vec![InvoiceRow {
                id: reference(RecordKind::Invoice, 5, "2026-0005"),
                client: ClientId(id(1)),
                client_name: "Aster".to_owned(),
                status: DocumentStatus::Issued,
                settlement: None,
                overdue: false,
                currency: "USD".to_owned(),
                issue_on: Some(day("2026-03-02")),
                due_on: None,
                total: Some(money("1000.00")),
                outstanding: Some(money("300.00")),
                flags: Vec::new(),
                revision: 2,
            }],
            next: None,
            total: None,
        }),
    );
    desk.press("credit_notes.new");
    desk.backend
        .queue("invoice", Ok(invoice("300.00", "700.00")));
    desk.press("credit_notes.invoice.choose");
    desk.press_named("2026-0005 · Aster");
    desk.press("credit_notes.scope.lines");
    let label = crate::i18n::catalog(Language::It)
        .tr_args("credit_notes.field.line_amount", &[("line", "1")]);
    desk.enter(&label, "100,50");
    assert!(desk.model.is_dirty());

    desk.backend.queue(
        "create_credit_note_draft",
        Ok(view(6, "", DocumentStatus::Draft)),
    );
    desk.read(
        view(6, "", DocumentStatus::Draft),
        invoice("300.00", "700.00"),
    );
    desk.press("shell.commit.save");

    let call = desk.calls("create_credit_note_draft").remove(0);
    assert!(call.contains("amount: \"100.5\""), "{call}");
    assert!(!desk.model.is_dirty());
}

#[test]
fn an_invalidation_fails_the_commit_in_flight() {
    let mut desk = reviewing(Language::En);
    desk.backend.queue("issue_credit_note", issue_plan());
    desk.press("credit_notes.review.plan");
    let name = desk.screen.tr("credit_notes.issue");
    desk.screen.press(&mut desk.model, &name);
    assert!(desk.model.is_saving());
    desk.screen.commands.clear();
    desk.model.invalidate();
    assert!(!desk.model.is_saving());
}

#[test]
fn an_empty_list_is_told_apart_from_a_filtered_one() {
    let mut desk = Desk::with_rows(Language::En, Vec::new());
    let frame = desk.sync();
    assert!(desk.offers(&frame, "shell.state.no_data"));
    desk.backend.queue(
        "list_credit_notes",
        Ok(Page::<CreditNoteRow> {
            rows: Vec::new(),
            next: None,
            total: None,
        }),
    );
    let frame = desk.press("credit_notes.status.void");
    assert!(desk.offers(&frame, "shell.state.no_matches"));
    let asked = desk.calls("list_credit_notes").pop().expect("a call");
    assert!(asked.contains("status: Some(Void)"), "{asked}");
}

#[test]
fn a_changed_draft_is_saved_before_its_review_and_discard_asks_first() {
    let draft = view(6, "", DocumentStatus::Draft);
    let mut desk = Desk::with_rows(Language::En, vec![row(6, "", DocumentStatus::Draft)]);
    desk.open("R-6", draft.clone());

    desk.press("credit_notes.discard");
    assert!(
        desk.calls("discard_credit_note_draft").is_empty(),
        "asks first"
    );
    desk.press("policy.confirm.cancel");

    let notes = desk.screen.tr("credit_notes.field.notes");
    desk.enter(&notes, "Damaged");
    desk.backend
        .queue("update_credit_note_draft", Ok(draft.clone()));
    desk.read(draft, invoice("300.00", "700.00"));
    desk.backend
        .queue("finance_today", Ok::<_, BackendError>(day("2026-04-02")));
    let frame = desk.press("credit_notes.review");
    assert!(desk.offers(&frame, "credit_notes.review.plan"));
    let call = desk.calls("update_credit_note_draft").remove(0);
    assert!(call.contains("notes: Set(\"Damaged\")"), "{call}");

    desk.backend.queue("issue_credit_note", issue_plan());
    let frame = desk.press("credit_notes.review.plan");
    assert!(frame.shows("300.00 USD"), "{:?}", frame.texts);
}

// --- TASK-14: the fixed commit bar of the drafts and the issue reviews (FR-17, FR-18, NFR-08) ---

/// A window of a given size, drawn headless frame by frame with the tree of
/// accessibility nodes read back: where each control lies, and which has the focus.
mod bar_window {
    use eframe::egui::{self, accesskit};
    use wl_backend_api::Language;

    use crate::features::{Context, Feature};
    use crate::worker::{Command, Tags};

    pub const SIZES: [(f32, f32); 2] = [(900.0, 640.0), (1440.0, 900.0)];

    pub struct Window {
        ctx: egui::Context,
        size: (f32, f32),
        tags: Tags,
        pub commands: Vec<Command>,
        language: Language,
    }

    pub struct Seen {
        pub focused: String,
        pub controls: Vec<(String, Option<egui::Rect>)>,
    }

    impl Seen {
        pub fn rect(&self, name: &str) -> egui::Rect {
            let found = self.controls.iter().find(|(own, _)| own == name);
            let found = found.unwrap_or_else(|| panic!("no {name:?} in {:?}", self.names()));
            found.1.unwrap_or_else(|| panic!("{name:?} has no bounds"))
        }

        pub fn names(&self) -> Vec<&str> {
            self.controls
                .iter()
                .map(|(name, _)| name.as_str())
                .collect()
        }
    }

    fn name_of(update: &accesskit::TreeUpdate, node: &accesskit::Node) -> String {
        let own = node.label().or_else(|| node.value());
        let labelled = node.labelled_by().iter().find_map(|id| {
            let (_, label) = update.nodes.iter().find(|(found, _)| found == id)?;
            label.label().or_else(|| label.value())
        });
        labelled.or(own).unwrap_or_default().to_owned()
    }

    impl Window {
        pub fn new(language: Language, size: (f32, f32)) -> Self {
            let ctx = egui::Context::default();
            ctx.enable_accesskit();
            Self {
                ctx,
                size,
                tags: Tags::default(),
                commands: Vec::new(),
                language,
            }
        }

        pub fn viewport(&self) -> egui::Rect {
            egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(self.size.0, self.size.1))
        }

        pub fn frame(&mut self, feature: &mut impl Feature, events: Vec<egui::Event>) -> Seen {
            let input = egui::RawInput {
                screen_rect: Some(self.viewport()),
                events,
                ..Default::default()
            };
            let (language, tags, commands) = (self.language, &mut self.tags, &mut self.commands);
            let output = self.ctx.run(input, |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    let mut cx = Context::new(language, tags, commands);
                    feature.show(ui, &mut cx);
                });
            });
            let update = output.platform_output.accesskit_update.expect("a tree");
            let focused = update.nodes.iter().find(|(id, _)| *id == update.focus);
            Seen {
                focused: focused.map_or_else(String::new, |(_, node)| name_of(&update, node)),
                controls: update
                    .nodes
                    .iter()
                    .map(|(_, node)| {
                        let bounds = node.bounds().map(|b| {
                            let (min, max) = (
                                egui::pos2(b.x0 as f32, b.y0 as f32),
                                egui::pos2(b.x1 as f32, b.y1 as f32),
                            );
                            egui::Rect::from_min_max(min, max)
                        });
                        (name_of(&update, node), bounds)
                    })
                    .collect(),
            }
        }

        /// Frames until layout and focus have settled.
        pub fn settle(&mut self, feature: &mut impl Feature, events: Vec<egui::Event>) -> Seen {
            self.frame(feature, events);
            for _ in 0..8 {
                self.frame(feature, Vec::new());
            }
            self.frame(feature, Vec::new())
        }

        /// Scrolls the body by the wheel, with the pointer over it.
        pub fn scroll(&mut self, feature: &mut impl Feature, delta: f32) -> Seen {
            let at = egui::pos2(self.size.0 / 2.0, self.size.1 / 3.0);
            self.frame(feature, vec![egui::Event::PointerMoved(at)]);
            let wheel = egui::Event::MouseWheel {
                unit: egui::MouseWheelUnit::Point,
                delta: egui::vec2(0.0, delta),
                modifiers: egui::Modifiers::default(),
            };
            self.settle(feature, vec![wheel])
        }

        pub fn tab(&mut self, feature: &mut impl Feature) -> Seen {
            let tab = egui::Event::Key {
                key: egui::Key::Tab,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::default(),
            };
            self.settle(feature, vec![tab])
        }

        /// The names Tab stops on, from the start, until the ring closes.
        pub fn tab_ring(&mut self, feature: &mut impl Feature) -> Vec<String> {
            let mut ring: Vec<String> = Vec::new();
            for _ in 0..120 {
                let focused = self.tab(feature).focused;
                if ring.first() == Some(&focused) && ring.len() > 1 {
                    break;
                }
                ring.push(focused);
            }
            ring
        }

        /// Tab until the control with this name has the focus.
        pub fn tab_to(&mut self, feature: &mut impl Feature, name: &str) -> Seen {
            for _ in 0..120 {
                let seen = self.tab(feature);
                if seen.focused == name {
                    return seen;
                }
            }
            panic!("Tab never reaches {name:?}");
        }
    }
}
use bar_window::{SIZES, Window};

fn position(ring: &[String], name: &str) -> usize {
    ring.iter()
        .position(|own| own == name)
        .unwrap_or_else(|| panic!("Tab never reaches {name:?}: {ring:?}"))
}

/// The commit actions lie inside the window at the top, the middle and the
/// bottom of a body taller than it (NFR-08). Returns nothing; the body moves.
fn assert_actions_inside(
    feature: &mut impl Feature,
    language: Language,
    size: (f32, f32),
    actions: &[String],
    first: &str,
) {
    let mut window = Window::new(language, size);
    let viewport = window.viewport();
    let top = window.settle(feature, Vec::new());
    let mut seen = vec![("top", top.rect(first).min.y, &top)];
    let middle = window.scroll(feature, -200.0);
    seen.push(("middle", middle.rect(first).min.y, &middle));
    let bottom = window.scroll(feature, -100_000.0);
    seen.push(("bottom", bottom.rect(first).min.y, &bottom));
    for (place, _, frame) in &seen {
        for action in actions {
            let rect = frame.rect(action);
            assert!(
                viewport.contains_rect(rect),
                "{action:?} at {place} of {size:?}: {rect:?}"
            );
        }
    }
    assert!(
        seen[2].1 < seen[0].1 - 1.0,
        "the body is taller than {size:?} and scrolls: {:?}",
        seen.iter().map(|s| (s.0, s.1)).collect::<Vec<_>>()
    );
}

fn cn_line(n: u8) -> CreditLineView {
    CreditLineView {
        invoice_line: InvoiceLineId(id(9)),
        description: format!("Line {n}"),
        amount: money("1.00"),
    }
}

fn key(key: egui::Key) -> egui::Event {
    egui::Event::Key {
        key,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: egui::Modifiers::default(),
    }
}

#[test]
fn the_credit_note_draft_keeps_its_commit_bar_in_the_window_and_after_its_fields() {
    for size in SIZES {
        let draft = view(6, "", DocumentStatus::Draft);
        let mut desk = Desk::with_rows(Language::En, vec![row(6, "", DocumentStatus::Draft)]);
        desk.sync();
        let mut tall = invoice("300.00", "700.00");
        tall.lines = (0..20)
            .map(|n| InvoiceLineView {
                id: InvoiceLineId(id(20 + n)),
                position: u32::from(n) + 1,
                ..tall.lines[0].clone()
            })
            .collect();
        desk.read(draft, tall);
        desk.backend
            .queue("finance_today", Ok::<_, BackendError>(day("2026-04-02")));
        desk.select("R-6");
        desk.press("credit_notes.open");
        desk.model
            .editor
            .as_mut()
            .expect("an editor")
            .entries
            .by_line = true;
        desk.sync();
        assert_eq!(desk.model.page_layout(), PageLayout::OwnScroll);

        let save = desk.screen.tr("shell.commit.save");
        let cancel = desk.screen.tr("shell.commit.cancel");
        let review = desk.screen.tr("credit_notes.review");
        let low = desk.screen.tr("credit_notes.field.notes");
        let first = desk.screen.tr("credit_notes.scope.remainder");
        let actions = [review.clone(), save.clone(), cancel.clone()];
        assert_actions_inside(&mut desk.model, Language::En, size, &actions, &first);

        let mut window = Window::new(Language::En, size);
        let ring = window.tab_ring(&mut desk.model);
        let order = [&low, &review, &save, &cancel].map(|name| position(&ring, name));
        assert!(
            order.windows(2).all(|pair| pair[0] < pair[1]),
            "fields, actions, Cancel: {ring:?}"
        );

        let mut window = Window::new(Language::En, size);
        let focused = window.tab_to(&mut desk.model, &low);
        let (field, bar) = (focused.rect(&low), focused.rect(&save));
        assert!(window.viewport().contains_rect(field), "{field:?}");
        assert!(
            field.max.y + 2.0 <= bar.min.y,
            "the field and its outline clear the bar: {field:?} {bar:?}"
        );

        desk.model.close_editor();
        assert_eq!(desk.model.page_layout(), PageLayout::ShellScroll);
    }
}

#[test]
fn the_credit_note_issue_review_keeps_its_actions_in_the_window_and_enter_never_accepts() {
    for size in SIZES {
        let draft = CreditNoteView {
            lines: (1..=25).map(cn_line).collect(),
            ..view(6, "", DocumentStatus::Draft)
        };
        let mut desk = Desk::with_rows(Language::En, vec![row(6, "", DocumentStatus::Draft)]);
        desk.open("R-6", draft);
        desk.backend
            .queue("finance_today", Ok::<_, BackendError>(day("2026-04-02")));
        desk.press("credit_notes.review");
        desk.backend.queue("issue_credit_note", issue_plan());
        desk.press("credit_notes.review.plan");
        assert_eq!(desk.model.page_layout(), PageLayout::OwnScroll);
        let plan = desk.screen.tr("credit_notes.review.plan");
        let issue = desk.screen.tr("credit_notes.issue");
        let cancel = desk.screen.tr("shell.commit.cancel");
        let first = desk.screen.required("credit_notes.field.issue_on");

        let actions = [plan.clone(), issue.clone(), cancel.clone()];
        assert_actions_inside(&mut desk.model, Language::En, size, &actions, &first);

        let mut window = Window::new(Language::En, size);
        let ring = window.tab_ring(&mut desk.model);
        let order = [&first, &plan, &issue, &cancel].map(|name| position(&ring, name));
        assert!(
            order.windows(2).all(|pair| pair[0] < pair[1]),
            "fields, action, Cancel: {ring:?}"
        );

        let mut window = Window::new(Language::En, size);
        window.tab_to(&mut desk.model, &issue);
        window.commands.clear();
        window.frame(&mut desk.model, vec![key(egui::Key::Enter)]);
        window.settle(&mut desk.model, Vec::new());
        assert_eq!(window.commands.len(), 0, "Enter does not accept");
        // The same control does accept by Space, so that the check above can fail.
        window.frame(&mut desk.model, vec![key(egui::Key::Space)]);
        assert!(!window.commands.is_empty(), "Space accepts");

        desk.model.close_editor();
        desk.model.close_editor();
        assert_eq!(desk.model.page_layout(), PageLayout::ShellScroll);
    }
}

// --- TASK-19: the destructive roles of the credit note actions (BUG-009, FR-27, C12, C51) ---

use crate::forms::flow::window::assert_roles;

fn named(desk: &Desk, keys: &[&'static str]) -> Vec<String> {
    keys.iter().map(|key| desk.screen.tr(key)).collect()
}

#[test]
fn voiding_a_credit_note_is_destructive_in_the_record_and_in_its_dialog() {
    let mut desk = voiding();
    // The record form has the focus on the reason the user just typed; the
    // focused Cancel of FR-28 belongs to the confirmation dialog (below).
    let reason = desk.screen.tr("credit_notes.field.reason");
    let frame = desk.sync();
    assert!(frame.focused.starts_with(&reason), "{}", frame.focused);
    let preview = VoidPreview {
        released_jobs: Vec::new(),
        turnover_removed: money("400.00"),
        base_removed: money("368.00"),
    };
    let planned: Result<Outcome<CreditNoteView>> = Ok(Outcome::Planned(plan(
        OperationId::CreditNoteVoid,
        FinancialPreview::CreditVoid(preview),
    )));
    desk.backend.queue("void_credit_note", planned);
    desk.press("credit_notes.void.plan");
    let roles = (
        named(&desk, &["credit_notes.void.confirm"]),
        named(&desk, &["credit_notes.void.plan", "shell.commit.cancel"]),
    );
    assert_roles(
        &mut desk.model,
        Language::En,
        (&roles.0, &roles.1),
        "void dialog",
    );

    let issued = view(6, "2026-0007", DocumentStatus::Issued);
    let mut desk = Desk::with_rows(
        Language::En,
        vec![row(6, "2026-0007", DocumentStatus::Issued)],
    );
    desk.open("2026-0007", issued);
    let roles = (named(&desk, &["credit_notes.void"]), Vec::new());
    assert_roles(
        &mut desk.model,
        Language::En,
        (&roles.0, &roles.1),
        "issued record",
    );
}

#[test]
fn discarding_a_draft_credit_note_is_destructive_and_issuing_is_not() {
    let draft = view(6, "", DocumentStatus::Draft);
    let mut desk = Desk::with_rows(Language::En, vec![row(6, "", DocumentStatus::Draft)]);
    desk.open("R-6", draft);
    let roles = (
        named(&desk, &["credit_notes.discard"]),
        named(&desk, &["credit_notes.review"]),
    );
    assert_roles(
        &mut desk.model,
        Language::En,
        (&roles.0, &roles.1),
        "draft bar",
    );
    let frame = desk.press("credit_notes.discard");
    assert_eq!(frame.focused, desk.screen.tr("policy.confirm.cancel"));
    let roles = (
        named(&desk, &["credit_notes.discard.confirm"]),
        named(&desk, &["policy.confirm.cancel"]),
    );
    assert_roles(
        &mut desk.model,
        Language::En,
        (&roles.0, &roles.1),
        "discard dialog",
    );

    let mut desk = reviewing(Language::En);
    desk.sync();
    let roles = (Vec::new(), named(&desk, &["credit_notes.issue"]));
    assert_roles(
        &mut desk.model,
        Language::En,
        (&roles.0, &roles.1),
        "issue review",
    );
}
