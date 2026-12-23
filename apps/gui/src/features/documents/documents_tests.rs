//! The preview (V29), the stages of an issue (V104, V105, V121) and the issued
//! archive (V123): a failure is never a blank success, only backend evidence
//! completes a stage, and a licence gap is never hidden.

use std::collections::BTreeSet;

use eframe::egui;
use wl_backend_api::mock::MockBackend;
use wl_backend_api::*;

use super::stages::{self, Evidence, Issued, Outcome, Stage};
use super::worker::handle;
use super::{ArchiveStep, Ask, Landed, Model, land};
use crate::features::Feature;
use crate::features::catalog::harness::{Frame, Screen};
use crate::layout_tests::{Size, run_scene};
use crate::messages::Failure;
use crate::shell::Route;
use crate::worker::{Command, RequestTag, Tags};

pub(crate) fn id(n: u8) -> RecordId {
    RecordId::from_bytes([n; 16])
}

pub(crate) fn record(number: Option<&str>) -> RecordRef {
    RecordRef {
        kind: RecordKind::Invoice,
        id: id(5),
        code: Some("IV-5".to_owned()),
        number: number.map(str::to_owned),
    }
}

pub(crate) fn row(n: u8, role: RenditionRole, language: Language) -> RenditionRow {
    RenditionRow {
        id: RenditionId(id(n)),
        record: record(Some("2026-0005")),
        doc_type: DocumentType::Invoice,
        role,
        language,
        format: PdfFormat::PdfA2u,
        created_at: UtcTimestamp::from_unix_millis(1_700_000_000_000).expect("a time"),
    }
}

pub(crate) fn run() -> ValidatorRun {
    ValidatorRun {
        tool: "veraPDF".to_owned(),
        version: "1.26.2".to_owned(),
        profile: "PDF/A-2U".to_owned(),
        report_sha256: "cd".repeat(32),
    }
}

pub(crate) fn view(n: u8, role: RenditionRole, validation: ValidationView) -> RenditionView {
    let language = if role == RenditionRole::Regeneration {
        Language::En
    } else {
        Language::It
    };
    RenditionView {
        id: RenditionId(id(n)),
        record: record(Some("2026-0005")),
        doc_type: DocumentType::Invoice,
        role,
        template: TemplateVersionRef {
            template: TemplateId(id(60)),
            version: TemplateVersionId(id(61)),
            version_no: 3,
        },
        language,
        format: PdfFormat::PdfA2u,
        choice: ArchiveChoice::PdfA2u,
        validation,
        pdf_sha256: "ab".repeat(32),
        pdf_bytes: 52_000,
        page_count: 2,
        compiler: "typst 0.14.2".to_owned(),
        fonts_sha256: "ef".repeat(32),
        captured_after_issue: false,
        integrity: IntegrityState::Intact,
        warnings: Vec::new(),
        created_at: UtcTimestamp::from_unix_millis(1_700_000_000_000).expect("a time"),
    }
}

pub(crate) fn issued_document(copy: WorkingCopy) -> IssuedDocument {
    IssuedDocument {
        rendition: row(40, RenditionRole::Original, Language::It),
        working_copy: copy,
    }
}

fn pages(count: u32, draft: bool) -> PreviewPages {
    reply(count, draft, &[1])
}

/// A reply with `count` pages in all, carrying those numbered `indexes`.
fn reply(count: u32, draft: bool, indexes: &[u32]) -> PreviewPages {
    let raster = |&index: &u32| RasterPage {
        index,
        width: 8,
        height: 8,
        rgba: vec![255; 8 * 8 * 4],
    };
    PreviewPages {
        page_count: count,
        draft,
        pages: indexes.iter().map(raster).collect(),
        warnings: Vec::new(),
    }
}

fn exported(complete: bool, omitted: &[&str]) -> ExportedFile {
    ExportedFile {
        file_name: "bundle.zip".to_owned(),
        media_type: "application/zip".to_owned(),
        sha256: "12".repeat(32),
        bytes: Vec::new(),
        complete,
        omitted: omitted.iter().map(|name| (*name).to_owned()).collect(),
    }
}

struct Desk {
    screen: Screen,
    model: Model,
    backend: MockBackend,
    /// The previews asked for; the preview thread answers them in the window.
    asked: Vec<(RequestTag, PreviewRequest)>,
}

impl Desk {
    fn new(language: Language) -> Self {
        Self {
            screen: Screen::new(language),
            model: Model::default(),
            backend: MockBackend::new(),
            asked: Vec::new(),
        }
    }

    fn previewing(language: Language) -> Self {
        let mut desk = Self::new(language);
        desk.model.open(Ask::Preview {
            record: record(None),
            doc_type: DocumentType::Invoice,
            language: Language::It,
        });
        desk
    }

    fn archived(copy: WorkingCopy, validation: ValidationView) -> Self {
        let mut desk = Self::new(Language::En);
        desk.queue_archive(validation);
        desk.model.open(Ask::Archive {
            record: record(Some("2026-0005")),
            issued: Some(issued_document(copy)),
            then: ArchiveStep::Show,
        });
        desk
    }

    /// An archive asked for with a step to take once it is read.
    fn asked_to(then: ArchiveStep, issued: Option<IssuedDocument>) -> Self {
        let mut desk = Self::new(Language::En);
        desk.queue_archive(ValidationView::Passed(run()));
        desk.model.open(Ask::Archive {
            record: record(Some("2026-0005")),
            issued,
            then,
        });
        desk
    }

    fn queue_archive(&mut self, validation: ValidationView) {
        let rows = vec![
            row(40, RenditionRole::Original, Language::It),
            row(41, RenditionRole::Regeneration, Language::En),
        ];
        self.backend.queue(
            "document_list",
            Ok(Page {
                rows,
                next: None,
                total: None,
            }),
        );
        let original = view(40, RenditionRole::Original, validation);
        self.backend.queue("document_get", Ok(original));
    }

    /// Answers what was asked for, except the previews, until nothing more is.
    fn sync(&mut self) -> Frame {
        loop {
            let frame = self.screen.settle(&mut self.model);
            let commands = std::mem::take(&mut self.screen.commands);
            if commands.is_empty() {
                return frame;
            }
            for command in commands {
                match command {
                    Command::Preview(tag, request) => self.asked.push((tag, *request)),
                    Command::Documents(tag, request) => {
                        let reply = handle(&self.backend, &self.backend, request);
                        let Landed::Own(reply) = land(tag, reply) else {
                            panic!("an own reply");
                        };
                        self.model.apply(tag, reply);
                    }
                    _ => panic!("only document commands"),
                }
            }
        }
    }

    fn answer(&mut self, result: std::result::Result<PreviewPages, Failure>) -> Frame {
        let (tag, _) = self.asked.last().expect("a preview asked");
        self.model.apply_preview(*tag, result);
        self.sync()
    }

    /// The first and last page of the request asked last.
    fn asked_pages(&self) -> (u32, u32) {
        let (_, request) = self.asked.last().expect("a preview asked");
        (request.first_page, request.last_page)
    }

    /// The text alternative of the page drawn.
    fn alt(&self, page: u32, count: u32) -> String {
        let (page, count) = (page.to_string(), count.to_string());
        crate::i18n::catalog(self.screen.language).tr_args(
            "documents.preview.alt",
            &[("page", &page), ("count", &count)],
        )
    }

    /// Two pages, with page 1 shown and page 2 asked for.
    fn on_the_way_to_page_2() -> Self {
        let mut desk = Self::previewing(Language::En);
        desk.sync();
        desk.answer(Ok(pages(2, true)));
        desk.press("documents.preview.next");
        desk
    }

    fn press(&mut self, context: &'static str) -> Frame {
        let name = self.screen.tr(context);
        self.sync();
        self.screen.press(&mut self.model, &name);
        self.sync()
    }

    fn enter(&mut self, context: &'static str, text: &str) {
        let name = self.screen.tr(context);
        self.sync();
        self.screen.enter(&mut self.model, &name, text);
        self.sync();
    }

    fn shows(&self, frame: &Frame, context: &'static str) -> bool {
        frame.shows(&self.screen.tr(context))
    }

    fn controls(&mut self) -> BTreeSet<String> {
        let tab = egui::Event::Key {
            key: egui::Key::Tab,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::default(),
        };
        let mut seen = BTreeSet::new();
        for _ in 0..60 {
            self.screen.frame(&mut self.model, vec![tab.clone()]);
            seen.insert(self.screen.settle(&mut self.model).focused);
        }
        seen.remove("");
        seen
    }

    fn calls(&self, method: &str) -> Vec<String> {
        let calls = self.backend.calls().into_iter();
        let found = calls.filter(|call| call.method == method);
        found.map(|call| call.arguments).collect()
    }
}

fn issued(copy: WorkingCopy, validation: ValidationView) -> Evidence {
    Evidence::Issued(Box::new(Issued {
        number: Some("2026-0005".to_owned()),
        document: issued_document(copy),
        rendition: Ok(view(40, RenditionRole::Original, validation)),
    }))
}

fn outcome_of(rows: &[stages::Row], stage: Stage) -> &Outcome {
    &rows
        .iter()
        .find(|row| row.stage == stage)
        .expect("a row")
        .outcome
}

#[test]
fn fr_tpl_15_v105_issue_pdf_validation_and_archive_are_separate_outcomes() {
    let unavailable = ValidationView::Unavailable(UnavailableValidator::NotConfigured);
    let rows = stages::result_rows(&issued(WorkingCopy::Pending, unavailable));

    assert!(matches!(
        outcome_of(&rows, Stage::Issuance),
        Outcome::Done(_)
    ));
    assert!(matches!(outcome_of(&rows, Stage::Pdf), Outcome::Done(_)));
    assert_eq!(
        outcome_of(&rows, Stage::Validation),
        &Outcome::Unavailable("documents.reason.not_configured"),
        "an absent validator is not a pass"
    );
    assert_eq!(outcome_of(&rows, Stage::Archive), &Outcome::Pending);
}

#[test]
fn fr_tpl_11_v121_each_validation_state_has_its_own_outcome() {
    let outcome = |validation| {
        let rows = stages::result_rows(&issued(WorkingCopy::Pending, validation));
        outcome_of(&rows, Stage::Validation).clone()
    };

    assert!(matches!(
        outcome(ValidationView::Passed(run())),
        Outcome::Done(Some(detail)) if detail.contains("veraPDF") && detail.contains("PDF/A-2U")
    ));
    assert_eq!(
        outcome(ValidationView::Failed(run())),
        Outcome::Failed(Failure::Backend(BackendError::PdfValidationFailed))
    );
    assert_eq!(
        outcome(ValidationView::TimedOut),
        Outcome::Unavailable("documents.reason.timed_out")
    );
    assert_eq!(outcome(ValidationView::NotRequested), Outcome::NotRequested);
}

#[test]
fn fr_tpl_15_v105_a_skipped_working_copy_is_a_reason_not_a_success() {
    let rows = stages::result_rows(&issued(
        WorkingCopy::Skipped(SkipReason::NoBusinessRoot),
        ValidationView::Passed(run()),
    ));
    assert_eq!(
        outcome_of(&rows, Stage::Archive),
        &Outcome::Unavailable("documents.reason.no_root")
    );
    let rows = stages::result_rows(&issued(
        WorkingCopy::Published(FileEntryId(id(70))),
        ValidationView::Passed(run()),
    ));
    assert!(matches!(
        outcome_of(&rows, Stage::Archive),
        Outcome::Done(_)
    ));
}

#[test]
fn fr_tpl_15_v105_a_refusal_before_the_commit_issues_nothing() {
    let refused = |error| Evidence::Refused(Failure::Backend(error));
    let unavailable = BackendError::ValidationUnavailable(ValidatorProblem::NotRunnable);
    let rows = stages::result_rows(&refused(unavailable));
    assert_eq!(outcome_of(&rows, Stage::Issuance), &Outcome::NotRun);
    assert_eq!(
        outcome_of(&rows, Stage::Validation),
        &Outcome::Unavailable("documents.reason.not_runnable")
    );
    assert_eq!(outcome_of(&rows, Stage::Archive), &Outcome::NotRun);

    let rows = stages::result_rows(&refused(BackendError::RenderFailed));
    assert_eq!(
        outcome_of(&rows, Stage::Pdf),
        &Outcome::Failed(Failure::Backend(BackendError::RenderFailed))
    );
    assert_eq!(outcome_of(&rows, Stage::Validation), &Outcome::NotRun);
}

#[test]
fn fr_tpl_11_v104_a_plan_confirms_the_money_and_nothing_of_the_document() {
    let draft = stages::review_rows(DocumentStatus::Draft, None, &[]);
    assert!(matches!(
        outcome_of(&draft, Stage::DraftDocument),
        Outcome::Done(_)
    ));
    for stage in [
        Stage::Template,
        Stage::Locale,
        Stage::Snapshot,
        Stage::Financial,
    ] {
        assert_eq!(outcome_of(&draft, stage), &Outcome::NotRun, "{stage:?}");
    }

    let plan = Plan {
        operation: OperationId::InvoiceIssue,
        affected: Vec::new(),
        consequences: Vec::new(),
        financial: None,
        provisional: Vec::new(),
        token: PlanToken("a".repeat(64)),
    };
    let planned = stages::review_rows(DocumentStatus::Draft, Some(&plan), &[]);
    assert!(matches!(
        outcome_of(&planned, Stage::Financial),
        Outcome::Done(_)
    ));
    for stage in [Stage::Render, Stage::ArchiveResult, Stage::Snapshot] {
        assert_eq!(
            outcome_of(&planned, stage),
            &Outcome::NotRun,
            "a preview is not an issue: {stage:?}"
        );
    }
}

#[test]
fn replies_of_the_issue_lane_land_in_the_module_that_asked() {
    let mut tags = Tags::default();
    let invoices = tags.next("invoices_commit");
    let notes = tags.next("credit_notes_commit");
    let own = tags.next("documents_list");
    let failure = Failure::Backend(BackendError::Busy);

    assert!(matches!(
        land(invoices, Err(failure)),
        Landed::Invoices(Err(_))
    ));
    assert!(matches!(
        land(notes, Err(failure)),
        Landed::CreditNotes(Err(_))
    ));
    assert!(matches!(land(own, Err(failure)), Landed::Own(Err(_))));
}

#[test]
fn fr_tpl_10_v29_a_draft_preview_is_marked_and_shows_no_number() {
    let mut desk = Desk::previewing(Language::En);
    desk.sync();
    assert_eq!(desk.asked.len(), 1, "one request, however many frames");
    let (_, request) = &desk.asked[0];
    assert_eq!(request.source, PreviewSource::Record(record(None)));
    assert_eq!(request.language, Language::It, "not the interface language");
    assert_eq!((request.first_page, request.last_page), (1, 1));
    assert_eq!(request.pixels_per_pt, "1");

    let frame = desk.answer(Ok(pages(2, true)));
    assert!(
        desk.shows(&frame, "documents.preview.draft"),
        "{:?}",
        frame.texts
    );
    assert!(frame.shows("1 / 2"), "{:?}", frame.texts);
    for issued_claim in ["documents.archive.title", "documents.result.title"] {
        assert!(!desk.shows(&frame, issued_claim), "{issued_claim}");
    }
    assert!(!desk.shows(&frame, "documents.preview.stale"));
}

#[test]
fn fr_tpl_10_v29_a_failure_marks_the_last_valid_page_stale_never_blank_success() {
    let mut desk = Desk::previewing(Language::En);
    desk.sync();
    desk.answer(Ok(pages(2, true)));

    desk.press("documents.preview.zoom_in");
    assert_eq!(desk.asked.len(), 2);
    assert_eq!(desk.asked[1].1.pixels_per_pt, "1.25");
    let frame = desk.answer(Err(Failure::Backend(BackendError::RenderFailed)));

    assert!(
        desk.shows(&frame, "documents.preview.stale"),
        "{:?}",
        frame.texts
    );
    assert!(
        desk.shows(&frame, "failure.render_failed"),
        "{:?}",
        frame.texts
    );
    assert!(
        frame.shows("1 / 2"),
        "the last valid page stays: {:?}",
        frame.texts
    );
}

#[test]
fn fr_tpl_10_v29_a_failure_without_a_valid_page_is_an_error_not_a_blank_page() {
    let mut desk = Desk::previewing(Language::En);
    desk.sync();
    let frame = desk.answer(Err(Failure::Backend(BackendError::RenderFailed)));

    assert!(
        desk.shows(&frame, "failure.render_failed"),
        "{:?}",
        frame.texts
    );
    assert!(!desk.shows(&frame, "documents.preview.draft"));
    assert!(!frame.shows("1 / "), "no page: {:?}", frame.texts);
}

#[test]
fn fr_07_v29_pages_are_asked_and_labelled_from_1() {
    let mut desk = Desk::previewing(Language::En);
    desk.sync();
    assert_eq!(desk.asked_pages(), (1, 1));
    let frame = desk.answer(Ok(pages(2, true)));
    assert!(frame.shows("1 / 2"), "{:?}", frame.texts);
    assert!(frame.shows(&desk.alt(1, 2)), "{:?}", frame.texts);
    let previous = desk.screen.tr("documents.preview.previous");
    assert!(!desk.controls().contains(&previous), "disabled on page 1");

    desk.press("documents.preview.next");
    assert_eq!(desk.asked_pages(), (2, 2));
    let frame = desk.answer(Ok(reply(2, true, &[2])));
    assert!(frame.shows("2 / 2"), "{:?}", frame.texts);
    assert!(frame.shows(&desk.alt(2, 2)), "{:?}", frame.texts);
    let next = desk.screen.tr("documents.preview.next");
    assert!(
        !desk.controls().contains(&next),
        "disabled on the last page"
    );
}

#[test]
fn fr_12_v29_a_shorter_draft_clamps_to_its_last_page_and_asks_for_it() {
    let mut desk = Desk::on_the_way_to_page_2();
    desk.answer(Ok(reply(2, true, &[2])));
    desk.press("documents.preview.zoom_in");
    assert_eq!(desk.asked_pages(), (2, 2));

    let frame = desk.answer(Ok(reply(1, true, &[])));
    assert_eq!(desk.asked_pages(), (1, 1));
    assert_eq!(desk.asked.len(), 4);
    assert!(!frame.shows("2 / 1"), "{:?}", frame.texts);
    assert!(!desk.shows(&frame, "failure.render_failed"));
    let next = desk.screen.tr("documents.preview.next");
    assert!(!desk.controls().contains(&next), "no page 2 any more");

    let frame = desk.answer(Ok(pages(1, true)));
    assert!(frame.shows("1 / 1"), "{:?}", frame.texts);
    assert!(frame.shows(&desk.alt(1, 1)), "{:?}", frame.texts);
}

#[test]
fn fr_13_v29_a_pending_page_leaves_the_last_one_under_its_own_number() {
    let mut desk = Desk::on_the_way_to_page_2();
    let frame = desk.sync();

    assert!(desk.shows(&frame, "documents.preview.rendering"));
    assert!(frame.shows("1 / 2"), "{:?}", frame.texts);
    assert!(!frame.shows("2 / 2"), "{:?}", frame.texts);
    assert!(frame.shows(&desk.alt(1, 2)), "{:?}", frame.texts);
}

#[test]
fn fr_13_v29_a_failed_page_leaves_the_last_one_stale_under_its_own_number() {
    let mut desk = Desk::on_the_way_to_page_2();
    let frame = desk.answer(Err(Failure::Backend(BackendError::RenderFailed)));

    assert!(desk.shows(&frame, "documents.preview.stale"));
    assert!(desk.shows(&frame, "failure.render_failed"));
    assert!(frame.shows("1 / 2"), "{:?}", frame.texts);
    assert!(frame.shows(&desk.alt(1, 2)), "{:?}", frame.texts);
}

#[test]
fn fr_07_v29_a_reply_with_no_page_count_is_a_failure_never_a_blank_success() {
    let mut desk = Desk::previewing(Language::En);
    desk.sync();
    let frame = desk.answer(Ok(reply(0, true, &[])));
    assert!(
        desk.shows(&frame, "failure.render_failed"),
        "{:?}",
        frame.texts
    );
    assert!(!frame.shows(" / "), "{:?}", frame.texts);

    let mut desk = Desk::on_the_way_to_page_2();
    let frame = desk.answer(Ok(reply(0, true, &[])));
    assert!(desk.shows(&frame, "documents.preview.stale"));
    assert!(frame.shows("1 / 2"), "{:?}", frame.texts);
}

#[test]
fn fr_07_v29_a_reply_without_the_page_asked_for_is_a_failure() {
    for indexes in [&[][..], &[1], &[2, 3]] {
        let mut desk = Desk::on_the_way_to_page_2();
        let frame = desk.answer(Ok(reply(2, true, indexes)));
        assert!(
            desk.shows(&frame, "failure.render_failed"),
            "{indexes:?}: {:?}",
            frame.texts
        );
        assert!(frame.shows(&desk.alt(1, 2)), "{indexes:?}");
    }
}

#[test]
fn fr_tpl_10_v29_a_reply_for_an_older_request_is_dropped() {
    let mut desk = Desk::previewing(Language::En);
    desk.sync();
    desk.answer(Ok(pages(2, true)));
    desk.press("documents.preview.zoom_in");
    let (older, _) = desk.asked[0];

    desk.model
        .apply_preview(older, Err(Failure::Backend(BackendError::RenderFailed)));
    let frame = desk.sync();
    assert!(
        !desk.shows(&frame, "failure.render_failed"),
        "{:?}",
        frame.texts
    );
    assert!(desk.shows(&frame, "documents.preview.rendering"));
}

#[test]
fn fr_tpl_10_v29_a_draft_has_no_pdf_to_export_and_the_toolbar_says_so() {
    let mut desk = Desk::previewing(Language::En);
    desk.sync();
    let frame = desk.answer(Ok(pages(1, true)));
    assert!(
        desk.shows(&frame, "documents.preview.no_export"),
        "{:?}",
        frame.texts
    );
    let controls = desk.controls();
    assert!(!controls.contains(&desk.screen.tr("documents.archive.export_pdf")));
}

#[test]
fn fr_tpl_21_v29_template_and_document_language_are_chosen_apart_from_the_interface() {
    let mut desk = Desk::previewing(Language::En);
    desk.sync();
    desk.answer(Ok(pages(1, true)));

    let frame = desk.press("documents.language.en");
    assert!(desk.shows(&frame, "documents.preview.language"));
    assert_eq!(desk.asked.last().expect("asked").1.language, Language::En);
    desk.press("documents.language.it");
    assert_eq!(desk.asked.last().expect("asked").1.language, Language::It);
}

#[test]
fn fr_tpl_12_v123_only_the_original_is_marked_original() {
    let mut desk = Desk::archived(WorkingCopy::Pending, ValidationView::Passed(run()));
    let frame = desk.sync();
    let original = desk.screen.tr("documents.role.original");
    let regeneration = desk.screen.tr("documents.role.regeneration");

    let marked: Vec<_> = frame
        .texts
        .iter()
        .filter(|text| text.starts_with(&format!("{original} ·")))
        .collect();
    assert_eq!(marked.len(), 1, "{:?}", frame.texts);
    assert!(marked[0].contains("Italian"), "{marked:?}");
    let second = frame
        .texts
        .iter()
        .find(|text| text.starts_with(&format!("{regeneration} ·")))
        .expect("the regeneration is listed apart");
    assert!(!second.contains(&original), "{second}");
}

#[test]
fn fr_tpl_12_v123_the_provenance_is_read_only_and_complete() {
    let mut desk = Desk::archived(WorkingCopy::Pending, ValidationView::Passed(run()));
    let frame = desk.sync();
    for context in [
        "documents.archive.format",
        "documents.archive.template",
        "documents.archive.snapshot",
        "documents.archive.hash",
        "documents.archive.compiler",
        "documents.archive.bundle",
    ] {
        assert!(desk.shows(&frame, context), "{context}: {:?}", frame.texts);
    }
    assert!(frame.shows(&"ab".repeat(32)));
    assert!(frame.shows("typst 0.14.2"));
    assert!(frame.shows("veraPDF"));
    assert!(frame.shows("v3"), "{:?}", frame.texts);
    assert!(
        !desk.shows(&frame, "documents.bundle.complete"),
        "not claimed before an export"
    );
}

#[test]
fn fr_tpl_15_v105_an_interrupted_issue_shows_its_stages_and_no_issue_action() {
    let mut desk = Desk::archived(WorkingCopy::Pending, ValidationView::Passed(run()));
    let frame = desk.sync();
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
        "the copy is pending"
    );
    let controls = desk.controls();
    for issue in ["invoices.issue", "credit_notes.issue", "invoices.review"] {
        assert!(
            !controls.contains(&desk.screen.tr(issue)),
            "{issue}: {controls:?}"
        );
    }
}

#[test]
fn fr_tpl_17_v123_a_bundle_with_a_licence_gap_is_never_called_complete() {
    let mut desk = Desk::archived(WorkingCopy::Pending, ValidationView::Passed(run()));
    desk.sync();
    desk.backend.queue(
        "document_export_bundle",
        Ok(exported(false, &["assets/logo.svg"])),
    );
    desk.backend.queue("document_save_as", Ok(()));
    desk.enter("documents.archive.target", "/exports/bundle.zip");
    let frame = desk.press("documents.archive.export_bundle");

    assert!(
        desk.shows(&frame, "documents.bundle.incomplete"),
        "{:?}",
        frame.texts
    );
    assert!(frame.shows("assets/logo.svg"));
    assert!(!desk.shows(&frame, "documents.bundle.complete"));
    let saved = desk.calls("document_save_as");
    assert_eq!(saved.len(), 1, "{saved:?}");
    assert!(saved[0].contains("Bundle"), "{saved:?}");
}

#[test]
fn fr_tpl_17_v123_a_complete_bundle_says_so_and_names_no_font_gap() {
    let mut desk = Desk::archived(WorkingCopy::Pending, ValidationView::Passed(run()));
    desk.sync();
    desk.backend
        .queue("document_export_bundle", Ok(exported(true, &[])));
    desk.backend.queue("document_save_as", Ok(()));
    desk.enter("documents.archive.target", "/exports/bundle.zip");
    let frame = desk.press("documents.archive.export_bundle");

    assert!(
        desk.shows(&frame, "documents.bundle.complete"),
        "{:?}",
        frame.texts
    );
    assert!(!desk.shows(&frame, "documents.bundle.incomplete"));
    assert!(
        desk.shows(&frame, "documents.bundle.fonts"),
        "fonts are the compiler's, never bundled: {:?}",
        frame.texts
    );
}

#[test]
fn fr_tpl_17_v123_a_refused_export_is_an_error_and_no_success() {
    let mut desk = Desk::archived(WorkingCopy::Pending, ValidationView::Passed(run()));
    desk.sync();
    desk.backend
        .queue("document_export_bundle", Ok(exported(true, &[])));
    desk.backend.queue::<()>(
        "document_save_as",
        Err(BackendError::DestinationRejected(
            PathRejection::AlreadyExists,
        )),
    );
    desk.enter("documents.archive.target", "/exports/bundle.zip");
    let frame = desk.press("documents.archive.export_bundle");

    assert!(
        desk.shows(&frame, "failure.destination_rejected"),
        "{:?}",
        frame.texts
    );
    assert!(!desk.shows(&frame, "documents.bundle.complete"));
}

#[test]
fn fr_tpl_18_v123_an_unavailable_handler_offers_export_and_keeps_the_hash() {
    let mut desk = Desk::archived(WorkingCopy::Pending, ValidationView::Passed(run()));
    desk.sync();
    desk.backend.queue(
        "document_open",
        Ok(DesktopOutcome::Unavailable(DesktopUnavailable::NoHandler)),
    );
    let frame = desk.press("documents.archive.open");

    assert!(
        desk.shows(&frame, "documents.desktop.no_handler"),
        "{:?}",
        frame.texts
    );
    assert!(desk.shows(&frame, "documents.desktop.export_offered"));
    assert!(
        frame.shows(&"ab".repeat(32)),
        "the stored hash is unchanged"
    );
    assert!(
        desk.controls()
            .contains(&desk.screen.tr("documents.archive.export_pdf"))
    );
    assert!(desk.calls("document_open")[0].contains("Open"));
}

#[test]
fn fr_tpl_18_v123_print_is_a_separate_action_and_each_unavailable_reason_has_words() {
    for (reason, context) in [
        (
            DesktopUnavailable::NoHandler,
            "documents.desktop.no_handler",
        ),
        (
            DesktopUnavailable::PortalMissing,
            "documents.desktop.portal_missing",
        ),
        (DesktopUnavailable::Cancelled, "documents.desktop.cancelled"),
    ] {
        let mut desk = Desk::archived(WorkingCopy::Pending, ValidationView::Passed(run()));
        desk.sync();
        desk.backend
            .queue("document_open", Ok(DesktopOutcome::Unavailable(reason)));
        let frame = desk.press("documents.archive.print");
        assert!(desk.shows(&frame, context), "{context}: {:?}", frame.texts);
        assert!(desk.calls("document_open")[0].contains("Print"));
    }
}

#[test]
fn fr_tpl_12_v123_a_regeneration_is_a_new_rendition_the_original_stays() {
    let mut desk = Desk::archived(WorkingCopy::Pending, ValidationView::Passed(run()));
    desk.sync();
    let regenerated = view(
        42,
        RenditionRole::Regeneration,
        ValidationView::Passed(run()),
    );
    desk.backend.queue("document_regenerate", Ok(regenerated));
    desk.backend.queue(
        "document_list",
        Ok(Page {
            rows: vec![
                row(40, RenditionRole::Original, Language::It),
                row(42, RenditionRole::Regeneration, Language::En),
            ],
            next: None,
            total: None,
        }),
    );
    let frame = desk.press("documents.archive.regenerate");
    let calls = desk.calls("document_regenerate");
    assert_eq!(calls.len(), 1, "{:?}", frame.texts);
    assert!(
        calls[0].contains("language: Some(En)"),
        "the other language: {calls:?}"
    );
    assert!(
        frame.shows(&"ab".repeat(32)),
        "the original hash is still shown"
    );
}

fn original() -> Option<IssuedDocument> {
    Some(issued_document(WorkingCopy::Pending))
}

fn missing_file() -> BackendError {
    BackendError::NotFound
}

#[test]
fn fr_41_v123_an_open_step_opens_the_original_once() {
    let mut desk = Desk::asked_to(ArchiveStep::Open, original());
    desk.backend
        .queue("document_open", Ok(DesktopOutcome::Done));
    let frame = desk.sync();

    let opened = desk.calls("document_open");
    assert_eq!(opened.len(), 1, "{opened:?}");
    let asked = format!("{:?}", RenditionId(id(40)));
    assert!(opened[0].contains(&asked), "the original: {opened:?}");
    assert!(opened[0].contains("Open"), "{opened:?}");
    assert!(desk.shows(&frame, "documents.desktop.done"));

    desk.queue_archive(ValidationView::Passed(run()));
    desk.model.invalidate();
    desk.sync();
    assert_eq!(
        desk.calls("document_open").len(),
        1,
        "a reload is not asked"
    );
}

#[test]
fn fr_42_v123_an_export_step_focuses_the_export_path_and_writes_nothing() {
    let mut desk = Desk::asked_to(ArchiveStep::Export, original());
    let frame = desk.sync();

    assert_eq!(frame.focused, desk.screen.tr("documents.archive.target"));
    assert!(desk.calls("document_save_as").is_empty());
    assert!(desk.calls("document_open").is_empty());
    assert!(!desk.shows(&frame, "documents.archive.saved_pdf"));
}

#[test]
fn fr_41_v123_a_show_step_only_shows() {
    let mut desk = Desk::asked_to(ArchiveStep::Show, original());
    let frame = desk.sync();

    assert!(frame.shows(&"ab".repeat(32)));
    assert_ne!(frame.focused, desk.screen.tr("documents.archive.target"));
    assert!(desk.calls("document_open").is_empty());
    assert!(desk.calls("document_save_as").is_empty());
}

#[test]
fn ec_37_v123_a_missing_file_is_an_error_and_retry_repeats_the_open() {
    let mut desk = Desk::asked_to(ArchiveStep::Open, original());
    desk.backend
        .queue::<DesktopOutcome>("document_open", Err(missing_file()));
    desk.backend
        .queue("document_open", Ok(DesktopOutcome::Done));
    let frame = desk.sync();
    assert!(desk.shows(&frame, "failure.not_found"), "{:?}", frame.texts);
    assert!(desk.shows(&frame, "shell.state.retry"), "{:?}", frame.texts);
    assert!(!desk.shows(&frame, "documents.desktop.done"));

    let frame = desk.press("shell.state.retry");

    let opened = desk.calls("document_open");
    assert_eq!(opened.len(), 2, "{opened:?}");
    assert_eq!(opened[0], opened[1], "the same step");
    assert!(desk.shows(&frame, "documents.desktop.done"));
    assert!(!desk.shows(&frame, "failure.not_found"));
}

#[test]
fn ec_37_v123_a_file_missing_at_load_keeps_the_step_for_retry() {
    let mut desk = Desk::new(Language::En);
    desk.queue_archive(ValidationView::Passed(run()));
    desk.backend = MockBackend::new();
    desk.backend
        .queue::<Page<RenditionRow>>("document_list", Err(missing_file()));
    desk.model.open(Ask::Archive {
        record: record(Some("2026-0005")),
        issued: original(),
        then: ArchiveStep::Open,
    });
    let frame = desk.sync();
    assert!(desk.shows(&frame, "failure.not_found"), "{:?}", frame.texts);
    assert!(desk.calls("document_open").is_empty());

    desk.queue_archive(ValidationView::Passed(run()));
    desk.backend
        .queue("document_open", Ok(DesktopOutcome::Done));
    desk.press("shell.state.retry");

    assert_eq!(desk.calls("document_open").len(), 1);
}

#[test]
fn fr_41_v123_a_rendition_that_cannot_be_read_offers_retry() {
    let mut desk = Desk::new(Language::En);
    desk.backend.queue(
        "document_list",
        Ok(Page {
            rows: vec![row(40, RenditionRole::Original, Language::It)],
            next: None,
            total: None,
        }),
    );
    desk.backend
        .queue::<RenditionView>("document_get", Err(missing_file()));
    desk.model.open(Ask::Archive {
        record: record(Some("2026-0005")),
        issued: original(),
        then: ArchiveStep::Open,
    });
    let frame = desk.sync();
    assert!(desk.shows(&frame, "shell.state.retry"), "{:?}", frame.texts);
    assert!(desk.calls("document_open").is_empty());

    desk.queue_archive(ValidationView::Passed(run()));
    desk.backend
        .queue("document_open", Ok(DesktopOutcome::Done));
    desk.press("shell.state.retry");

    assert_eq!(desk.calls("document_open").len(), 1);
}

#[test]
fn ec_37_v123_without_an_original_no_step_runs_and_none_is_offered() {
    for then in [ArchiveStep::Open, ArchiveStep::Export] {
        let mut desk = Desk::asked_to(then, None);
        let frame = desk.sync();

        assert!(desk.calls("document_open").is_empty(), "{then:?}");
        assert!(desk.calls("document_save_as").is_empty(), "{then:?}");
        assert_ne!(frame.focused, desk.screen.tr("documents.archive.target"));
        assert!(!desk.shows(&frame, "shell.state.retry"), "{then:?}");
    }
}

#[test]
fn fr_42_v123_a_failed_export_is_reported_claims_nothing_and_can_be_retried() {
    let mut desk = Desk::asked_to(ArchiveStep::Export, original());
    desk.sync();
    for _ in 0..2 {
        desk.backend
            .queue::<()>("document_save_as", Err(missing_file()));
    }
    desk.enter("documents.archive.target", "/exports/invoice.pdf");
    let frame = desk.press("documents.archive.export_pdf");
    assert!(desk.shows(&frame, "failure.not_found"), "{:?}", frame.texts);
    assert!(!desk.shows(&frame, "documents.archive.saved_pdf"));

    let frame = desk.press("shell.state.retry");

    let saved = desk.calls("document_save_as");
    assert_eq!(saved.len(), 2, "{saved:?}");
    assert_eq!(saved[0], saved[1], "the same step");
    assert!(desk.shows(&frame, "failure.not_found"), "{:?}", frame.texts);
    assert!(!desk.shows(&frame, "documents.archive.saved_pdf"));
}

#[test]
fn fr_42_v123_the_export_path_is_in_sight_at_both_window_sizes() {
    for size in [Size::Min, Size::Wide] {
        let dims = size.dims();
        let mut desk = Desk::asked_to(ArchiveStep::Export, original());
        desk.screen = Screen::windowed(Language::It, dims.x, dims.y);
        desk.sync();
        // The page scrolls to the focus over several frames.
        for _ in 0..30 {
            desk.screen.frame(&mut desk.model, Vec::new());
        }

        let frame = desk.screen.settle(&mut desk.model);
        let field = frame.focus.expect("a focused field");
        let window = egui::Rect::from_min_size(egui::Pos2::ZERO, dims);
        assert!(window.contains_rect(field), "{size:?}: {field:?}");
    }
}

#[test]
fn fr_46_the_documents_route_has_no_layout_violation() {
    for size in [Size::Min, Size::Wide] {
        for language in [Language::It, Language::En] {
            let found = run_scene(Route::Documents, "documents", size, language);
            assert_eq!(found, Vec::new(), "{size:?} {language:?}");
        }
    }
}
