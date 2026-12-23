//! Acceptance of the shortcut system over the whole window: the registry
//! against every kind of modal dialog, and the behaviour of each shortcut
//! (FR-16 to FR-26, NFR-08, EC-08, EC-20 to EC-25).
//!
//! Every test drives the real application window of the acceptance harness
//! with key events; none calls a handler directly.

use eframe::egui::{self, Key, Modifiers};
use wl_backend_api::{ClientId, Language};

use super::Route;
use super::keys::{REGISTRY, Shortcut};
use crate::acceptance_tests::{LANGUAGES, THOUSAND, Window, dirty, id, written};
use crate::features::Feature;
use crate::features::clients::model::Archived;
use crate::features::clients::worker::Request as ClientRequest;
use crate::layout_tests::Size;
use crate::widgets::undo::Toast;
use crate::worker::Command;

/// The modal dialogs the application draws with `egui::Modal`, by the id they
/// are built with, and how the matrix reaches each (OQ-33). The source scan in
/// `keys_scan_tests` fails when production code builds a modal that is not
/// listed here, so a new kind cannot go without a decision.
pub(super) const MODAL_IDS: [(&str, Reach); 11] = [
    ("unsaved-changes", Reach::Matrix("V43")),
    ("help-topic", Reach::Matrix("V93")),
    ("invoice-void", Reach::Matrix("V90 of an invoice")),
    ("entity-picker", Reach::Matrix("the searchable pickers")),
    (
        "dialog.id",
        Reach::Matrix("C51, by the id its caller gives"),
    ),
    ("credit-note-void", Reach::Gate("V90 of a credit note")),
    (
        "time_recovery",
        Reach::Gate("the recovery dialog of the time module"),
    ),
    (
        "time_correct",
        Reach::Gate("the correction dialog of the time module"),
    ),
    (
        "policy-confirmation",
        Reach::Gate("the protection page's policy question"),
    ),
    (
        "plaintext-confirmation",
        Reach::Gate("the backup page's plaintext question"),
    ),
    ("create-confirmation", Reach::Startup),
];

/// How a modal kind is covered.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Reach {
    /// Opened in the real window and put through the whole matrix here.
    Matrix(&'static str),
    /// Gated by the same `form::modal_open`, which looks at egui's top modal
    /// layer and not at the kind; reached by `keys_tests` at widget level only.
    Gate(&'static str),
    /// Drawn before the dataset is ready, where the shell and its keys do not exist.
    Startup,
}

fn event(key: Key, modifiers: Modifiers) -> egui::Event {
    egui::Event::Key {
        key,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers,
    }
}

/// The commands one chord caused.
#[derive(Debug, Default)]
struct Sent {
    total: usize,
    client_creates: usize,
    client_unarchives: usize,
}

impl Sent {
    fn is_empty(&self) -> bool {
        self.total == 0
    }

    fn count(&mut self, command: &Command) {
        self.total += 1;
        match command {
            Command::Clients(_, ClientRequest::Create(_)) => self.client_creates += 1,
            Command::Clients(_, ClientRequest::Unarchive(..)) => self.client_unarchives += 1,
            _ => {}
        }
    }

    fn add(&mut self, other: Sent) {
        self.total += other.total;
        self.client_creates += other.client_creates;
        self.client_unarchives += other.client_unarchives;
    }
}

/// Takes what the window asked for since the last look, and has the scripted
/// world answer it when `answer` is set.
fn drain(window: &mut Window, answer: bool) -> Sent {
    let mut sent = Sent::default();
    let asked: Vec<Command> = window.commands.try_iter().collect();
    for command in asked {
        sent.count(&command);
        if answer && let Some(event) = window.world.answer(command) {
            window.events.send(event).expect("the window listens");
        }
    }
    sent
}

/// One chord as the owner presses it: what it caused over the frame of the
/// key and the next, and then the window settles.
fn fire(window: &mut Window, key: Key, modifiers: Modifiers) -> Sent {
    window.frame(vec![event(key, modifiers)], false);
    let mut sent = drain(window, true);
    // A request may follow a frame or two after the chord (a form waits for
    // an answer first); count what the chord causes until three frames in a
    // row ask for nothing, so a slow machine does not change the count.
    let mut quiet = 0;
    for _ in 0..30 {
        window.frame(Vec::new(), false);
        let more = drain(window, true);
        quiet = if more.total == 0 { quiet + 1 } else { 0 };
        sent.add(more);
        if quiet >= 3 {
            break;
        }
    }
    // Settling answers what is still asked, a request that waited for a job
    // among them: it is counted too (it was not, and the count came out short
    // on a loaded windows-2022 machine: the form showed "Saving…" and the
    // create had been answered, unseen, by the settle).
    window.settle_seen(&mut |command| sent.count(command));
    sent
}

/// The frame of the key alone, with nothing answered.
fn fire_once(window: &mut Window, key: Key, modifiers: Modifiers) -> Sent {
    window.frame(vec![event(key, modifiers)], false);
    drain(window, false)
}

fn ctrl() -> Modifiers {
    Modifiers::COMMAND
}

fn ctrl_shift() -> Modifiers {
    Modifiers::COMMAND | Modifiers::SHIFT
}

fn focused(window: &Window) -> Option<egui::Id> {
    window.ctx.memory(|memory| memory.focused())
}

fn header_entry() -> egui::Id {
    egui::Id::new("search-entry")
}

fn modal_up(window: &Window) -> bool {
    window
        .ctx
        .memory(|memory| memory.top_modal_layer().is_some())
        || window.app.shell.modal_open()
}

/// The records a module keeps open, with the active one.
fn records(window: &mut Window, route: Route) -> Vec<bool> {
    let host = window
        .app
        .shell
        .features
        .get(route)
        .and_then(|module| module.records());
    host.map(|host| {
        host.summaries()
            .iter()
            .map(|summary| summary.active)
            .collect()
    })
    .unwrap_or_default()
}

/// What stands behind a modal, or beside a key that must change nothing.
#[derive(Debug, PartialEq)]
struct Behind {
    route: Route,
    drawer: bool,
    /// The route a held start is waiting for.
    pending: Option<Route>,
    dirty: Vec<Route>,
    texts: Vec<String>,
}

impl Behind {
    /// Everything but the texts on screen.
    fn state(&self) -> (Route, bool, Option<Route>, &[Route]) {
        (self.route, self.drawer, self.pending, &self.dirty)
    }
}

fn behind(window: &mut Window) -> Behind {
    let dirty = Route::ALL
        .into_iter()
        .filter(|&route| {
            let module = window.app.shell.features.get(route);
            module.is_some_and(|module| module.is_dirty())
        })
        .collect();
    let mut texts = window.texts();
    texts.sort();
    texts.dedup();
    Behind {
        route: window.app.shell.routes.current(),
        drawer: window.app.shell.drawer_open,
        pending: window.app.shell.pending.as_ref().map(|(route, _)| *route),
        dirty,
        texts,
    }
}

// ---- The modal kinds, each opened in the real window over an open drawer.

struct Kind {
    name: &'static str,
    open: fn(Language) -> Window,
}

fn kinds() -> [Kind; 8] {
    [
        Kind {
            name: "C51",
            open: c51,
        },
        Kind {
            name: "V43",
            open: v43,
        },
        Kind {
            name: "V93",
            open: v93,
        },
        Kind {
            name: "V90",
            open: v90,
        },
        Kind {
            name: "picker of jobs",
            open: |l| picker(l, Route::Jobs, "jobs.new", "jobs.choose_client"),
        },
        Kind {
            name: "picker of quotes",
            open: |l| picker(l, Route::Quotes, "quotes.new", "quotes.choose_client"),
        },
        Kind {
            name: "picker of invoices",
            open: |l| picker(l, Route::Invoices, "invoices.new", "invoices.client.choose"),
        },
        Kind {
            name: "picker of payments",
            open: |l| {
                picker(
                    l,
                    Route::Payments,
                    "payments.record",
                    "payments.client.choose",
                )
            },
        },
    ]
}

/// A C51 confirmation over the unit list.
fn c51(language: Language) -> Window {
    let mut window = Window::open(language, 1.0, Size::Min);
    window.go(Route::Catalog);
    window.press("catalog.tab.units");
    window.select_row("word");
    window.press("shell.navigation.menu");
    window.press("catalog.archive");
    window
}

/// V43, asked by Alt+Left over a dirty job.
fn v43(language: Language) -> Window {
    let mut window = dirty(language);
    window.press("shell.navigation.menu");
    window.key(Key::ArrowLeft, Modifiers::ALT);
    window
}

fn v93(language: Language) -> Window {
    let mut window = Window::open(language, 1.0, Size::Min);
    window.press("shell.navigation.menu");
    window.key(Key::F1, Modifiers::NONE);
    window
}

/// V90: the void confirmation of an issued invoice.
fn v90(language: Language) -> Window {
    let mut window = Window::open(language, 1.0, Size::Min);
    window.world.finance.complete();
    window.go(Route::Invoices);
    window.open_row("2026-0001");
    window.press("shell.navigation.menu");
    window.press("invoices.void");
    window
}

fn picker(language: Language, route: Route, new: &'static str, choose: &'static str) -> Window {
    let mut window = Window::open(language, 1.0, Size::Min);
    window.go(route);
    window.press(new);
    window.press("shell.navigation.menu");
    window.press(choose);
    window
}

/// Every kind in both languages, opened and ready for keys.
fn open_kinds() -> Vec<(String, Window)> {
    let mut opened = Vec::new();
    for language in LANGUAGES {
        for kind in kinds() {
            let window = (kind.open)(language);
            let name = format!("{} {language:?}", kind.name);
            assert!(modal_up(&window), "{name}: the modal is not open");
            assert!(
                window.app.shell.drawer_open,
                "{name}: the drawer is not open"
            );
            opened.push((name, window));
        }
    }
    opened
}

#[test]
fn the_matrix_has_every_registry_shortcut_and_every_kind_in_both_languages() {
    assert_eq!(REGISTRY.len(), 11);
    assert_eq!(open_kinds().len(), 16);
}

#[test]
fn no_shortcut_but_escape_acts_behind_a_modal() {
    let mut failures = Vec::new();
    for (name, mut window) in open_kinds() {
        let mut before = behind(&mut window);
        for binding in REGISTRY.iter().filter(|b| b.shortcut != Shortcut::Escape) {
            let sent = fire(&mut window, binding.key, binding.modifiers);
            if !sent.is_empty() {
                failures.push(format!(
                    "{name}: {:?} sent {} commands",
                    binding.shortcut, sent.total
                ));
            }
            if !modal_up(&window) {
                failures.push(format!("{name}: {:?} closed the modal", binding.shortcut));
            }
            let after = behind(&mut window);
            if after.state() != before.state() {
                failures.push(format!(
                    "{name}: {:?} changed the view behind",
                    binding.shortcut
                ));
            }
            // The Tab of egui moves the focus, and may scroll, whatever
            // modifiers are held: plain Tab does the same. What the page
            // shows is compared for every other key.
            if binding.key != Key::Tab && after.texts != before.texts {
                failures.push(format!(
                    "{name}: {:?} changed what the page shows",
                    binding.shortcut
                ));
            }
            before = after;
        }
    }
    assert!(failures.is_empty(), "{failures:#?}");
}

#[test]
fn escape_closes_only_the_modal_and_leaves_route_draft_and_drawer() {
    let mut failures = Vec::new();
    for (name, mut window) in open_kinds() {
        let before = behind(&mut window);
        let sent = fire(&mut window, Key::Escape, Modifiers::NONE);
        let after = behind(&mut window);
        if modal_up(&window) {
            failures.push(format!("{name}: the modal is still open"));
        }
        if !sent.is_empty() || !window.world.created.is_empty() {
            failures.push(format!("{name}: Escape wrote or asked something"));
        }
        let kept = (before.route, before.drawer, &before.pending, &before.dirty);
        if kept != (after.route, after.drawer, &after.pending, &after.dirty) {
            failures.push(format!(
                "{name}: route, drawer, held start or draft changed"
            ));
        }
    }
    assert!(failures.is_empty(), "{failures:#?}");
}

#[test]
fn the_escape_after_the_modal_closes_the_drawer_and_still_nothing_else() {
    let mut failures = Vec::new();
    for (name, mut window) in open_kinds() {
        fire(&mut window, Key::Escape, Modifiers::NONE);
        let route = window.app.shell.routes.current();
        let dirty = behind(&mut window).dirty;
        fire(&mut window, Key::Escape, Modifiers::NONE);
        let after = behind(&mut window);
        if window.app.shell.drawer_open || after.route != route || after.dirty != dirty {
            failures.push(name);
        }
    }
    assert!(failures.is_empty(), "{failures:#?}");
}

// ---- The same shortcuts with no modal open.

/// Whether the shortcut did what the registry names it for, in a window that
/// has no modal open.
fn acts(shortcut: Shortcut) -> bool {
    let mut window = Window::open(Language::En, 1.0, Size::Min);
    let binding = REGISTRY
        .iter()
        .find(|b| b.shortcut == shortcut)
        .expect("listed");
    let (key, mods) = (binding.key, binding.modifiers);
    match shortcut {
        Shortcut::New => {
            window.show(Route::Jobs);
            fire(&mut window, key, mods);
            records(&mut window, Route::Jobs).len() == 1
        }
        Shortcut::Save => {
            window.show(Route::Clients);
            window.press("clients.action.new_client");
            let name = window.required("field.client.name");
            window.enter(&name, "Nuovo");
            let sent = fire(&mut window, key, mods);
            sent.client_creates == 1
        }
        Shortcut::LocalSearch => {
            window.show(Route::Clients);
            fire(&mut window, key, mods);
            let search = window.app.shell.features.clients.local_search();
            search.is_some() && focused(&window) == search
        }
        Shortcut::GlobalSearch => {
            window.show(Route::Clients);
            fire(&mut window, key, mods);
            focused(&window) == Some(header_entry())
        }
        Shortcut::CloseRecord => {
            window.show(Route::Jobs);
            fire(&mut window, Key::N, ctrl());
            fire(&mut window, key, mods);
            records(&mut window, Route::Jobs).is_empty()
        }
        Shortcut::NextRecord | Shortcut::PreviousRecord => {
            let (before, after) = cycled(&mut window, key, mods);
            before != after
        }
        Shortcut::Back => {
            window.show(Route::Clients);
            window.show(Route::Jobs);
            fire(&mut window, key, mods);
            window.app.shell.routes.current() == Route::Clients
        }
        Shortcut::Help => {
            fire(&mut window, key, mods);
            window.app.help.is_open()
        }
        Shortcut::Escape => {
            window.press("shell.navigation.menu");
            fire(&mut window, key, mods);
            !window.app.shell.drawer_open
        }
        Shortcut::Undo => {
            let toasted = undo_toast(&mut window);
            fire(&mut window, key, mods);
            toasted && window.app.shell.features.clients.undo.is_none()
        }
    }
}

/// Two job drafts are open; returns which one is active before and after the
/// chord.
fn cycled(window: &mut Window, key: Key, mods: Modifiers) -> (Vec<bool>, Vec<bool>) {
    window.show(Route::Jobs);
    fire(window, Key::N, ctrl());
    fire(window, Key::N, ctrl());
    let before = records(window, Route::Jobs);
    assert_eq!(before.len(), 2, "two drafts are open");
    fire(window, key, mods);
    (before, records(window, Route::Jobs))
}

/// A client record with the AM-15 toast of an archive on screen.
fn undo_toast(window: &mut Window) -> bool {
    window.show(Route::Clients);
    window.open_row("CL-1");
    let toast = Toast::new(
        "Aster archived".to_owned(),
        Archived::Client(ClientId(id(1))),
    );
    window.app.shell.features.clients.undo = Some(toast);
    window.frame(Vec::new(), false);
    window.app.shell.features.clients.undo.is_some()
}

#[test]
fn every_registry_shortcut_acts_when_no_modal_is_open() {
    let silent: Vec<_> = REGISTRY
        .iter()
        .map(|binding| binding.shortcut)
        .filter(|&shortcut| !acts(shortcut))
        .collect();
    assert!(silent.is_empty(), "{silent:?} did nothing");
}

// ---- Ctrl+N.

/// The routes with a New action and the control that carries it.
pub(super) const NEW_BUTTONS: [(Route, &str); 11] = [
    (Route::Clients, "clients.action.new_client"),
    (Route::Catalog, "catalog.new"),
    (Route::Prices, "prices.new"),
    (Route::Projects, "projects.action.new"),
    (Route::Jobs, "jobs.new"),
    (Route::Quotes, "quotes.new"),
    (Route::Invoices, "invoices.new"),
    (Route::CreditNotes, "credit_notes.new"),
    (Route::Payments, "payments.record"),
    (Route::Refunds, "refunds.record"),
    (Route::Rates, "rates.new"),
];

pub(super) fn settled_on(route: Route) -> Window {
    let mut window = Window::open(Language::En, 1.0, Size::Min);
    window.world.backed = true;
    window.show(route);
    window
}

#[test]
fn ctrl_n_opens_what_the_new_button_opens_on_every_list_route_that_has_one() {
    let mut failures = Vec::new();
    for (route, button) in NEW_BUTTONS {
        let mut by_key = settled_on(route);
        let list = behind(&mut by_key);
        fire(&mut by_key, Key::N, ctrl());
        let mut by_click = settled_on(route);
        by_click.press(button);
        let (key, click) = (behind(&mut by_key), behind(&mut by_click));
        if key.texts == list.texts {
            failures.push(format!("{route:?}: Ctrl+N changed nothing"));
        }
        if (key.route, &key.texts) != (click.route, &click.texts) {
            failures.push(format!(
                "{route:?}: Ctrl+N and the button open different pages"
            ));
        }
    }
    assert!(failures.is_empty(), "{failures:#?}");
}

#[test]
fn only_the_routes_with_a_new_button_take_ctrl_n() {
    let offering: Vec<Route> = Route::ALL
        .into_iter()
        .filter(|&route| {
            let mut window = settled_on(route);
            let module = window.app.shell.features.get(route);
            module.is_some_and(|module| module.can_start_new())
        })
        .collect();
    let listed: Vec<Route> = NEW_BUTTONS.iter().map(|(route, _)| *route).collect();
    assert_eq!(
        offering,
        Route::ALL
            .into_iter()
            .filter(|r| listed.contains(r))
            .collect::<Vec<_>>()
    );
}

#[test]
fn ctrl_n_does_nothing_on_dashboard_documents_and_settings() {
    let mut failures = Vec::new();
    for route in [Route::Dashboard, Route::Documents, Route::Settings] {
        let mut window = settled_on(route);
        let before = behind(&mut window);
        let sent = fire(&mut window, Key::N, ctrl());
        if !sent.is_empty() || behind(&mut window) != before {
            failures.push(format!("{route:?}"));
        }
    }
    assert!(failures.is_empty(), "{failures:#?}");
}

/// A job ready to save, with the save sent and not answered.
fn saving_job() -> Window {
    let mut window = Window::open(Language::En, 1.0, Size::Min);
    window.go(Route::Jobs);
    window.press("jobs.new");
    window.press("jobs.choose_client");
    window.press_named("Aster · CL-1");
    let name = window.required("field.job.name");
    window.enter(&name, "Manuale");
    window.press("pricing.mode.free");
    let save = window.tr("shell.commit.save");
    window.tab_to(&save);
    let mut sent = fire_once(&mut window, Key::Enter, Modifiers::NONE);
    // The save leaves a frame or two after the key on a slow machine.
    for _ in 0..60 {
        if sent.total > 0 {
            break;
        }
        window.frame(Vec::new(), false);
        sent = drain(&mut window, false);
    }
    assert!(sent.total > 0, "the save was never sent");
    window
}

#[test]
fn ctrl_n_does_nothing_while_a_save_is_in_flight() {
    let mut window = saving_job();
    let saving = window.app.shell.features.jobs.is_saving();
    let drafts = records(&mut window, Route::Jobs).len();
    let sent = fire_once(&mut window, Key::N, ctrl());
    assert!(saving, "the save is in flight");
    assert!(sent.is_empty());
    assert_eq!(records(&mut window, Route::Jobs).len(), drafts);
    assert_eq!(behind(&mut window).pending, None);
}

/// A drafted invoice at the V63 review, its plan asked for.
fn invoice_review() -> Window {
    let mut window = Window::open(Language::En, 1.0, Size::Min);
    let client = format!("Aster · {}", window.world.finance.client_code);
    let total = written(window.language, THOUSAND);
    window.go(Route::Invoices);
    window.press("invoices.new");
    window.press("invoices.client.choose");
    window.press_named(&client);
    window.press_named(&format!("JB-3 · {total}"));
    window.press("shell.commit.save");
    window.press("invoices.review");
    window.press("invoices.review.plan");
    let issue = window.tr("invoices.issue");
    assert!(window.texts().contains(&issue), "the review stage is shown");
    window
}

#[test]
fn ctrl_n_and_ctrl_s_do_nothing_in_the_invoice_review_stage() {
    let mut window = invoice_review();
    let before = behind(&mut window);
    let by_n = fire(&mut window, Key::N, ctrl());
    let by_s = fire(&mut window, Key::S, ctrl());
    assert!(
        by_n.is_empty() && by_s.is_empty(),
        "no command: {} {}",
        by_n.total,
        by_s.total
    );
    assert_eq!(behind(&mut window), before);
}

#[test]
fn ctrl_n_with_v43_open_leaves_the_held_start_where_it_was() {
    use crate::features::handoff::Handoff;
    let mut window = dirty(Language::En);
    let held = window.app.shell.hold(Route::Quotes, Handoff::New);
    assert!(
        window.app.shell.leave(held).is_none(),
        "V43 holds the start back"
    );
    window.settle();
    let before = behind(&mut window);
    assert_eq!(before.pending, Some(Route::Quotes));
    let sent = fire(&mut window, Key::N, ctrl());
    assert!(sent.is_empty());
    assert_eq!(behind(&mut window), before);
}

// ---- Ctrl+F, Ctrl+Shift+F and Ctrl+K.

#[test]
fn ctrl_f_focuses_the_local_search_where_there_is_one_and_nothing_elsewhere() {
    let mut failures = Vec::new();
    for route in Route::ALL {
        let mut window = settled_on(route);
        let before = focused(&window);
        let search = window
            .app
            .shell
            .features
            .get(route)
            .and_then(|m| m.local_search());
        fire(&mut window, Key::F, ctrl());
        let after = focused(&window);
        let acted = match search {
            Some(field) => after == Some(field),
            None => after == before,
        };
        if !acted || after == Some(header_entry()) {
            failures.push(format!("{route:?}: {before:?} -> {after:?}"));
        }
    }
    assert!(failures.is_empty(), "{failures:#?}");
}

#[test]
fn ctrl_shift_f_focuses_the_header_entry_on_every_route() {
    let mut failures = Vec::new();
    for route in Route::ALL {
        let mut window = settled_on(route);
        fire(&mut window, Key::F, ctrl_shift());
        if focused(&window) != Some(header_entry()) {
            failures.push(format!("{route:?}"));
        }
    }
    assert!(failures.is_empty(), "{failures:#?}");
}

#[test]
fn ctrl_k_changes_nothing_on_any_route() {
    let mut failures = Vec::new();
    for route in Route::ALL {
        let mut window = settled_on(route);
        let (before, focus) = (behind(&mut window), focused(&window));
        let sent = fire(&mut window, Key::K, ctrl());
        if !sent.is_empty() || behind(&mut window) != before || focused(&window) != focus {
            failures.push(format!("{route:?}"));
        }
    }
    assert!(failures.is_empty(), "{failures:#?}");
}

// ---- Esc.

/// A clients list with "zebra" typed in the local search and the column
/// settings (C71) open over it: a popup, a search and nothing else to close.
fn search_under_a_popup() -> Window {
    let mut window = settled_on(Route::Clients);
    fire(&mut window, Key::F, ctrl());
    window.frame(vec![egui::Event::Text("zebra".to_owned())], false);
    window.settle();
    window.tab_to_row("CL-1");
    window.key(Key::F10, Modifiers::SHIFT);
    window
}

fn popup_and_search(window: &mut Window) -> (bool, bool) {
    let texts = behind(window).texts;
    let popup = texts.iter().any(|text| text.starts_with("Hide "));
    (popup, texts.iter().any(|text| text == "zebra"))
}

#[test]
fn escape_closes_the_popup_then_clears_the_search_then_does_nothing() {
    let mut window = search_under_a_popup();
    let start = popup_and_search(&mut window);
    let mut stages = Vec::new();
    for _ in 0..3 {
        let sent = fire(&mut window, Key::Escape, Modifiers::NONE);
        stages.push((popup_and_search(&mut window), sent.total));
    }
    assert_eq!(start, (true, true), "a popup is open over a typed search");
    assert_eq!(
        stages[0].0,
        (false, true),
        "the first Esc closes the popup only"
    );
    assert_eq!(
        stages[1].0,
        (false, false),
        "the second Esc clears the search"
    );
    assert_eq!(stages[2].0, (false, false), "the third Esc does nothing");
}

#[test]
fn a_third_escape_with_nothing_to_close_changes_nothing() {
    let mut window = settled_on(Route::Invoices);
    let before = behind(&mut window);
    let sent = fire(&mut window, Key::Escape, Modifiers::NONE);
    assert!(sent.is_empty());
    assert_eq!(behind(&mut window), before);
}

#[test]
fn escape_never_discards_a_dirty_draft() {
    let mut window = dirty(Language::En);
    for _ in 0..3 {
        fire(&mut window, Key::Escape, Modifiers::NONE);
    }
    let draft = window.texts().iter().any(|text| text == "Bozza");
    assert!(draft && behind(&mut window).dirty == [Route::Jobs]);
    assert_eq!(window.app.shell.routes.current(), Route::Jobs);
}

// ---- Alt+Left, Ctrl+W, Ctrl+Tab and Ctrl+S.

#[test]
fn alt_left_and_ctrl_w_with_a_dirty_draft_open_v43() {
    let mut failures = Vec::new();
    for (key, mods) in [(Key::ArrowLeft, Modifiers::ALT), (Key::W, ctrl())] {
        let mut window = dirty(Language::En);
        fire(&mut window, key, mods);
        let asked = window.texts().contains(&window.tr("shell.unsaved.title"));
        let kept = behind(&mut window).dirty == [Route::Jobs];
        if !(asked && kept && modal_up(&window)) {
            failures.push(format!("{key:?}: asked {asked} kept {kept}"));
        }
    }
    assert!(failures.is_empty(), "{failures:#?}");
}

#[test]
fn ctrl_tab_does_not_cycle_while_a_text_field_has_the_focus() {
    let mut window = Window::open(Language::En, 1.0, Size::Min);
    window.show(Route::Jobs);
    fire(&mut window, Key::N, ctrl());
    fire(&mut window, Key::N, ctrl());
    let name = window.required("field.job.name");
    window.tab_to(&name);
    let before = records(&mut window, Route::Jobs);
    fire(&mut window, Key::Tab, ctrl());
    fire(&mut window, Key::Tab, ctrl_shift());
    assert_eq!(records(&mut window, Route::Jobs), before);
}

#[test]
fn ctrl_tab_and_ctrl_shift_tab_cycle_the_open_records_outside_a_text_field() {
    let mut window = Window::open(Language::En, 1.0, Size::Min);
    let (start, next) = cycled(&mut window, Key::Tab, ctrl());
    fire(&mut window, Key::Tab, ctrl_shift());
    let back = records(&mut window, Route::Jobs);
    assert_ne!(start, next, "Ctrl+Tab shows the other record");
    assert_eq!(start, back, "Ctrl+Shift+Tab returns to it");
}

#[test]
fn ctrl_s_saves_a_dirty_client_draft_once() {
    let mut window = Window::open(Language::En, 1.0, Size::Min);
    window.show(Route::Clients);
    window.press("clients.action.new_client");
    let name = window.required("field.client.name");
    window.enter(&name, "Nuovo");
    let sent = fire(&mut window, Key::S, ctrl());
    assert_eq!(sent.client_creates, 1);
}

#[test]
fn ctrl_z_undoes_nothing_behind_a_dialog() {
    let mut window = Window::open(Language::En, 1.0, Size::Min);
    assert!(undo_toast(&mut window), "the toast is on screen");
    window.key(Key::F1, Modifiers::NONE);
    assert!(modal_up(&window), "the help dialog is open");
    let sent = fire(&mut window, Key::Z, ctrl());
    assert_eq!(sent.client_unarchives, 0);
    assert!(window.app.shell.features.clients.undo.is_some());
}
