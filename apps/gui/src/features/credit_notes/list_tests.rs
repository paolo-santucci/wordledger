//! The credit notes list over the core grid (C38 to C40, C42), the start from
//! an invoice (FR-40) and the shortcut hooks of the route (FR-18, FR-26).

use eframe::egui::{self, accesskit};
use wl_backend_api::mock::MockBackend;
use wl_backend_api::*;

use super::credit_notes_tests::{id, invoice, row, totals};
use super::model::{Intent, Model};
use super::worker::handle;
use crate::acceptance_tests::{Size, Window};
use crate::features::handoff::{CreditStart, Handoff};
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
    shapes: Vec<egui::epaint::ClippedShape>,
}

fn note(n: u8) -> CreditNoteRow {
    row(n, &format!("CN-{n:04}"), DocumentStatus::Issued)
}

fn notes(numbers: &[u8]) -> Vec<CreditNoteRow> {
    numbers.iter().map(|n| note(*n)).collect()
}

fn key(n: u8) -> CreditNoteId {
    CreditNoteId(id(n))
}

fn page(rows: Vec<CreditNoteRow>, next: Option<&str>) -> Result<Page<CreditNoteRow>> {
    Ok(Page {
        rows,
        next: next.map(|cursor| Cursor(cursor.to_owned())),
        total: None,
    })
}

impl Stage {
    fn new(language: Language, numbers: &[u8]) -> Self {
        let stage = Self::unanswered(language);
        stage.queue(page(notes(numbers), None));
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
            shapes: Vec::new(),
        }
    }

    fn queue(&self, reply: Result<Page<CreditNoteRow>>) {
        self.backend.queue("list_credit_notes", reply);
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
        self.shapes = output.shapes;
    }

    /// Long enough for a scroll to come to rest.
    fn settle(&mut self) {
        for _ in 0..40 {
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
                let Command::CreditNotes(tag, request) = command else {
                    panic!("only credit note commands");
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

    fn shows(&self, context: &'static str) -> bool {
        let text = self.tr(context);
        self.names().iter().any(|found| found.contains(&text))
    }

    fn focused(&self) -> String {
        let tree = self.tree.as_ref().expect("a tree");
        let found = tree.nodes.iter().find(|(node, _)| *node == tree.focus);
        found
            .and_then(|(_, node)| node.label())
            .unwrap_or_default()
            .to_owned()
    }

    fn button(&self, context: &'static str) -> Option<&accesskit::Node> {
        let name = self.tr(context);
        self.nodes().map(|(_, node)| node).find(|node| {
            node.role() == accesskit::Role::Button && node.label() == Some(name.as_str())
        })
    }

    /// Whether the button with this name is there and can be used.
    fn enabled(&self, context: &'static str) -> Option<bool> {
        self.button(context).map(|node| !node.is_disabled())
    }

    fn row(&self, n: u8) -> Option<egui::Rect> {
        let found = self.ctx.read_response(row_id("credit_notes", &key(n)));
        found.map(|response| response.rect)
    }

    fn click_at(&mut self, at: egui::Pos2) {
        let button = |pressed| egui::Event::PointerButton {
            pos: at,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        self.frame(vec![egui::Event::PointerMoved(at), button(true)]);
        self.frame(vec![button(false)]);
        // Few frames, so that two clicks still make a double click.
        self.frame(Vec::new());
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

    fn selected(&self) -> Vec<CreditNoteId> {
        self.model.grid.selection().ids().copied().collect()
    }

    /// Whether the last frame painted a focus stroke on this rectangle.
    fn outlined(&self, row: egui::Rect) -> bool {
        let wanted = crate::widgets::palette::focus(self.ctx.style().visuals.dark_mode);
        self.shapes.iter().any(|clipped| {
            matches!(&clipped.shape, egui::Shape::Rect(found)
                if found.stroke.width >= 2.0
                    && found.stroke.color == wanted
                    && row.expand(3.0).contains_rect(found.rect)
                    && found.rect.expand(3.0).contains_rect(row))
        })
    }

    fn reload(&mut self, numbers: &[u8]) {
        self.model.invalidate();
        self.queue(page(notes(numbers), None));
        self.sync();
    }

    fn asked(&self, method: &str) -> usize {
        let calls = self.backend.calls();
        calls.iter().filter(|call| call.method == method).count()
    }

    fn footer(&self, loaded: u64) -> bool {
        let n = loaded.to_string();
        let text = self
            .texts()
            .tr_plural("grid.footer.loaded", loaded, &[("n", &n)]);
        self.names().contains(&text)
    }

    /// The reads an opened credit note asks for.
    fn readable(&self, n: u8) {
        let found = note(n);
        let view = CreditNoteView {
            row: found,
            code: format!("R-{n}"),
            number: Some(format!("CN-{n:04}")),
            scope: CreditScopeView::Lines,
            lines: Vec::new(),
            totals: totals(),
            base_total: None,
            rate: None,
            reduction_settlement: None,
            refunds: Vec::new(),
            void: None,
            void_blockers: Vec::new(),
            original: None,
        };
        self.backend
            .queue("credit_note", Ok::<_, BackendError>(view));
        self.backend.queue(
            "invoice",
            Ok::<_, BackendError>(invoice("300.00", "700.00")),
        );
    }
}

#[test]
fn the_list_is_the_core_grid_and_a_click_selects_by_id_without_opening() {
    let mut stage = Stage::new(Language::En, &[1, 2]);
    stage.sync();

    for context in [
        "credit_notes.column.credit_note",
        "credit_notes.field.client",
        "credit_notes.field.status",
    ] {
        assert!(stage.shows(context), "{context}");
    }
    assert_eq!(stage.row(1).expect("a row").height(), 36.0);
    assert!(stage.footer(2), "{:?}", stage.names());
    assert!(!stage.shows("shell.grid.loaded"), "no legacy header");
    assert_eq!(stage.enabled("credit_notes.open"), Some(false));

    stage.click_row(2);

    assert_eq!(stage.selected(), [key(2)]);
    assert_eq!(stage.enabled("credit_notes.open"), Some(true));
    assert!(stage.model.shown.is_none(), "a click does not open");
    let marked = stage
        .nodes()
        .filter(|(_, node)| node.is_selected() == Some(true));
    assert_eq!(marked.count(), 1);
}

#[test]
fn a_refresh_keeps_the_selection_by_id_and_drops_it_with_the_record() {
    let mut stage = Stage::new(Language::En, &[1, 2]);
    stage.sync();
    stage.click_row(2);

    stage.reload(&[2, 1]);
    assert_eq!(stage.selected(), [key(2)]);
    assert_eq!(stage.enabled("credit_notes.open"), Some(true));

    stage.reload(&[1, 3]);
    assert_eq!(stage.selected(), []);
    assert_eq!(stage.model.grid.cursor(), None);
    assert_eq!(stage.enabled("credit_notes.open"), Some(false));
}

#[test]
fn the_grid_is_one_named_tab_stop_with_an_outlined_cursor() {
    let mut stage = Stage::new(Language::En, &[1, 2, 3]);
    stage.sync();
    stage.click_row(1);
    let title = stage.tr("credit_notes.title");
    assert_eq!(stage.focused(), title, "the row area");

    for (pressed, n) in [
        (egui::Key::ArrowDown, 2),
        (egui::Key::End, 3),
        (egui::Key::Home, 1),
    ] {
        stage.press(pressed);
        assert_eq!(stage.model.grid.cursor(), Some(&key(n)));
        assert!(stage.outlined(stage.row(n).expect("a row")), "{pressed:?}");
    }

    stage.press(egui::Key::Tab);
    assert_ne!(stage.focused(), title, "left in one press");
}

#[test]
fn enter_on_the_cursor_row_and_a_double_click_open_the_credit_note() {
    let mut stage = Stage::new(Language::En, &[1, 2]);
    stage.sync();
    stage.click_row(1);
    stage.press(egui::Key::ArrowDown);
    stage.readable(2);
    stage.press(egui::Key::Enter);
    stage.sync();
    assert_eq!(stage.model.shown, Some(key(2)));

    let mut stage = Stage::new(Language::En, &[1, 2]);
    stage.sync();
    stage.readable(2);
    let at = stage.row(2).expect("a row").center();
    stage.click_at(at);
    stage.click_at(at);
    stage.sync();
    assert_eq!(stage.model.shown, Some(key(2)));
}

#[test]
fn loading_empty_no_match_and_failures_are_distinct() {
    let mut stage = Stage::unanswered(Language::En);
    stage.settle();
    let spinners = stage
        .nodes()
        .filter(|(_, node)| node.role() == accesskit::Role::ProgressIndicator);
    assert_eq!(spinners.count(), 1);
    assert!(stage.shows("shell.state.loading"));
    assert!(!stage.shows("credit_notes.column.credit_note"));

    let mut stage = Stage::new(Language::En, &[]);
    stage.sync();
    assert!(stage.shows("shell.state.no_data"));
    assert!(!stage.shows("credit_notes.column.credit_note"));
    assert!(!stage.footer(0));
    assert!(stage.button("invoices.filter.clear").is_none());

    stage.queue(page(Vec::new(), None));
    stage.click("credit_notes.status.void");
    stage.sync();
    assert!(stage.shows("shell.state.no_matches"));
    assert!(!stage.shows("shell.state.no_data"));
    stage.queue(page(notes(&[1]), None));
    stage.click("invoices.filter.clear");
    stage.sync();
    assert_eq!(stage.model.status, None);
    assert!(stage.row(1).is_some());

    let mut stage = Stage::unanswered(Language::En);
    stage.queue(Err(BackendError::Busy));
    stage.sync();
    assert!(stage.shows("failure.busy"));
    assert!(stage.button("shell.state.retry").is_some());
    assert!(!stage.shows("shell.state.no_data"));
}

#[test]
fn a_failed_later_page_keeps_the_rows_and_the_selection_under_the_error() {
    let mut stage = Stage::unanswered(Language::En);
    stage.queue(page(notes(&[1, 2]), Some("page-2")));
    stage.sync();
    stage.click_row(2);
    stage.queue(Err(BackendError::Busy));
    stage.click("grid.footer.more");
    stage.sync();

    assert!(stage.shows("failure.busy"));
    assert!(stage.button("shell.state.retry").is_some());
    assert!(stage.row(1).is_some());
    assert_eq!(stage.selected(), [key(2)]);
    assert_eq!(stage.model.grid.cursor(), Some(&key(2)));
}

#[test]
fn back_restores_the_selection_and_the_scroll_and_forgets_a_removed_record() {
    let numbers: Vec<u8> = (1..=60).collect();
    let mut stage = Stage::new(Language::En, &numbers);
    stage.sync();
    stage.click_row(1);
    stage.press(egui::Key::End);
    let last = stage.row(60).expect("scrolled to the last row");
    stage.readable(60);
    stage.press(egui::Key::Enter);
    stage.sync();
    assert!(stage.model.shown.is_some());

    stage.click("credit_notes.back");
    stage.sync();
    assert_eq!(stage.selected(), [key(60)]);
    assert_eq!(stage.row(60), Some(last), "same scroll offset");

    stage.readable(60);
    stage.click("credit_notes.open");
    stage.sync();
    stage.model.invalidate();
    stage.readable(60);
    stage.queue(page(notes(&numbers[..59]), None));
    stage.sync();
    stage.click("credit_notes.back");
    stage.sync();
    assert_eq!(stage.selected(), []);
    assert_eq!(stage.model.grid.cursor(), None);
    assert!(stage.model.list.failure().is_none());
    assert_eq!(stage.asked("list_credit_notes"), 2);
}

#[test]
fn the_header_offers_no_sort() {
    let mut stage = Stage::new(Language::En, &[1]);
    stage.sync();
    let names = stage.names().join("|").to_lowercase();
    assert!(!names.contains("sort"), "{names}");
}

fn start() -> Handoff {
    Handoff::CreditNote(CreditStart {
        invoice: InvoiceId(id(5)),
    })
}

#[test]
fn a_start_from_an_invoice_reads_it_into_a_new_draft() {
    let mut stage = Stage::new(Language::En, &[1]);
    stage.sync();
    stage.model.receive(start());
    let editor = stage.model.editor.as_ref().expect("an editor");
    assert_eq!(editor.entries.invoice, Some(InvoiceId(id(5))));
    assert!(editor.note.is_none());
    assert!(!stage.model.is_dirty(), "nothing is typed yet");

    stage.backend.queue(
        "invoice",
        Ok::<_, BackendError>(invoice("300.00", "700.00")),
    );
    stage.sync();
    assert_eq!(stage.asked("invoice"), 1);
    assert!(stage.shows("credit_notes.field.invoice"));
    assert_eq!(stage.asked("create_credit_note_draft"), 0);
    assert_eq!(stage.asked("issue_credit_note"), 0);
}

#[test]
fn a_refused_invoice_load_shows_the_error_over_an_empty_editor() {
    let mut stage = Stage::unanswered(Language::En);
    stage.model.receive(start());
    stage
        .backend
        .queue("invoice", Err::<InvoiceDetail, _>(BackendError::Busy));
    stage.sync();

    assert!(stage.shows("failure.busy"));
    assert!(stage.button("shell.state.retry").is_some());
    assert!(!stage.shows("shell.state.loading"), "nothing is on its way");
    assert!(!stage.shows("credit_notes.field.invoice_total"));
    assert!(stage.model.editor_invoice().is_none());
    assert_eq!(stage.asked("issue_credit_note"), 0);
}

#[test]
fn a_new_draft_is_started_only_from_the_idle_list() {
    let mut stage = Stage::new(Language::En, &[1]);
    stage.sync();
    assert!(stage.model.can_start_new());
    assert_eq!(
        stage.model.local_search(),
        None,
        "CreditNoteQuery has no search"
    );

    stage.model.receive(Handoff::New);
    let editor = stage.model.editor.as_ref().expect("an editor");
    assert_eq!(editor.entries.invoice, None);
    assert!(!stage.model.can_start_new(), "the editor is open");

    stage.model.discard();
    stage.readable(1);
    stage.model.act(
        Intent::Open(key(1)),
        &mut Context::new(Language::En, &mut stage.tags, &mut stage.commands),
    );
    stage.sync();
    assert!(!stage.model.can_start_new(), "a record is shown");
    stage.model.act(
        Intent::Void,
        &mut Context::new(Language::En, &mut stage.tags, &mut stage.commands),
    );
    assert!(!stage.model.can_start_new(), "under review");
}

#[test]
fn ctrl_n_on_the_route_opens_a_new_draft() {
    let mut window = Window::open(Language::En, 1.0, Size::Wide);
    window.show(Route::CreditNotes);
    window.key(egui::Key::N, egui::Modifiers::COMMAND);
    let title = window.tr("credit_notes.draft.new_title");
    assert!(window.texts().contains(&title), "{:?}", window.texts());
}

#[test]
fn the_new_button_names_its_shortcut_in_both_languages() {
    for language in [Language::It, Language::En] {
        let mut stage = Stage::new(language, &[1]);
        stage.sync();
        let rect = stage
            .button("credit_notes.new")
            .and_then(accesskit::Node::bounds)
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
        let shown = stage.names().contains(&hint);
        assert!(shown, "{hint}: {:?}", stage.names());
    }
}

#[test]
fn the_list_stays_inside_the_window_at_both_sizes() {
    for size in [Size::Min, Size::Wide] {
        for language in [Language::It, Language::En] {
            let found = run_scene(Route::CreditNotes, "credit notes", size, language);
            assert!(found.is_empty(), "{size:?} {language:?}: {found:?}");
        }
    }
}
