//! FR-38: the one table that says which modules a write makes stale.

use eframe::egui;
use wl_backend_api::{
    CapabilityClass, CreditNoteId, FsOperationId, FsOperationKind, FsOperationReport,
    FsOperationState, InvoiceId, Language, OperationId, Page, RecordId,
};

use super::invalidation::{Module, invalidates};
use super::stale::written;
use crate::app::App;
use crate::features::documents::stages::Evidence;
use crate::features::settings::{folders, numbering};
use crate::features::{Context, credit_notes, files, invoices};
use crate::messages::Failure;
use crate::worker::{Event, RequestTag, Tags};

const SOURCE: &str = include_str!("invalidation.rs");

/// Writes that change nothing a module caches.
const NOTHING_STALE: [OperationId; 6] = [
    OperationId::DemoIncrement,
    // Staging builds a separate dataset; abandoning discards it.
    OperationId::MigrationStage,
    OperationId::MigrationAbandon,
    OperationId::ViewSave,
    OperationId::ViewRename,
    OperationId::ViewDelete,
];

fn set(operation: OperationId) -> Vec<Module> {
    let mut modules = invalidates(operation).to_vec();
    modules.sort_by_key(|m| *m as u8);
    modules
}

fn sorted(mut modules: Vec<Module>) -> Vec<Module> {
    modules.sort_by_key(|m| *m as u8);
    modules
}

#[test]
fn fr_ux_05_executor_invoice_issue_invalidates_the_listed_modules() {
    assert_eq!(
        set(OperationId::InvoiceIssue),
        sorted(vec![
            Module::Invoices,
            Module::Accounts,
            Module::Payments,
            Module::Documents,
            Module::Settings
        ])
    );
}

#[test]
fn fr_ux_05_executor_the_table_has_no_wildcard_arm() {
    let start = SOURCE.find("// TABLE-START").expect("start marker");
    let end = SOURCE.find("// TABLE-END").expect("end marker");
    let table = &SOURCE[start..end];
    let wildcard = ["_", " =>"].concat();
    assert!(
        !table.contains(&wildcard),
        "a wildcard arm hides new operations"
    );
    assert!(table.contains("OperationId::InvoiceIssue"));
}

#[test]
fn fr_ux_05_executor_reads_invalidate_nothing_and_writes_something() {
    for &operation in OperationId::ALL {
        let class = operation.spec().capability;
        let modules = invalidates(operation);
        match class {
            CapabilityClass::Read => assert!(modules.is_empty(), "{}", operation.code()),
            CapabilityClass::Export => {}
            _ if NOTHING_STALE.contains(&operation) => assert!(modules.is_empty()),
            _ => assert!(
                !modules.is_empty(),
                "{} invalidates nothing",
                operation.code()
            ),
        }
    }
}

#[test]
fn fr_ux_05_executor_no_operation_lists_a_module_twice() {
    for &operation in OperationId::ALL {
        let modules = set(operation);
        let mut unique = modules.clone();
        unique.dedup();
        assert_eq!(modules, unique, "{}", operation.code());
    }
}

#[test]
fn fr_ux_05_executor_the_hand_lists_of_the_window_are_covered() {
    // app.rs invalidated these by hand after each finance write.
    let payments = set(OperationId::PaymentRecord);
    for module in [
        Module::Accounts,
        Module::Invoices,
        Module::Jobs,
        Module::CreditNotes,
        Module::Refunds,
    ] {
        assert!(payments.contains(&module), "{module:?}");
    }
    let refund = set(OperationId::RefundRecord);
    for module in [Module::Accounts, Module::CreditNotes, Module::Invoices] {
        assert!(refund.contains(&module), "{module:?}");
    }
    assert!(set(OperationId::SettingsSetBaseCurrency).contains(&Module::Rates));
    assert!(set(OperationId::BatchInvoiceCommit).contains(&Module::Jobs));
}

// C-10: what an issue and a business folder change make stale (FR-20 to FR-24).

fn tag() -> RequestTag {
    Tags::default().next("test")
}

fn report() -> FsOperationReport {
    FsOperationReport {
        id: FsOperationId(RecordId::from_bytes([7; 16])),
        kind: FsOperationKind::Relocate,
        state: FsOperationState::Done,
        total_steps: 1,
        done_steps: 1,
    }
}

fn evidence() -> Box<Evidence> {
    Box::new(Evidence::Refused(Failure::BackendUnavailable))
}

fn note() -> CreditNoteId {
    CreditNoteId(RecordId::from_bytes([6; 16]))
}

#[test]
fn c10_written_maps_the_issue_and_folder_events_to_their_operation() {
    let invoice = InvoiceId(RecordId::from_bytes([5; 16]));
    let cases = [
        (
            Event::Invoices(
                tag(),
                Ok(invoices::worker::Reply::Issued(invoice, evidence())),
            ),
            (OperationId::InvoiceIssue, Module::Invoices),
        ),
        (
            Event::CreditNotes(tag(), Ok(credit_notes::worker::Reply::Saved(note(), 1))),
            (OperationId::CreditNoteIssue, Module::CreditNotes),
        ),
        (
            Event::CreditNotes(
                tag(),
                Ok(credit_notes::worker::Reply::Issued(note(), 1, evidence())),
            ),
            (OperationId::CreditNoteIssue, Module::CreditNotes),
        ),
        (
            Event::CreditNotes(tag(), Ok(credit_notes::worker::Reply::Discarded)),
            (OperationId::CreditNoteIssue, Module::CreditNotes),
        ),
        (
            Event::Folders(tag(), Ok(folders::Reply::RootSet)),
            (OperationId::BusinessRootSet, Module::Settings),
        ),
        (
            Event::Files(tag(), Ok(files::worker::Reply::Relocated(report()))),
            (OperationId::RelocationRun, Module::Files),
        ),
        (
            Event::Files(tag(), Ok(files::worker::Reply::Recovered(Vec::new()))),
            (OperationId::RelocationRun, Module::Files),
        ),
    ];
    for (event, expected) in cases {
        assert_eq!(written(&event), Some(expected));
    }
}

#[test]
fn c10_a_refused_write_marks_nothing() {
    let failed = || Failure::BackendUnavailable;
    let events = [
        Event::Invoices(tag(), Err(failed())),
        Event::CreditNotes(tag(), Err(failed())),
        Event::Folders(tag(), Err(failed())),
        Event::Files(tag(), Err(failed())),
    ];
    for event in events {
        assert_eq!(written(&event), None);
    }
}

#[test]
fn c10_the_table_pins_the_five_sets() {
    assert_eq!(
        set(OperationId::CreditNoteIssue),
        sorted(vec![
            Module::CreditNotes,
            Module::Invoices,
            Module::Accounts,
            Module::Payments,
            Module::Refunds,
            Module::Documents,
            Module::Settings
        ])
    );
    let business_root = sorted(vec![Module::Settings, Module::Files, Module::Knowledge]);
    assert_eq!(set(OperationId::BusinessRootSet), business_root);
    let root_move = sorted(vec![
        Module::Files,
        Module::Documents,
        Module::Settings,
        Module::Knowledge,
    ]);
    assert_eq!(set(OperationId::RelocationRun), root_move);
    assert_eq!(set(OperationId::FilesRecover), root_move);
}

#[test]
fn c10_the_other_settings_writes_still_invalidate_settings_alone() {
    for operation in [
        OperationId::IssuerSave,
        OperationId::ValidatorSet,
        OperationId::FolderTemplateSave,
    ] {
        assert_eq!(
            set(operation),
            vec![Module::Settings],
            "{}",
            operation.code()
        );
    }
}

fn empty_page<T>() -> Page<T> {
    Page {
        rows: Vec::new(),
        next: None,
        total: None,
    }
}

#[test]
fn c10_an_issue_reads_numbering_again_and_keeps_the_open_editor() {
    let (commands, _sent) = std::sync::mpsc::channel();
    let (_events, received) = std::sync::mpsc::channel();
    let mut app = App::headless(&egui::Context::default(), commands, received);
    let mut tags = Tags::default();
    let numbering = &mut app.shell.features.settings.numbering;
    let read = numbering.list.refresh(&mut tags, "numbering_list", false);
    numbering.list.accept(read, Ok(empty_page()));
    let mut queued = Vec::new();
    let mut cx = Context::new(Language::En, &mut tags, &mut queued);
    numbering.act(numbering::Intent::New, &mut cx);
    numbering.act(numbering::Intent::Select(0), &mut cx);
    let editor = numbering.editor.as_mut().expect("an open editor");
    let numbering::Form::Format { prefix, .. } = &mut editor.form else {
        panic!("a format editor");
    };
    prefix.push_str("NC-");
    assert!(!numbering.list.needs_load());

    let issued = Event::Invoices(
        tags.next("invoices_commit"),
        Ok(invoices::worker::Reply::Issued(
            InvoiceId(RecordId::from_bytes([5; 16])),
            evidence(),
        )),
    );
    app.apply(issued);

    let numbering = &mut app.shell.features.settings.numbering;
    assert!(numbering.list.needs_load(), "the list is requested again");
    assert!(numbering.is_dirty(), "the typed values are kept");
    assert_eq!(numbering.selected, Some(0));
    let editor = numbering.editor.as_ref().expect("the editor is kept");
    let numbering::Form::Format { prefix, .. } = &editor.form else {
        panic!("a format editor");
    };
    assert_eq!(prefix, "NC-");
}
