//! Exchange rates (V95, V96): a zero rate is refused beside its field, a rate
//! is added or superseded by dry run then confirm, never as the owner, and a
//! replaced rate stays listed as superseded.

use wl_backend_api::mock::MockBackend;
use wl_backend_api::*;

use super::model::Model;
use super::worker::handle;
use crate::features::catalog::harness::{Frame, Screen};
use crate::features::{Feature, PageLayout};
use crate::worker::Command;

fn id(n: u8) -> ExchangeRateId {
    ExchangeRateId(RecordId::from_bytes([n; 16]))
}

fn day(text: &str) -> CivilDate {
    CivilDate::parse(text).expect("a date")
}

fn ok<T>(value: T) -> std::result::Result<T, BackendError> {
    Ok(value)
}

fn rate(n: u8, value: &str, superseded: Option<u8>) -> ExchangeRateView {
    ExchangeRateView {
        id: id(n),
        currency: "USD".to_owned(),
        base_currency: "EUR".to_owned(),
        rate: value.to_owned(),
        rate_on: day("2026-12-06"),
        note: None,
        superseded: superseded.map(id),
        revision: 4,
    }
}

fn planned(superseded: Option<ExchangeRateView>) -> Outcome<ExchangeRateView> {
    Outcome::Planned(Plan {
        operation: OperationId::FxRateAdd,
        affected: Vec::new(),
        consequences: Vec::new(),
        financial: Some(Box::new(FinancialPreview::Rate(RatePreview {
            rate: rate(0, "0.92", None),
            superseded,
        }))),
        provisional: Vec::new(),
        token: PlanToken("plan-1".to_owned()),
    })
}

struct Desk {
    screen: Screen,
    model: Model,
    backend: MockBackend,
}

impl Desk {
    fn new(language: Language, rows: Vec<ExchangeRateView>) -> Self {
        Self::in_screen(Screen::new(language), rows)
    }

    fn in_screen(screen: Screen, rows: Vec<ExchangeRateView>) -> Self {
        let desk = Self {
            screen,
            model: Model::default(),
            backend: MockBackend::new(),
        };
        desk.listing(rows);
        desk
    }

    fn listing(&self, rows: Vec<ExchangeRateView>) {
        let page: std::result::Result<_, BackendError> = Ok(Page {
            rows,
            next: None,
            total: None,
        });
        self.backend.queue("list_rates", page);
    }

    fn sync(&mut self) -> Frame {
        loop {
            let frame = self.screen.settle(&mut self.model);
            let commands = std::mem::take(&mut self.screen.commands);
            if commands.is_empty() {
                return frame;
            }
            for command in commands {
                let Command::Rates(tag, request) = command else {
                    panic!("only rate commands");
                };
                let reply = handle(&self.backend, request);
                self.model.apply(tag, reply);
            }
        }
    }

    fn press_named(&mut self, name: &str) -> Frame {
        self.sync();
        self.screen.press(&mut AsShell(&mut self.model), name);
        self.sync()
    }

    fn press(&mut self, context: &'static str) -> Frame {
        let name = self.screen.tr(context);
        self.press_named(&name)
    }

    fn enter(&mut self, context: &'static str, text: &str) {
        let name = self.screen.required(context);
        self.sync();
        self.screen
            .enter(&mut AsShell(&mut self.model), &name, text);
        self.sync();
    }

    fn shows(&self, frame: &Frame, context: &'static str) -> bool {
        frame.shows(&self.screen.tr(context))
    }

    fn asked(&self, method: &str) -> Vec<String> {
        let calls = self.backend.calls().into_iter();
        calls
            .filter(|call| call.method == method)
            .map(|call| call.arguments)
            .collect()
    }

    /// The form of a new rate, filled in.
    fn typed(language: Language, value: &str) -> Self {
        let mut desk = Self::new(language, Vec::new());
        desk.backend.queue("finance_today", ok(day("2026-12-06")));
        desk.press("rates.new");
        desk.enter("field.rate.currency", "usd");
        desk.enter("field.rate.rate", value);
        desk
    }
}

#[test]
fn a_zero_rate_is_refused_beside_its_field() {
    for language in [Language::It, Language::En] {
        let mut desk = Desk::typed(language, "0");
        let refused = BackendError::Validation(FieldError {
            field: FieldId::RateValue,
            reason: FieldReason::NotPositive,
        });
        desk.backend
            .queue("add_rate", Err::<Outcome<ExchangeRateView>, _>(refused));
        let frame = desk.press("rates.plan");
        assert!(
            desk.shows(&frame, "field_reason.not_positive"),
            "{:?}",
            frame.texts
        );
        assert_eq!(frame.focused, desk.screen.required("field.rate.rate"));
        let sent = desk.asked("add_rate");
        assert_eq!(sent.len(), 1, "{sent:?}");
        for part in ["currency: \"USD\"", "rate: \"0\"", "DryRun"] {
            assert!(sent[0].contains(part), "{sent:?}");
        }
    }
}

#[test]
fn a_rate_is_added_by_dry_run_then_confirm_and_never_as_the_owner() {
    let mut desk = Desk::typed(Language::It, "0,92");
    desk.backend.queue("add_rate", ok(planned(None)));
    let frame = desk.press("rates.plan");
    assert!(frame.shows("1 USD = 0,92 EUR"), "{:?}", frame.texts);
    desk.backend
        .queue("add_rate", ok(Outcome::Applied(rate(1, "0.92", None))));
    desk.listing(vec![rate(1, "0.92", None)]);
    let frame = desk.press("rates.save");
    let sent = desk.asked("add_rate");
    assert_eq!(sent.len(), 2, "{sent:?}");
    assert!(
        sent[1].contains("Confirm(PlanToken(\"plan-1\"))"),
        "{sent:?}"
    );
    assert!(!sent.iter().any(|call| call.contains("Owner")));
    assert!(!desk.model.is_dirty());
    assert_eq!(desk.asked("list_rates").len(), 2);
    assert!(frame.shows("0,92"), "{:?}", frame.texts);
}

#[test]
fn a_replaced_rate_stays_listed_as_superseded() {
    let mut desk = Desk::new(
        Language::En,
        vec![rate(1, "0.90", None), rate(2, "0.92", Some(1))],
    );
    let frame = desk.sync();
    let count = |context: &'static str| {
        let word = desk.screen.tr(context);
        // The word follows the mark of its tone.
        let marked = |text: &&String| text.ends_with(&word) && !text.contains(", ");
        frame.texts.iter().filter(marked).count()
    };
    assert!(count("rates.status.superseded") >= 1, "{:?}", frame.texts);
    assert!(count("rates.status.active") >= 1, "{:?}", frame.texts);
}

#[test]
fn superseding_sends_the_old_row_and_its_revision() {
    let mut desk = Desk::new(Language::En, vec![rate(1, "0.90", None)]);
    desk.click_row("USD");
    desk.press("rates.supersede");
    desk.backend
        .queue("supersede_rate", ok(planned(Some(rate(1, "0.90", None)))));
    let frame = desk.press("rates.plan");
    assert!(frame.shows("1 USD = 0.90 EUR"), "{:?}", frame.texts);
    let sent = desk.asked("supersede_rate");
    assert_eq!(sent.len(), 1, "{sent:?}");
    for part in ["rate: \"0.9\"", ", 4,", "DryRun"] {
        assert!(sent[0].contains(part), "{sent:?}");
    }
}

#[test]
fn a_stale_plan_asks_to_keep_the_draft_or_reload() {
    let mut desk = Desk::typed(Language::En, "0.92");
    desk.backend.queue("add_rate", ok(planned(None)));
    desk.press("rates.plan");
    desk.backend.queue(
        "add_rate",
        Err::<Outcome<ExchangeRateView>, _>(BackendError::PlanStale),
    );
    desk.listing(Vec::new());
    let frame = desk.press("rates.save");
    assert!(
        desk.shows(&frame, "shell.conflict.title"),
        "{:?}",
        frame.texts
    );
    let frame = desk.press("shell.conflict.keep");
    assert!(!desk.shows(&frame, "shell.conflict.title"));
    assert!(desk.model.is_dirty());
}

// --- TASK-13: the commit bar of the rate editor stays in the window (FR-17, FR-18) ---

#[test]
fn the_rate_editor_keeps_its_commit_bar_in_the_window() {
    for (width, height) in [(900.0, 640.0), (1440.0, 900.0), (900.0, 300.0)] {
        let screen = Screen::windowed(Language::En, width, height);
        let mut desk = Desk::in_screen(screen, Vec::new());
        desk.backend.queue("finance_today", ok(day("2026-12-06")));
        desk.press("rates.new");
        let plan = desk.screen.tr("rates.plan");
        crate::features::catalog::harness::assert_fixed_bar(
            &mut desk.screen,
            &mut desk.model,
            &plan,
        );
        desk.model.close_editor();
        assert_eq!(desk.model.page_layout(), PageLayout::ShellScroll);
    }
}

// --- TASK-19: the rate list is the canon grid, keyed by rate id (FR-05 to FR-07) ---

use eframe::egui;

use crate::features::handoff::Handoff;
use crate::layout_tests::{Size, run_scene};
use crate::shell::{Route, keys};

/// The accessible names of the rows drawn, in order.
fn rows(frame: &Frame) -> Vec<&String> {
    let named = |text: &&String| text.starts_with("USD, ");
    frame.texts.iter().filter(named).collect()
}

/// Where the cell that reads `text` is drawn.
fn cell(frame: &Frame, text: &str) -> egui::Rect {
    let found = frame.places.iter().find(|(name, ..)| name == text);
    found
        .unwrap_or_else(|| panic!("no cell {text:?} in {:?}", frame.texts))
        .2
}

fn key(key: egui::Key, modifiers: egui::Modifiers) -> egui::Event {
    egui::Event::Key {
        key,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers,
    }
}

impl Desk {
    /// Clicks the cell that reads `text`.
    fn click_row(&mut self, text: &str) -> Frame {
        let pos = cell(&self.sync(), text).center();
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

    fn keys(&mut self, pressed: &[egui::Key]) -> Frame {
        for &one in pressed {
            let event = key(one, egui::Modifiers::NONE);
            self.screen
                .frame(&mut AsShell(&mut self.model), vec![event]);
            self.sync();
        }
        self.sync()
    }

    /// The names of the next Tab stops, from the focused one.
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

    fn can_supersede(&mut self) -> bool {
        let name = self.screen.tr("rates.supersede");
        self.stops().contains(&name)
    }

    /// The id and revision the supersede editor would replace.
    fn superseding(&mut self) -> String {
        self.press("rates.supersede");
        self.backend
            .queue("supersede_rate", ok(planned(Some(rate(1, "0.90", None)))));
        self.press("rates.plan");
        let sent = self.asked("supersede_rate");
        self.model.close_editor();
        sent.last().expect("a dry run").clone()
    }

    fn refreshed(&mut self, list: Vec<ExchangeRateView>) -> Frame {
        self.model.invalidate();
        self.listing(list);
        self.sync()
    }
}

fn revised(n: u8, value: &str, revision: i64) -> ExchangeRateView {
    ExchangeRateView {
        revision,
        ..rate(n, value, None)
    }
}

fn two_rates() -> Vec<ExchangeRateView> {
    vec![revised(1, "0.90", 11), revised(2, "0.92", 22)]
}

fn wide() -> Desk {
    let screen = Screen::windowed(Language::En, 1440.0, 900.0);
    Desk::in_screen(screen, two_rates())
}

#[test]
fn the_rate_list_is_the_canon_grid_and_a_click_selects_one_rate_by_id() {
    let mut desk = wide();
    let frame = desk.sync();
    let shown = rows(&frame);
    assert_eq!(shown.len(), 2, "{:?}", frame.texts);
    let pitch = cell(&frame, "0.92").center().y - cell(&frame, "0.90").center().y;
    assert!((pitch - 36.0).abs() < 0.5, "one line per row: {pitch}");
    assert!(frame.shows("2 rows loaded"), "{:?}", frame.texts);
    assert!(!desk.can_supersede(), "nothing is selected yet");

    desk.click_row("0.92");
    assert!(!desk.model.is_dirty());
    assert_eq!(
        desk.model.page_layout(),
        PageLayout::ShellScroll,
        "one click"
    );
    assert!(desk.can_supersede());
    let sent = desk.superseding();
    assert!(sent.contains(", 22,"), "{sent}");
}

#[test]
fn the_selected_rate_follows_its_id_through_a_refresh() {
    let mut desk = wide();
    desk.click_row("0.92");
    let mut moved = two_rates();
    moved.reverse();
    desk.refreshed(moved);
    assert!(desk.can_supersede());
    let sent = desk.superseding();
    assert!(sent.contains(", 22,"), "{sent}");

    desk.refreshed(vec![revised(1, "0.90", 11)]);
    assert!(!desk.can_supersede(), "no neighbour takes the selection");
    desk.refreshed(two_rates());
    assert!(!desk.can_supersede(), "a dropped id does not come back");
}

#[test]
fn the_rate_grid_is_one_tab_stop_driven_by_the_keyboard() {
    let mut desk = wide();
    let grid = desk.screen.tr("rates.title");
    desk.sync();
    desk.screen.tab_to(&mut AsShell(&mut desk.model), &grid);
    let stops = desk.stops_after_grid();
    let back = stops.iter().position(|name| *name == grid);
    assert!(back.expect("comes back") > 0, "one press leaves: {stops:?}");
    assert!(
        !stops.iter().any(|name| name.contains("USD, ")),
        "{stops:?}"
    );

    desk.screen.tab_to(&mut AsShell(&mut desk.model), &grid);
    desk.keys(&[egui::Key::End, egui::Key::Enter]);
    assert_eq!(desk.model.page_layout(), PageLayout::ShellScroll);
    let sent = desk.superseding();
    assert!(sent.contains(", 22,"), "{sent}");

    desk.screen.tab_to(&mut AsShell(&mut desk.model), &grid);
    desk.keys(&[egui::Key::Home, egui::Key::Enter]);
    let sent = desk.superseding();
    assert!(sent.contains(", 11,"), "{sent}");

    desk.screen.tab_to(&mut AsShell(&mut desk.model), &grid);
    let frame = desk.keys(&[egui::Key::Tab]);
    assert_ne!(frame.focused, grid, "one press leaves the grid");
}

#[test]
fn the_rate_list_states_never_look_alike() {
    let loaded = "rows loaded";
    // First page on its way.
    let mut screen = Screen::windowed(Language::En, 1440.0, 900.0);
    let mut model = Model::default();
    let frame = screen.settle(&mut model);
    let loading = screen.tr("shell.state.loading");
    assert!(frame.shows(&loading), "{:?}", frame.texts);
    assert!(rows(&frame).is_empty());

    // Nothing at all.
    let mut desk = Desk::new(Language::En, Vec::new());
    let frame = desk.sync();
    assert!(
        desk.shows(&frame, "shell.state.no_data"),
        "{:?}",
        frame.texts
    );
    assert!(!frame.shows(loaded) && rows(&frame).is_empty());

    // Nothing for the filter, which can be cleared.
    desk.listing(Vec::new());
    let label = desk.screen.tr("rates.filter.currency");
    desk.screen
        .enter(&mut AsShell(&mut desk.model), &label, "chf");
    let frame = desk.press("rates.filter.apply");
    assert!(
        desk.shows(&frame, "shell.state.no_matches"),
        "{:?}",
        frame.texts
    );
    assert!(!desk.shows(&frame, "shell.state.no_data"));
    desk.listing(two_rates());
    let frame = desk.press("invoices.filter.clear");
    assert_eq!(rows(&frame).len(), 2, "{:?}", frame.texts);
    assert_eq!(desk.model.filter, "");
    let asked = desk.asked("list_rates");
    assert!(asked.last().expect("a read").contains("None"), "{asked:?}");

    // A failed first page is an error with Retry, not an empty list.
    let mut desk = Desk::new(Language::En, Vec::new());
    desk.backend = MockBackend::new();
    let busy: std::result::Result<Page<ExchangeRateView>, _> = Err(BackendError::Busy);
    desk.backend.queue("list_rates", busy);
    let frame = desk.sync();
    assert!(desk.shows(&frame, "failure.busy"), "{:?}", frame.texts);
    assert!(desk.shows(&frame, "shell.state.retry"));
    assert!(!desk.shows(&frame, "shell.state.no_data"));
}

#[test]
fn closing_the_rate_editor_returns_to_the_same_selection() {
    let mut desk = wide();
    desk.click_row("0.92");
    desk.press("rates.new");
    desk.model.close_editor();
    desk.sync();
    let sent = desk.superseding();
    assert!(sent.contains(", 22,"), "{sent}");
}

#[test]
fn new_is_offered_only_while_the_module_can_start_one() {
    let mut desk = wide();
    desk.sync();
    assert!(desk.model.can_start_new());
    assert_eq!(desk.model.local_search(), None);
    assert!(!desk.model.escape());

    desk.backend.queue("finance_today", ok(day("2026-12-06")));
    desk.model.receive(Handoff::New);
    desk.sync();
    assert_eq!(desk.model.page_layout(), PageLayout::OwnScroll);
    assert!(desk.model.can_start_new(), "a clean editor is replaced");
    desk.enter("field.rate.currency", "usd");
    desk.enter("field.rate.rate", "0.92");
    desk.backend.queue("add_rate", ok(planned(None)));
    desk.press("rates.plan");
    assert!(!desk.model.can_start_new(), "not during the review");
}

#[test]
fn ctrl_n_opens_the_new_rate_through_the_shell() {
    let mut window = crate::acceptance_tests::Window::open(Language::En, 1.0, Size::Wide);
    window.world.finance.complete();
    window.show(Route::Rates);
    window.key(egui::Key::N, egui::Modifiers::COMMAND);
    assert_eq!(
        window.app.shell.features.rates.page_layout(),
        PageLayout::OwnScroll
    );
}

#[test]
fn the_new_rate_button_says_its_shortcut() {
    for language in [Language::It, Language::En] {
        let screen = Screen::windowed(language, 1440.0, 900.0);
        let mut desk = Desk::in_screen(screen, two_rates());
        let name = desk.screen.tr("rates.new");
        let at = desk.sync().button(&name).expect("the button").center();
        let over = vec![egui::Event::PointerMoved(at)];
        desk.screen.frame(&mut desk.model, over);
        for _ in 0..90 {
            desk.screen.frame(&mut desk.model, Vec::new());
        }
        let frame = desk.screen.frame(&mut desk.model, Vec::new());
        let texts = crate::i18n::catalog(language);
        let hint = keys::hint(keys::Shortcut::New, texts);
        assert!(hint.ends_with("(Ctrl+N)"), "{hint}");
        assert!(frame.painted.contains(&hint), "{:?}", frame.painted);
    }
}

#[test]
fn ctrl_s_plans_the_rate_once_and_never_from_behind_a_modal() {
    let mut desk = Desk::typed(Language::En, "0.92");
    desk.sync();
    desk.backend.queue("add_rate", ok(planned(None)));
    let save = key(egui::Key::S, egui::Modifiers::COMMAND);
    desk.screen.frame(&mut desk.model, vec![save.clone()]);
    desk.sync();
    assert_eq!(desk.asked("add_rate").len(), 1);

    let mut window = crate::forms::flow::window::Window::new(Language::En, 900.0, 640.0);
    window.settle(&mut desk.model);
    window.commands.clear();
    window.modal(true);
    window.frame(&mut desk.model, vec![save]);
    window.settle(&mut desk.model);
    assert!(window.commands.is_empty());
}

#[test]
fn the_rate_list_fits_both_window_sizes() {
    for size in [Size::Min, Size::Wide] {
        for language in [Language::It, Language::En] {
            let found = run_scene(Route::Rates, "rates", size, language);
            assert!(found.is_empty(), "{size:?} {language:?}: {found:?}");
        }
    }
}

#[test]
fn the_rate_sources_hold_no_position_and_no_legacy_table() {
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
        "consume_key",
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
fn rate_scenes_fit_both_window_sizes_in_both_languages() {
    for size in [
        crate::layout_tests::Size::Min,
        crate::layout_tests::Size::Wide,
    ] {
        for language in [Language::It, Language::En] {
            let found =
                crate::layout_tests::run_scene(crate::shell::Route::Rates, "rates", size, language);
            assert!(found.is_empty(), "{size:?} {language:?}: {found:?}");
        }
    }
}

/// The page root has one scroll owner, no wrapped row holds a frame and no
/// control has a literal pixel width.
#[test]
fn rate_views_keep_the_layout_rules() {
    let sources: [(&str, &str); 1] = [("view.rs", include_str!("view.rs"))];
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
