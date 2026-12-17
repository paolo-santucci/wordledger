//! The jobs module under the M6 contract: the list on the shared grid
//! (FR-UX-02), the job editor (FR-UX-03) and the editors kept as open records
//! (FR-UX-04). Names start with the parent row they prove.

use super::*;
use crate::features::jobs::fields::{EditorField, editor_fields};
use crate::forms::records::RecordSummary;

fn listed(n: u8, code: &str, deadline: &str) -> (JobRow, String) {
    let row = JobRow {
        id: JobId(id(n)),
        code: code.to_owned(),
        name: format!("Job {n}"),
        client: ClientId(id(1)),
        project: None,
        deadline_at: Some(CivilDateTime::parse(deadline).expect("a time")),
        status: coded(WorkStatus::Open, "open"),
        total: eur("85.00"),
        revision: 1,
        billing: JobBilling::Unbilled,
    };
    (row, "Aster".to_owned())
}

fn last_query(desk: &Desk) -> JobQuery {
    let asked = desk.reads.iter().rev().find_map(|(_, read)| match read {
        Request::List { query, .. } => Some(query.clone()),
        _ => None,
    });
    asked.expect("the list was asked for")
}

fn summaries(desk: &mut Desk) -> Vec<RecordSummary> {
    desk.model.records().expect("jobs keep records").summaries()
}

/// The order the job codes were drawn in.
fn order(codes: &[&str], texts: &[String]) -> Vec<String> {
    let mut found: Vec<(usize, String)> = Vec::new();
    for code in codes {
        let at = texts.iter().position(|text| text.starts_with(code));
        found.extend(at.map(|at| (at, (*code).to_owned())));
    }
    found.sort();
    found.into_iter().map(|(_, code)| code).collect()
}

#[test]
fn fr_ux_03_editor_fields() {
    for language in [Language::It, Language::En] {
        for saved in [false, true] {
            let mut desk = Desk::new(language, job());
            desk.statuses = definitions();
            let frame = if saved {
                desk.open_record();
                desk.press("jobs.edit")
            } else {
                // The client comes first: its projects and contacts follow.
                desk.press("jobs.new");
                desk.press("jobs.choose_client");
                desk.press_named("Aster · CL-1")
            };
            let fields = editor_fields(saved);
            for needed in [
                EditorField::Client,
                EditorField::Name,
                EditorField::PoNumber,
                EditorField::DeadlineAt,
                EditorField::WorkNotes,
                EditorField::Instructions,
                EditorField::WorkStatus,
                EditorField::SpecialStatuses,
                EditorField::FolderAccess,
            ] {
                assert!(fields.contains(&needed), "{needed:?} is missing");
            }
            for field in fields {
                let name = desk.screen.tr(field.label());
                let seen = frame.shows(&name);
                assert!(seen, "{field:?} has no name: {:?}", frame.texts);
            }
            for field in [
                EditorField::Name,
                EditorField::ClientReference,
                EditorField::PoNumber,
                EditorField::AssignedAt,
                EditorField::DeadlineAt,
                EditorField::WorkNotes,
                EditorField::Instructions,
            ] {
                let name = if field.required() {
                    desk.screen.required(field.label())
                } else {
                    desk.screen.tr(field.label())
                };
                desk.screen.tab_to(&mut desk.model, &name);
            }
            if saved {
                let open = desk.screen.tr("jobs.folder.open");
                desk.screen.tab_to(&mut desk.model, &open);
            } else {
                let hint = desk.screen.tr("jobs.folder.save_first");
                assert!(frame.shows(&hint), "{:?}", frame.texts);
            }
        }
    }
}

fn refusal(field: FieldId, reason: FieldReason, texts: &'static crate::i18n::Catalog) -> String {
    let error = BackendError::Validation(FieldError { field, reason });
    Failure::from(error)
        .detail(texts)
        .expect("a message")
        .to_owned()
}

#[test]
fn fr_ux_03_failed_save() {
    for language in [Language::It, Language::En] {
        let texts = crate::i18n::catalog(language);
        let mut desk = Desk::new(language, job());
        desk.press("jobs.new");
        desk.enter_required("field.job.name", "Manuale ✓");
        desk.press("pricing.mode.free");
        desk.enter("field.job.deadline_at", "31/02/2026 10:00");
        let before = desk.model.active_form().cloned().expect("an open draft");
        let frame = desk.press("shell.commit.save");
        assert!(desk.writes.is_empty(), "nothing is sent");
        for (field, label, reason) in [
            (
                FieldId::JobClient,
                "field.job.client",
                FieldReason::Required,
            ),
            (
                FieldId::JobDeadlineAt,
                "field.job.deadline_at",
                FieldReason::Malformed,
            ),
        ] {
            let summary = format!(
                "{}: {}",
                desk.screen.tr(label),
                refusal(field, reason, texts)
            );
            assert!(frame.shows(&summary), "{summary:?} in {:?}", frame.texts);
        }
        assert_eq!(frame.focused, desk.screen.tr("jobs.choose_client"));
        let after = desk.model.active_form().cloned().expect("an open draft");
        assert_eq!(format!("{after:?}"), format!("{before:?}"));
        assert!(desk.model.is_dirty());
    }
}

#[test]
fn fr_ux_03_a_refusal_of_the_backend_keeps_the_draft_and_names_the_field() {
    for language in [Language::It, Language::En] {
        let texts = crate::i18n::catalog(language);
        let mut desk = Desk::new(language, job());
        desk.new_job();
        let before = desk.model.active_form().cloned().expect("an open draft");
        let (tag, _) = desk.save();
        let refused = FieldError {
            field: FieldId::JobDeadlineAt,
            reason: FieldReason::Malformed,
        };
        let frame = desk.refuse(tag, BackendError::Validation(refused));
        let message = refusal(refused.field, refused.reason, texts);
        assert!(frame.shows(&message), "{:?}", frame.texts);
        assert_eq!(frame.focused, desk.screen.tr("field.job.deadline_at"));
        let after = desk.model.active_form().cloned().expect("an open draft");
        assert_eq!(after, before);
        assert!(desk.model.is_dirty() && !desk.model.is_saving());
    }
}

#[test]
fn fr_ux_02_jobs_grid() {
    for language in [Language::It, Language::En] {
        let mut desk = Desk::new(language, job());
        // The order of the backend is the order of no key the client could sort by.
        desk.listing = vec![
            listed(1, "JB-1", "2026-12-01T09:00"),
            listed(2, "JB-2", "2026-12-31T09:00"),
        ];
        desk.model.invalidate();
        desk.sync();
        let deadline = desk.screen.tr("field.job.deadline_at");
        let frame = desk.press_named(&deadline);
        let sort = SortSpec {
            group: None,
            key: JobSortKey::DeadlineAt,
            direction: Direction::Desc,
        };
        assert_eq!(last_query(&desk).sort, sort);
        let drawn = order(&["JB-1", "JB-2"], &frame.texts);
        assert_eq!(drawn, ["JB-1", "JB-2"], "the backend order, as answered");
        let code = desk.screen.tr("jobs.column.code");
        desk.press_named(&code);
        let sort = SortSpec {
            group: None,
            key: JobSortKey::Code,
            direction: Direction::Asc,
        };
        assert_eq!(last_query(&desk).sort, sort);
    }
}

#[test]
fn fr_ux_02_search_text_goes_to_the_backend_query() {
    let mut desk = Desk::new(Language::En, job());
    desk.enter("jobs.search", "Aster 100%");
    desk.press("jobs.search.apply");
    let search = last_query(&desk).search;
    assert_eq!(search, Some(SearchText::new("Aster 100%").expect("text")));
    desk.press("jobs.search.clear");
    assert_eq!(last_query(&desk).search, None);
}

#[test]
fn fr_ux_02_the_date_range_is_read_in_the_regional_format_and_never_inverted() {
    use crate::features::jobs::grid::{DateProblem, date_range};
    let day = |d: u8, m: u8| CivilDate::new(2026, m, d).expect("a date");
    for language in [Language::It, Language::En] {
        let range = |from: &str, to: &str| date_range(language, from, to);
        let both = range("01/12/2026", "31/12/2026");
        let expected = DateRange {
            field: JobDateField::DeadlineAt,
            from: Some(day(1, 12)),
            to: Some(day(31, 12)),
        };
        assert_eq!(both, Ok(Some(expected)));
        let open = range("", "31/12/2026").expect("an open start");
        assert_eq!(open.map(|range| range.from), Some(None));
        assert_eq!(range("", " "), Ok(None), "no bound is all time");
        assert_eq!(range("31/02/2026", ""), Err(DateProblem::Malformed));
        assert_eq!(range("2026-12-01", ""), Err(DateProblem::Malformed));
        assert_eq!(
            range("31/12/2026", "01/12/2026"),
            Err(DateProblem::Inverted)
        );
    }
}

#[test]
fn fr_ux_04_each_open_editor_is_its_own_record() {
    let mut desk = Desk::new(Language::En, job());
    desk.open_record();
    desk.press("jobs.edit");
    desk.enter("field.job.instructions", "first");
    desk.press("jobs.back");
    desk.press("jobs.new");
    let open = summaries(&mut desk);
    assert_eq!(open.len(), 2);
    assert!(open[0].dirty && !open[1].dirty, "{open:?}");
    let (first, second) = (open[0].id, open[1].id);
    desk.model.records().expect("records").show_record(first);
    let (tag, write) = desk.save();
    assert_eq!(tag.draft, Some(first), "the write is the record's own");
    assert!(matches!(write, Write::Update(..)), "{write:?}");
    desk.model.records().expect("records").show_record(second);
    desk.reply(tag, Ok(Reply::Saved(JobId(id(5)))));
    let open = summaries(&mut desk);
    assert_eq!(open.len(), 1, "only the saved record closed");
    assert_eq!(open[0].id, second);
    assert!(open[0].active && !open[0].dirty);
    desk.reply(tag, Ok(Reply::Saved(JobId(id(5)))));
    assert_eq!(
        summaries(&mut desk).len(),
        1,
        "the reply of a closed record is dropped"
    );
}

#[test]
fn fr_ux_04_a_new_epoch_marks_every_draft_and_writes_nothing() {
    let mut desk = Desk::new(Language::En, job());
    desk.new_job();
    let (tag, _) = desk.save();
    desk.model.invalidate();
    desk.model.records().expect("records").dataset_changed();
    let open = summaries(&mut desk);
    assert!(
        open[0].marked && open[0].dirty && !open[0].saving,
        "{open:?}"
    );
    desk.reply(tag, Ok(Reply::Saved(JobId(id(5)))));
    assert_eq!(summaries(&mut desk).len(), 1, "the draft is kept");
    desk.press("shell.commit.save");
    assert!(
        desk.writes.is_empty(),
        "nothing is written into the new dataset"
    );
}

fn list_asked(screen: &mut Screen) -> Vec<(RequestTag, Option<Cursor>)> {
    let commands = screen.commands.drain(..);
    commands
        .filter_map(|command| match command {
            Command::Jobs(tag, Request::List { cursor, .. }) => Some((tag, cursor)),
            _ => None,
        })
        .collect()
}

#[test]
fn fr_ux_02_a_cursor_that_no_longer_fits_restarts_the_list_at_page_one() {
    let (mut screen, mut model) = (Screen::new(Language::En), Model::default());
    screen.settle(&mut model);
    let first = list_asked(&mut screen);
    assert_eq!(first.len(), 1, "page one is asked for once");
    let refused = Failure::from(BackendError::CursorMismatch);
    model.apply(first[0].0, Err(refused));
    screen.settle(&mut model);
    let again = list_asked(&mut screen);
    assert_eq!(again.len(), 1, "and again, once");
    assert!(again[0].0.seq > first[0].0.seq);
    assert_eq!(again[0].1, None, "from page one, with no cursor");
}
