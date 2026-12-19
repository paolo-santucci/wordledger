//! Invoices: the list states, the filters kept when nothing matches, reads only
//! in every state, figures shown as received and legacy rows never offered for a
//! change (V18, V20).

use std::collections::BTreeSet;

use eframe::egui;
use wl_backend_api::mock::MockBackend;
use wl_backend_api::*;

use super::model::{Intent, Model};
use super::worker::handle;
use crate::features::catalog::harness::{Frame, Screen};
use crate::features::documents::{self, Landed};
use crate::features::{Context, Feature};
use crate::worker::Command;

pub(super) fn id(n: u8) -> RecordId {
    RecordId::from_bytes([n; 16])
}

pub(super) fn money(amount: &str, currency: &str) -> Amount {
    Amount {
        currency: currency.to_owned(),
        amount: amount.to_owned(),
    }
}

pub(super) fn day(text: &str) -> CivilDate {
    CivilDate::parse(text).expect("a date")
}

pub(super) fn reference(kind: RecordKind, n: u8, number: &str) -> RecordRef {
    RecordRef {
        kind,
        id: id(n),
        code: Some(format!("IV-{n}")),
        number: Some(number.to_owned()),
    }
}

pub(super) fn row() -> InvoiceRow {
    InvoiceRow {
        id: reference(RecordKind::Invoice, 5, "2026-0005"),
        client: ClientId(id(1)),
        client_name: "Aster".to_owned(),
        status: DocumentStatus::Issued,
        settlement: Some(SettlementState::PartiallySettled),
        overdue: true,
        currency: "USD".to_owned(),
        issue_on: Some(day("2026-03-02")),
        due_on: Some(day("2026-04-01")),
        total: Some(money("1000.00", "USD")),
        outstanding: Some(money("400.00", "USD")),
        flags: Vec::new(),
        revision: 2,
    }
}

fn legacy_row() -> InvoiceRow {
    InvoiceRow {
        id: RecordRef {
            number: None,
            ..reference(RecordKind::LegacyInvoice, 7, "")
        },
        settlement: Some(SettlementState::Settled),
        overdue: false,
        due_on: None,
        outstanding: None,
        flags: vec![FinanceFlag::LegacyRecord, FinanceFlag::MissingRate],
        ..row()
    }
}

pub(super) fn detail() -> InvoiceDetail {
    let usd = |amount| money(amount, "USD");
    InvoiceDetail {
        original: None,
        id: InvoiceId(id(5)),
        code: "IV-5".to_owned(),
        number: Some("2026-0005".to_owned()),
        client: ClientId(id(1)),
        client_snapshot: None,
        status: DocumentStatus::Issued,
        settlement: Some(SettlementState::PartiallySettled),
        overdue: true,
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
            amount: usd("1000.00"),
            credited: usd("0.00"),
        }],
        totals: InvoiceTotalsView {
            lines_total: usd("1000.00"),
            components: Vec::new(),
            net: usd("1000.00"),
            tax_basis: usd("0.00"),
            tax_total: usd("0.00"),
            total: usd("1000.00"),
            calc_policy: "v1".to_owned(),
        },
        base_total: Some(money("920.00", "EUR")),
        rate: Some(RateSnapshotView {
            currency: "USD".to_owned(),
            base_currency: "EUR".to_owned(),
            rate: "0.92".to_owned(),
            direction: RateDirection::BasePerUnit,
            rate_on: day("2026-03-02"),
            source: RateSource::Entered,
            catalogue_rate: None,
        }),
        balance: Some(BalanceView {
            as_of: day("2026-05-01"),
            outstanding: usd("400.00"),
            paid: usd("600.00"),
            credited_reduction: usd("0.00"),
            adjusted: usd("0.00"),
            refundable_credit: usd("0.00"),
            historical_base_remaining: money("368.00", "EUR"),
            cash_received: usd("600.00"),
            refundable_capacity: usd("0.00"),
        }),
        credit_notes: Vec::new(),
        settlements: vec![reference(RecordKind::Settlement, 8, "")],
        void_blockers: Vec::new(),
        void: None,
        corrects: None,
        corrected_by: Vec::new(),
        excluded_jobs: Vec::new(),
        flags: Vec::new(),
        revision: 2,
    }
}

pub(super) fn settlement() -> SettlementView {
    let gain = Availability::Available(money("12.00", "EUR"));
    SettlementView {
        id: Some(SettlementId(id(8))),
        kind: SettlementKindView::PaymentAllocation,
        client: ClientId(id(1)),
        effective_on: day("2026-03-20"),
        legs: vec![LegView {
            role: LegRole::Target,
            record: reference(RecordKind::Invoice, 5, "2026-0005"),
            seq: 1,
            amount: money("600.00", "USD"),
            posted_share: Availability::Available(money("552.00", "EUR")),
            effective_share: Availability::Available(money("552.00", "EUR")),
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

fn legacy() -> LegacyInvoiceView {
    let unavailable = Availability::Unavailable(UnavailableReason::LegacyWithoutRate);
    LegacyInvoiceView {
        id: LegacyInvoiceId(id(7)),
        code: "IV-7".to_owned(),
        client: ClientId(id(1)),
        status: Coded {
            value: None,
            code: "paid".to_owned(),
            needs_review: false,
        },
        currency: "USD".to_owned(),
        issue_on: day("2025-02-01"),
        total: Availability::Available(money("50.00", "USD")),
        base_total: unavailable,
        fx_rate: None,
        lines: Vec::new(),
        allocations: Vec::new(),
        flags: vec![FinanceFlag::LegacyRecord, FinanceFlag::MissingRate],
        revision: 1,
    }
}

pub(super) fn page(rows: Vec<InvoiceRow>) -> Result<Page<InvoiceRow>> {
    Ok(Page {
        rows,
        next: None,
        total: None,
    })
}

/// The window over the module and the scripted mock behind its worker.
pub(super) struct Desk {
    pub(super) screen: Screen,
    pub(super) model: Model,
    pub(super) backend: MockBackend,
    /// The calls the library lane served.
    pub(super) lane: usize,
}

impl Desk {
    pub(super) fn new(language: Language) -> Self {
        Self {
            screen: Screen::new(language),
            model: Model::default(),
            backend: MockBackend::new(),
            lane: 0,
        }
    }

    pub(super) fn with_rows(language: Language, rows: Vec<InvoiceRow>) -> Self {
        let desk = Self::new(language);
        desk.backend.queue("list_invoices", page(rows));
        desk
    }

    /// Answers what was asked for until nothing more is.
    pub(super) fn sync(&mut self) -> Frame {
        loop {
            let frame = self.screen.settle(&mut self.model);
            let commands = std::mem::take(&mut self.screen.commands);
            if commands.is_empty() {
                return frame;
            }
            for command in commands {
                match command {
                    Command::Invoices(tag, request) => {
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
                        let Landed::Invoices(reply) = documents::land(tag, reply) else {
                            panic!("a reply for the invoices");
                        };
                        self.model.apply(tag, reply);
                    }
                    _ => panic!("only invoice and document commands"),
                }
            }
        }
    }

    pub(super) fn press(&mut self, context: &'static str) -> Frame {
        let name = self.screen.tr(context);
        self.press_named(&name)
    }

    pub(super) fn press_named(&mut self, name: &str) -> Frame {
        self.sync();
        self.screen.press(&mut self.model, name);
        self.sync()
    }

    pub(super) fn open(&mut self, number: &str) -> Frame {
        self.press_named(number);
        self.press("invoices.open")
    }

    pub(super) fn shows(&self, frame: &Frame, context: &'static str) -> bool {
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
        seen.remove("");
        seen
    }

    pub(super) fn methods(&self) -> BTreeSet<&'static str> {
        self.backend
            .calls()
            .iter()
            .map(|call| call.method)
            .collect()
    }
}

#[test]
fn an_empty_list_reads_no_data() {
    for language in [Language::It, Language::En] {
        let mut desk = Desk::with_rows(language, Vec::new());
        let frame = desk.sync();
        assert!(desk.shows(&frame, "shell.state.no_data"));
        assert!(!desk.shows(&frame, "shell.state.no_matches"));
        assert!(!desk.shows(&frame, "shell.state.retry"));
    }
}

#[test]
fn a_filter_with_no_match_keeps_the_filter() {
    let mut desk = Desk::with_rows(Language::En, vec![row()]);
    desk.backend.queue("list_invoices", page(Vec::new()));
    let frame = desk.press("invoices.filter.overdue");
    assert!(desk.shows(&frame, "shell.state.no_matches"));
    assert!(!desk.shows(&frame, "shell.state.no_data"));
    assert!(desk.shows(&frame, "invoices.filter.overdue"));
    assert!(desk.model.grid.query().overdue_only);
    let asked = desk.backend.calls().pop().expect("a call").arguments;
    assert!(asked.contains("overdue_only: true"), "{asked}");

    desk.backend.queue("list_invoices", page(Vec::new()));
    desk.press("invoices.status.void");
    let asked = desk.backend.calls().pop().expect("a call").arguments;
    assert!(asked.contains("status: Some(Void)"), "{asked}");
    assert!(asked.contains("overdue_only: true"), "{asked}");
}

#[test]
fn a_load_error_is_not_an_empty_list() {
    for (error, message) in [
        (BackendError::Busy, "failure.busy"),
        (BackendError::AccessDenied, "failure.access_denied"),
    ] {
        let mut desk = Desk::new(Language::En);
        desk.backend
            .queue::<Page<InvoiceRow>>("list_invoices", Err(error));
        let frame = desk.sync();
        assert!(desk.shows(&frame, message), "{:?}", frame.texts);
        assert!(!desk.shows(&frame, "shell.state.no_data"));
        assert!(!desk.shows(&frame, "shell.state.no_matches"));

        desk.backend.queue("list_invoices", page(vec![row()]));
        let frame = desk.press("shell.state.retry");
        assert!(frame.shows("2026-0005"));
    }
}

#[test]
fn a_row_says_its_status_and_flags_in_words() {
    let mut desk = Desk::with_rows(Language::It, vec![row(), legacy_row()]);
    let frame = desk.sync();
    for text in [
        "2026-0005",
        "Aster",
        "02/03/2026",
        "01/04/2026",
        "1.000,00 USD",
        "400,00 USD",
    ] {
        assert!(frame.shows(text), "{text}: {:?}", frame.texts);
    }
    for context in [
        "invoices.status.issued",
        "invoices.settlement.partial",
        "invoices.overdue",
        "invoices.flag.legacy_record",
        "invoices.flag.missing_rate",
    ] {
        assert!(desk.shows(&frame, context), "{context}: {:?}", frame.texts);
    }
}

#[test]
fn reading_writes_nothing_and_offers_only_the_actions_of_the_record() {
    let mut desk = Desk::with_rows(Language::En, vec![row()]);
    desk.backend.queue("invoice", Ok(detail()));
    desk.backend.queue("settlement", Ok(settlement()));
    desk.sync();
    let tr = |context| desk.screen.tr(context);
    let listed = [
        "invoices.new",
        "invoices.status.any",
        "invoices.status.draft",
        "invoices.status.issued",
        "invoices.status.void",
        "invoices.filter.overdue",
    ];
    let mut expected: BTreeSet<String> = listed.into_iter().map(tr).collect();
    let list = desk.controls();
    // The grid adds its own reads: the toolbar, the headers, the resizers and
    // one row with its check box. No control changes a record.
    let chrome = [
        "invoices.search.label",
        "invoices.search.apply",
        "invoices.filter.on_issue",
        "invoices.filter.on_due",
        "invoices.column.invoice",
        "invoices.field.client",
        "invoices.field.issue_on",
        "invoices.field.due_on",
        "invoices.field.total",
        "invoices.field.outstanding",
        "invoices.field.status",
        "grid.columns.menu",
        "grid.group.menu",
        "grid.export.menu",
        "grid.select.all",
    ]
    .map(|context| desk.screen.tr(context));
    let rows: Vec<&String> = list
        .difference(&expected)
        .filter(|name| !chrome.contains(name))
        .filter(|name| !name.starts_with("Resize column ") && !name.starts_with("Issue date: "))
        .collect();
    assert_eq!(rows.len(), 2, "the row and its check box only: {rows:?}");
    assert_eq!(
        rows.iter()
            .filter(|name| name.starts_with("Select 2026-0005"))
            .count(),
        1
    );
    assert!(rows.iter().any(|name| name.starts_with("2026-0005")));

    desk.open("2026-0005");
    expected = ["invoices.back", "invoices.void"]
        .map(|context| desk.screen.tr(context))
        .into();
    assert_eq!(desk.controls(), expected);
    assert_eq!(
        desk.methods(),
        ["invoice", "list_invoices", "settlement"].into()
    );
}

#[test]
fn the_record_shows_the_backend_figures_as_received() {
    for (language, base, total, gain) in [
        (
            Language::It,
            "920,00 EUR",
            "1.000,00 USD",
            "+12,00 EUR (utile)",
        ),
        (
            Language::En,
            "920.00 EUR",
            "1,000.00 USD",
            "+12.00 EUR (gain)",
        ),
    ] {
        let mut desk = Desk::with_rows(language, vec![row()]);
        desk.backend.queue("invoice", Ok(detail()));
        desk.backend.queue("settlement", Ok(settlement()));
        let frame = desk.open("2026-0005");
        for text in [base, total, gain, "0,92", "Aster", "JB-3", "Manual"] {
            let text = match language {
                Language::En => text.replace("0,92", "0.92"),
                Language::It => text.to_owned(),
            };
            assert!(frame.shows(&text), "{text}: {:?}", frame.texts);
        }
        for context in [
            "invoices.field.base_total",
            "invoices.field.outstanding",
            "invoices.field.paid",
            "invoices.settlements",
            "invoices.settlement_kind.payment_allocation",
            "invoices.overdue",
        ] {
            assert!(desk.shows(&frame, context), "{context}: {:?}", frame.texts);
        }
    }
}

#[test]
fn an_issued_invoice_keeps_the_client_name_of_its_snapshot_after_a_rename() {
    let renamed = InvoiceRow {
        client_name: "Borealis".to_owned(),
        ..row()
    };
    let issued = InvoiceDetail {
        client_snapshot: Some(ClientSnapshot {
            name: "Aster Ltd".to_owned(),
            company: None,
            address: None,
            country: None,
            vat_id: None,
            tax_code: None,
            payment_terms_days: Some(30),
        }),
        ..detail()
    };
    let mut desk = Desk::with_rows(Language::En, vec![renamed]);
    desk.backend.queue("invoice", Ok(issued));
    desk.backend.queue("settlement", Ok(settlement()));
    let frame = desk.open("2026-0005");
    assert!(frame.shows("Aster Ltd"), "{:?}", frame.texts);
    assert!(!frame.shows("Borealis"), "{:?}", frame.texts);
}

#[test]
fn a_legacy_invoice_is_read_only_and_its_unknown_base_is_never_zero() {
    let mut desk = Desk::with_rows(Language::En, vec![legacy_row()]);
    desk.backend.queue("legacy_invoice", Ok(legacy()));
    let frame = desk.open("IV-7");
    assert!(desk.shows(&frame, "invoices.legacy"), "{:?}", frame.texts);
    assert!(desk.shows(&frame, "shell.value.unavailable"));
    assert!(frame.shows("50.00 USD"));
    assert!(!frame.shows("0.00 EUR"));
    assert_eq!(desk.controls(), [desk.screen.tr("invoices.back")].into());
    assert_eq!(desk.methods(), ["legacy_invoice", "list_invoices"].into());
}

#[test]
fn a_record_that_fails_to_load_can_be_retried_and_a_new_dataset_reloads() {
    let mut desk = Desk::with_rows(Language::En, vec![row()]);
    desk.backend
        .queue::<InvoiceDetail>("invoice", Err(BackendError::Busy));
    let frame = desk.open("2026-0005");
    assert!(desk.shows(&frame, "failure.busy"));
    assert!(!frame.shows("920.00 EUR"));

    desk.backend.queue("invoice", Ok(detail()));
    desk.backend.queue("settlement", Ok(settlement()));
    assert!(desk.press("shell.state.retry").shows("920.00 EUR"));

    desk.model.invalidate();
    let frame = desk.sync();
    assert!(
        !frame.shows("920.00 EUR"),
        "nothing of the old dataset stays"
    );
}

#[test]
fn an_intent_to_go_back_returns_to_the_list() {
    let mut desk = Desk::with_rows(Language::En, vec![row()]);
    desk.backend.queue("invoice", Ok(detail()));
    desk.backend.queue("settlement", Ok(settlement()));
    desk.open("2026-0005");
    let (mut tags, mut commands) = Default::default();
    let mut cx = Context::new(Language::En, &mut tags, &mut commands);
    desk.model.act(Intent::Back, &mut cx);
    assert!(desk.sync().shows("2026-0005"));
    assert_eq!(desk.model.shown, None);
}
