//! Client account, summaries, realized and potential FX (V53, V89, V114 to
//! V116). An empty period is zero and complete; a missing rate names its
//! currency, date and exposure and marks the total incomplete; no open position
//! is the empty state; an export goes to the path the owner typed.

use eframe::egui::{self, accesskit};
use wl_backend_api::mock::MockBackend;
use wl_backend_api::*;

use super::model::Model;
use super::worker::handle;
use crate::features::Feature;
use crate::features::catalog::harness::{Frame, Screen};
use crate::shell::{Leave, Route};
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

fn eur(amount: &str) -> Amount {
    money(amount, "EUR")
}

fn known(amount: &str) -> Availability<Amount> {
    Availability::Available(eur(amount))
}

fn unknown() -> Availability<Amount> {
    Availability::Unavailable(UnavailableReason::NoValuationRate)
}

fn day(text: &str) -> CivilDate {
    CivilDate::parse(text).expect("a date")
}

fn ok<T>(value: T) -> std::result::Result<T, BackendError> {
    Ok(value)
}

fn page<T>(rows: Vec<T>) -> std::result::Result<Page<T>, BackendError> {
    Ok(Page {
        rows,
        next: None,
        total: None,
    })
}

fn reference(kind: RecordKind, n: u8, code: &str) -> RecordRef {
    RecordRef {
        kind,
        id: id(n),
        code: Some(code.to_owned()),
        number: None,
    }
}

fn totals(potential: Availability<Amount>, valued: u32, unavailable: u32) -> ValuationTotals {
    ValuationTotals {
        as_of: day("2026-12-06"),
        by_currency: Vec::new(),
        potential,
        valued,
        unavailable,
        complete: unavailable == 0,
    }
}

fn zero() -> Figure {
    Figure {
        by_currency: Vec::new(),
        base: known("0.00"),
        complete: true,
    }
}

fn empty_summary() -> FinancialSummaryView {
    FinancialSummaryView {
        from: day("2026-12-01"),
        to: day("2026-12-06"),
        base_currency: "EUR".to_owned(),
        net_turnover: zero(),
        gross_receipts: zero(),
        net_receipts: zero(),
        refunds: zero(),
        bank_fees: zero(),
        non_cash_adjustments: zero(),
        realized_gains: zero(),
        realized_losses: zero(),
        realized_net: zero(),
        credit_rounding_residual: zero(),
        potential: totals(known("0.00"), 0, 0),
        policy: "fin-alloc/1".to_owned(),
        complete: true,
    }
}

const SUMMARY_FIGURES: [&str; 11] = [
    "accounts.figure.net_turnover",
    "accounts.figure.gross_receipts",
    "accounts.figure.net_receipts",
    "accounts.figure.refunds",
    "accounts.figure.bank_fees",
    "accounts.figure.non_cash",
    "accounts.figure.realized_gains",
    "accounts.figure.realized_losses",
    "accounts.figure.realized_net",
    "accounts.figure.rounding",
    "accounts.figure.potential",
];

/// GBP 400 held at EUR 460 with no rate on the valuation date.
fn missing_rate() -> ValuationView {
    let exposure = CurrencyExposure {
        currency: "GBP".to_owned(),
        receivable: money("400.00", "GBP"),
        refundable: money("0.00", "GBP"),
        rate: None,
        potential: unknown(),
    };
    ValuationView {
        totals: ValuationTotals {
            by_currency: vec![exposure],
            ..totals(unknown(), 0, 1)
        },
        positions: vec![ValuationPosition {
            record: reference(RecordKind::Invoice, 5, "IV-5"),
            kind: PositionKind::Receivable,
            currency: "GBP".to_owned(),
            native_exposure: money("400.00", "GBP"),
            historical_base: eur("460.00"),
            rate: None,
            current_base: unknown(),
            potential: unknown(),
        }],
        truncated: false,
    }
}

fn no_position() -> ValuationView {
    ValuationView {
        totals: totals(known("0.00"), 0, 0),
        positions: Vec::new(),
        truncated: false,
    }
}

struct Desk {
    screen: Screen,
    model: Model,
    backend: MockBackend,
}

impl Desk {
    fn new(language: Language) -> Self {
        let desk = Self {
            screen: Screen::windowed(language, 1440.0, 900.0),
            model: Model::default(),
            backend: MockBackend::new(),
        };
        desk.backend.queue("finance_today", ok(day("2026-12-06")));
        desk
    }

    fn sync(&mut self) -> Frame {
        loop {
            let frame = self.screen.settle(&mut self.model);
            let commands = std::mem::take(&mut self.screen.commands);
            if commands.is_empty() {
                return frame;
            }
            for command in commands {
                let Command::Accounts(tag, request) = command else {
                    panic!("only account commands");
                };
                let reply = handle(&self.backend, &self.backend, request);
                self.model.apply(tag, reply);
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

    fn enter(&mut self, context: &'static str, text: &str) {
        let name = self.screen.required(context);
        self.sync();
        self.screen.enter(&mut self.model, &name, text);
        self.sync();
    }

    fn shows(&self, frame: &Frame, context: &'static str) -> bool {
        frame.shows(&self.screen.tr(context))
    }

    fn asked(&self, method: &str) -> Vec<String> {
        self.backend
            .calls()
            .into_iter()
            .filter(|call| call.method == method)
            .map(|call| call.arguments)
            .collect()
    }

    /// The valuation section with `view` shown.
    fn valued(language: Language, view: ValuationView) -> (Self, Frame) {
        let mut desk = Self::new(language);
        desk.press("accounts.tab.valuation");
        desk.backend.queue("valuation", ok(view));
        let frame = desk.press("accounts.refresh");
        (desk, frame)
    }
}

#[test]
fn an_empty_period_shows_zero_figures_that_are_complete() {
    for (language, nothing) in [(Language::It, "0,00 EUR"), (Language::En, "0.00 EUR")] {
        let mut desk = Desk::new(language);
        desk.press("accounts.tab.summary");
        desk.backend.queue("financial_summary", ok(empty_summary()));
        let frame = desk.press("accounts.show");
        for context in SUMMARY_FIGURES {
            assert!(desk.shows(&frame, context), "{context}: {:?}", frame.texts);
        }
        let zeros = frame.texts.iter().filter(|text| *text == nothing).count();
        assert!(zeros >= SUMMARY_FIGURES.len(), "{zeros}: {:?}", frame.texts);
        assert!(desk.shows(&frame, "accounts.coverage.complete"));
        assert!(!desk.shows(&frame, "accounts.coverage.incomplete"));
        assert!(!desk.shows(&frame, "shell.value.unavailable"));
        let sent = desk.asked("financial_summary");
        for part in ["month: 12, day: 1 }", "month: 12, day: 6 }"] {
            assert!(sent[0].contains(part), "{sent:?}");
        }
    }
}

#[test]
fn a_period_that_ends_before_it_starts_is_refused_beside_its_end() {
    let mut desk = Desk::new(Language::En);
    desk.press("accounts.tab.summary");
    let refused = BackendError::Validation(FieldError {
        field: FieldId::SummaryTo,
        reason: FieldReason::DateOrder,
    });
    desk.backend
        .queue("financial_summary", Err::<FinancialSummaryView, _>(refused));
    let frame = desk.press("accounts.show");
    assert!(
        desk.shows(&frame, "field_reason.date_order"),
        "{:?}",
        frame.texts
    );
}

#[test]
fn a_missing_rate_shows_currency_date_exposure_and_the_incomplete_mark() {
    for (language, exposure, date) in [
        (Language::It, "400,00 GBP", "06/12/2026"),
        (Language::En, "400.00 GBP", "06/12/2026"),
    ] {
        let (desk, frame) = Desk::valued(language, missing_rate());
        assert!(
            desk.shows(&frame, "accounts.missing.title"),
            "{:?}",
            frame.texts
        );
        for text in ["GBP", exposure, date] {
            assert!(frame.shows(text), "{text}: {:?}", frame.texts);
        }
        assert!(desk.shows(&frame, "accounts.coverage.incomplete"));
        assert!(!desk.shows(&frame, "accounts.coverage.complete"));
        assert!(desk.shows(&frame, "shell.value.unavailable"));
        assert!(!desk.shows(&frame, "accounts.valuation.none"));
        // An unknown total is never a zero one.
        let zero = |text: &String| text == "0.00 EUR" || text == "0,00 EUR";
        assert!(!frame.texts.iter().any(zero), "{:?}", frame.texts);
    }
}

#[test]
fn the_missing_rate_state_opens_the_exchange_rates() {
    let (mut desk, _) = Desk::valued(Language::En, missing_rate());
    desk.press("accounts.missing.open_rates");
    assert_eq!(desk.screen.left, Some(Leave::To(Route::Rates)));
}

#[test]
fn no_open_position_is_the_empty_state_and_not_the_missing_rate_one() {
    let (desk, frame) = Desk::valued(Language::En, no_position());
    assert!(
        desk.shows(&frame, "accounts.valuation.none"),
        "{:?}",
        frame.texts
    );
    assert!(!desk.shows(&frame, "accounts.missing.title"));
    assert!(!desk.shows(&frame, "accounts.coverage.incomplete"));
}

fn export_to(desk: &mut Desk, path: &str) -> Frame {
    desk.enter("accounts.field.path", path);
    desk.press("accounts.export")
}

#[test]
fn an_export_is_saved_to_the_chosen_absolute_path() {
    let (mut desk, _) = Desk::valued(Language::En, no_position());
    desk.backend.queue(
        "save_export",
        ok(ExportSaved {
            file_name: "valuation-2026-12-06.csv".to_owned(),
            bytes: 120,
        }),
    );
    let frame = export_to(&mut desk, "/synthetic/out/valuation.csv");
    let sent = desk.asked("save_export");
    assert_eq!(sent.len(), 1, "{sent:?}");
    for part in [
        "Valuation",
        "month: 12, day: 6 }",
        "Csv",
        "\"/synthetic/out/valuation.csv\"",
    ] {
        assert!(sent[0].contains(part), "{part}: {sent:?}");
    }
    assert!(frame.shows("valuation-2026-12-06.csv"), "{:?}", frame.texts);
}

#[test]
fn json_is_exported_when_it_is_chosen_and_nothing_is_sent_without_a_path() {
    let (mut desk, _) = Desk::valued(Language::En, no_position());
    let frame = desk.press("accounts.export");
    assert!(
        desk.shows(&frame, "field_reason.required"),
        "{:?}",
        frame.texts
    );
    assert!(desk.asked("save_export").is_empty());
    desk.press("accounts.export.json");
    export_to(&mut desk, "/synthetic/out/valuation.json");
    assert!(desk.asked("save_export")[0].contains("Json"));
}

#[test]
fn an_existing_file_is_reported_and_nothing_claims_to_be_saved() {
    let (mut desk, _) = Desk::valued(Language::En, no_position());
    let taken = BackendError::DestinationRejected(PathRejection::AlreadyExists);
    desk.backend
        .queue("save_export", Err::<ExportSaved, _>(taken));
    let frame = export_to(&mut desk, "/synthetic/out/valuation.csv");
    assert!(
        desk.shows(&frame, "accounts.export.failed"),
        "{:?}",
        frame.texts
    );
    assert!(
        desk.shows(&frame, "path.already_exists"),
        "{:?}",
        frame.texts
    );
    assert!(!desk.shows(&frame, "failure.destination_rejected"));
}

fn account(balances: Vec<CurrencyBalance>, invoices: u32, complete: bool) -> ClientAccountView {
    ClientAccountView {
        client: ClientId(id(1)),
        base_currency: "EUR".to_owned(),
        as_of: day("2026-12-06"),
        balances,
        counts: AccountCounts {
            invoices,
            credit_notes: 0,
            payments: 0,
            refunds: 0,
            adjustments: 0,
        },
        complete,
    }
}

fn balance() -> CurrencyBalance {
    CurrencyBalance {
        currency: "USD".to_owned(),
        open_receivable: money("600.00", "USD"),
        overdue: money("100.00", "USD"),
        unallocated_cash: money("25.00", "USD"),
        unrefunded_credit: money("10.00", "USD"),
        base_open_receivable: eur("552.00"),
        base_unrefunded_credit: eur("9.20"),
        complete: false,
    }
}

fn entry() -> AccountEntry {
    AccountEntry {
        record: reference(RecordKind::Invoice, 5, "IV-5"),
        date: day("2026-04-01"),
        native: Availability::Available(money("1000.00", "USD")),
        base: Availability::Unavailable(UnavailableReason::LegacyWithoutRate),
        open: Some(money("600.00", "USD")),
        flags: vec![FinanceFlag::LegacyRecord, FinanceFlag::MissingRate],
    }
}

/// The account of a client chosen in the picker.
fn account_shown(view: ClientAccountView, entries: Vec<AccountEntry>) -> (Desk, Frame) {
    let mut desk = Desk::new(Language::En);
    let client = desk
        .backend
        .create_client(&new_client(), None)
        .expect("a client");
    desk.press("accounts.client.choose");
    desk.backend.queue("client_account", ok(view));
    desk.backend.queue("account_activity", page(entries));
    desk.press_named(&format!("Aster · {}", client.code));
    let frame = desk.sync();
    (desk, frame)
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

#[test]
fn an_account_keeps_native_and_base_figures_apart_and_marks_what_is_incomplete() {
    let (desk, frame) = account_shown(account(vec![balance()], 1, false), vec![entry()]);
    for text in [
        "600.00 USD",
        "100.00 USD",
        "25.00 USD",
        "10.00 USD",
        "552.00 EUR",
        "9.20 EUR",
        "IV-5",
        "1,000.00 USD",
    ] {
        assert!(frame.shows(text), "{text}: {:?}", frame.texts);
    }
    for context in [
        "accounts.figure.open_receivable",
        "accounts.figure.unallocated_cash",
        "accounts.figure.unrefunded_credit",
        "accounts.coverage.incomplete",
        "shell.value.unavailable",
        "accounts.flag.missing_rate",
    ] {
        assert!(desk.shows(&frame, context), "{context}: {:?}", frame.texts);
    }
}

#[test]
fn an_account_without_records_is_the_empty_state() {
    let (desk, frame) = account_shown(account(Vec::new(), 0, true), Vec::new());
    assert!(
        desk.shows(&frame, "shell.state.no_data"),
        "{:?}",
        frame.texts
    );
}

#[test]
fn a_change_elsewhere_reads_the_shown_report_again() {
    let (mut desk, _) = Desk::valued(Language::En, no_position());
    desk.model.invalidate_reports();
    desk.backend.queue("valuation", ok(missing_rate()));
    let frame = desk.sync();
    assert_eq!(desk.asked("valuation").len(), 2);
    assert!(
        desk.shows(&frame, "accounts.missing.title"),
        "{:?}",
        frame.texts
    );
    desk.model.invalidate();
    assert!(!desk.model.is_dirty());
}

#[test]
fn realized_differences_carry_sign_and_word_beside_the_period_totals() {
    let mut desk = Desk::new(Language::En);
    desk.press("accounts.tab.realized");
    let figure = |amount: &str| Figure {
        by_currency: Vec::new(),
        base: known(amount),
        complete: true,
    };
    let summary = FinancialSummaryView {
        realized_gains: figure("50.00"),
        realized_losses: figure("-4.00"),
        realized_net: figure("46.00"),
        ..empty_summary()
    };
    let row = RealizedFxRow {
        settlement: SettlementId(id(7)),
        kind: SettlementKindView::PaymentAllocation,
        client: ClientId(id(1)),
        effective_on: day("2026-12-02"),
        document: reference(RecordKind::Invoice, 5, "IV-5"),
        movement: Some(reference(RecordKind::Payment, 6, "PY-6")),
        document_rate: None,
        movement_rate: None,
        amount: known("30.00"),
        cause: RealizedCause::Posting,
        policy: "fin-alloc/1".to_owned(),
    };
    desk.backend.queue("financial_summary", ok(summary));
    desk.backend.queue("realized_fx", page(vec![row]));
    let frame = desk.press("accounts.show");
    for text in [
        "+50.00 EUR (gain)",
        "\u{2212}4.00 EUR (loss)",
        "+46.00 EUR (gain)",
        "+30.00 EUR (gain)",
        "IV-5",
        "PY-6",
    ] {
        assert!(frame.shows(text), "{text}: {:?}", frame.texts);
    }
}

// The three tables on the shared grid core (C38 to C40, C42): none of them
// has a record to select, so all are read-only.

/// The names of the rows, in tree order: the cells of a line, joined.
fn rows_of(frame: &Frame) -> Vec<String> {
    let line = |name: &&String| {
        (name.starts_with("IV-") || name.starts_with("PY-")) && name.contains(", ")
    };
    frame.texts.iter().filter(line).cloned().collect()
}

/// Where the cell with this text is.
fn cell(frame: &Frame, text: &str) -> egui::Rect {
    let found = frame
        .places
        .iter()
        .find(|(name, role, _)| name == text && *role == accesskit::Role::Label);
    found
        .unwrap_or_else(|| panic!("no cell {text}: {:?}", frame.texts))
        .2
}

fn on_grid(frame: &Frame) -> bool {
    let grids = frame.places.iter();
    grids
        .filter(|(_, role, _)| *role == accesskit::Role::Grid)
        .any(|(_, _, rect)| Some(*rect) == frame.focus)
}

fn key(desk: &mut Desk, key: egui::Key) -> Frame {
    let event = egui::Event::Key {
        key,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: egui::Modifiers::NONE,
    };
    desk.screen.frame(&mut desk.model, vec![event]);
    desk.screen.settle(&mut desk.model)
}

fn click(desk: &mut Desk, at: egui::Pos2) -> Frame {
    let button = |pressed| egui::Event::PointerButton {
        pos: at,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: egui::Modifiers::NONE,
    };
    let events = vec![egui::Event::PointerMoved(at), button(true), button(false)];
    desk.screen.frame(&mut desk.model, events);
    desk.screen.settle(&mut desk.model)
}

/// Tab by Tab until the grid has the focus.
fn tab_to_grid(desk: &mut Desk) -> Frame {
    for _ in 0..60 {
        let frame = key(desk, egui::Key::Tab);
        if on_grid(&frame) {
            return frame;
        }
    }
    panic!("Tab never reaches the grid");
}

/// How often Tab enters and stays in a grid over one round of the page.
fn grid_stops(desk: &mut Desk) -> (usize, usize) {
    let (mut entered, mut frames, mut was_on) = (0, 0, false);
    let first = desk.screen.tr("accounts.tab.account");
    let mut rounds = 0;
    for _ in 0..120 {
        let frame = key(desk, egui::Key::Tab);
        if frame.focused == first {
            rounds += 1;
        }
        match rounds {
            0 => {}
            1 => {
                let on = on_grid(&frame);
                entered += usize::from(on && !was_on);
                frames += usize::from(on);
                was_on = on;
            }
            _ => return (entered, frames),
        }
    }
    panic!("Tab never comes round");
}

fn cell_header(frame: &Frame, title: &str) -> egui::Rect {
    let found = frame
        .places
        .iter()
        .find(|(name, role, _)| name == title && *role == accesskit::Role::ColumnHeader);
    found.unwrap_or_else(|| panic!("no header {title}")).2
}

fn second_entry() -> AccountEntry {
    AccountEntry {
        record: reference(RecordKind::Payment, 6, "PY-6"),
        flags: Vec::new(),
        ..entry()
    }
}

fn two_lines() -> (Desk, Frame) {
    account_shown(
        account(vec![balance()], 1, true),
        vec![entry(), second_entry()],
    )
}

fn loaded(desk: &Desk, frame: &Frame, count: u64) -> bool {
    let texts = crate::i18n::catalog(desk.screen.language);
    let n = count.to_string();
    frame.shows(&texts.tr_plural("grid.footer.loaded", count, &[("n", &n)]))
}

/// No check column, no selection and nothing sent, whatever is done to a line.
fn assert_read_only(desk: &mut Desk) {
    let frame = tab_to_grid(desk);
    let name = rows_of(&frame)[0].clone();
    let first = cell(&frame, name.split(", ").next().expect("a first cell"));
    click(desk, first.center());
    click(desk, first.center());
    for pressed in [egui::Key::Space, egui::Key::Enter] {
        key(desk, pressed);
    }
    let frame = desk.screen.settle(&mut desk.model);
    assert!(desk.screen.commands.is_empty());
    assert_eq!(desk.screen.left, None);
    let line = |name: &String| rows_of(&frame).contains(name);
    assert!(!frame.checked.iter().any(line), "{:?}", frame.checked);
}

#[test]
fn the_statement_lines_are_a_read_only_grid_with_one_tab_stop() {
    let (mut desk, frame) = two_lines();
    let rows = rows_of(&frame);
    assert_eq!(rows.len(), 2, "{:?}", frame.texts);
    assert!(rows[0].starts_with("IV-5, "), "{rows:?}");
    assert!(rows[1].starts_with("PY-6, "), "{rows:?}");
    let (first, second) = (cell(&frame, "IV-5"), cell(&frame, "PY-6"));
    assert_eq!(second.center().y - first.center().y, 36.0, "one-line rows");
    assert!(loaded(&desk, &frame, 2), "{:?}", frame.texts);
    // The first cell starts the row: there is no lead column before it.
    let title = cell_header(&frame, &desk.screen.tr("accounts.column.record"));
    assert!(
        (first.left() - title.left()).abs() < 12.0,
        "{first:?} {title:?}"
    );
    // One Tab enters the grid and the next one leaves it.
    assert_eq!(grid_stops(&mut desk), (1, 1));
    assert_read_only(&mut desk);
}

#[test]
fn realized_differences_and_valuation_positions_are_read_only_grids() {
    let (mut desk, frame) = Desk::valued(Language::En, missing_rate());
    assert_eq!(rows_of(&frame).len(), 1, "{:?}", frame.texts);
    assert!(loaded(&desk, &frame, 1), "{:?}", frame.texts);
    assert_eq!(grid_stops(&mut desk), (1, 1));
    assert_read_only(&mut desk);

    let (mut desk, frame) = realized_shown(vec![difference(7)], None);
    assert_eq!(rows_of(&frame).len(), 1, "{:?}", frame.texts);
    assert!(loaded(&desk, &frame, 1), "{:?}", frame.texts);
    assert_eq!(grid_stops(&mut desk), (1, 1));
    assert_read_only(&mut desk);
}

fn difference(n: u8) -> RealizedFxRow {
    RealizedFxRow {
        settlement: SettlementId(id(n)),
        kind: SettlementKindView::PaymentAllocation,
        client: ClientId(id(1)),
        effective_on: day("2026-12-02"),
        document: reference(RecordKind::Invoice, n, &format!("IV-{n}")),
        movement: None,
        document_rate: None,
        movement_rate: None,
        amount: known("30.00"),
        cause: RealizedCause::Posting,
        policy: "fin-alloc/1".to_owned(),
    }
}

fn realized_shown(rows: Vec<RealizedFxRow>, next: Option<&str>) -> (Desk, Frame) {
    let mut desk = Desk::new(Language::En);
    desk.press("accounts.tab.realized");
    desk.backend.queue("financial_summary", ok(empty_summary()));
    let first = Page {
        rows,
        next: next.map(|cursor| Cursor(cursor.to_owned())),
        total: None,
    };
    desk.backend.queue("realized_fx", ok(first));
    let frame = desk.press("accounts.show");
    (desk, frame)
}

#[test]
fn a_list_without_rows_draws_no_grid() {
    let (desk, frame) = realized_shown(Vec::new(), None);
    assert!(
        desk.shows(&frame, "accounts.realized.none"),
        "{:?}",
        frame.texts
    );
    assert!(rows_of(&frame).is_empty());
    assert!(!frame.shows("loaded"), "{:?}", frame.texts);
    assert!(!desk.shows(&frame, "accounts.column.difference"));
}

#[test]
fn a_failed_first_page_offers_retry_and_is_not_the_empty_state() {
    let mut desk = Desk::new(Language::En);
    desk.press("accounts.tab.realized");
    desk.backend.queue("financial_summary", ok(empty_summary()));
    desk.backend.queue(
        "realized_fx",
        Err::<Page<RealizedFxRow>, _>(BackendError::Busy),
    );
    let frame = desk.press("accounts.show");
    assert!(desk.shows(&frame, "shell.state.retry"), "{:?}", frame.texts);
    assert!(!desk.shows(&frame, "accounts.realized.none"));
    assert!(rows_of(&frame).is_empty());
    assert!(!frame.shows("loaded"), "{:?}", frame.texts);
}

#[test]
fn a_failed_later_page_keeps_the_rows_under_the_error() {
    let (mut desk, frame) = realized_shown(vec![difference(7)], Some("next"));
    assert!(desk.shows(&frame, "grid.footer.more"), "{:?}", frame.texts);
    desk.backend.queue(
        "realized_fx",
        Err::<Page<RealizedFxRow>, _>(BackendError::Busy),
    );
    let frame = desk.press("grid.footer.more");
    assert!(desk.shows(&frame, "shell.state.retry"), "{:?}", frame.texts);
    let rows = rows_of(&frame);
    assert_eq!(rows.len(), 1, "{:?}", frame.texts);
    assert!(loaded(&desk, &frame, 1), "{:?}", frame.texts);
    let retry = desk.screen.tr("shell.state.retry");
    let retry = frame.button(&retry).expect("Retry");
    let line = cell(&frame, "IV-7");
    assert!(retry.bottom() <= line.top(), "{retry:?} {line:?}");
}

#[test]
fn a_next_page_is_appended_in_the_backend_order() {
    let (mut desk, _) = realized_shown(vec![difference(8)], Some("next"));
    desk.backend.queue("realized_fx", page(vec![difference(7)]));
    let frame = desk.press("grid.footer.more");
    let names = rows_of(&frame);
    assert!(
        names[0].starts_with("IV-8, ") && names[1].starts_with("IV-7, "),
        "{names:?}"
    );
    assert!(loaded(&desk, &frame, 2), "{:?}", frame.texts);
    assert!(!desk.shows(&frame, "grid.footer.more"));
}

#[test]
fn a_column_header_offers_no_sort() {
    let (mut desk, frame) = two_lines();
    let before = rows_of(&frame);
    let title = desk.screen.tr("accounts.column.record");
    let header = cell_header(&frame, &title);
    let frame = click(&mut desk, header.center());
    assert_eq!(rows_of(&frame), before, "a header click reorders nothing");
    assert!(desk.screen.commands.is_empty());
}

#[test]
fn the_tables_use_neither_the_legacy_grid_nor_an_index_intent() {
    for source in [include_str!("view.rs"), include_str!("model.rs")] {
        for gone in [
            "grid::legacy",
            "grid::show(",
            "GridEvent",
            "Column::",
            "Option<usize>",
        ] {
            assert!(!source.contains(gone), "{gone}");
        }
    }
}

#[test]
fn the_keys_move_the_cursor_and_a_reread_list_starts_without_one() {
    let (mut desk, _) = two_lines();
    tab_to_grid(&mut desk);
    for (pressed, line) in [
        (egui::Key::ArrowDown, 0),
        (egui::Key::End, 1),
        (egui::Key::Home, 0),
        (egui::Key::ArrowDown, 1),
    ] {
        key(&mut desk, pressed);
        assert_eq!(
            desk.model.tables.activity.cursor(),
            Some(line),
            "{pressed:?}"
        );
    }
    desk.model.invalidate_reports();
    let view = account(vec![balance()], 1, true);
    desk.backend.queue("client_account", ok(view));
    desk.backend
        .queue("account_activity", page(vec![second_entry()]));
    let frame = desk.sync();
    assert_eq!(rows_of(&frame).len(), 1, "{:?}", frame.texts);
    assert_eq!(desk.model.tables.activity.cursor(), None);
}
