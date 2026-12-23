//! The payments list over the core grid (C38 to C40, C42), the hand-off from
//! an invoice (FR-39) and the shortcut hooks of the route (FR-18, FR-26).

use eframe::egui::{self, accesskit};
use wl_backend_api::mock::MockBackend;
use wl_backend_api::*;

use super::super::model::{Model, RowKey};
use super::super::worker::handle;
use super::{day, id, money, page, row, view};
use crate::acceptance_tests::{Size, Window};
use crate::features::handoff::{Handoff, PaymentStart};
use crate::features::{Context, Feature};
use crate::i18n::{self, Catalog};
use crate::layout_tests::run_scene;
use crate::shell::Route;
use crate::shell::keys::{self, Shortcut};
use crate::widgets::grid::view::row_id;
use crate::worker::{Command, Tags};

/// The module alone in a window of the wide size, with its scripted backend.
struct Stage {
    ctx: egui::Context,
    model: Model,
    backend: MockBackend,
    language: Language,
    tags: Tags,
    commands: Vec<Command>,
    tree: Option<accesskit::TreeUpdate>,
}

fn payment(n: u8) -> CashRow {
    let mut found = row();
    found.id.id = id(n);
    found.id.code = Some(format!("PY-{n}"));
    found
}

fn key(n: u8) -> RowKey {
    RowKey::Payment(id(n))
}

fn payments(numbers: &[u8]) -> Vec<CashRow> {
    numbers.iter().map(|n| payment(*n)).collect()
}

impl Stage {
    fn new(language: Language, rows: Vec<CashRow>) -> Self {
        let stage = Self::unanswered(language);
        stage.backend.queue("list_payments", page(rows));
        stage
    }

    fn unanswered(language: Language) -> Self {
        let ctx = egui::Context::default();
        ctx.enable_accesskit();
        Self {
            ctx,
            model: Model::default(),
            backend: MockBackend::new(),
            language,
            tags: Tags::default(),
            commands: Vec::new(),
            tree: None,
        }
    }

    fn texts(&self) -> &'static Catalog {
        i18n::catalog(self.language)
    }

    fn tr(&self, context: &'static str) -> String {
        self.texts().tr(context).to_owned()
    }

    fn frame(&mut self, events: Vec<egui::Event>) {
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                Size::Wide.dims(),
            )),
            events,
            ..Default::default()
        };
        let (language, tags, commands) = (self.language, &mut self.tags, &mut self.commands);
        let model = &mut self.model;
        let output = self.ctx.run(input, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                model.show(ui, &mut Context::new(language, tags, commands));
            });
        });
        self.tree = output.platform_output.accesskit_update;
    }

    /// Enough frames for a scroll that was asked for to arrive.
    fn settle(&mut self) {
        for _ in 0..30 {
            self.frame(Vec::new());
        }
    }

    /// Answers what was asked for until nothing more is.
    fn sync(&mut self) {
        loop {
            self.settle();
            let commands = std::mem::take(&mut self.commands);
            if commands.is_empty() {
                return;
            }
            for command in commands {
                let Command::Payments(tag, request) = command else {
                    panic!("only payment commands");
                };
                self.model.apply(tag, handle(&self.backend, request));
            }
        }
    }

    fn nodes(&self) -> impl Iterator<Item = &(accesskit::NodeId, accesskit::Node)> {
        self.tree.as_ref().expect("a tree").nodes.iter()
    }

    fn names(&self) -> Vec<String> {
        self.nodes()
            .flat_map(|(_, node)| [node.label(), node.value()])
            .flatten()
            .map(str::to_owned)
            .collect()
    }

    fn shows(&self, text: &str) -> bool {
        self.names().iter().any(|found| found.contains(text))
    }

    /// How many nodes say exactly this.
    fn count(&self, text: &str) -> usize {
        // A label repeats its text in a text run.
        let says = |node: &accesskit::Node| {
            node.role() != accesskit::Role::TextRun
                && node.label().or_else(|| node.value()) == Some(text)
        };
        self.nodes().filter(|(_, node)| says(node)).count()
    }

    fn focused(&self) -> String {
        let tree = self.tree.as_ref().expect("a tree");
        let found = tree.nodes.iter().find(|(node, _)| *node == tree.focus);
        found
            .and_then(|(_, node)| node.label())
            .unwrap_or_default()
            .to_owned()
    }

    /// Whether the button with this name is there and can be used.
    fn enabled(&self, context: &'static str) -> Option<bool> {
        let name = self.tr(context);
        self.nodes()
            .find(|(_, node)| {
                node.role() == accesskit::Role::Button && node.label() == Some(name.as_str())
            })
            .map(|(_, node)| !node.is_disabled())
    }

    fn row(&self, n: u8) -> Option<egui::Rect> {
        let found = self.ctx.read_response(row_id("payments", &key(n)));
        found.map(|response| response.rect)
    }

    /// One press and release, with no quiet frames that would end a double
    /// click.
    fn tap(&mut self, at: egui::Pos2) {
        let button = |pressed| egui::Event::PointerButton {
            pos: at,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        self.frame(vec![egui::Event::PointerMoved(at), button(true)]);
        self.frame(vec![button(false)]);
    }

    fn click_at(&mut self, at: egui::Pos2) {
        self.tap(at);
        self.settle();
    }

    fn click_row(&mut self, n: u8) {
        let at = self.row(n).expect("the row is drawn").center();
        self.click_at(at);
    }

    fn click(&mut self, context: &'static str) {
        let name = self.tr(context);
        let node = self
            .nodes()
            .find(|(_, node)| node.label() == Some(name.as_str()))
            .map(|(node, _)| *node)
            .unwrap_or_else(|| panic!("no control {name:?}"));
        self.frame(vec![egui::Event::AccessKitActionRequest(
            accesskit::ActionRequest {
                action: accesskit::Action::Click,
                target: node,
                data: None,
            },
        )]);
        self.settle();
    }

    fn press(&mut self, pressed: egui::Key) {
        self.frame(vec![egui::Event::Key {
            key: pressed,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        }]);
        self.settle();
    }

    fn selected(&self) -> Vec<RowKey> {
        let rows = self.model.list.rows();
        rows.iter()
            .map(|line| RowKey::of(&line.row.id))
            .filter(|found| self.model.grid.selection().contains(found))
            .collect()
    }

    fn reload(&mut self, numbers: &[u8]) {
        self.model.invalidate();
        self.backend.queue("list_payments", page(payments(numbers)));
        self.sync();
    }

    fn asked(&self, method: &str) -> usize {
        let calls = self.backend.calls();
        calls.iter().filter(|call| call.method == method).count()
    }
}

#[test]
fn the_list_is_the_core_grid_and_a_click_selects_by_id_without_opening() {
    let mut stage = Stage::new(Language::En, payments(&[1, 2]));
    stage.sync();

    for context in [
        "payments.column.payment",
        "payments.field.client",
        "payments.field.status",
    ] {
        assert!(stage.shows(&stage.tr(context)), "{context}");
    }
    let first = stage.row(1).expect("a row");
    assert_eq!(first.height(), 36.0, "one line C40 row");
    let footer = stage
        .texts()
        .tr_plural("grid.footer.loaded", 2, &[("n", "2")]);
    assert!(stage.shows(&footer), "{:?}", stage.names());
    assert!(!stage.shows(&stage.tr("shell.grid.loaded")));
    assert_eq!(stage.enabled("payments.open"), Some(false));

    stage.click_row(2);

    assert_eq!(stage.selected(), [key(2)]);
    assert_eq!(stage.model.grid.cursor(), Some(&key(2)));
    assert_eq!(stage.enabled("payments.open"), Some(true));
    assert!(stage.model.shown.is_none(), "a click does not open");
}

#[test]
fn a_refresh_keeps_the_selection_by_id_and_drops_it_with_the_record() {
    let mut stage = Stage::new(Language::En, payments(&[1, 2]));
    stage.sync();
    stage.click_row(2);

    stage.reload(&[2, 1]);
    assert_eq!(stage.selected(), [key(2)]);
    assert_eq!(stage.enabled("payments.open"), Some(true));

    stage.reload(&[1, 3]);
    assert_eq!(stage.selected(), []);
    assert_eq!(stage.model.grid.cursor(), None);
    assert_eq!(stage.enabled("payments.open"), Some(false));
}

#[test]
fn the_grid_is_one_named_tab_stop_with_a_cursor_that_the_keys_move() {
    let mut stage = Stage::new(Language::En, payments(&[1, 2, 3]));
    stage.sync();
    stage.click_row(1);
    assert_eq!(stage.focused(), stage.tr("payments.title"), "the row area");

    stage.press(egui::Key::ArrowDown);
    assert_eq!(stage.model.grid.cursor(), Some(&key(2)));
    stage.press(egui::Key::End);
    assert_eq!(stage.model.grid.cursor(), Some(&key(3)));
    stage.press(egui::Key::Home);
    assert_eq!(stage.model.grid.cursor(), Some(&key(1)));

    stage.press(egui::Key::Tab);
    assert_ne!(
        stage.focused(),
        stage.tr("payments.title"),
        "left in one press"
    );
}

#[test]
fn enter_on_the_cursor_row_and_a_double_click_open_the_payment() {
    let mut stage = Stage::new(Language::En, payments(&[1, 2]));
    stage.sync();
    stage.click_row(1);
    stage.press(egui::Key::ArrowDown);
    stage
        .backend
        .queue("payment", Ok::<_, BackendError>(view(payment(2))));
    stage.press(egui::Key::Enter);
    stage.sync();
    assert_eq!(stage.asked("payment"), 1);
    assert!(stage.model.shown.is_some());

    let mut stage = Stage::new(Language::En, payments(&[1, 2]));
    stage.sync();
    stage
        .backend
        .queue("payment", Ok::<_, BackendError>(view(payment(2))));
    let at = stage.row(2).expect("a row").center();
    stage.tap(at);
    stage.tap(at);
    stage.settle();
    stage.sync();
    assert_eq!(stage.asked("payment"), 1);
}

#[test]
fn back_restores_the_selection_and_the_scroll_and_forgets_a_removed_record() {
    let numbers: Vec<u8> = (1..=60).collect();
    let mut stage = Stage::new(Language::En, payments(&numbers));
    stage.sync();
    stage.click_row(1);
    stage.press(egui::Key::End);
    let last = stage.row(60).expect("scrolled to the last row");
    stage
        .backend
        .queue("payment", Ok::<_, BackendError>(view(payment(60))));
    stage.press(egui::Key::Space);
    stage.click("payments.open");
    stage.sync();
    assert!(stage.model.shown.is_some());

    stage.click("payments.back");
    stage.sync();
    assert_eq!(stage.selected(), [key(60)]);
    assert_eq!(stage.row(60), Some(last), "same scroll offset");

    stage
        .backend
        .queue("payment", Ok::<_, BackendError>(view(payment(60))));
    stage.click("payments.open");
    stage.sync();
    stage.model.invalidate();
    stage
        .backend
        .queue("payment", Ok::<_, BackendError>(view(payment(60))));
    stage
        .backend
        .queue("list_payments", page(payments(&numbers[..59])));
    stage.sync();
    stage.click("payments.back");
    stage.sync();
    assert_eq!(stage.selected(), []);
    assert_eq!(stage.model.grid.cursor(), None);
    assert!(stage.model.list.failure().is_none());
}

#[test]
fn loading_empty_and_failures_are_distinct_and_keep_no_table_furniture() {
    let mut stage = Stage::unanswered(Language::En);
    stage.settle();
    assert_eq!(stage.count(&stage.tr("shell.state.loading")), 1);
    assert!(!stage.shows(&stage.tr("payments.column.payment")));

    let mut stage = Stage::new(Language::En, Vec::new());
    stage.sync();
    assert!(stage.shows(&stage.tr("shell.state.no_data")));
    assert!(!stage.shows(&stage.tr("payments.column.payment")));
    assert!(!stage.shows("loaded"), "no footer: {:?}", stage.names());

    let mut stage = Stage::unanswered(Language::En);
    stage
        .backend
        .queue("list_payments", Err::<Page<CashRow>, _>(BackendError::Busy));
    stage.sync();
    assert!(stage.shows(&stage.tr("failure.busy")));
    assert!(stage.enabled("shell.state.retry").is_some());
    assert!(!stage.shows(&stage.tr("shell.state.no_data")));
}

#[test]
fn a_failed_later_page_keeps_the_rows_and_the_selection_under_the_error() {
    let mut stage = Stage::unanswered(Language::En);
    let next = Some(Cursor("page-2".to_owned()));
    stage.backend.queue(
        "list_payments",
        Ok::<_, BackendError>(Page {
            rows: payments(&[1, 2]),
            next,
            total: None,
        }),
    );
    stage.sync();
    stage.click_row(2);
    stage
        .backend
        .queue("list_payments", Err::<Page<CashRow>, _>(BackendError::Busy));
    stage.click("grid.footer.more");
    stage.sync();

    assert!(stage.shows(&stage.tr("failure.busy")));
    assert!(stage.row(1).is_some());
    assert_eq!(stage.selected(), [key(2)]);
    assert_eq!(stage.model.grid.cursor(), Some(&key(2)));
}

#[test]
fn the_header_offers_no_sort() {
    let mut stage = Stage::new(Language::En, payments(&[1]));
    stage.sync();
    let names = stage.names().join("|").to_lowercase();
    assert!(!names.contains("sort"), "{names}");
}

fn start(currency: &str, outstanding: Option<Amount>) -> PaymentStart {
    PaymentStart {
        client: ClientId(id(1)),
        client_name: "Aster".to_owned(),
        invoice: InvoiceId(id(5)),
        invoice_name: "2026-0001".to_owned(),
        currency: currency.to_owned(),
        outstanding,
    }
}

fn started(currency: &str, outstanding: Option<Amount>) -> Model {
    let mut model = Model::default();
    model.receive(Handoff::Payment(start(currency, outstanding)));
    model
}

#[test]
fn a_start_from_an_invoice_selects_the_client_and_one_allocation() {
    let model = started("EUR", Some(money("100.00", "EUR")));
    let recording = model.recording.as_ref().expect("a form");
    let entries = &recording.flow.entries;
    assert_eq!(entries.client, Some(ClientId(id(1))));
    assert_eq!(recording.client_name, "Aster");
    assert_eq!(entries.currency, "EUR");
    let [allocation] = entries.allocations.as_slice() else {
        panic!("one allocation: {}", entries.allocations.len());
    };
    assert_eq!(
        allocation.document,
        DocumentTarget::Invoice(InvoiceId(id(5)))
    );
    assert_eq!(allocation.name, "2026-0001");
    assert_eq!(allocation.document_amount, "100.00");
    assert_eq!(allocation.cash_amount, "");
    assert_eq!((entries.amount.as_str(), entries.rate.as_str()), ("", ""));
    assert!(!model.is_dirty(), "nothing is typed yet");
}

#[test]
fn the_outstanding_is_copied_as_text_or_not_at_all() {
    let exact = "9007199254740993.01";
    let cases = [
        (Some(money(exact, "EUR")), exact),
        (Some(money("100.00", "USD")), ""),
        (None, ""),
    ];
    for (outstanding, expected) in cases {
        let model = started("EUR", outstanding);
        let entries = &model.recording.as_ref().expect("a form").flow.entries;
        assert_eq!(entries.allocations[0].document_amount, expected);
        assert_eq!(entries.allocations[0].cash_amount, "");
        assert_eq!((entries.amount.as_str(), entries.rate.as_str()), ("", ""));
    }
}

#[test]
fn a_start_replaces_what_is_open_and_writes_nothing() {
    let mut stage = Stage::new(Language::En, payments(&[1]));
    stage.sync();
    stage.click("payments.record");
    let typed = stage.model.recording.as_mut().expect("a form");
    typed.flow.entries.notes = "typed".to_owned();
    assert!(stage.model.is_dirty());

    // The abandoned form asked for today too, and takes the first reply.
    for _ in 0..2 {
        stage
            .backend
            .queue("finance_today", Ok::<_, BackendError>(day("2026-03-20")));
    }
    stage.sync();
    stage
        .model
        .receive(Handoff::Payment(start("EUR", Some(money("100.00", "EUR")))));
    stage.sync();

    let entries = &stage.model.recording.as_ref().expect("a form").flow.entries;
    assert_eq!(entries.notes, "");
    assert_eq!(entries.allocations.len(), 1);
    assert!(!entries.on.is_empty(), "today is asked for");
    assert_eq!(stage.asked("record_payment"), 0);
}

#[test]
fn a_new_payment_is_offered_only_from_the_list() {
    let mut stage = Stage::new(Language::En, payments(&[1]));
    stage.sync();
    assert!(stage.model.can_start_new());
    assert_eq!(stage.model.local_search(), None, "CashQuery has no search");

    stage.model.receive(Handoff::New);
    let recording = stage.model.recording.as_ref().expect("a form");
    assert_eq!(recording.flow.entries.client, None);
    assert!(!stage.model.can_start_new(), "a form is open");

    stage.model.discard();
    stage
        .backend
        .queue("payment", Ok::<_, BackendError>(view(payment(1))));
    stage.click_row(1);
    stage.click("payments.open");
    stage.sync();
    assert!(!stage.model.can_start_new(), "a record is shown");
}

#[test]
fn ctrl_n_on_the_route_opens_the_record_form() {
    let mut window = Window::open(Language::En, 1.0, Size::Wide);
    window.show(Route::Payments);
    window.key(egui::Key::N, egui::Modifiers::COMMAND);
    let title = window.tr("payments.record.title");
    assert!(window.texts().contains(&title), "{:?}", window.texts());
}

#[test]
fn the_new_button_names_its_shortcut_in_both_languages() {
    for language in [Language::It, Language::En] {
        let mut stage = Stage::new(language, payments(&[1]));
        stage.sync();
        let name = stage.tr("payments.record");
        let rect = stage
            .nodes()
            .find(|(_, node)| node.label() == Some(name.as_str()))
            .and_then(|(_, node)| node.bounds())
            .expect("the button");
        let at = egui::pos2(
            ((rect.x0 + rect.x1) / 2.0) as f32,
            ((rect.y0 + rect.y1) / 2.0) as f32,
        );
        stage.frame(vec![egui::Event::PointerMoved(at)]);
        for _ in 0..90 {
            stage.frame(Vec::new());
        }
        let hint = keys::hint(Shortcut::New, stage.texts());
        assert!(hint.contains("Ctrl+N"), "{hint}");
        assert!(stage.shows(&hint), "{hint}: {:?}", stage.names());
    }
}

#[test]
fn the_list_stays_inside_the_window_at_both_sizes() {
    for size in [Size::Min, Size::Wide] {
        for language in [Language::It, Language::En] {
            let found = run_scene(Route::Payments, "payments", size, language);
            assert!(found.is_empty(), "{size:?} {language:?}: {found:?}");
        }
    }
}
