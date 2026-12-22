//! One entry for every state the harness draws. Only the harness and the gate
//! (TASK-38) edit this file.

use eframe::egui;
use wl_backend_api::mock::MockBackend;
use wl_backend_api::*;

use super::harness::Size;
use crate::acceptance_tests::{Window, eur, page, reference};
use crate::backup::BackupEvent;
use crate::features::documents::documents_tests::{row, run, view};
use crate::features::documents::worker as documents;
use crate::shell::{Leave, Route};
use crate::startup::Completion;
use crate::worker::{Command, Event};

#[derive(Clone, Copy)]
pub(crate) struct Scene {
    pub route: Route,
    pub name: &'static str,
    /// From the module of `route`, already shown, to the state.
    pub drive: fn(&mut Window),
}

/// The screens that are not a module; each is a scene of that name.
pub(super) const OFF_ROUTE: &[&str] = &["startup", "restore", "backup"];

/// Routes not covered, each with its reason. Empty is the goal.
pub(super) const ALLOWLIST: &[(Route, &str)] = &[];

const fn scene(route: Route, name: &'static str, drive: fn(&mut Window)) -> Scene {
    Scene { route, name, drive }
}

/// The module as it opens.
fn shown(_: &mut Window) {}

pub(super) const SCENES: &[Scene] = &[
    scene(Route::Home, "home", shown),
    scene(Route::Clients, "clients", shown),
    scene(Route::Clients, "client record", |w| w.open_row("CL-1")),
    scene(Route::Clients, "new client", |w| {
        w.press("clients.action.new_client");
    }),
    scene(Route::Clients, "client edit", |w| {
        w.open_row("CL-1");
        w.press("clients.action.edit");
    }),
    scene(Route::Clients, "new contact", |w| {
        w.open_row("CL-1");
        w.press("clients.action.new_contact");
    }),
    scene(Route::Clients, "new note", |w| {
        w.open_row("CL-1");
        w.press("clients.action.new_note");
    }),
    scene(Route::Catalog, "catalog groups", shown),
    scene(Route::Catalog, "new group", |w| w.press("catalog.new")),
    scene(Route::Catalog, "new service", |w| {
        w.press("catalog.tab.services");
        w.press("catalog.new");
    }),
    scene(Route::Catalog, "new unit", |w| {
        w.press("catalog.tab.units");
        w.press("catalog.new");
    }),
    scene(Route::Catalog, "new ratio", |w| {
        w.press("catalog.tab.ratios");
        w.press("catalog.new");
    }),
    scene(Route::Catalog, "unit edit", |w| {
        w.press("catalog.tab.units");
        w.open_row("word");
    }),
    scene(Route::Prices, "prices", shown),
    scene(Route::Prices, "new price", |w| w.press("prices.new")),
    scene(Route::Prices, "price lookup", |w| w.press("prices.lookup")),
    scene(Route::Prices, "price edit", |w| w.open_row("Editorial")),
    scene(Route::Projects, "projects", shown),
    scene(Route::Projects, "project record", |w| w.open_row("PJ-1")),
    scene(Route::Projects, "new project", |w| {
        w.press("projects.action.new");
    }),
    scene(Route::Projects, "project edit", |w| {
        w.open_row("PJ-1");
        w.press("projects.action.edit");
    }),
    scene(Route::Projects, "project completion", |w| {
        w.open_row("PJ-1");
        w.press("projects.action.complete");
    }),
    scene(Route::Projects, "project cancellation", |w| {
        w.open_row("PJ-1");
        w.press("projects.action.cancel");
    }),
    scene(Route::Jobs, "jobs", shown),
    scene(Route::Jobs, "job record", |w| w.open_row("JB-1")),
    scene(Route::Jobs, "new job", |w| w.press("jobs.new")),
    scene(Route::Jobs, "job edit", |w| {
        w.open_row("JB-1");
        w.press("jobs.edit");
    }),
    scene(Route::Jobs, "job completion", |w| {
        w.open_row("JB-1");
        w.press("jobs.complete");
    }),
    scene(Route::Jobs, "job reassignment", |w| {
        w.open_row("JB-1");
        w.press("jobs.reassign");
    }),
    scene(Route::Jobs, "job cancellation", |w| {
        w.open_row("JB-1");
        w.press("jobs.cancel_job");
    }),
    scene(Route::Quotes, "quotes", shown),
    scene(Route::Quotes, "quote record", |w| w.open_row("QT-1")),
    scene(Route::Quotes, "new quote", |w| w.press("quotes.new")),
    scene(Route::Quotes, "quote item", |w| {
        w.press("quotes.new");
        w.press("quotes.choose_client");
        w.press_named("Aster · CL-1");
        w.press("quotes.item.add");
    }),
    scene(Route::Quotes, "quote edit", |w| {
        w.open_row("QT-1");
        w.press("quotes.edit");
    }),
    scene(Route::Quotes, "quote conversion", |w| {
        w.open_row("QT-1");
        w.press("quotes.convert");
    }),
    scene(Route::Invoices, "invoices", shown),
    scene(Route::Invoices, "invoice record", |w| {
        w.open_row("2026-0001")
    }),
    scene(Route::Invoices, "new invoice", |w| w.press("invoices.new")),
    // The action row of an issued invoice with a document and an amount owed.
    scene(Route::Invoices, "invoice actions", |w| {
        w.world.finance.give("invoice", archived_invoice(w, false));
        w.open_row("2026-0001");
    }),
    // The same row with a credit note that stops the void, and its reason.
    scene(Route::Invoices, "invoice void blocked", |w| {
        w.world.finance.give("invoice", archived_invoice(w, true));
        w.open_row("2026-0001");
    }),
    // From the action row to the archive: Open opens the original, Export
    // asks for the path.
    scene(Route::Documents, "archive open", |w| {
        w.show(Route::Invoices);
        w.world.finance.give("invoice", archived_invoice(w, false));
        w.open_row("2026-0001");
        press_with_archive(w, "invoices.action.open_document");
    }),
    scene(Route::Documents, "archive export", |w| {
        w.show(Route::Invoices);
        w.world.finance.give("invoice", archived_invoice(w, false));
        w.open_row("2026-0001");
        press_with_archive(w, "invoices.action.export_document");
    }),
    scene(Route::CreditNotes, "credit notes", shown),
    scene(Route::CreditNotes, "credit note record", |w| {
        w.open_row("CN-0001")
    }),
    scene(Route::CreditNotes, "new credit note", |w| {
        w.press("credit_notes.new");
    }),
    scene(Route::Payments, "payments", shown),
    scene(Route::Payments, "payment record", |w| w.open_row("PY-1")),
    scene(Route::Payments, "new payment", |w| {
        w.press("payments.record")
    }),
    scene(Route::Refunds, "refunds", shown),
    scene(Route::Refunds, "refund record", |w| w.open_row("RF-1")),
    scene(Route::Batch, "batch", shown),
    scene(Route::Accounts, "accounts", shown),
    scene(Route::Rates, "rates", shown),
    scene(Route::Files, "files", shown),
    scene(Route::Templates, "templates", shown),
    scene(Route::Documents, "documents", shown),
    scene(Route::Proposals, "proposals", shown),
    scene(Route::Dashboard, "dashboard", shown),
    scene(Route::Search, "search", shown),
    scene(Route::Calendar, "calendar", shown),
    scene(Route::Time, "time", shown),
    scene(Route::Knowledge, "knowledge", shown),
    scene(Route::Transfer, "transfer", shown),
    scene(Route::Migration, "migration", shown),
    scene(Route::Settings, "settings", shown),
    scene(Route::Settings, "preferences", |w| {
        w.press("settings.preferences.open");
    }),
    scene(Route::Settings, "status edit", |w| w.open_row("Waiting")),
    scene(Route::Settings, "workflow mode", |w| {
        w.press("settings.mode.change");
    }),
    scene(Route::Settings, "new status", |w| {
        w.press("settings.status.new");
    }),
    scene(Route::Protection, "protection", answer_backup),
    // Off the routes: the drive replaces what the module showed.
    scene(Route::Home, "startup", |w| {
        *w = over(w, DatasetState::NotInitialized);
    }),
    scene(Route::Protection, "restore", |w| {
        w.app.leave(Leave::Restore);
        w.settle();
    }),
    scene(Route::Protection, "backup", blocked_backup),
];

/// The record the invoice scenes show, as the archive knows it.
fn invoice_record() -> RecordRef {
    reference(RecordKind::Invoice, 5, "2026-0001")
}

/// The original that the invoice issued, with the number of the invoice.
fn original_row() -> RenditionRow {
    RenditionRow {
        record: invoice_record(),
        ..row(40, RenditionRole::Original, Language::It)
    }
}

/// The issued invoice with its archived original, something left to pay and
/// optionally a credit note that blocks its void.
fn archived_invoice(window: &Window, blocked: bool) -> InvoiceDetail {
    let finance = &window.world.finance;
    let balance = BalanceView {
        outstanding: eur("1000.00"),
        paid: eur("0.00"),
        historical_base_remaining: eur("1000.00"),
        cash_received: eur("0.00"),
        refundable_capacity: eur("0.00"),
        ..finance.balance(false)
    };
    let blockers = if blocked {
        vec![reference(RecordKind::CreditNote, 6, "CN-0001")]
    } else {
        Vec::new()
    };
    InvoiceDetail {
        original: Some(IssuedDocument {
            rendition: original_row(),
            working_copy: WorkingCopy::Pending,
        }),
        balance: Some(balance),
        void_blockers: blockers,
        ..finance.invoice_detail()
    }
}

/// Presses an action of the invoice that hands over to the archive, then
/// answers what the archive asks for. The shared world does not script the
/// documents module, so its requests are answered here from the mock.
fn press_with_archive(window: &mut Window, action: &'static str) {
    let name = window.tr(action);
    window.tab_to(&name);
    let mock = &window.world.finance.mock;
    mock.queue("document_list", Ok(page(vec![original_row()])));
    let original = RenditionView {
        record: invoice_record(),
        ..view(40, RenditionRole::Original, ValidationView::Passed(run()))
    };
    mock.queue("document_get", Ok(original));
    mock.queue("document_open", Ok(DesktopOutcome::Done));
    let press = egui::Event::Key {
        key: egui::Key::Space,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: egui::Modifiers::NONE,
    };
    window.frame(vec![press], false);
    answer_with_archive(window);
}

/// `Window::settle`, with the requests of the documents module answered by its
/// worker over the mock.
fn answer_with_archive(window: &mut Window) {
    for _ in 0..20 {
        for drawn in 0..60 {
            if drawn >= 3 && !window.repaint_now {
                break;
            }
            window.frame(Vec::new(), false);
        }
        window.app.settle_jobs();
        let asked: Vec<Command> = window.commands.try_iter().collect();
        if asked.is_empty() {
            return;
        }
        for command in asked {
            let event = match command {
                Command::Documents(tag, request) => {
                    let mock = &window.world.finance.mock;
                    Some(Event::Documents(
                        tag,
                        documents::handle(mock, mock, request),
                    ))
                }
                other => window.world.answer(other),
            };
            if let Some(event) = event {
                window.events.send(event).expect("the window listens");
            }
        }
    }
    panic!("the window never stops asking");
}

/// What the modules outside the scripted world read as they open, so that
/// they reach their list state and not a failure. Proposals stay refused: the
/// mock has no proposal administration.
pub(super) fn script(mock: &MockBackend) {
    // One answer per read; a view may read more than once.
    for _ in 0..4 {
        mock.queue("dashboard", Ok(dashboard()));
        mock.queue("list_views", Ok(Vec::<SavedView>::new()));
        mock.queue("finance_today", Ok(today()));
        mock.queue("calendar", Ok(Vec::<CalendarEntry>::new()));
        mock.queue("list_reminders", Ok(page::<ReminderView>(Vec::new())));
        mock.queue("list_time_entries", Ok(page::<TimeEntryView>(Vec::new())));
        mock.queue("list_articles", Ok(page::<ArticleSummary>(Vec::new())));
        mock.queue("template_list", Ok(page::<TemplateRow>(Vec::new())));
        mock.queue("folder_settings", Ok(folders()));
        mock.queue("folder_templates", Ok(Vec::<FolderTemplateView>::new()));
        mock.queue("files_list", Ok(page::<FileEntryRow>(Vec::new())));
    }
}

fn today() -> CivilDate {
    CivilDate::parse("2026-03-02").expect("a date")
}

/// Every card, with figures.
fn dashboard() -> DashboardView {
    DashboardView {
        widgets: vec![
            Widget::OpenJobs { count: 41 },
            Widget::DueThisWeek { count: 7 },
            Widget::OverdueInvoices { count: 3 },
            Widget::Outstanding {
                totals: vec![eur("1234567.00"), eur("1000.00")],
            },
            Widget::RevenueThisYear {
                totals: vec![eur("1234567.00")],
            },
            Widget::UpcomingReminders {
                reminders: Vec::new(),
            },
        ],
        as_of: today(),
    }
}

fn folders() -> FolderSettingsView {
    FolderSettingsView {
        root: None,
        create_on_record_creation: false,
    }
}

/// A new window of the same language, scale and size over this dataset.
fn over(window: &Window, state: DatasetState) -> Window {
    let size = if window.canvas == Size::Wide.dims() {
        Size::Wide
    } else {
        Size::Min
    };
    Window::open_state(window.language, window.scale, size, state)
}

/// The overview the backup pages wait for, as of a profile never set up.
fn answer_backup(window: &mut Window) {
    let overview = BackupOverview {
        settings: BackupSettingsView::default(),
        destinations: Vec::new(),
        health: BackupHealth::NotConfigured,
        last_run: None,
        last_verified_at: None,
        next_due_at: None,
        overdue: false,
        missed_runs: 0,
    };
    let event = Event::Backup(BackupEvent::Overview(Ok(Box::new(overview))));
    window.events.send(event).expect("the window listens");
    window.settle();
}

/// An upgrade stopped by its backup, then the choice of a destination (V124).
fn blocked_backup(window: &mut Window) {
    let legacy = DatasetState::UpgradeRequired {
        found: 1,
        legacy_layout: true,
    };
    *window = over(window, legacy);
    window.press("action.upgrade");
    let status = DatasetStatus {
        state: legacy,
        supported_schema: 3,
        app_version: "0.0.0-test".to_owned(),
        synthetic: true,
        last_verified_backup: None,
        pre_upgrade_backup: None,
    };
    let completion = Completion {
        status: Ok(status),
        error: Some(BackendError::PreOperationBackupFailed.into()),
    };
    let event = Event::Completed {
        generation: window.app.startup.generation(),
        completion,
    };
    window.events.send(event).expect("the window listens");
    // The screen takes the focus and scrolls to it.
    window.frame(vec![egui::Event::PointerGone], false);
    window.settle();
    window.press("action.choose_destination");
    answer_backup(window);
}
