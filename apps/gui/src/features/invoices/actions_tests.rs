//! The actions of one issued invoice (V20, FR-39 to FR-45): which are offered,
//! which are on or off and why, and what each one starts.

use eframe::egui;
use wl_backend_api::mock::MockBackend;
use wl_backend_api::*;

use super::invoices_tests::{Desk, detail, id, money, reference};
use super::model::Model;
use super::view_actions::{Availability, InvoiceAction, record_actions};
use crate::acceptance_tests::Window as Shell;
use crate::features::catalog::harness::{Frame, Screen};
use crate::features::documents::ArchiveStep;
use crate::features::documents::Ask;
use crate::features::documents::documents_tests::issued_document;
use crate::features::documents::documents_tests::{row, run, view};
use crate::features::documents::{self, Landed};
use crate::features::handoff::Handoff;
use crate::features::{Context, Feature, PageLayout};
use crate::layout_tests::harness::Size;
use crate::shell::Route;
use crate::widgets::button::ActionRole;
use crate::worker::Command;

const NINETEEN_DIGITS: &str = "9007199254740993.01";

const RECORD: &str = "invoices.action.record_payment";
const CREDIT: &str = "invoices.action.credit_note";
const OPEN: &str = "invoices.action.open_document";
const EXPORT: &str = "invoices.action.export_document";
const PAID: &str = "invoices.action.paid";
const BLOCKED: &str = "invoices.void.blocked";
const LOADING: &str = "shell.state.loading";

fn invoice(
    status: DocumentStatus,
    outstanding: Option<&str>,
    original: bool,
    blocked: bool,
) -> InvoiceDetail {
    let found = detail();
    let balance = found.balance.clone().expect("a balance");
    InvoiceDetail {
        status,
        balance: outstanding.map(|text| BalanceView {
            outstanding: money(text, "USD"),
            ..balance
        }),
        original: original.then(|| issued_document(WorkingCopy::Pending)),
        void_blockers: if blocked {
            vec![reference(RecordKind::CreditNote, 6, "CN-0001")]
        } else {
            Vec::new()
        },
        ..found
    }
}

/// What a row of the table offers: the label, then why it is off.
type Offered = Vec<(&'static str, Option<&'static str>)>;

fn offered(actions: &[InvoiceAction]) -> Offered {
    let reason = |action: &InvoiceAction| match action.availability {
        Availability::Enabled => None,
        Availability::Disabled { reason } => Some(reason),
    };
    actions.iter().map(|a| (a.label, reason(a))).collect()
}

struct Case {
    name: &'static str,
    detail: InvoiceDetail,
    busy: bool,
    expected: Offered,
}

fn cases() -> Vec<Case> {
    use DocumentStatus::{Draft, Issued, Void};
    let case = |name, detail, busy, expected| Case {
        name,
        detail,
        busy,
        expected,
    };
    vec![
        case(
            "issued, outstanding, archived",
            invoice(Issued, Some("100.00"), true, false),
            false,
            vec![
                (RECORD, None),
                (CREDIT, None),
                (OPEN, None),
                (EXPORT, None),
                ("invoices.void", None),
            ],
        ),
        case(
            "issued, settled, no archive",
            invoice(Issued, Some("0.00"), false, false),
            false,
            vec![
                (RECORD, Some(PAID)),
                (CREDIT, None),
                ("invoices.void", None),
            ],
        ),
        case(
            "issued, a negative outstanding is not above zero",
            invoice(Issued, Some("-5.00"), false, false),
            false,
            vec![
                (RECORD, Some(PAID)),
                (CREDIT, None),
                ("invoices.void", None),
            ],
        ),
        case(
            "issued, no balance",
            invoice(Issued, None, true, false),
            false,
            vec![
                (RECORD, Some(PAID)),
                (CREDIT, None),
                (OPEN, None),
                (EXPORT, None),
                ("invoices.void", None),
            ],
        ),
        case(
            "issued, 19 digits are above zero",
            invoice(Issued, Some(NINETEEN_DIGITS), false, false),
            false,
            vec![(RECORD, None), (CREDIT, None), ("invoices.void", None)],
        ),
        case(
            "issued, blocked void, the rest keep their state",
            invoice(Issued, Some("100.00"), true, true),
            false,
            vec![
                (RECORD, None),
                (CREDIT, None),
                (OPEN, None),
                (EXPORT, None),
                ("invoices.void", Some(BLOCKED)),
            ],
        ),
        case(
            "issued, blocked and settled",
            invoice(Issued, Some("0.00"), true, true),
            false,
            vec![
                (RECORD, Some(PAID)),
                (CREDIT, None),
                (OPEN, None),
                (EXPORT, None),
                ("invoices.void", Some(BLOCKED)),
            ],
        ),
        case(
            "issued and busy",
            invoice(Issued, Some("100.00"), true, true),
            true,
            vec![
                (RECORD, Some(LOADING)),
                (CREDIT, Some(LOADING)),
                (OPEN, Some(LOADING)),
                (EXPORT, Some(LOADING)),
                ("invoices.void", Some(LOADING)),
            ],
        ),
        case(
            "void, archived",
            invoice(Void, None, true, false),
            false,
            vec![("invoices.correct", None), (OPEN, None), (EXPORT, None)],
        ),
        case(
            "void, no archive",
            invoice(Void, Some("100.00"), false, false),
            false,
            vec![("invoices.correct", None)],
        ),
        case(
            "draft",
            invoice(Draft, Some("100.00"), false, false),
            false,
            vec![
                ("invoices.review", None),
                ("invoices.edit", None),
                ("invoices.discard", None),
                ("documents.record.preview", None),
            ],
        ),
        case(
            "draft and busy",
            invoice(Draft, None, false, false),
            true,
            vec![
                ("invoices.review", Some(LOADING)),
                ("invoices.edit", Some(LOADING)),
                ("invoices.discard", Some(LOADING)),
                ("documents.record.preview", Some(LOADING)),
            ],
        ),
    ]
}

#[test]
fn the_table_offers_each_status_its_own_actions_with_their_own_state() {
    for case in cases() {
        let actions = record_actions(&case.detail, case.busy);
        assert_eq!(offered(&actions), case.expected, "{}", case.name);
    }
}

#[test]
fn the_roles_are_primary_for_payment_destructive_for_void_and_discard() {
    use DocumentStatus::{Draft, Issued, Void};
    let role = |found: &InvoiceDetail, label| {
        let actions = record_actions(found, false);
        let action = actions.iter().find(|action| action.label == label);
        action.unwrap_or_else(|| panic!("{label}")).role
    };
    let issued = invoice(Issued, Some("100.00"), true, false);
    assert_eq!(role(&issued, RECORD), Some(ActionRole::Primary));
    assert_eq!(
        role(&issued, "invoices.void"),
        Some(ActionRole::Destructive)
    );
    for label in [CREDIT, OPEN, EXPORT] {
        assert_eq!(role(&issued, label), None, "{label}");
    }
    let draft = invoice(Draft, None, false, false);
    assert_eq!(
        role(&draft, "invoices.discard"),
        Some(ActionRole::Destructive)
    );
    let void = invoice(Void, None, true, false);
    assert_eq!(role(&void, "invoices.correct"), None);
}

#[test]
fn a_void_blocker_disables_only_void_and_busy_disables_all() {
    let free = invoice(DocumentStatus::Issued, Some("100.00"), true, false);
    let held = invoice(DocumentStatus::Issued, Some("100.00"), true, true);
    let (free, held) = (
        offered(&record_actions(&free, false)),
        offered(&record_actions(&held, false)),
    );
    let differing: Vec<_> = free.iter().zip(&held).filter(|(a, b)| a != b).collect();
    assert_eq!(differing.len(), 1, "{differing:?}");
    assert_eq!(differing[0].1.0, "invoices.void");

    for case in cases() {
        let busy = record_actions(&case.detail, true);
        assert!(
            busy.iter()
                .all(|action| matches!(action.availability, Availability::Disabled { .. })),
            "{}",
            case.name
        );
    }
}

#[test]
fn every_reason_exists_in_both_catalogs() {
    for case in cases() {
        for busy in [false, true] {
            for action in record_actions(&case.detail, busy) {
                let Availability::Disabled { reason } = action.availability else {
                    continue;
                };
                assert!(!reason.is_empty(), "{}", case.name);
                for language in [Language::En, Language::It] {
                    let words = crate::i18n::catalog(language).tr(reason);
                    assert_ne!(words, reason, "{reason} in {language:?}");
                }
            }
        }
        for action in record_actions(&case.detail, false) {
            for language in [Language::En, Language::It] {
                let words = crate::i18n::catalog(language).tr(action.label);
                assert_ne!(words, action.label, "{} in {language:?}", action.label);
            }
        }
    }
}

#[test]
fn a_void_invoice_offers_no_payment_and_no_credit_note_and_no_archive_no_documents() {
    let archived = invoice(DocumentStatus::Void, Some("100.00"), true, false);
    let labels: Vec<_> = record_actions(&archived, false)
        .iter()
        .map(|a| a.label)
        .collect();
    assert!(
        !labels.contains(&RECORD) && !labels.contains(&CREDIT),
        "{labels:?}"
    );
    let issued = invoice(DocumentStatus::Issued, Some("100.00"), false, false);
    let labels: Vec<_> = record_actions(&issued, false)
        .iter()
        .map(|a| a.label)
        .collect();
    assert!(
        !labels.contains(&OPEN) && !labels.contains(&EXPORT),
        "{labels:?}"
    );
}

#[test]
fn the_intents_are_the_ones_the_table_names() {
    let issued = invoice(DocumentStatus::Issued, Some("100.00"), true, false);
    let intents: Vec<String> = record_actions(&issued, false)
        .iter()
        .map(|action| format!("{:?}", action.intent))
        .collect();
    assert_eq!(
        intents,
        [
            "RecordPayment",
            "CreditNote",
            "OpenDocument",
            "ExportDocument",
            "Void"
        ]
    );
}

// --- the window ---

/// A module that keeps what it hands to another, which the shell would take.
struct Asking<'a> {
    inner: &'a mut Model,
    handoff: Option<Handoff>,
}

impl Feature for Asking<'_> {
    fn show(&mut self, ui: &mut egui::Ui, cx: &mut Context) {
        self.inner.show(ui, cx);
        if let Some(handoff) = cx.take_handoff() {
            self.handoff = Some(handoff);
        }
    }

    fn invalidate(&mut self) {
        self.inner.invalidate();
    }

    fn page_layout(&self) -> PageLayout {
        self.inner.page_layout()
    }
}

/// The desk over this invoice, and what pressing a control hands over.
fn pressed(found: InvoiceDetail, context: &'static str) -> Option<Handoff> {
    let mut desk = Desk::with_rows(Language::En, vec![super::invoices_tests::row()]);
    desk.backend.queue("invoice", Ok(found));
    desk.backend
        .queue("settlement", Ok(super::invoices_tests::settlement()));
    desk.open("2026-0005");
    desk.sync();
    let name = desk.screen.tr(context);
    let mut asking = Asking {
        inner: &mut desk.model,
        handoff: None,
    };
    desk.screen.press(&mut asking, &name);
    asking.handoff
}

fn same_currency(outstanding: &str) -> InvoiceDetail {
    InvoiceDetail {
        currency: "EUR".to_owned(),
        rate: None,
        base_total: None,
        balance: Some(BalanceView {
            outstanding: money(outstanding, "EUR"),
            ..detail().balance.expect("a balance")
        }),
        ..detail()
    }
}

#[test]
fn record_payment_hands_over_backend_text_only() {
    let Some(Handoff::Payment(start)) = pressed(same_currency(NINETEEN_DIGITS), RECORD) else {
        panic!("a payment start");
    };
    assert_eq!(start.client, ClientId(id(1)));
    assert_eq!(start.client_name, "Aster");
    assert_eq!(start.invoice, InvoiceId(id(5)));
    assert_eq!(start.invoice_name, "2026-0005");
    assert_eq!(start.currency, "EUR");
    assert_eq!(start.outstanding, Some(money(NINETEEN_DIGITS, "EUR")));
}

#[test]
fn an_unnumbered_invoice_is_named_by_its_code() {
    let found = InvoiceDetail {
        number: None,
        ..same_currency("100.00")
    };
    let Some(Handoff::Payment(start)) = pressed(found, RECORD) else {
        panic!("a payment start");
    };
    assert_eq!(start.invoice_name, "IV-5");
}

#[test]
fn a_foreign_currency_invoice_hands_over_no_amount() {
    let Some(Handoff::Payment(start)) = pressed(detail(), RECORD) else {
        panic!("a payment start");
    };
    assert_eq!(start.currency, "USD");
    assert_eq!(start.outstanding, None, "nothing of the base is copied");
}

#[test]
fn credit_note_hands_over_the_invoice() {
    let Some(Handoff::CreditNote(start)) = pressed(same_currency("100.00"), CREDIT) else {
        panic!("a credit note start");
    };
    assert_eq!(start.invoice, InvoiceId(id(5)));
}

#[test]
fn the_document_actions_ask_the_archive_for_their_own_step() {
    let archived = InvoiceDetail {
        original: Some(issued_document(WorkingCopy::Pending)),
        ..same_currency("100.00")
    };
    for (context, step) in [(OPEN, ArchiveStep::Open), (EXPORT, ArchiveStep::Export)] {
        let Some(Handoff::Document(Ask::Archive {
            record,
            issued,
            then,
        })) = pressed(archived.clone(), context)
        else {
            panic!("an archive ask for {context}");
        };
        assert_eq!(record.id, id(5));
        assert_eq!(record.number.as_deref(), Some("2026-0005"));
        assert!(issued.is_some());
        assert_eq!(then, step, "{context}");
    }
}

/// An issued invoice in the window, read from the scripted finance.
fn window_on_invoice(language: Language) -> Shell {
    let mut window = Shell::open(language, 1.0, Size::Wide);
    window.world.finance.invoice = Some(DocumentStatus::Issued);
    window.show(Route::Invoices);
    window.open_row("2026-0001");
    window
}

fn written(window: &Shell) -> Vec<&'static str> {
    let calls = window.world.finance.mock.calls();
    let writes = [
        "record_payment",
        "issue_credit_note",
        "create_credit_note_draft",
    ];
    calls
        .iter()
        .map(|call| call.method)
        .filter(|method| writes.contains(method))
        .collect()
}

#[test]
fn record_payment_opens_the_payment_form_prefilled_and_posts_nothing() {
    let mut window = window_on_invoice(Language::En);
    window.press("invoices.action.record_payment");

    assert_eq!(window.app.shell.routes.current(), Route::Payments);
    let payments = &window.app.shell.features.payments;
    let recording = payments.recording.as_ref().expect("the record form");
    let entries = &recording.flow.entries;
    assert_eq!(entries.client, Some(window.world.finance.client));
    assert_eq!(entries.allocations.len(), 1);
    let allocation = &entries.allocations[0];
    assert_eq!(
        allocation.document_amount,
        window.world.finance.outstanding()
    );
    assert_eq!(allocation.cash_amount, "");
    assert_eq!((entries.amount.as_str(), entries.rate.as_str()), ("", ""));
    assert!(written(&window).is_empty(), "{:?}", written(&window));
}

#[test]
fn credit_note_opens_the_draft_form_for_that_invoice_and_issues_nothing() {
    let mut window = window_on_invoice(Language::En);
    window.press("invoices.action.credit_note");

    assert_eq!(window.app.shell.routes.current(), Route::CreditNotes);
    let editor = window.app.shell.features.credit_notes.editor.as_ref();
    let invoice = editor.and_then(|editor| editor.entries.invoice);
    assert_eq!(invoice, Some(InvoiceId(id(5))));
    assert!(written(&window).is_empty(), "{:?}", written(&window));
}

/// A dirty record form in the payments module, while the invoice is open.
fn dirty_payments(window: &mut Shell) {
    let payments = &mut window.app.shell.features.payments;
    payments.new_payment();
    let recording = payments.recording.as_mut().expect("a form");
    recording.flow.entries.notes = "typed".to_owned();
    assert!(window.app.shell.features.payments.is_dirty());
}

#[test]
fn over_a_dirty_form_the_guard_asks_and_keep_editing_starts_nothing() {
    let mut window = window_on_invoice(Language::En);
    dirty_payments(&mut window);
    window.press("invoices.action.record_payment");
    assert!(window.app.shell.modal_open(), "V43 asks first");
    assert_eq!(window.tr("shell.unsaved.keep"), window.focused());

    window.press("shell.unsaved.keep");
    assert!(!window.app.shell.modal_open());
    assert_eq!(window.app.shell.routes.current(), Route::Invoices);
    let payments = &window.app.shell.features.payments;
    let entries = &payments.recording.as_ref().expect("the form").flow.entries;
    assert_eq!(
        (entries.notes.as_str(), entries.allocations.len()),
        ("typed", 0)
    );
    window.app.hand_over();
    let entries = &window.app.shell.features.payments.recording;
    assert_eq!(
        entries.as_ref().expect("the form").flow.entries.notes,
        "typed"
    );
}

#[test]
fn over_a_dirty_form_discard_starts_the_prefilled_flow() {
    let mut window = window_on_invoice(Language::En);
    dirty_payments(&mut window);
    window.press("invoices.action.record_payment");
    window.press("shell.unsaved.discard");

    assert_eq!(window.app.shell.routes.current(), Route::Payments);
    let payments = &window.app.shell.features.payments;
    let entries = &payments.recording.as_ref().expect("the form").flow.entries;
    assert_eq!((entries.notes.as_str(), entries.allocations.len()), ("", 1));
    assert!(!payments.is_dirty());
}

#[test]
fn over_a_dirty_form_a_refused_save_starts_nothing() {
    let mut window = window_on_invoice(Language::En);
    dirty_payments(&mut window);
    window.press("invoices.action.record_payment");
    window.press("shell.unsaved.save");

    assert_eq!(window.app.shell.routes.current(), Route::Invoices);
    let payments = &window.app.shell.features.payments;
    let entries = &payments.recording.as_ref().expect("the form").flow.entries;
    assert_eq!(
        (entries.notes.as_str(), entries.allocations.len()),
        ("typed", 0)
    );
    assert!(written(&window).is_empty(), "{:?}", written(&window));
}

/// The documents module over the ask an invoice made, on a scripted backend.
struct Archive {
    screen: Screen,
    model: documents::Model,
    backend: MockBackend,
}

impl Archive {
    fn asked(ask: Ask) -> Self {
        let backend = MockBackend::new();
        let rows = vec![
            row(40, RenditionRole::Original, Language::It),
            row(41, RenditionRole::Regeneration, Language::En),
        ];
        let page = Page {
            rows,
            next: None,
            total: None,
        };
        backend.queue("document_list", Ok(page));
        let original = view(40, RenditionRole::Original, ValidationView::Passed(run()));
        backend.queue("document_get", Ok(original));
        let mut model = documents::Model::default();
        model.open(ask);
        Self {
            screen: Screen::new(Language::En),
            model,
            backend,
        }
    }

    fn sync(&mut self) -> Frame {
        loop {
            let frame = self.screen.settle(&mut self.model);
            let commands = std::mem::take(&mut self.screen.commands);
            if commands.is_empty() {
                return frame;
            }
            for command in commands {
                let Command::Documents(tag, request) = command else {
                    panic!("only document commands");
                };
                let reply = documents::worker::handle(&self.backend, &self.backend, request);
                let Landed::Own(reply) = documents::land(tag, reply) else {
                    panic!("an own reply");
                };
                self.model.apply(tag, reply);
            }
        }
    }

    fn opened(&self) -> usize {
        let calls = self.backend.calls();
        calls
            .iter()
            .filter(|call| call.method == "document_open")
            .count()
    }
}

fn archived_ask(context: &'static str) -> Ask {
    let archived = InvoiceDetail {
        original: Some(issued_document(WorkingCopy::Pending)),
        ..same_currency("100.00")
    };
    let Some(Handoff::Document(ask)) = pressed(archived, context) else {
        panic!("an archive ask");
    };
    ask
}

#[test]
fn open_issued_document_opens_the_original_once_and_export_writes_nothing_yet() {
    let mut archive = Archive::asked(archived_ask(OPEN));
    archive
        .backend
        .queue("document_open", Ok(DesktopOutcome::Done));
    archive.sync();
    assert_eq!(archive.opened(), 1);

    let mut archive = Archive::asked(archived_ask(EXPORT));
    archive.sync();
    assert_eq!(archive.opened(), 0);
    let saved = archive.backend.calls();
    assert!(saved.iter().all(|call| call.method != "document_save_as"));
}

#[test]
fn a_missing_archive_file_shows_the_error_and_retry_repeats_the_open() {
    let mut archive = Archive::asked(archived_ask(OPEN));
    for _ in 0..2 {
        archive
            .backend
            .queue::<DesktopOutcome>("document_open", Err(BackendError::NotFound));
    }
    let frame = archive.sync();
    let words = archive.screen.tr("failure.not_found");
    assert!(frame.shows(&words), "{:?}", frame.texts);
    let retry = archive.screen.tr("shell.state.retry");
    archive.screen.press(&mut archive.model, &retry);
    archive.sync();
    assert_eq!(archive.opened(), 2);
}

#[test]
fn the_action_row_wraps_inside_the_minimum_window_in_both_languages() {
    use super::invoices_tests::bar_window::Window;
    for language in [Language::En, Language::It] {
        let archived = invoice(DocumentStatus::Issued, Some("100.00"), true, false);
        let mut desk = Desk::with_rows(language, vec![super::invoices_tests::row()]);
        desk.backend.queue("invoice", Ok(archived));
        desk.backend
            .queue("settlement", Ok(super::invoices_tests::settlement()));
        desk.open("2026-0005");
        desk.sync();
        let mut window = Window::new(language, (900.0, 640.0));
        let seen = window.settle(&mut desk.model, Vec::new());
        let viewport = window.viewport();
        for label in [RECORD, CREDIT, OPEN, EXPORT, "invoices.void"] {
            let name = crate::i18n::catalog(language).tr(label);
            let rect = seen.rect(name);
            assert!(
                viewport.contains_rect(rect),
                "{name:?} in {language:?}: {rect:?}"
            );
        }
    }
}
