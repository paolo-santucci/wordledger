//! The batch previews on the canon grid core (C38 to C42, FR-05, FR-12,
//! FR-14): read-only rows, one Tab stop per grid, states outside the rows.

use eframe::egui::{self, Id, accesskit};
use wl_backend_api::mock::MockBackend;
use wl_backend_api::*;

use super::batch_tests::{id, invoice_row, new_client, preview};
use super::worker::handle;
use crate::acceptance_tests::Window;
use crate::layout_tests::{Size, run_scene};
use crate::shell::Route;
use crate::widgets::grid::view::{header_id, row_id};
use crate::worker::{Command, Event};

const DRAFTS: &str = "batch-drafts";
const EXCLUDED: &str = "batch-excluded";
const PAYMENTS: &str = "batch-payments";

/// The whole window on the batch module, its batch commands answered by the
/// scripted mock.
struct Desk {
    window: Window,
    backend: MockBackend,
    client: ClientId,
    /// The name of the client in its picker.
    choice: String,
}

impl Desk {
    fn open(language: Language, size: Size) -> Self {
        let mut window = Window::open(language, 1.0, size);
        window.show(Route::Batch);
        let backend = MockBackend::new();
        let client = backend
            .create_client(&new_client(), None)
            .expect("a client");
        Self {
            window,
            backend,
            client: client.id,
            choice: format!("Aster · {}", client.code),
        }
    }

    fn frames(&mut self) {
        for _ in 0..4 {
            self.window.frame(Vec::new(), false);
        }
    }

    /// Answers what was asked for until nothing more is.
    fn pump(&mut self) {
        loop {
            self.frames();
            // A request reaches the scripted mock through a job thread: one
            // still under way would be answered by the window's own mock.
            self.window.app.settle_jobs();
            let asked: Vec<_> = self.window.commands.try_iter().collect();
            if asked.is_empty() {
                return;
            }
            for command in asked {
                let Command::Batch(tag, request) = command else {
                    panic!("only batch commands");
                };
                let event = Event::Batch(tag, handle(&self.backend, request));
                self.window.events.send(event).expect("the window listens");
            }
        }
    }

    fn send_key(&mut self, key: egui::Key, modifiers: egui::Modifiers) {
        let event = egui::Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers,
        };
        self.window.frame(vec![event], false);
    }

    /// Presses the control without answering what it asks for.
    fn start(&mut self, name: &str) {
        self.window.tab_to(name);
        self.send_key(egui::Key::Space, egui::Modifiers::NONE);
    }

    fn press_named(&mut self, name: &str) {
        self.start(name);
        self.pump();
    }

    fn press(&mut self, context: &'static str) {
        let name = self.window.tr(context);
        self.press_named(&name);
    }

    fn choose_client(&mut self) {
        self.press("batch.add.client");
        self.press_named(&self.choice.clone());
    }

    fn preview_invoices(&mut self, reply: Result<InvoiceBatchPreview>) {
        self.choose_client();
        self.backend.queue("preview_invoice_batch", reply);
        self.press("batch.preview");
    }

    fn preview_payment(&mut self) {
        self.backend.queue(
            "finance_today",
            Ok::<_, BackendError>(CivilDate::parse("2026-04-10").expect("a date")),
        );
        self.press("batch.tab.payments");
        self.backend.queue(
            "list_invoices",
            Ok::<_, BackendError>(Page {
                rows: vec![invoice_row(1, ClientId(id(1)))],
                next: None,
                total: None,
            }),
        );
        self.press("batch.add.invoice");
        self.press_named("2026-1 · Aster · 120.00 EUR");
        self.backend.queue(
            "preview_payment_batch",
            Ok::<_, BackendError>(PaymentBatchPreview {
                items: vec![(1, BatchItemPlan::Excluded(ExclusionReason::AmountRequired))],
            }),
        );
        self.press("batch.preview");
    }

    fn texts_show(&self, context: &'static str) -> bool {
        let wanted = self.window.tr(context);
        self.window
            .texts()
            .iter()
            .any(|text| text.contains(&wanted))
    }

    fn rows(&self) -> Vec<&accesskit::Node> {
        let nodes = self.window.tree().nodes.iter();
        nodes
            .map(|(_, node)| node)
            .filter(|node| node.role() == accesskit::Role::Row)
            .collect()
    }

    fn rect(&self, id: Id) -> egui::Rect {
        let response = self.window.ctx.read_response(id);
        response.expect("the widget is drawn").rect
    }

    fn header(&self, salt: &str, column: &str) -> egui::Rect {
        self.rect(header_id(salt, &ColumnId::new(column).expect("an id")))
    }

    fn focus(&self) -> Option<Id> {
        self.window.ctx.memory(|memory| memory.focused())
    }

    fn click(&mut self, at: egui::Pos2) {
        for pressed in [true, false] {
            let button = egui::Event::PointerButton {
                pos: at,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: egui::Modifiers::NONE,
            };
            self.window
                .frame(vec![egui::Event::PointerMoved(at), button], false);
        }
        self.frames();
    }

    fn tab_to_grid(&mut self, body: Id) {
        for _ in 0..80 {
            if self.focus() == Some(body) {
                return;
            }
            self.send_key(egui::Key::Tab, egui::Modifiers::NONE);
            self.frames();
        }
        panic!("Tab never reaches the grid");
    }

    /// Header, 36pt rows with names, footer count, no lead column, and a row
    /// that neither click, Space nor Enter selects or opens.
    fn assert_read_only_grid(&mut self, salt: &str, first_column: &str, row: Id) {
        let shown = self.rect(row);
        assert!((shown.height() - 36.0).abs() < 0.5, "{salt}: {shown:?}");
        let header = self.header(salt, first_column);
        assert!(header.bottom() <= shown.top(), "{salt}: header first");
        assert!(
            (header.left() - shown.left()).abs() < 0.5,
            "{salt}: no check column {header:?} {shown:?}"
        );
        let body = Id::new((salt, "body"));
        self.click(shown.center());
        self.tab_to_grid(body);
        for key in [egui::Key::Space, egui::Key::Enter] {
            self.send_key(key, egui::Modifiers::NONE);
            self.frames();
        }
        assert!(
            self.window.commands.try_recv().is_err(),
            "{salt}: a command"
        );
        for node in self.rows() {
            assert_eq!(node.is_selected(), None, "{salt}: no selection");
            assert!(node.label().is_some_and(|name| !name.is_empty()));
        }
        self.send_key(egui::Key::Tab, egui::Modifiers::NONE);
        self.frames();
        assert_ne!(self.focus(), Some(body), "{salt}: one Tab leaves");
        self.send_key(egui::Key::Tab, egui::Modifiers::SHIFT);
        self.frames();
        assert_eq!(self.focus(), Some(body), "{salt}: one Shift+Tab returns");
    }

    fn footer(&self, loaded: u64) -> bool {
        let catalog = crate::i18n::catalog(self.window.language);
        let n = loaded.to_string();
        let wanted = catalog.tr_plural("grid.footer.loaded", loaded, &[("n", &n)]);
        self.window.texts().contains(&wanted)
    }
}

#[test]
fn the_invoice_previews_are_read_only_grids() {
    for language in [Language::It, Language::En] {
        let mut desk = Desk::open(language, Size::Wide);
        let client = desk.client;
        desk.preview_invoices(Ok(preview(client, true)));
        assert_eq!(desk.rows().len(), 2);
        assert!(desk.footer(1), "{:?}", desk.window.texts());
        let draft = row_id(DRAFTS, &(client, "EUR".to_owned()));
        desk.assert_read_only_grid(DRAFTS, "client", draft);
        let excluded = row_id(EXCLUDED, &JobId(id(3)));
        desk.assert_read_only_grid(EXCLUDED, "job", excluded);
    }
}

#[test]
fn the_payment_preview_is_a_read_only_grid() {
    let mut desk = Desk::open(Language::En, Size::Wide);
    desk.preview_payment();
    assert_eq!(desk.rows().len(), 1);
    assert!(desk.footer(1), "{:?}", desk.window.texts());
    desk.assert_read_only_grid(PAYMENTS, "client", row_id(PAYMENTS, &1_u32));
}

#[test]
fn a_loading_preview_has_no_rows() {
    let mut desk = Desk::open(Language::En, Size::Wide);
    desk.choose_client();
    let name = desk.window.tr("batch.preview");
    desk.start(&name);
    desk.frames();
    assert!(desk.texts_show("shell.state.loading"));
    assert!(desk.rows().is_empty());
}

#[test]
fn a_failed_preview_is_an_error_with_retry_and_no_rows() {
    let mut desk = Desk::open(Language::En, Size::Wide);
    desk.preview_invoices(Err(BackendError::Storage));
    assert!(desk.texts_show("shell.state.retry"));
    assert!(!desk.texts_show("shell.state.no_data"), "not an empty list");
    assert!(desk.rows().is_empty());
    let client = desk.client;
    desk.backend.queue(
        "preview_invoice_batch",
        Ok::<_, BackendError>(preview(client, true)),
    );
    desk.press("shell.state.retry");
    assert_eq!(desk.rows().len(), 2, "{:?}", desk.window.texts());
}

#[test]
fn an_empty_preview_says_so_without_a_grid() {
    let mut desk = Desk::open(Language::En, Size::Wide);
    let empty = InvoiceBatchPreview {
        groups: Vec::new(),
        excluded: Vec::new(),
    };
    desk.preview_invoices(Ok(empty));
    assert!(desk.texts_show("shell.state.no_data"));
    assert!(desk.rows().is_empty());
    assert!(!desk.footer(0), "no footer count");
}

#[test]
fn a_long_preview_shows_ten_rows_and_counts_them_all() {
    let mut desk = Desk::open(Language::En, Size::Wide);
    let excluded = (1..=30).map(|n| (JobId(id(n)), ExclusionReason::AlreadyBilled));
    desk.preview_invoices(Ok(InvoiceBatchPreview {
        groups: Vec::new(),
        excluded: excluded.collect(),
    }));
    assert!(desk.footer(30), "{:?}", desk.window.texts());
    let drawn = desk.rows().len();
    assert!((10..=12).contains(&drawn), "{drawn} rows drawn");
}

#[test]
fn the_minimum_window_keeps_the_identifying_column_and_reaches_the_rest() {
    let mut desk = Desk::open(Language::It, Size::Min);
    let client = desk.client;
    desk.preview_invoices(Ok(preview(client, true)));
    let first = desk.header(DRAFTS, "client");
    let window = desk.window.canvas.x;
    assert!(first.right() <= window, "{first:?}");
    let over = egui::pos2(first.center().x, first.center().y);
    for _ in 0..6 {
        let wheel = egui::Event::MouseWheel {
            unit: egui::MouseWheelUnit::Point,
            delta: egui::vec2(-400.0, 0.0),
            modifiers: egui::Modifiers::NONE,
        };
        desk.window
            .frame(vec![egui::Event::PointerMoved(over), wheel], false);
        desk.frames();
    }
    let last = desk.header(DRAFTS, "jobs");
    assert!(last.left() < window - 100.0, "{last:?}");
}

#[test]
fn the_batch_scene_has_no_violation() {
    for size in [Size::Min, Size::Wide] {
        for language in [Language::It, Language::En] {
            let found = run_scene(Route::Batch, "batch", size, language);
            assert!(found.is_empty(), "{size:?} {language:?}: {found:?}");
        }
    }
}

#[test]
fn the_module_uses_neither_the_legacy_grid_nor_positional_intents() {
    let sources = concat!(
        include_str!("model.rs"),
        include_str!("view.rs"),
        include_str!("tables.rs")
    );
    for banned in [
        "grid::legacy",
        "grid::show",
        "selected: Option<usize>",
        "Select(usize)",
        "Open(usize)",
        "Edit(usize)",
        "Intent::Open(index)",
    ] {
        assert!(!sources.contains(banned), "{banned}");
    }
}
