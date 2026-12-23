//! The issue review as the document boundary (V104, V105, V121, V122): the
//! options go into the request, the issue runs on the library lane, a
//! validation that cannot be had blocks it with the way out named, and only
//! the backend's evidence completes a stage.

use wl_backend_api::*;

use super::invoices_tests::{day, detail, id};
use super::write_tests::{applied, asked, draft, issue_plan, key_in, opened, reviewing};
use crate::features::documents::documents_tests::{issued_document, run, view};

fn unavailable() -> Result<Outcome<InvoiceDetail>> {
    Err(BackendError::ValidationUnavailable(
        ValidatorProblem::NotConfigured,
    ))
}

/// A review whose commit was refused for want of a validator.
fn blocked() -> super::invoices_tests::Desk {
    let mut desk = reviewing(Language::En);
    desk.backend.queue("issue_invoice", issue_plan());
    desk.press("invoices.review.plan");
    desk.backend.queue("issue_invoice", unavailable());
    desk.press("invoices.issue");
    desk
}

#[test]
fn fr_tpl_10_the_issue_runs_on_the_library_lane() {
    let mut desk = reviewing(Language::En);
    desk.backend.queue("issue_invoice", issue_plan());
    desk.press("invoices.review.plan");
    desk.backend.queue("issue_invoice", applied());
    desk.backend.queue("invoice", Ok(detail()));
    desk.backend
        .queue("settlement", Ok(super::invoices_tests::settlement()));
    desk.press("invoices.issue");

    assert_eq!(desk.lane, 2, "the dry run and the confirmation");
}

#[test]
fn fr_tpl_11_v121_an_unavailable_validator_blocks_issue_and_names_the_way_out() {
    let mut desk = blocked();
    let frame = desk.sync();

    for context in [
        "documents.validation.title",
        "documents.reason.not_configured",
        "documents.value.unverified",
        "documents.value.not_issued",
        "documents.value.passed",
    ] {
        assert!(desk.shows(&frame, context), "{context}: {:?}", frame.texts);
    }
    let controls = desk.controls();
    for action in [
        "documents.validation.retry",
        "documents.validation.choose_ordinary",
    ] {
        assert!(
            controls.contains(&desk.screen.tr(action)),
            "{action}: {controls:?}"
        );
    }
    assert!(
        !frame.shows("2026-0005"),
        "nothing was numbered: {:?}",
        frame.texts
    );
}

#[test]
fn fr_tpl_11_v121_retry_sends_the_same_commit_again() {
    let mut desk = blocked();
    desk.backend.queue("issue_invoice", unavailable());
    desk.press("documents.validation.retry");

    let calls = asked(&desk, "issue_invoice");
    assert_eq!(calls.len(), 3, "{calls:?}");
    assert_eq!(calls[1], calls[2], "the same key and the same plan");
}

#[test]
fn fr_tpl_11_v122_ordinary_pdf_is_for_this_document_only_and_cancel_keeps_the_draft() {
    let mut desk = blocked();
    let frame = desk.press("documents.validation.choose_ordinary");
    for context in [
        "documents.ordinary.title",
        "documents.ordinary.no_claim",
        "documents.ordinary.this_document",
        "documents.ordinary.not_generated",
    ] {
        assert!(desk.shows(&frame, context), "{context}: {:?}", frame.texts);
    }

    let frame = desk.press("documents.ordinary.cancel");
    assert!(
        desk.shows(&frame, "documents.validation.title"),
        "back on the review"
    );
    assert_eq!(asked(&desk, "issue_invoice").len(), 2, "nothing was sent");
    assert!(
        !desk
            .model
            .operation
            .as_ref()
            .expect("a review")
            .entries
            .document
            .ordinary
    );
}

#[test]
fn fr_tpl_11_v122_confirming_asks_for_a_new_plan_with_a_new_key() {
    let mut desk = blocked();
    desk.press("documents.validation.choose_ordinary");
    desk.backend.queue("issue_invoice", issue_plan());
    desk.press("documents.ordinary.confirm");

    let mut issued = detail();
    issued.original = Some(issued_document(WorkingCopy::Published(FileEntryId(id(70)))));
    desk.backend
        .queue("issue_invoice", Ok(Outcome::Applied(issued.clone())));
    let ordinary = view(40, RenditionRole::Original, ValidationView::NotRequested);
    desk.backend.queue("document_get", Ok(ordinary));
    desk.backend.queue("invoice", Ok(issued));
    desk.backend
        .queue("settlement", Ok(super::invoices_tests::settlement()));
    desk.press("invoices.issue");

    let calls = asked(&desk, "issue_invoice");
    assert_eq!(calls.len(), 4, "{calls:?}");
    assert!(
        calls[..2]
            .iter()
            .all(|call| !call.contains("OrdinaryConfirmed")),
        "{calls:?}"
    );
    assert!(
        calls[2].contains("DryRun") && calls[2].contains("OrdinaryConfirmed"),
        "{calls:?}"
    );
    assert!(
        calls[3].contains("Confirm(") && calls[3].contains("OrdinaryConfirmed"),
        "{calls:?}"
    );
    assert_ne!(
        key_in(&calls[1]),
        key_in(&calls[2]),
        "another payload, another key"
    );
    assert_eq!(key_in(&calls[2]), key_in(&calls[3]));
}

#[test]
fn fr_tpl_11_the_next_document_defaults_to_pdf_a_again() {
    let mut desk = blocked();
    desk.press("documents.validation.choose_ordinary");
    desk.backend.queue("issue_invoice", issue_plan());
    desk.press("documents.ordinary.confirm");
    desk.press("shell.commit.cancel");

    desk.backend.queue(
        "finance_today",
        Ok::<_, BackendError>(super::invoices_tests::day("2026-03-02")),
    );
    desk.press("invoices.review");
    desk.backend.queue("issue_invoice", issue_plan());
    desk.press("invoices.review.plan");

    let last = asked(&desk, "issue_invoice").pop().expect("a call");
    assert!(!last.contains("OrdinaryConfirmed"), "{last}");
    assert!(last.contains("format: PdfA2u"), "{last}");
}

#[test]
fn fr_tpl_15_v105_after_the_issue_the_stages_are_separate_and_no_issue_action_remains() {
    let mut desk = reviewing(Language::En);
    desk.backend.queue("issue_invoice", issue_plan());
    desk.press("invoices.review.plan");
    let mut issued = detail();
    issued.original = Some(issued_document(WorkingCopy::Pending));
    desk.backend
        .queue("issue_invoice", Ok(Outcome::Applied(issued.clone())));
    let passed = view(40, RenditionRole::Original, ValidationView::Passed(run()));
    desk.backend.queue("document_get", Ok(passed));
    desk.backend.queue("invoice", Ok(issued));
    desk.backend
        .queue("settlement", Ok(super::invoices_tests::settlement()));
    let frame = desk.press("invoices.issue");

    for context in [
        "documents.result.title",
        "documents.stage.document_id",
        "documents.stage.issuance",
        "documents.stage.pdf",
        "documents.stage.validation",
        "documents.stage.archive_status",
    ] {
        assert!(desk.shows(&frame, context), "{context}: {:?}", frame.texts);
    }
    assert!(
        desk.shows(&frame, "documents.outcome.pending"),
        "the copy is not done"
    );
    let controls = desk.controls();
    for issue in [
        "invoices.issue",
        "invoices.review",
        "documents.validation.retry",
    ] {
        assert!(
            !controls.contains(&desk.screen.tr(issue)),
            "{issue}: {controls:?}"
        );
    }
    for action in [
        "invoices.action.open_document",
        "invoices.action.export_document",
    ] {
        assert!(
            controls.contains(&desk.screen.tr(action)),
            "{action}: {controls:?}"
        );
    }
}

#[test]
fn fr_tpl_21_the_language_and_the_format_are_part_of_the_plan() {
    let mut desk = reviewing(Language::It);
    desk.backend.queue("issue_invoice", issue_plan());
    desk.press("invoices.review.plan");
    let issue = desk.screen.tr("invoices.issue");
    assert!(desk.controls().contains(&issue));

    desk.press("documents.language.en");
    assert!(!desk.controls().contains(&issue), "the plan is withdrawn");
    desk.backend.queue("issue_invoice", issue_plan());
    desk.press("invoices.review.plan");
    let last = asked(&desk, "issue_invoice").pop().expect("a call");
    assert!(
        last.contains("language: Some(En)"),
        "not the interface language: {last}"
    );
}

#[test]
fn fr_tpl_21_a_template_of_the_library_is_offered_beside_the_default() {
    let mut desk = opened(Language::En, draft());
    let row = TemplateRow {
        id: TemplateId(id(60)),
        code: "invoice-standard".to_owned(),
        doc_type: DocumentType::Invoice,
        origin: TemplateOrigin::Builtin,
        name: LocalizedText {
            it: "Fattura standard".to_owned(),
            en: "Standard invoice".to_owned(),
        },
        latest_published: Some(TemplateVersionRef {
            template: TemplateId(id(60)),
            version: TemplateVersionId(id(61)),
            version_no: 3,
        }),
        registered: true,
        revision: Some(1),
    };
    desk.backend.queue(
        "template_list",
        Ok(Page {
            rows: vec![row],
            next: None,
            total: None,
        }),
    );
    desk.backend
        .queue("finance_today", Ok::<_, BackendError>(day("2026-03-02")));
    let frame = desk.press("invoices.review");

    assert!(
        desk.shows(&frame, "documents.template.default"),
        "{:?}",
        frame.texts
    );
    assert!(frame.shows("Standard invoice"), "{:?}", frame.texts);
    assert!(asked(&desk, "template_list")[0].contains("Invoice"));
}
