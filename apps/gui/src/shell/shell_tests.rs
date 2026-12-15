//! The V43 guard and the route stack.

use eframe::egui;
use wl_backend_api::{BackendError, Language};

use super::{Guard, Leave, Route, Routes, Shell, Tags};
use crate::features::{Context, Feature};
use crate::forms::draft::Draft;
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
}

impl Screen {
    fn guarding(leave: Leave) -> Self {
        let mut guard = Guard::default();
        assert_eq!(guard.request(leave, true), None);
        let mut screen = Self {
            ctx: egui::Context::default(),
            guard,
            form: Form::dirty(),
        };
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
            ..Default::default()
        };
        let (mut tags, mut commands) = (Tags::default(), Vec::<Command>::new());
        let mut left = None;
        let _ = self.ctx.run(input, |ctx| {
            let mut cx = Context::new(Language::En, &mut tags, &mut commands);
            left = self.guard.show(ctx, &mut self.form, &mut cx);
        });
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
        assert_eq!(listed, route != Route::Documents, "{name}: {found:?}");
    }
    let none = egui::Modifiers::NONE;
    // The second Tab reaches the second module.
    for _ in 0..2 {
        navigate(&ctx, &mut shell, 1440.0, Some((egui::Key::Tab, none)));
    }
    let chosen = navigate(&ctx, &mut shell, 1440.0, Some((egui::Key::Enter, none))).0;
    assert_eq!(chosen, Some(Leave::To(Route::Clients)));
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
        let position = Route::ALL.iter().position(|&listed| listed == route);
        for _ in 0..=position.expect("a listed route") {
            navigate(&ctx, &mut shell, 1440.0, Some((egui::Key::Tab, none)));
        }
        let chosen = navigate(&ctx, &mut shell, 1440.0, Some((egui::Key::Enter, none))).0;
        assert_eq!(chosen, Some(Leave::To(route)));
    }
}

#[test]
fn every_finance_module_draws_its_own_translated_heading() {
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
    assert_eq!(found.len(), 1 + listed, "{found:?}");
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
