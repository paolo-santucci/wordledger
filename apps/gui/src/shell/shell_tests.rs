//! The V43 guard and the route stack.

use eframe::egui;
use wl_backend_api::{BackendError, Language};

use super::guard::Subject;
use super::records::{self, Dirty, Modules};
use super::routes::Group;
use super::{Guard, Leave, Route, Routes, Shell, Tags, strip};
use crate::features::{Context, Feature, RecordHost};
use crate::forms::draft::Draft;
use crate::forms::records::{DraftId, OpenRecords, RecordSummary};
use crate::i18n::catalog;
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

#[test]
fn a_refund_asked_by_a_credit_note_opens_in_the_refunds_module() {
    use crate::features::refunds::RefundStart;
    use wl_backend_api::{
        ClientId, CreditNoteRow, DocumentStatus, RecordId, RecordKind, RecordRef,
    };

    let (commands, _sent) = std::sync::mpsc::channel();
    let (_events, received) = std::sync::mpsc::channel();
    let mut app = crate::app::App::headless(&egui::Context::default(), commands, received);
    let reference = |kind, n| RecordRef {
        kind,
        id: RecordId::from_bytes([n; 16]),
        code: None,
        number: None,
    };
    let client = ClientId(RecordId::from_bytes([1; 16]));
    app.shell.features.credit_notes.refund_asked = Some(RefundStart {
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
    });
    app.hand_over();
    assert!(app.shell.features.refunds.recording.is_some());
    assert!(app.shell.features.credit_notes.refund_asked.is_none());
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
    let shared_it = include_str!("../../../../locales/it/LC_MESSAGES/wordlegger.po");
    let dashboard_it = include_str!("../../../../locales/it/LC_MESSAGES/fragments/dashboard.po");
    let shared_en = include_str!("../../../../locales/en/LC_MESSAGES/wordlegger.po");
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
