//! The credit note review as the document boundary (V65, V104, V121): the
//! issue runs on the library lane and a validation that cannot be had blocks it.

use wl_backend_api::*;

use super::credit_notes_tests::{Desk, issue_plan, key_in, reviewing};
use crate::features::documents::documents_tests::{issued_document, run, view};

fn unavailable() -> Result<Outcome<CreditNoteView>> {
    Err(BackendError::PdfValidationFailed)
}

#[test]
fn fr_tpl_11_v121_a_failed_validation_blocks_the_credit_note_and_offers_the_way_out() {
    let mut desk: Desk = reviewing(Language::En);
    desk.backend.queue("issue_credit_note", issue_plan());
    desk.press("credit_notes.review.plan");
    desk.backend.queue("issue_credit_note", unavailable());
    let frame = desk.press("credit_notes.issue");

    for context in [
        "documents.validation.title",
        "documents.reason.failed",
        "documents.value.unverified",
        "documents.value.not_issued",
    ] {
        assert!(desk.offers(&frame, context), "{context}: {:?}", frame.texts);
    }
    let controls = desk.controls();
    assert!(controls.contains(&desk.screen.tr("documents.validation.choose_ordinary")));
    assert_eq!(desk.lane, 2);
}

#[test]
fn fr_tpl_11_v122_the_ordinary_choice_gets_its_own_key_and_the_next_note_defaults_again() {
    let mut desk: Desk = reviewing(Language::En);
    desk.backend.queue("issue_credit_note", issue_plan());
    desk.press("credit_notes.review.plan");
    desk.backend.queue("issue_credit_note", unavailable());
    desk.press("credit_notes.issue");
    desk.press("documents.validation.choose_ordinary");
    desk.backend.queue("issue_credit_note", issue_plan());
    desk.press("documents.ordinary.confirm");

    let calls = desk.calls("issue_credit_note");
    assert_eq!(calls.len(), 3, "{calls:?}");
    assert!(calls[2].contains("OrdinaryConfirmed"), "{calls:?}");
    assert_ne!(key_in(&calls[1]), key_in(&calls[2]));
    assert!(!calls[0].contains("OrdinaryConfirmed"));
}

#[test]
fn fr_tpl_15_v105_an_issued_credit_note_shows_the_stages_apart() {
    let mut desk: Desk = reviewing(Language::En);
    desk.backend.queue("issue_credit_note", issue_plan());
    desk.press("credit_notes.review.plan");
    let issued = Ok(Outcome::Applied(
        super::credit_notes_tests::view_with_original(
            6,
            "2026-0007",
            issued_document(WorkingCopy::Skipped(SkipReason::NoBusinessRoot)),
        ),
    ));
    desk.backend.queue("issue_credit_note", issued);
    let passed = view(40, RenditionRole::Original, ValidationView::Passed(run()));
    desk.backend.queue("document_get", Ok(passed));
    desk.read(
        super::credit_notes_tests::view_with_original(
            6,
            "2026-0007",
            issued_document(WorkingCopy::Skipped(SkipReason::NoBusinessRoot)),
        ),
        super::credit_notes_tests::invoice("0.00", "600.00"),
    );
    let frame = desk.press("credit_notes.issue");

    for context in [
        "documents.result.title",
        "documents.stage.pdf",
        "documents.stage.validation",
        "documents.stage.archive_status",
        "documents.reason.no_root",
    ] {
        assert!(desk.offers(&frame, context), "{context}: {:?}", frame.texts);
    }
    let controls = desk.controls();
    assert!(!controls.contains(&desk.screen.tr("credit_notes.issue")));
}
