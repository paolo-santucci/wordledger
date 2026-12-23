//! The V43 guard and the route stack.

use eframe::egui;
use wl_backend_api::{
    BackendError, ClientId, CreditNoteRow, DocumentStatus, DocumentType, Language, RecordId,
    RecordKind, RecordRef,
};

use super::guard::Subject;
use super::records::{self, Dirty, Modules};
use super::routes::Group;
use super::{Guard, Leave, Route, Routes, Shell, Tags, lost_by, page_shortcuts, strip};
use crate::acceptance_tests::Window;
use crate::features::documents::Ask;
use crate::features::handoff::Handoff;
use crate::features::refunds::RefundStart;
use crate::features::{Context, Feature, RecordHost};
use crate::forms::draft::Draft;
use crate::forms::records::{DraftId, OpenRecords, RecordSummary};
use crate::i18n::catalog;
use crate::layout_tests::harness::Size;
use crate::worker::Command;

struct Form {
    draft: Draft<String>,
    writes: usize,
    closed: bool,
}

impl Form {
    fn dirty() -> Self {
        let mut draft = Draft::new(String::new());
        draft.value_mut().push('x');
        Self {
            draft,
            writes: 0,
            closed: false,
        }
    }
}

impl Feature for Form {
    fn show(&mut self, _: &mut egui::Ui, _: &mut Context) {}
    fn invalidate(&mut self) {}
    fn is_dirty(&self) -> bool {
        self.draft.is_dirty()
    }
    fn is_saving(&self) -> bool {
        self.draft.is_saving()
    }
    fn save(&mut self, _: &mut Context) {
        if self.draft.submit(|value| Ok(value.clone())).is_some() {
            self.writes += 1;
        }
    }
    fn discard(&mut self) {
        self.draft.discard();
    }
    fn close_editor(&mut self) {
        self.closed = true;
    }
}

struct Screen {
    ctx: egui::Context,
    guard: Guard,
    form: Form,
    /// The accessibility tree of the last frame.
    tree: Option<egui::accesskit::TreeUpdate>,
}

impl Screen {
    fn guarding(leave: Leave) -> Self {
        let mut guard = Guard::default();
        assert_eq!(guard.request(leave, true), None);
        let mut screen = Self {
            ctx: egui::Context::default(),
            guard,
            form: Form::dirty(),
            tree: None,
        };
        screen.ctx.enable_accesskit();
        // The modal is measured, then focused.
        screen.frame(None);
        screen.frame(None);
        screen
    }

    fn frame(&mut self, key: Option<egui::Key>) -> Option<Leave> {
        let events = key
            .map(|key| egui::Event::Key {
                key,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::default(),
            })
            .into_iter()
            .collect();
        let input = egui::RawInput {
            events,
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(900.0, 640.0),
            )),
            ..Default::default()
        };
        let (mut tags, mut commands) = (Tags::default(), Vec::<Command>::new());
        let mut left = None;
        let output = self.ctx.run(input, |ctx| {
            let mut cx = Context::new(Language::En, &mut tags, &mut commands);
            left = self.guard.show(ctx, &mut self.form, &mut cx);
        });
        self.tree = output.platform_output.accesskit_update;
        left
    }

    /// Activates the control reached by `tabs` Tab presses from the default.
    fn choose(&mut self, tabs: usize, key: egui::Key) -> Option<Leave> {
        for _ in 0..tabs {
            self.frame(Some(egui::Key::Tab));
            self.frame(None);
        }
        self.frame(Some(key))
    }
}

/// The three answers in Tab order.
const ANSWERS: [&str; 3] = [
    "shell.unsaved.keep",
    "shell.unsaved.discard",
    "shell.unsaved.save",
];

impl Screen {
    /// Ids, labels and bounds, in the order of the accessibility tree.
    fn nodes(&self) -> Vec<(egui::accesskit::NodeId, String, f64)> {
        let tree = self.tree.as_ref().expect("a tree");
        let mut nodes = Vec::new();
        let mut next = vec![tree.tree.as_ref().map_or(tree.focus, |t| t.root)];
        while let Some(id) = next.pop() {
            let Some((_, node)) = tree.nodes.iter().find(|(other, _)| *other == id) else {
                continue;
            };
            let left = node.bounds().map_or(0.0, |bounds| bounds.x0);
            nodes.push((id, node.label().unwrap_or_default().to_owned(), left));
            next.extend(node.children().iter().rev());
        }
        nodes
    }

    fn focused(&self) -> String {
        let focus = self.tree.as_ref().expect("a tree").focus;
        let found = self.nodes().into_iter().find(|(id, ..)| *id == focus);
        found.map(|(_, label, _)| label).unwrap_or_default()
    }

    fn tab(&mut self, times: usize) {
        for _ in 0..times {
            self.frame(Some(egui::Key::Tab));
            self.frame(None);
        }
    }
}

fn answers() -> [String; 3] {
    ANSWERS.map(|key| catalog(Language::En).tr(key).to_owned())
}

#[test]
fn fr_29_v43_reads_save_discard_keep_and_tabs_keep_discard_save() {
    let mut screen = Screen::guarding(Leave::Back);
    let [keep, discard, save] = answers();
    let listed: Vec<_> = screen
        .nodes()
        .into_iter()
        .filter(|(_, label, _)| [&keep, &discard, &save].contains(&label))
        .collect();
    let order: Vec<&String> = listed.iter().map(|(_, label, _)| label).collect();
    assert_eq!(order, [&keep, &discard, &save]);
    let lefts: Vec<f64> = listed.iter().map(|&(.., left)| left).collect();
    assert!(lefts[2] < lefts[1] && lefts[1] < lefts[0], "{lefts:?}");
    for expected in [&keep, &discard, &save] {
        assert_eq!(&screen.focused(), expected);
        screen.tab(1);
    }
}

#[test]
fn fr_29_enter_never_discards_or_saves() {
    for tabs in [1, 2] {
        let mut screen = Screen::guarding(Leave::Back);
        assert_eq!(screen.choose(tabs, egui::Key::Enter), None);
        screen.frame(None);
        assert!(screen.guard.is_open(), "{tabs}");
        assert!(screen.form.is_dirty());
        assert_eq!(screen.form.writes, 0);
    }
}

#[test]
fn fr_29_space_activates_each_answer_and_escape_keeps() {
    for (tabs, key, writes, dirty) in [
        (0, egui::Key::Space, 0, true),
        (1, egui::Key::Space, 0, false),
        (2, egui::Key::Space, 1, true),
        (1, egui::Key::Escape, 0, true),
    ] {
        let mut screen = Screen::guarding(Leave::Back);
        let left = screen.choose(tabs, key);
        assert_eq!(left.is_some(), !dirty, "{tabs} {key:?}");
        assert_eq!(screen.form.writes, writes, "{tabs} {key:?}");
        assert_eq!(screen.form.is_dirty(), dirty, "{tabs} {key:?}");
        assert_eq!(screen.guard.is_open(), writes == 1, "{tabs} {key:?}");
    }
}

const LEAVES: [Leave; 6] = [
    Leave::To(Route::Jobs),
    Leave::Back,
    Leave::Editor,
    Leave::Close,
    Leave::Retry,
    Leave::Restore,
];

#[test]
fn a_dirty_form_asks_before_any_way_out_and_focuses_keep_editing() {
    for leave in LEAVES {
        let mut screen = Screen::guarding(leave);
        assert!(screen.guard.is_open());
        assert_eq!(screen.choose(0, egui::Key::Enter), None, "{leave:?}");
        assert!(!screen.guard.is_open());
        assert!(screen.form.is_dirty());
        assert_eq!(screen.form.writes, 0);
    }
}

#[test]
fn a_clean_form_is_left_without_a_question() {
    for leave in LEAVES {
        let mut guard = Guard::default();
        assert_eq!(guard.request(leave, false), Some(leave));
        assert!(!guard.is_open());
    }
}

#[test]
fn a_stored_payment_drops_the_invoices_and_jobs_that_were_read() {
    use crate::features::payments::worker::Reply;
    use crate::worker::Event;
    use wl_backend_api::{Page, PaymentId, RecordId};

    let (commands, _sent) = std::sync::mpsc::channel();
    let (_events, received) = std::sync::mpsc::channel();
    let mut app = crate::app::App::headless(&egui::Context::default(), commands, received);
    let mut tags = Tags::default();
    let empty = || Page {
        rows: Vec::new(),
        next: None,
        total: None,
    };
    let features = &mut app.shell.features;
    let tag = features.invoices.list.refresh(&mut tags, "invoices", false);
    features.invoices.list.accept(tag, Ok(empty()));
    let tag = features.jobs.list.refresh(&mut tags, "jobs", false);
    features.jobs.list.accept(
        tag,
        Ok(Page {
            rows: Vec::new(),
            next: None,
            total: None,
        }),
    );
    assert!(!features.invoices.list.needs_load() && !features.jobs.list.needs_load());

    let stored = Reply::Saved(PaymentId(RecordId::from_bytes([4; 16])));
    app.apply(Event::Payments(tags.next("payments_commit"), Ok(stored)));
    assert!(app.shell.features.invoices.list.needs_load());
    assert!(app.shell.features.jobs.list.needs_load());
}

#[test]
fn credit_notes_refresh_with_the_invoices_and_payments_they_change() {
    use crate::features::credit_notes::worker::Reply;
    use crate::features::payments::worker::Reply as Paid;
    use crate::worker::Event;
    use wl_backend_api::{CreditNoteId, Page, PaymentId, RecordId};

    fn empty<T>() -> Page<T> {
        Page {
            rows: Vec::new(),
            next: None,
            total: None,
        }
    }

    let (commands, _sent) = std::sync::mpsc::channel();
    let (_events, received) = std::sync::mpsc::channel();
    let mut app = crate::app::App::headless(&egui::Context::default(), commands, received);
    let mut tags = Tags::default();
    let features = &mut app.shell.features;
    let tag = features.invoices.list.refresh(&mut tags, "invoices", false);
    features.invoices.list.accept(tag, Ok(empty()));
    let tag = features.payments.list.refresh(&mut tags, "payments", false);
    features.payments.list.accept(tag, Ok(empty()));
    let tag = features
        .credit_notes
        .list
        .refresh(&mut tags, "notes", false);
    features.credit_notes.list.accept(tag, Ok(empty()));

    let written = Reply::Saved(CreditNoteId(RecordId::from_bytes([6; 16])), 1);
    app.apply(Event::CreditNotes(
        tags.next("credit_notes_commit"),
        Ok(written),
    ));
    assert!(app.shell.features.invoices.list.needs_load());
    assert!(app.shell.features.payments.list.needs_load());

    let stored = Paid::Saved(PaymentId(RecordId::from_bytes([4; 16])));
    app.apply(Event::Payments(tags.next("payments_commit"), Ok(stored)));
    assert!(app.shell.features.credit_notes.list.needs_load());
}

#[test]
fn a_stored_refund_drops_the_credit_notes_and_invoices_that_were_read() {
    use crate::features::refunds::worker::Reply;
    use crate::worker::Event;
    use wl_backend_api::{Page, RecordId, RefundId};

    let (commands, _sent) = std::sync::mpsc::channel();
    let (_events, received) = std::sync::mpsc::channel();
    let mut app = crate::app::App::headless(&egui::Context::default(), commands, received);
    let mut tags = Tags::default();
    let features = &mut app.shell.features;
    let tag = features.invoices.list.refresh(&mut tags, "invoices", false);
    features.invoices.list.accept(
        tag,
        Ok(Page {
            rows: Vec::new(),
            next: None,
            total: None,
        }),
    );
    let tag = features
        .credit_notes
        .list
        .refresh(&mut tags, "notes", false);
    features.credit_notes.list.accept(
        tag,
        Ok(Page {
            rows: Vec::new(),
            next: None,
            total: None,
        }),
    );
    assert!(!features.invoices.list.needs_load() && !features.credit_notes.list.needs_load());

    let stored = Reply::Saved(RefundId(RecordId::from_bytes([4; 16])));
    app.apply(Event::Refunds(tags.next("refunds_commit"), Ok(stored)));
    assert!(app.shell.features.invoices.list.needs_load());
    assert!(app.shell.features.credit_notes.list.needs_load());
}

#[test]
fn a_stored_payment_drops_the_account_report_that_was_read() {
    use crate::features::payments::worker::Reply as Paid;
    use crate::messages::Failure;
    use crate::worker::Event;
    use wl_backend_api::{PaymentId, RecordId};

    let (commands, _sent) = std::sync::mpsc::channel();
    let (_events, received) = std::sync::mpsc::channel();
    let mut app = crate::app::App::headless(&egui::Context::default(), commands, received);
    let mut tags = Tags::default();
    let features = &mut app.shell.features;
    let tag = features
        .accounts
        .summary
        .reply
        .begin(&mut tags, "accounts_summary");
    app.apply(Event::Accounts(tag, Err(Failure::BackendUnavailable)));
    assert!(!app.shell.features.accounts.summary.reply.needs_load());

    let stored = Paid::Saved(PaymentId(RecordId::from_bytes([4; 16])));
    app.apply(Event::Payments(tags.next("payments_commit"), Ok(stored)));
    assert!(app.shell.features.accounts.summary.reply.needs_load());
}

#[test]
fn a_rate_or_base_currency_write_has_the_reports_read_again() {
    use crate::features::rates::worker::Reply as Rate;
    use crate::features::settings::base_currency::Reply as Base;
    use crate::messages::Failure;
    use crate::worker::{Event, Tags};

    let (commands, _sent) = std::sync::mpsc::channel();
    let (_events, received) = std::sync::mpsc::channel();
    let mut app = crate::app::App::headless(&egui::Context::default(), commands, received);
    let mut tags = Tags::default();
    let writes = [
        Event::Rates(tags.next("rates_write"), Ok(Rate::Saved)),
        Event::BaseCurrency(tags.next("base_currency_write"), Ok(Base::Changed)),
    ];
    for write in writes {
        let summary = &mut app.shell.features.accounts.summary.reply;
        let tag = summary.begin(&mut tags, "accounts_summary");
        app.apply(Event::Accounts(tag, Err(Failure::BackendUnavailable)));
        assert!(!app.shell.features.accounts.summary.reply.needs_load());

        app.apply(write);
        assert!(app.shell.features.accounts.summary.reply.needs_load());
    }
}

// --- TASK-11: feature hooks, hand-off through the guard and page shortcuts ---

/// A module that overrides nothing.
struct Plain;

impl Feature for Plain {
    fn show(&mut self, _: &mut egui::Ui, _: &mut Context) {}
    fn invalidate(&mut self) {}
}

#[test]
fn a_module_without_hooks_starts_and_searches_nothing() {
    assert!(!Plain.can_start_new());
    assert_eq!(Plain.local_search(), None);
    assert!(!Plain.escape());
}

#[cfg(debug_assertions)]
#[test]
#[should_panic(expected = "Plain")]
fn an_unexpected_hand_off_names_the_module() {
    Plain.receive(Handoff::New);
}

fn refund_start() -> RefundStart {
    let reference = |kind, n| RecordRef {
        kind,
        id: RecordId::from_bytes([n; 16]),
        code: None,
        number: Some(format!("N-{n}")),
    };
    let client = ClientId(RecordId::from_bytes([1; 16]));
    RefundStart {
        client,
        client_name: "Aster".to_owned(),
        note: CreditNoteRow {
            id: reference(RecordKind::CreditNote, 6),
            invoice: reference(RecordKind::Invoice, 5),
            client,
            status: DocumentStatus::Issued,
            issue_on: None,
            total: None,
            reduction: None,
            refundable: None,
            unrefunded: None,
            revision: 1,
        },
    }
}

fn preview_ask() -> Ask {
    Ask::Preview {
        record: RecordRef {
            kind: RecordKind::Invoice,
            id: RecordId::from_bytes([5; 16]),
            code: None,
            number: None,
        },
        doc_type: DocumentType::Invoice,
        language: Language::En,
    }
}

/// Asks as a view does: the hand-off is held, then the route is left for.
fn ask_to_start(window: &mut Window, route: Route, handoff: Handoff) {
    let leave = window.app.shell.hold(route, handoff);
    window.app.leave(leave);
    window.app.hand_over();
    window.settle();
}

#[test]
fn a_start_is_delivered_once_to_its_module() {
    let mut window = Window::open(Language::En, 1.0, Size::Wide);
    ask_to_start(&mut window, Route::Refunds, Handoff::Refund(refund_start()));
    assert_eq!(window.app.shell.routes.current(), Route::Refunds);
    assert!(window.app.shell.features.refunds.recording.is_some());

    window.app.shell.features.refunds.recording = None;
    window.app.hand_over();
    assert!(window.app.shell.features.refunds.recording.is_none());
}

/// A refund form with something typed in it, on its own route.
fn dirty_refund() -> Window {
    let mut window = Window::open(Language::En, 1.0, Size::Wide);
    ask_to_start(&mut window, Route::Refunds, Handoff::Refund(refund_start()));
    let name = window.required("refunds.field.amount");
    window.enter(&name, "400");
    assert!(window.app.shell.features.refunds.is_dirty());
    window
}

#[test]
fn keep_editing_drops_the_hand_off_and_changes_nothing() {
    let mut window = dirty_refund();
    ask_to_start(&mut window, Route::Refunds, Handoff::Refund(refund_start()));
    assert!(window.app.shell.modal_open(), "V43 asks first");
    window.press("shell.unsaved.keep");
    assert!(!window.app.shell.modal_open());
    assert!(window.app.shell.features.refunds.is_dirty());

    window.app.shell.features.refunds.recording = None;
    window.app.hand_over();
    assert!(window.app.shell.features.refunds.recording.is_none());
}

#[test]
fn a_request_while_v43_is_open_is_refused_and_discard_delivers_the_first() {
    let mut window = dirty_refund();
    ask_to_start(&mut window, Route::Refunds, Handoff::Refund(refund_start()));
    ask_to_start(
        &mut window,
        Route::Documents,
        Handoff::Document(preview_ask()),
    );
    assert!(window.app.shell.modal_open());
    assert_eq!(window.app.shell.routes.current(), Route::Refunds);

    window.press("shell.unsaved.discard");
    assert_eq!(window.app.shell.routes.current(), Route::Refunds);
    assert!(window.app.shell.features.refunds.recording.is_some());
    assert!(!window.app.shell.features.refunds.is_dirty());
}

#[test]
fn a_dirty_form_in_another_module_is_asked_about_before_a_start() {
    let mut window = dirty_refund();
    ask_to_start(
        &mut window,
        Route::Documents,
        Handoff::Document(preview_ask()),
    );
    assert!(window.app.shell.modal_open());
    window.press("shell.unsaved.discard");
    assert_eq!(window.app.shell.routes.current(), Route::Documents);
    assert!(!window.texts().contains(&window.tr("documents.nothing")));
}

#[test]
fn a_module_that_keeps_records_starts_another_without_a_question() {
    let (mut jobs, _) = three_job_editors();
    for current in [Route::Jobs, Route::Clients] {
        assert!(lost_by(&mut jobs, Leave::Start(Route::Jobs), current).is_empty());
    }
    assert_eq!(
        lost_by(&mut jobs, Leave::To(Route::Home), Route::Jobs).len(),
        3
    );
}

#[test]
fn a_later_start_of_the_same_frame_replaces_the_earlier() {
    let (mut tags, mut commands) = (Tags::default(), Vec::new());
    let mut cx = Context::new(Language::En, &mut tags, &mut commands);
    cx.start(Route::Refunds, Handoff::Refund(refund_start()));
    cx.start(Route::Documents, Handoff::Document(preview_ask()));
    assert_eq!(cx.requested(), Some(Leave::Start(Route::Documents)));
    assert!(matches!(cx.take_handoff(), Some(Handoff::Document(_))));
    assert!(cx.take_handoff().is_none());

    cx.start(Route::Documents, Handoff::Document(preview_ask()));
    cx.navigate(Route::Clients);
    assert!(cx.take_handoff().is_none());
}

#[test]
fn a_preview_asked_by_an_invoice_opens_in_documents() {
    let mut window = Window::open(Language::En, 1.0, Size::Wide);
    window.world.finance.invoice = Some(DocumentStatus::Draft);
    window.show(Route::Invoices);
    window.open_row("2026-0001");
    window.press("documents.record.preview");
    assert_eq!(window.app.shell.routes.current(), Route::Documents);
    assert!(!window.texts().contains(&window.tr("documents.nothing")));
}

#[test]
fn a_preview_asked_by_a_credit_note_opens_in_documents() {
    let mut window = Window::open(Language::En, 1.0, Size::Wide);
    window.world.finance.invoice = Some(DocumentStatus::Issued);
    window.show(Route::CreditNotes);
    window.press("credit_notes.new");
    window.press("credit_notes.invoice.choose");
    window.press_named("2026-0001 · Aster");
    window.press("credit_notes.review");
    window.press("credit_notes.review.plan");
    window.press("documents.record.preview");
    assert_eq!(window.app.shell.routes.current(), Route::Documents);
    assert!(!window.texts().contains(&window.tr("documents.nothing")));
}

#[test]
fn the_old_hand_off_fields_are_gone() {
    let gone = [concat!("refund", "_asked"), concat!("document", "_asked")];
    fn check(folder: &std::path::Path, gone: &[&str]) {
        for entry in std::fs::read_dir(folder).expect("the sources") {
            let path = entry.expect("an entry").path();
            if path.is_dir() {
                check(&path, gone);
                continue;
            }
            let text = std::fs::read_to_string(&path).expect("readable");
            for name in gone {
                assert!(!text.contains(name), "{name} in {}", path.display());
            }
        }
    }
    let sources = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    check(&sources, &gone);
}

/// A module with a list to start a record in and a local search.
#[derive(Default)]
struct Listing {
    eligible: bool,
    search: String,
    cleared: usize,
    searchable: bool,
}

const LISTING_SEARCH: &str = "listing-search";

impl Feature for Listing {
    fn show(&mut self, ui: &mut egui::Ui, _: &mut Context) {
        ui.add(egui::TextEdit::singleline(&mut self.search).id(egui::Id::new(LISTING_SEARCH)));
    }
    fn invalidate(&mut self) {}
    fn can_start_new(&self) -> bool {
        self.eligible
    }
    fn local_search(&self) -> Option<egui::Id> {
        self.searchable.then(|| egui::Id::new(LISTING_SEARCH))
    }
    fn escape(&mut self) -> bool {
        if self.search.is_empty() {
            return false;
        }
        self.search.clear();
        self.cleared += 1;
        true
    }
}

/// One frame of a page followed by the shortcuts, as the window draws it.
/// Returns whether a new record is asked for and whether the key was left.
fn press_on(
    ctx: &egui::Context,
    module: &mut Listing,
    chord: Option<(egui::Key, egui::Modifiers)>,
    popup_was_open: bool,
) -> (bool, bool) {
    let events: Vec<_> = chord
        .map(|(key, modifiers)| key_event(key, modifiers))
        .into_iter()
        .collect();
    let input = egui::RawInput {
        modifiers: chord.map(|(_, modifiers)| modifiers).unwrap_or_default(),
        events,
        ..Default::default()
    };
    let mut seen = (false, false);
    let _ = ctx.run(input, |ctx| {
        egui::CentralPanel::default().show(ctx, |ui| {
            let (mut tags, mut commands) = (Tags::default(), Vec::new());
            module.show(
                ui,
                &mut Context::new(Language::En, &mut tags, &mut commands),
            );
            seen.0 = page_shortcuts(ui, module, popup_was_open);
            seen.1 = chord.is_some_and(|(key, _)| ui.input(|input| input.key_pressed(key)));
        });
    });
    seen
}

fn key_event(key: egui::Key, modifiers: egui::Modifiers) -> egui::Event {
    egui::Event::Key {
        key,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers,
    }
}

const CTRL_N: (egui::Key, egui::Modifiers) = (egui::Key::N, egui::Modifiers::COMMAND);
const CTRL_F: (egui::Key, egui::Modifiers) = (egui::Key::F, egui::Modifiers::COMMAND);
const ESCAPE: (egui::Key, egui::Modifiers) = (egui::Key::Escape, egui::Modifiers::NONE);

#[test]
fn ctrl_n_asks_for_a_new_record_only_where_one_can_start() {
    let ctx = egui::Context::default();
    let mut module = Listing::default();
    assert_eq!(
        press_on(&ctx, &mut module, Some(CTRL_N), false),
        (false, true)
    );
    module.eligible = true;
    assert_eq!(
        press_on(&ctx, &mut module, Some(CTRL_N), false),
        (true, false)
    );

    crate::widgets::form::set_shell_modal(&ctx, true);
    assert_eq!(
        press_on(&ctx, &mut module, Some(CTRL_N), false),
        (false, true)
    );
}

#[test]
fn ctrl_f_focuses_the_local_search_and_nothing_else() {
    let ctx = egui::Context::default();
    let mut module = Listing::default();
    assert_eq!(
        press_on(&ctx, &mut module, Some(CTRL_F), false),
        (false, true)
    );
    press_on(&ctx, &mut module, None, false);
    assert_eq!(ctx.memory(|memory| memory.focused()), None);

    module.searchable = true;
    assert_eq!(
        press_on(&ctx, &mut module, Some(CTRL_F), false),
        (false, false)
    );
    press_on(&ctx, &mut module, None, false);
    let field = Some(egui::Id::new(LISTING_SEARCH));
    assert_eq!(ctx.memory(|memory| memory.focused()), field);
}

#[test]
fn escape_clears_the_local_search_once_and_waits_for_a_popup() {
    let ctx = egui::Context::default();
    let mut module = Listing {
        search: "ast".to_owned(),
        ..Listing::default()
    };
    press_on(&ctx, &mut module, Some(ESCAPE), true);
    assert_eq!(module.search, "ast", "the popup had the key");
    press_on(&ctx, &mut module, Some(ESCAPE), false);
    press_on(&ctx, &mut module, Some(ESCAPE), false);
    assert_eq!((module.search.as_str(), module.cleared), ("", 1));
}

#[test]
fn escape_with_the_drawer_open_closes_only_the_drawer() {
    let ctx = egui::Context::default();
    let mut shell = Shell {
        drawer_open: true,
        ..Shell::default()
    };
    let mut module = Listing {
        search: "ast".to_owned(),
        ..Listing::default()
    };
    let input = egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(
            egui::Pos2::ZERO,
            egui::vec2(900.0, 640.0),
        )),
        events: vec![key_event(ESCAPE.0, ESCAPE.1)],
        ..Default::default()
    };
    let _ = ctx.run(input, |ctx| {
        egui::CentralPanel::default().show(ctx, |ui| {
            shell.navigation(ui, crate::i18n::catalog(Language::En));
            page_shortcuts(ui, &mut module, false);
        });
    });
    assert!(!shell.drawer_open);
    assert_eq!(module.search, "ast");
}

#[test]
fn ctrl_n_does_nothing_on_routes_without_a_new_action() {
    let mut window = Window::open(Language::En, 1.0, Size::Wide);
    for route in [Route::Dashboard, Route::Documents, Route::Settings] {
        window.show(route);
        let before = window.texts();
        window.key(egui::Key::N, egui::Modifiers::COMMAND);
        assert_eq!(window.app.shell.routes.current(), route);
        assert_eq!(window.texts(), before, "{route:?}");
    }
}

#[test]
fn discard_is_deliberate_and_enter_never_picks_it() {
    let mut screen = Screen::guarding(Leave::Retry);
    assert_eq!(screen.choose(1, egui::Key::Enter), None);
    assert!(screen.form.is_dirty());
    assert_eq!(screen.frame(Some(egui::Key::Space)), Some(Leave::Retry));
    assert!(!screen.form.is_dirty());
}

#[test]
fn save_leaves_only_after_success_and_sends_one_write() {
    let mut screen = Screen::guarding(Leave::Close);
    assert_eq!(screen.choose(2, egui::Key::Space), None);
    assert_eq!(screen.frame(Some(egui::Key::Space)), None);
    assert_eq!(screen.form.writes, 1);
    assert!(screen.guard.is_open());
    screen.form.draft.save_succeeded();
    assert_eq!(screen.frame(None), Some(Leave::Close));
    assert!(!screen.guard.is_open());
}

#[test]
fn a_failed_save_stays_with_the_draft() {
    let mut screen = Screen::guarding(Leave::Back);
    screen.choose(2, egui::Key::Space);
    screen.form.draft.save_failed(BackendError::Conflict);
    assert_eq!(screen.frame(None), None);
    assert!(!screen.guard.is_open());
    assert_eq!(screen.form.draft.value(), "x");
}

#[test]
fn routes_go_back_the_way_they_came() {
    let mut routes = Routes::default();
    assert_eq!(routes.current(), Route::Home);
    assert!(!routes.can_go_back());
    routes.go(Route::Jobs);
    routes.go(Route::Jobs);
    routes.go(Route::Clients);
    routes.back();
    assert_eq!(routes.current(), Route::Jobs);
    routes.back();
    routes.back();
    assert_eq!(routes.current(), Route::Home);
}

/// One frame of the module navigation on a window of this width.
fn navigate(
    ctx: &egui::Context,
    shell: &mut Shell,
    width: f32,
    key: Option<(egui::Key, egui::Modifiers)>,
) -> (Option<Leave>, egui::FullOutput) {
    let events = key
        .map(|(key, modifiers)| egui::Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers,
        })
        .into_iter()
        .collect();
    let input = egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(
            egui::Pos2::ZERO,
            egui::vec2(width, 640.0),
        )),
        modifiers: key.map(|(_, modifiers)| modifiers).unwrap_or_default(),
        events,
        ..Default::default()
    };
    let mut left = None;
    let output = ctx.run(input, |ctx| {
        egui::CentralPanel::default().show(ctx, |ui| {
            left = shell.navigation(ui, catalog(Language::En));
        });
    });
    (left, output)
}

fn names(output: egui::FullOutput) -> Vec<String> {
    let update = output.platform_output.accesskit_update.expect("a tree");
    let nodes = update.nodes.iter();
    nodes
        .filter(|(_, node)| node.supports_action(egui::accesskit::Action::Focus))
        .filter_map(|(_, node)| node.label().map(str::to_owned))
        .collect()
}

#[test]
fn every_module_is_named_and_reached_by_tab_and_enter() {
    let ctx = egui::Context::default();
    ctx.enable_accesskit();
    let mut shell = Shell::default();
    let found = names(navigate(&ctx, &mut shell, 1440.0, None).1);
    for route in Route::ALL {
        let name = catalog(Language::En).tr(route.title());
        let listed = found.iter().any(|label| label == name);
        let reached_elsewhere =
            matches!(route, Route::Documents | Route::Search | Route::Migration);
        assert_eq!(listed, !reached_elsewhere, "{name}: {found:?}");
    }
    let none = egui::Modifiers::NONE;
    // Each group heading is a Tab stop before its modules.
    for _ in 0..tab_stops_to(Route::Clients) {
        navigate(&ctx, &mut shell, 1440.0, Some((egui::Key::Tab, none)));
    }
    let chosen = navigate(&ctx, &mut shell, 1440.0, Some((egui::Key::Enter, none))).0;
    assert_eq!(chosen, Some(Leave::To(Route::Clients)));
}

/// The Tab presses from the window to `route`: each group heading, then its
/// modules in navigation order.
fn tab_stops_to(route: Route) -> usize {
    let mut stops = 0;
    for group in Group::ALL {
        stops += 1;
        for &listed in group.routes() {
            stops += 1;
            if listed == route {
                return stops;
            }
        }
    }
    panic!("{route:?} is not listed")
}

#[test]
fn every_listed_module_is_in_exactly_one_group() {
    for route in Route::ALL {
        let groups = Group::ALL
            .iter()
            .filter(|group| group.routes().contains(&route))
            .count();
        assert_eq!(groups, usize::from(route.is_listed()), "{route:?}");
        assert_eq!(route.group().is_some(), route.is_listed(), "{route:?}");
    }
}

const FINANCE: [Route; 7] = [
    Route::Invoices,
    Route::CreditNotes,
    Route::Payments,
    Route::Refunds,
    Route::Batch,
    Route::Accounts,
    Route::Rates,
];

#[test]
fn every_finance_module_is_reached_by_tab_and_enter() {
    let none = egui::Modifiers::NONE;
    for route in FINANCE {
        let ctx = egui::Context::default();
        ctx.enable_accesskit();
        let mut shell = Shell::default();
        for _ in 0..tab_stops_to(route) {
            navigate(&ctx, &mut shell, 1440.0, Some((egui::Key::Tab, none)));
        }
        let chosen = navigate(&ctx, &mut shell, 1440.0, Some((egui::Key::Enter, none))).0;
        assert_eq!(chosen, Some(Leave::To(route)));
    }
}

#[test]
fn every_finance_module_is_headed_by_its_translated_title() {
    for route in FINANCE {
        for language in [Language::It, Language::En] {
            let title = catalog(language).tr(route.title());
            assert_ne!(title, route.title(), "{route:?} has no translation");
            let ctx = egui::Context::default();
            ctx.enable_accesskit();
            let mut shell = Shell::default();
            shell.arrive(Leave::To(route));
            let mut commands = Vec::new();
            let output = ctx.run(egui::RawInput::default(), |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    shell.header(ui, language, &mut commands);
                    assert_eq!(shell.feature(ui, language, &mut commands), None);
                });
            });
            let update = output.platform_output.accesskit_update.expect("a tree");
            assert!(
                update
                    .nodes
                    .iter()
                    .any(|(_, node)| node.value() == Some(title)),
                "{route:?} shows no {title:?}"
            );
            // The built modules load their list; the stubs ask for nothing.
            let loads = usize::from(matches!(
                route,
                Route::Invoices
                    | Route::CreditNotes
                    | Route::Payments
                    | Route::Refunds
                    | Route::Accounts
                    | Route::Rates
            ));
            assert_eq!(commands.len(), loads, "{route:?}");
        }
    }
}

#[test]
fn a_narrow_window_has_a_named_menu_that_opens_the_modules() {
    let ctx = egui::Context::default();
    ctx.enable_accesskit();
    let mut shell = Shell::default();
    assert_eq!(
        names(navigate(&ctx, &mut shell, 900.0, None).1),
        ["Modules"]
    );
    let none = egui::Modifiers::NONE;
    navigate(&ctx, &mut shell, 900.0, Some((egui::Key::Tab, none)));
    navigate(&ctx, &mut shell, 900.0, Some((egui::Key::Enter, none)));
    let found = names(navigate(&ctx, &mut shell, 900.0, None).1);
    let listed = Route::ALL.iter().filter(|route| route.is_listed()).count();
    // The menu button, the four group headings and every module.
    assert_eq!(found.len(), 1 + Group::ALL.len() + listed, "{found:?}");
}

#[test]
fn alt_left_goes_back_only_where_there_is_a_way_back() {
    let ctx = egui::Context::default();
    let mut shell = Shell::default();
    assert_eq!(shell.leave(Leave::Back), None);
    assert_eq!(shell.leave(Leave::To(Route::Home)), None);
    shell.arrive(Leave::To(Route::Jobs));
    let back = Some((egui::Key::ArrowLeft, egui::Modifiers::ALT));
    assert_eq!(
        navigate(&ctx, &mut shell, 1440.0, back).0,
        Some(Leave::Back)
    );
    assert_eq!(shell.leave(Leave::Back), Some(Leave::Back));
}

#[test]
fn every_posting_has_the_base_currency_lock_read_again() {
    use crate::features::credit_notes::worker::Reply as Credit;
    use crate::features::invoices::worker::Reply as Invoice;
    use crate::features::payments::worker::Reply as Paid;
    use crate::features::refunds::worker::Reply as Refund;
    use crate::messages::Failure;
    use crate::worker::Event;
    use wl_backend_api::{BaseCurrencyView, CreditNoteId, PaymentId, RecordId, RefundId};

    let (commands, _sent) = std::sync::mpsc::channel();
    let (_events, received) = std::sync::mpsc::channel();
    let mut app = crate::app::App::headless(&egui::Context::default(), commands, received);
    let mut tags = Tags::default();
    let id = RecordId::from_bytes([4; 16]);
    let postings = [
        Event::Invoices(tags.next("invoices_commit"), Ok(Invoice::Discarded)),
        Event::CreditNotes(
            tags.next("credit_notes_commit"),
            Ok(Credit::Saved(CreditNoteId(id), 1)),
        ),
        Event::Payments(tags.next("payments_commit"), Ok(Paid::Saved(PaymentId(id)))),
        Event::Refunds(tags.next("refunds_commit"), Ok(Refund::Saved(RefundId(id)))),
        // A failed batch commit may have posted some of its items.
        Event::Batch(tags.next("batch_commit"), Err(Failure::BackendUnavailable)),
    ];
    for posting in postings {
        let current = &mut app.shell.features.settings.base_currency.current;
        let tag = current.begin(&mut tags, "base_currency_read");
        let open = BaseCurrencyView {
            currency: "EUR".to_owned(),
            locked: false,
            revision: 1,
        };
        current.accept(tag, Ok(open));

        app.apply(posting);

        assert!(
            app.shell
                .features
                .settings
                .base_currency
                .current
                .needs_load()
        );
    }
}

// FR-UX-04: several open records, each with its own guard (FR-41).

/// A module that keeps its job editors as open records.
struct Jobs {
    records: OpenRecords<String>,
    commands: usize,
}

impl Feature for Jobs {
    fn show(&mut self, _: &mut egui::Ui, _: &mut Context) {}
    fn invalidate(&mut self) {}
    fn is_dirty(&self) -> bool {
        self.records.iter().any(|record| record.draft().is_dirty())
    }
    fn records(&mut self) -> Option<&mut dyn RecordHost> {
        Some(self)
    }
}

impl RecordHost for Jobs {
    fn summaries(&self) -> Vec<RecordSummary> {
        self.records.summaries()
    }
    fn save_record(&mut self, id: DraftId, _: &mut Context) {
        self.commands += usize::from(self.records.get(id).is_some());
    }
    fn discard_record(&mut self, id: DraftId) {
        if let Some(record) = self.records.get_mut(id) {
            record.draft_mut().discard();
        }
    }
    fn close_record(&mut self, id: DraftId) {
        self.records.close(id);
    }
    fn show_record(&mut self, id: DraftId) {
        self.records.show(id);
    }
    fn dataset_changed(&mut self) {
        self.records.dataset_changed();
    }
}

impl Modules for Jobs {
    fn module(&mut self, route: Route) -> Option<&mut dyn Feature> {
        (route == Route::Jobs).then_some(self as &mut dyn Feature)
    }
}

/// Three job editors, all edited.
fn three_job_editors() -> (Jobs, [DraftId; 3]) {
    let mut jobs = Jobs {
        records: OpenRecords::new(),
        commands: 0,
    };
    let ids = [1_u8, 2, 3].map(|n| {
        let opened = jobs
            .records
            .open("job", None, format!("J-{n}"), None, String::new());
        let id = opened.expect("room").id;
        jobs.records
            .get_mut(id)
            .expect("open")
            .draft_mut()
            .value_mut()
            .push('x');
        id
    });
    (jobs, ids)
}

/// Every text and name the last frame of the ctx drew.
fn drawn(output: egui::FullOutput) -> Vec<String> {
    let update = output.platform_output.accesskit_update.expect("a tree");
    let nodes = update.nodes.iter();
    nodes
        .flat_map(|(_, node)| [node.label(), node.value()])
        .flatten()
        .map(str::to_owned)
        .collect()
}

/// The guard of `leave` over `jobs`, drawn twice as the real one is.
fn ask_about(jobs: &mut Jobs, leave: Leave) -> Vec<String> {
    let guarded = records::dirty(jobs, leave);
    let mut guard = Guard::default();
    assert_eq!(guard.request(leave, !guarded.is_empty()), None);
    let ctx = egui::Context::default();
    ctx.enable_accesskit();
    let (mut tags, mut commands) = (Tags::default(), Vec::<Command>::new());
    let mut output = None;
    for _ in 0..2 {
        output = Some(ctx.run(egui::RawInput::default(), |ctx| {
            let mut subject = Dirty::new(jobs, &guarded);
            let mut cx = Context::new(Language::En, &mut tags, &mut commands);
            guard.show(ctx, &mut subject, &mut cx);
        }));
    }
    drawn(output.expect("a frame"))
}

#[test]
fn fr_ux_04_guard() {
    let (mut jobs, [_, _, three]) = three_job_editors();

    let texts = ask_about(&mut jobs, Leave::Record(Route::Jobs, three));

    let sentence = "Your edits to “J-3” have not been saved.";
    assert!(texts.iter().any(|text| text == sentence), "{texts:?}");
    assert!(
        !texts
            .iter()
            .any(|text| text.contains("J-1") || text.contains("J-2"))
    );
    assert!(
        !texts
            .iter()
            .any(|text| text == "Your edits have not been saved.")
    );
}

#[test]
fn fr_ux_04_closing_the_window_lists_every_dirty_record() {
    let (mut jobs, _) = three_job_editors();

    let texts = ask_about(&mut jobs, Leave::Close);

    for name in ["J-1", "J-2", "J-3"] {
        let line = format!("• {name}");
        assert!(texts.contains(&line), "{name}: {texts:?}");
    }
}

#[test]
fn fr_ux_04_dirty_routes_are_reported_for_each_record() {
    let (mut jobs, ids) = three_job_editors();

    let guarded = records::dirty(&mut jobs, Leave::To(Route::Home));

    let drafts: Vec<_> = guarded.iter().map(|item| item.draft).collect();
    assert_eq!(drafts, ids.map(Some));
    let one = records::dirty(&mut jobs, Leave::Record(Route::Jobs, ids[1]));
    assert_eq!(one.len(), 1);
    assert_eq!(one[0].draft, Some(ids[1]));
}

#[test]
fn fr_ux_04_a_clean_record_closes_without_a_question() {
    let (mut jobs, [one, ..]) = three_job_editors();
    jobs.discard_record(one);

    let guarded = records::dirty(&mut jobs, Leave::Record(Route::Jobs, one));

    assert!(guarded.is_empty());
    let mut guard = Guard::default();
    let leave = Leave::Record(Route::Jobs, one);
    assert_eq!(guard.request(leave, !guarded.is_empty()), Some(leave));
}

#[test]
fn fr_ux_04_discard_and_save_act_on_the_guarded_record_only() {
    let (mut jobs, [one, two, three]) = three_job_editors();
    let guarded = records::dirty(&mut jobs, Leave::Record(Route::Jobs, three));
    let (mut tags, mut commands) = (Tags::default(), Vec::<Command>::new());

    let mut subject = Dirty::new(&mut jobs, &guarded);
    subject.discard();
    let mut cx = Context::new(Language::En, &mut tags, &mut commands);
    subject.save(&mut cx);

    let dirty: Vec<_> = jobs
        .summaries()
        .iter()
        .map(|summary| summary.dirty)
        .collect();
    assert_eq!(dirty, [true, true, false]);
    assert_eq!(jobs.commands, 1);
    let _ = (one, two);
}

fn strip_frame(entries: &[records::Entry]) -> Vec<String> {
    let ctx = egui::Context::default();
    ctx.enable_accesskit();
    let mut output = None;
    for _ in 0..2 {
        output = Some(ctx.run(egui::RawInput::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                strip::show(ui, entries, Route::Jobs, catalog(Language::En));
            });
        }));
    }
    drawn(output.expect("a frame"))
}

#[test]
fn fr_ux_04_the_strip_shows_only_while_several_records_are_open() {
    let (mut jobs, [one, two, three]) = three_job_editors();
    let entries = records::open(&mut jobs);

    let texts = strip_frame(&entries);
    assert!(
        texts.contains(&"J-2, unsaved changes".to_owned()),
        "{texts:?}"
    );
    assert!(texts.contains(&"Close J-2".to_owned()));

    jobs.close_record(one);
    jobs.close_record(three);
    assert_eq!(jobs.summaries().len(), 1);
    assert!(strip_frame(&records::open(&mut jobs)).is_empty());
    let _ = two;
}

#[test]
fn fr_ux_04_the_strip_marks_drafts_kept_from_another_dataset() {
    let (mut jobs, _) = three_job_editors();
    jobs.dataset_changed();

    let texts = strip_frame(&records::open(&mut jobs));

    assert!(
        texts
            .iter()
            .any(|text| text.ends_with("kept from the previous data")),
        "{texts:?}"
    );
    assert!(
        texts
            .iter()
            .any(|text| text.contains("nothing was written"))
    );
}

#[test]
fn fr_ux_04_ctrl_w_without_an_open_record_leaves_nothing() {
    let ctx = egui::Context::default();
    let mut shell = Shell::default();
    let key = Some((egui::Key::W, egui::Modifiers::COMMAND));
    let (left, _) = navigate(&ctx, &mut shell, 1200.0, key);
    assert_eq!(left, None);
}

// --- TASK-11: page names (C-11), page layout and the shell modal flag ---

#[test]
fn every_route_title_is_different_in_both_languages() {
    for language in [Language::En, Language::It] {
        let texts = catalog(language);
        let mut seen = std::collections::BTreeMap::new();
        for route in Route::ALL {
            let title = texts.tr(route.title());
            let other = seen.insert(title, route);
            assert!(
                other.is_none(),
                "{language:?}: {route:?} and {other:?} are both {title:?}"
            );
        }
    }
}

/// The catalog entry of `context` and its blank line, cut out of a .po text.
fn without(source: &str, context: &str) -> String {
    let marker = format!("msgctxt \"{context}\"");
    source
        .split("\n\n")
        .filter(|block| !block.contains(&marker))
        .collect::<Vec<_>>()
        .join("\n\n")
}

#[test]
fn home_and_dashboard_still_differ_without_their_italian_entries() {
    let shared_it = include_str!("../../../../locales/it/LC_MESSAGES/wordledger.po");
    let dashboard_it = include_str!("../../../../locales/it/LC_MESSAGES/fragments/dashboard.po");
    let shared_en = include_str!("../../../../locales/en/LC_MESSAGES/wordledger.po");
    let dashboard_en = include_str!("../../../../locales/en/LC_MESSAGES/fragments/dashboard.po");
    let italian = [
        without(shared_it, "app.page.home"),
        without(dashboard_it, "dashboard.title"),
    ];
    let texts = crate::i18n::Catalog::new(
        &[italian[0].as_str(), italian[1].as_str()],
        &[shared_en, dashboard_en],
    );
    assert_ne!(
        texts.tr(Route::Home.title()),
        texts.tr(Route::Dashboard.title())
    );
}

#[test]
fn a_feature_scrolls_in_the_shell_unless_it_says_otherwise() {
    assert_eq!(
        Form::dirty().page_layout(),
        crate::features::PageLayout::ShellScroll
    );
}

#[test]
fn a_pending_guard_counts_as_an_open_modal() {
    let mut shell = Shell::default();
    assert!(!shell.modal_open());
    assert_eq!(shell.guard.request(Leave::Close, true), None);
    assert!(shell.modal_open());
}

#[test]
fn the_width_bands_follow_bible_3_1() {
    use super::navigation::{NavBand, band};
    let expected = [
        (600.0, NavBand::Rail),
        (899.0, NavBand::Rail),
        (900.0, NavBand::Rail),
        (1039.0, NavBand::Rail),
        (1040.0, NavBand::Collapsible),
        (1279.0, NavBand::Collapsible),
        (1280.0, NavBand::Expanded),
        (1440.0, NavBand::Expanded),
    ];
    for (width, band_of) in expected {
        assert_eq!(band(width), band_of, "{width}");
    }
}

/// The module panel of the last frame: its identifier and its width.
fn side_panel(window: &Window) -> (&'static str, f32) {
    ["modules", "module-rail"]
        .into_iter()
        .find_map(|id| {
            egui::containers::panel::PanelState::load(&window.ctx, egui::Id::new(id))
                .map(|state| (id, state.rect.width()))
        })
        .expect("a module panel")
}

#[test]
fn the_shell_frame_shows_the_arrangement_of_each_band_with_the_page_unclipped() {
    let widths = [
        (600.0, "module-rail"),
        (899.0, "module-rail"),
        (900.0, "module-rail"),
        (1039.0, "module-rail"),
        (1040.0, "modules"),
        (1279.0, "modules"),
        (1280.0, "modules"),
        (1440.0, "modules"),
    ];
    for (width, id) in widths {
        let mut window = Window::open(Language::En, 1.0, Size::Wide);
        window.canvas = egui::vec2(width, 640.0);
        window.show(Route::Dashboard);
        assert_eq!(side_panel(&window).0, id, "{width}");
        assert_eq!(window.outside(false), Vec::<String>::new(), "{width}");
    }
}

#[test]
fn the_menu_of_the_collapsible_band_folds_the_sidebar_into_the_rail_and_back() {
    let mut window = Window::open(Language::En, 1.0, Size::Wide);
    window.canvas = egui::vec2(1100.0, 640.0);
    window.show(Route::Dashboard);
    assert_eq!(side_panel(&window).0, "modules");
    window.press("shell.navigation.menu");
    assert_eq!(side_panel(&window).0, "module-rail");
    window.press("shell.navigation.menu");
    assert_eq!(side_panel(&window).0, "modules");
    // The expanded band has no menu: the sidebar is always there.
    window.canvas = egui::vec2(1440.0, 640.0);
    window.settle();
    assert!(!window.texts().is_empty());
    assert_eq!(side_panel(&window).0, "modules");
}

#[test]
fn a_module_label_of_the_drawer_keeps_its_full_text_as_accessible_name() {
    let mut window = Window::open(Language::It, 1.0, Size::Min);
    window.show(Route::Dashboard);
    window.press("shell.navigation.menu");
    let texts = catalog(Language::It);
    let tree = window.tree();
    let named: Vec<String> = tree
        .nodes
        .iter()
        .map(|(_, node)| window.name_of(node))
        .collect();
    assert!(named.iter().any(|name| name == "Estratti conto clienti"));
    for route in Route::ALL.iter().filter(|route| route.is_listed()) {
        let title = texts.tr(route.title());
        assert!(named.iter().any(|name| name == title), "{title}");
    }
}

#[test]
fn a_label_that_does_not_fit_its_row_is_found_by_measuring() {
    let ctx = egui::Context::default();
    let mut fits = (true, true);
    let _ = ctx.run(egui::RawInput::default(), |ctx| {
        egui::CentralPanel::default().show(ctx, |ui| {
            fits = (
                super::navigation::fits(ui, "Estratti conto clienti", 192.0),
                super::navigation::fits(
                    ui,
                    "Estratti conto clienti e altri rapporti lunghi",
                    100.0,
                ),
            );
        });
    });
    assert_eq!(fits, (true, false));
}

#[test]
fn the_page_roots_have_one_vertical_scroll_owner_and_never_shrink_both_axes() {
    let sources = [
        ("app.rs", include_str!("../app.rs")),
        ("scroll.rs", include_str!("../widgets/scroll.rs")),
        ("form.rs", include_str!("../widgets/form.rs")),
        ("navigation.rs", include_str!("navigation.rs")),
        ("routes.rs", include_str!("routes.rs")),
    ];
    for (name, source) in sources {
        let code = source.split("#[cfg(test)]").next().unwrap_or(source);
        assert!(!code.contains("auto_shrink([true, true])"), "{name}");
    }
    let app = sources[0].1;
    assert!(
        !app.contains("egui::ScrollArea::vertical()"),
        "app.rs scrolls a page through scroll::page only"
    );
    assert_eq!(app.matches("scroll::page(").count(), 2, "Home and features");
    let scroll = sources[1].1;
    assert!(scroll.contains(".auto_shrink([false, false])"));
}

#[test]
fn central_pages_span_the_panel_at_the_minimum_and_the_wide_window() {
    use crate::layout_tests::{Violation, run_scene};
    for (route, scene) in [
        (Route::Dashboard, "dashboard"),
        (Route::Clients, "clients"),
        (Route::Settings, "settings"),
    ] {
        for size in [Size::Min, Size::Wide] {
            let found = run_scene(route, scene, size, Language::En);
            let narrow: Vec<_> = found
                .iter()
                .filter(|violation| matches!(violation, Violation::NotFullWidth { .. }))
                .collect();
            assert!(narrow.is_empty(), "{route:?} {size:?}: {narrow:?}");
        }
    }
}

/// The top of the C02 status footer in a window of this height.
fn footer_top(window: &Window) -> f64 {
    f64::from(window.canvas.y) - 28.0
}

/// The bounds of the focused control.
fn focused_bounds(window: &Window) -> egui::accesskit::Rect {
    let tree = window.tree();
    let (_, node) = tree
        .nodes
        .iter()
        .find(|(id, _)| *id == tree.focus)
        .expect("a focused node");
    node.bounds().expect("bounds of the focused control")
}

#[test]
fn every_module_is_reachable_above_the_status_footer_at_the_minimum_and_the_wide_window() {
    for size in [Size::Min, Size::Wide] {
        let mut window = Window::open(Language::En, 1.0, size);
        window.show(Route::Dashboard);
        let narrow = side_panel(&window).0 == "module-rail";
        if narrow {
            window.press("shell.navigation.menu");
        }
        let footer = footer_top(&window);
        let panel =
            egui::containers::panel::PanelState::load(&window.ctx, egui::Id::new("modules"))
                .expect("the open sidebar");
        assert!(
            f64::from(panel.rect.bottom()) <= footer,
            "{size:?}: the sidebar ends at {} under the footer top {footer}",
            panel.rect.bottom()
        );
        for route in Route::ALL.iter().filter(|route| route.is_listed()) {
            let title = window.tr(route.title());
            window.tab_to(&title);
            let bounds = focused_bounds(&window);
            assert!(
                bounds.y1 <= footer + 0.5 && bounds.y0 >= -0.5,
                "{size:?}: {title:?} is focused at {}..{} under the footer top {footer}",
                bounds.y0,
                bounds.y1
            );
        }
    }
}

/// The scroll bar of the sidebar list: the painted rectangles in its right
/// margin, from the track to the handle.
fn sidebar_bar_widths(window: &Window) -> Vec<f32> {
    let panel = egui::containers::panel::PanelState::load(&window.ctx, egui::Id::new("modules"))
        .expect("the open sidebar");
    window
        .shapes
        .iter()
        .filter_map(|clipped| match &clipped.shape {
            egui::epaint::Shape::Rect(rect) => Some(rect.rect),
            _ => None,
        })
        .filter(|rect| {
            rect.right() <= panel.rect.right() && rect.right() >= panel.rect.right() - 12.0
        })
        .filter(|rect| rect.width() <= 12.0 && rect.height() > 30.0)
        .map(|rect| rect.width())
        .collect()
}

#[test]
fn a_sidebar_list_taller_than_the_window_shows_a_solid_scroll_bar_without_hovering() {
    let mut window = Window::open(Language::En, 1.0, Size::Wide);
    window.show(Route::Dashboard);
    let widths = sidebar_bar_widths(&window);
    assert!(
        widths.iter().any(|width| *width >= 4.0),
        "the 25 modules do not fit 900pt and only a hairline hints at the rest: {widths:?}"
    );
}
