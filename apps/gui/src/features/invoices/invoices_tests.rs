//! Invoices: the list states, the filters kept when nothing matches, reads only
//! in every state, figures shown as received and legacy rows never offered for a
//! change (V18, V20).

use std::collections::BTreeSet;

use eframe::egui;
use wl_backend_api::mock::MockBackend;
use wl_backend_api::*;

use super::model::{Intent, Model};
use super::worker::{Target, handle};
use crate::features::catalog::harness::{Frame, Screen};
use crate::features::documents::{self, Landed};
use crate::features::search::{Ask, open};
use crate::features::{Context, Feature, Features, PageLayout, knowledge};
use crate::i18n;
use crate::shell::{Leave, Route, Shell};
use crate::worker::{Command, Tags};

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
    // the row area, which is one Tab stop for every row and check box (NFR-07).
    // No control changes a record.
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
    let area = desk.screen.tr("invoices.title");
    assert_eq!(rows, [&area], "the row area only, not a stop for each row");

    desk.open("2026-0005");
    expected = [
        "invoices.back",
        "invoices.action.record_payment",
        "invoices.action.credit_note",
        "invoices.void",
    ]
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

// Search hits (FR-05, FR-06): a hit opens its record by id, never a grid search.

fn found(kind: SearchKind, record: RecordKind, n: u8) -> Ask {
    let hit = SearchHit {
        kind,
        record: reference(record, n, ""),
        title: "Synthetic hit".to_owned(),
        snippet: "a word only in the notes".to_owned(),
        archived: false,
    };
    let text = "notes".to_owned();
    Ask::Open { hit, text }
}

fn followed(ask: Ask) -> (Features, Vec<Command>) {
    let mut features = Features::default();
    let (mut tags, mut commands) = (Tags::default(), Vec::new());
    let mut cx = Context::new(Language::En, &mut tags, &mut commands);
    open::follow(&mut features, ask, &mut cx);
    (features, commands)
}

/// The window on the invoices module as the hit left it.
fn desk_after(record: RecordKind, n: u8) -> Desk {
    let (features, _) = followed(found(SearchKind::Invoice, record, n));
    assert!(features.invoices.search_text.is_empty());
    assert!(features.invoices.grid.query().search.is_none());
    let mut desk = Desk::new(Language::En);
    desk.model = features.invoices;
    desk
}

#[test]
fn an_invoice_hit_reads_that_invoice_and_searches_no_grid() {
    let mut desk = desk_after(RecordKind::Invoice, 5);
    desk.backend.queue("invoice", Ok(detail()));
    desk.backend.queue("settlement", Ok(settlement()));
    let frame = desk.sync();
    let target = desk.model.shown.as_ref().map(|shown| shown.target);
    assert_eq!(target, Some(Target::Invoice(InvoiceId(id(5)))));
    assert!(frame.shows("2026-0005"), "{:?}", frame.texts);
    assert!(desk.methods().contains("invoice"));
    assert!(!desk.methods().contains("list_invoices"));
}

#[test]
fn a_legacy_invoice_hit_reads_the_legacy_record() {
    let mut desk = desk_after(RecordKind::LegacyInvoice, 7);
    desk.backend.queue("legacy_invoice", Ok(legacy()));
    let frame = desk.sync();
    let target = desk.model.shown.as_ref().map(|shown| shown.target);
    assert_eq!(target, Some(Target::Legacy(LegacyInvoiceId(id(7)))));
    assert!(frame.shows("IV-7"), "{:?}", frame.texts);
    assert!(!desk.methods().contains("list_invoices"));
}

#[test]
fn a_hit_on_a_removed_invoice_says_not_found_and_shows_no_grid() {
    let mut desk = desk_after(RecordKind::Invoice, 5);
    desk.backend
        .queue::<InvoiceDetail>("invoice", Err(BackendError::NotFound));
    let frame = desk.sync();
    assert!(desk.shows(&frame, "failure.not_found"), "{:?}", frame.texts);
    assert!(desk.shows(&frame, "invoices.back"));
    assert!(!desk.shows(&frame, "shell.state.no_data"));
    assert!(!desk.shows(&frame, "shell.state.no_matches"));
    assert!(!desk.methods().contains("list_invoices"));
}

#[test]
fn a_hit_leaves_a_clean_editor_and_keeps_the_name_of_a_loaded_row() {
    let mut desk = Desk::with_rows(Language::En, vec![row()]);
    desk.sync();
    desk.press("invoices.new");
    assert!(desk.model.editor.is_some());
    let (mut tags, mut commands) = (Tags::default(), Vec::new());
    let mut cx = Context::new(Language::En, &mut tags, &mut commands);
    let target = Target::Invoice(InvoiceId(id(5)));
    desk.model.act(Intent::OpenRecord(target), &mut cx);
    assert!(desk.model.editor.is_none());
    let shown = desk.model.shown.as_ref().expect("a record");
    assert_eq!((shown.target, shown.client.as_str()), (target, "Aster"));
}

#[test]
fn an_article_hit_opens_the_article() {
    let (features, commands) = followed(found(SearchKind::Article, RecordKind::Article, 4));
    let article = ArticleId(id(4));
    assert!(matches!(
        commands.as_slice(),
        [Command::Knowledge(_, knowledge::worker::Request::Get(asked))] if *asked == article
    ));
    let opened = features.knowledge.open.and_then(|open| open.id);
    assert_eq!(opened, Some(article));
}

/// The texts and names of a frame of the shell: the search box, then V43.
fn shell_frame(
    ctx: &egui::Context,
    shell: &mut Shell,
    commands: &mut Vec<Command>,
    events: Vec<egui::Event>,
) -> (Option<Leave>, Vec<String>) {
    let input = egui::RawInput {
        events,
        ..Default::default()
    };
    let mut left = None;
    let output = ctx.run(input, |ctx| {
        egui::CentralPanel::default().show(ctx, |ui| {
            shell.search_box(ui, Language::En, commands);
        });
        left = shell.show_guard(ctx, Language::En, commands);
    });
    let update = output.platform_output.accesskit_update.expect("a tree");
    let nodes = update.nodes.iter();
    let texts = nodes.filter_map(|(_, node)| node.label().or(node.value()));
    (left, texts.map(str::to_owned).collect())
}

#[test]
fn an_article_hit_over_a_dirty_draft_asks_first_and_keep_editing_keeps_it() {
    let mut shell = Shell::default();
    let (mut tags, mut commands) = (Tags::default(), Vec::new());
    let mut cx = Context::new(Language::En, &mut tags, &mut commands);
    shell
        .features
        .knowledge
        .act(knowledge::model::Intent::New, &mut cx);
    let draft = shell.features.knowledge.open.as_mut().expect("a draft");
    draft.title = "Unsaved".to_owned();
    shell
        .features
        .search
        .ask(found(SearchKind::Article, RecordKind::Article, 4));
    let ctx = egui::Context::default();
    ctx.enable_accesskit();
    let title = i18n::catalog(Language::En).tr("shell.unsaved.title");
    shell_frame(&ctx, &mut shell, &mut commands, Vec::new());
    let (_, texts) = shell_frame(&ctx, &mut shell, &mut commands, Vec::new());
    assert!(texts.iter().any(|text| text == title), "{texts:?}");
    // Escape is Keep editing (C51).
    let escape = egui::Event::Key {
        key: egui::Key::Escape,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: egui::Modifiers::default(),
    };
    let (left, _) = shell_frame(&ctx, &mut shell, &mut commands, vec![escape]);
    assert_eq!(left, None);
    let (_, texts) = shell_frame(&ctx, &mut shell, &mut commands, Vec::new());
    assert!(!texts.iter().any(|text| text == title), "{texts:?}");
    assert_eq!(shell.routes.current(), Route::Home);
    let draft = shell.features.knowledge.open.as_ref().expect("the draft");
    assert_eq!((draft.id, draft.title.as_str()), (None, "Unsaved"));
    assert!(commands.is_empty(), "nothing is read or written");
}

// --- TASK-14: the fixed commit bar of the drafts and the issue reviews (FR-17, FR-18, NFR-08) ---

/// A window of a given size, drawn headless frame by frame with the tree of
/// accessibility nodes read back: where each control lies, and which has the focus.
pub(super) mod bar_window {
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

fn inv_line(position: u32) -> InvoiceLineView {
    InvoiceLineView {
        position,
        description: format!("Line {position}"),
        ..detail().lines[0].clone()
    }
}

#[test]
fn the_invoice_draft_keeps_its_commit_bar_in_the_window_and_after_its_fields() {
    use super::form::ComponentEntry;
    use super::write_tests::{draft, opened};
    for size in SIZES {
        let mut desk = opened(Language::En, draft());
        desk.press("invoices.edit");
        let value = desk
            .model
            .editor
            .as_mut()
            .expect("an editor")
            .draft
            .value_mut();
        for n in 0..6 {
            value.components.push(ComponentEntry {
                label: format!("Extra {n}"),
                ..ComponentEntry::default()
            });
        }
        assert_eq!(desk.model.page_layout(), PageLayout::OwnScroll);
        let (save, cancel) = (
            desk.screen.tr("shell.commit.save"),
            desk.screen.tr("shell.commit.cancel"),
        );
        let low = desk.screen.tr("invoices.field.due_on");
        let first = desk.screen.tr("invoices.component.add");

        assert_actions_inside(
            &mut desk.model,
            Language::En,
            size,
            &[save.clone(), cancel.clone()],
            &first,
        );

        let mut window = Window::new(Language::En, size);
        let ring = window.tab_ring(&mut desk.model);
        let (field, action, last) = (
            position(&ring, &low),
            position(&ring, &save),
            position(&ring, &cancel),
        );
        assert!(
            field < action && action < last,
            "fields, Save, Cancel: {ring:?}"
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
fn the_invoice_issue_review_keeps_its_actions_in_the_window_and_enter_never_accepts() {
    use super::write_tests::{draft, issue_plan, opened};
    for size in SIZES {
        let tall = InvoiceDetail {
            lines: (1..=25).map(inv_line).collect(),
            ..draft()
        };
        let mut desk = opened(Language::En, tall);
        desk.backend
            .queue("finance_today", Ok::<_, BackendError>(day("2026-03-02")));
        desk.press("invoices.review");
        desk.backend.queue("issue_invoice", issue_plan());
        desk.press("invoices.review.plan");
        assert_eq!(desk.model.page_layout(), PageLayout::OwnScroll);
        let (plan, issue) = (
            desk.screen.tr("invoices.review.plan"),
            desk.screen.tr("invoices.issue"),
        );
        let cancel = desk.screen.tr("shell.commit.cancel");
        let first = desk.screen.required("invoices.field.issue_on");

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

        window.tab_to(&mut desk.model, &cancel);
        window.frame(&mut desk.model, vec![key(egui::Key::Space)]);
        window.settle(&mut desk.model, Vec::new());
        assert_eq!(desk.model.page_layout(), PageLayout::ShellScroll);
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
