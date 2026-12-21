//! Workflow mode and special statuses: the C81 draft, the V75 counts, field
//! errors, stale replies, kept drafts and keyboard operation.

use std::cell::RefCell;
use std::result::Result;

use wl_backend_api::*;

use super::model::{Intent, Model};
use super::worker::{Reads, Reply, Request, handle};
use crate::features::Feature;
use crate::features::catalog::harness::Screen;
use crate::messages::Failure;
use crate::shell::Leave;
use crate::worker::{Command, RequestTag};

fn id(n: u8) -> SpecialStatusId {
    SpecialStatusId(RecordId::from_bytes([n; 16]))
}

fn coded<T>(value: T, code: &str) -> Coded<T> {
    Coded {
        value: Some(value),
        code: code.to_owned(),
        needs_review: false,
    }
}

fn workflow(mode: WorkflowMode, revision: i64) -> WorkflowView {
    WorkflowView {
        mode: coded(mode, "mode"),
        revision,
        projects: 7,
        jobs: 41,
    }
}

fn status(n: u8, name: &str, archived: bool) -> SpecialStatusView {
    SpecialStatusView {
        id: id(n),
        name: name.to_owned(),
        colour: coded(StatusColour::Amber, "amber"),
        applies_to: coded(AppliesTo::Both, "both"),
        archived_at: archived.then(|| UtcTimestamp::from_unix_millis(0).expect("a time")),
        revision: 3,
    }
}

/// Records each owner write and answers it with what was set up.
#[derive(Default)]
struct Owner {
    writes: RefCell<Vec<String>>,
    statuses: Vec<SpecialStatusView>,
}

impl Owner {
    fn wrote<T>(&self, write: String) -> wl_backend_api::Result<T> {
        self.writes.borrow_mut().push(write);
        Err(BackendError::Unsupported)
    }
}

impl Reads for Owner {
    fn mode(&self) -> wl_backend_api::Result<WorkflowView> {
        Ok(workflow(WorkflowMode::Mixed, 4))
    }

    fn statuses(
        &self,
        _: &CatalogQuery,
        page: &PageRequest,
    ) -> wl_backend_api::Result<Page<SpecialStatusView>> {
        let first = page.cursor.is_none();
        let rows = self.statuses.iter().skip(usize::from(!first)).take(1);
        let more = first && self.statuses.len() > 1;
        Ok(Page {
            rows: rows.cloned().collect(),
            next: more.then(|| Cursor("next".to_owned())),
            total: None,
        })
    }
}

impl BusinessSettingsAdmin for Owner {
    fn set_workflow_mode(
        &self,
        mode: WorkflowMode,
        rev: i64,
    ) -> wl_backend_api::Result<WorkflowView> {
        self.wrote(format!("mode {mode:?} {rev}"))
    }

    fn define_special_status(
        &self,
        r: &NewSpecialStatus,
    ) -> wl_backend_api::Result<SpecialStatusView> {
        self.wrote(format!(
            "define {} {:?} {:?}",
            r.name, r.colour, r.applies_to
        ))
    }

    fn update_special_status(
        &self,
        _: SpecialStatusId,
        rev: i64,
        p: &SpecialStatusPatch,
    ) -> wl_backend_api::Result<SpecialStatusView> {
        self.wrote(format!(
            "update {} {rev}",
            p.name.as_deref().unwrap_or_default()
        ))
    }

    fn archive_special_status(
        &self,
        _: SpecialStatusId,
        rev: i64,
    ) -> wl_backend_api::Result<SpecialStatusView> {
        self.wrote(format!("archive {rev}"))
    }
}

/// The settings requests queued since the last call.
fn sent(screen: &mut Screen) -> Vec<(RequestTag, Request)> {
    screen
        .commands
        .drain(..)
        .filter_map(|command| match command {
            Command::Settings(tag, request) => Some((tag, request)),
            _ => None,
        })
        .collect()
}

/// Answers what is being read.
fn answer(screen: &mut Screen, model: &mut Model, mode: WorkflowView, rows: &[SpecialStatusView]) {
    screen.settle(model);
    for (tag, request) in sent(screen) {
        let reply = match request {
            Request::Workflow => Reply::Workflow(mode.clone()),
            Request::Statuses(_) => Reply::Statuses(rows.to_vec()),
            other => panic!("not a read: {other:?}"),
        };
        model.apply(tag, Ok(reply));
    }
    screen.settle(model);
}

fn loaded(language: Language, rows: Vec<SpecialStatusView>) -> (Screen, Model) {
    let (mut screen, mut model) = (Screen::new(language), Model::default());
    answer(
        &mut screen,
        &mut model,
        workflow(WorkflowMode::Mixed, 4),
        &rows,
    );
    (screen, model)
}

/// The one write queued since the last call.
fn one_write(screen: &mut Screen) -> (RequestTag, Request) {
    let mut queued = sent(screen);
    queued.retain(|(_, request)| matches!(request, Request::Write(_) | Request::SetMode { .. }));
    assert_eq!(queued.len(), 1, "exactly one write: {queued:?}");
    queued.remove(0)
}

/// What the backend is asked to do by a request.
fn performed(request: Request) -> String {
    let owner = Owner::default();
    assert!(handle(&owner, &owner, request).is_err());
    owner.writes.take().join(";")
}

fn stale(tag: RequestTag) -> RequestTag {
    RequestTag {
        seq: tag.seq - 1,
        ..tag
    }
}

fn failed(error: BackendError) -> Result<Reply, Failure> {
    Err(Failure::from(error))
}

fn review_of(language: Language) -> (Screen, Model) {
    let (mut screen, mut model) = loaded(language, Vec::new());
    screen.press(&mut model, &screen.tr("settings.mode.change"));
    (screen, model)
}

fn apply_label(screen: &Screen) -> String {
    screen.tr("settings.mode.apply")
}

#[test]
fn selecting_a_mode_changes_nothing_until_apply() {
    let (mut screen, mut model) = review_of(Language::En);
    assert!(!model.is_dirty());
    screen.press(&mut model, &screen.tr("shell.mode.project"));
    assert!(sent(&mut screen).is_empty(), "a selection is only a draft");
    assert!(model.is_dirty());
    screen.press(&mut model, &apply_label(&screen));
    let (_, request) = one_write(&mut screen);
    assert_eq!(performed(request), "mode Project 4");
    assert!(model.is_saving());
}

#[test]
fn v75_shows_counts_and_consequences_with_cancel_focused_first() {
    for language in [Language::It, Language::En] {
        let (mut screen, mut model) = review_of(language);
        let shown = screen.settle(&mut model);
        assert_eq!(shown.focused, screen.tr("shell.commit.cancel"));
        let counts = crate::i18n::catalog(language)
            .tr_args("settings.mode.counts", &[("projects", "7"), ("jobs", "41")]);
        assert!(shown.shows(&counts), "{:?}", shown.texts);
        for context in [
            "settings.mode.jobs_mixed",
            "settings.mode.projects_allowed",
            "settings.mode.changed_none",
        ] {
            assert!(shown.shows(&screen.tr(context)), "{context}");
        }
        screen.press(&mut model, &screen.tr("shell.mode.independent"));
        let shown = screen.settle(&mut model);
        assert!(shown.shows(&screen.tr("settings.mode.jobs_independent")));
        assert!(shown.shows(&screen.tr("settings.mode.projects_forbidden")));
    }
}

#[test]
fn apply_sends_nothing_while_the_selection_is_the_current_mode() {
    let (mut screen, mut model) = review_of(Language::En);
    let mut tags = crate::worker::Tags::default();
    let mut commands = Vec::new();
    let mut cx = crate::features::Context::new(Language::En, &mut tags, &mut commands);
    model.act(Intent::ApplyMode, &mut cx);
    assert!(commands.is_empty());
    assert!(sent(&mut screen).is_empty());
}

#[test]
fn cancelling_the_review_leaves_through_the_guard_and_writes_nothing() {
    let (mut screen, mut model) = review_of(Language::En);
    screen.press(&mut model, &screen.tr("shell.mode.project"));
    screen.press(&mut model, &screen.tr("shell.commit.cancel"));
    assert_eq!(screen.left, Some(Leave::Editor));
    model.discard();
    assert!(!model.is_dirty());
    model.close_editor();
    let shown = screen.settle(&mut model);
    assert!(shown.shows(&screen.tr("settings.mode.change")));
    assert!(sent(&mut screen).is_empty());
}

#[test]
fn a_stale_or_failed_mode_reply_keeps_the_selection() {
    let (mut screen, mut model) = review_of(Language::En);
    screen.press(&mut model, &screen.tr("shell.mode.project"));
    screen.press(&mut model, &apply_label(&screen));
    let (tag, _) = one_write(&mut screen);
    model.apply(stale(tag), Ok(Reply::ModeSet));
    assert!(model.is_saving() && model.is_dirty());
    model.apply(tag, failed(BackendError::Storage));
    assert!(!model.is_saving() && model.is_dirty());
    let shown = screen.settle(&mut model);
    assert!(shown.shows(&screen.tr("settings.mode.unchanged")));
}

#[test]
fn a_mode_changed_elsewhere_is_read_again_and_the_selection_kept() {
    let (mut screen, mut model) = review_of(Language::En);
    screen.press(&mut model, &screen.tr("shell.mode.project"));
    screen.press(&mut model, &apply_label(&screen));
    let (tag, _) = one_write(&mut screen);
    model.apply(tag, failed(BackendError::Conflict));
    answer(
        &mut screen,
        &mut model,
        workflow(WorkflowMode::Independent, 5),
        &[],
    );
    let shown = screen.settle(&mut model);
    assert!(shown.shows(&screen.tr("settings.mode.changed_elsewhere")));
    screen.press(&mut model, &apply_label(&screen));
    let (_, request) = one_write(&mut screen);
    assert_eq!(performed(request), "mode Project 5");
}

#[test]
fn an_applied_mode_closes_the_review_and_is_read_again() {
    let (mut screen, mut model) = review_of(Language::En);
    screen.press(&mut model, &screen.tr("shell.mode.project"));
    screen.press(&mut model, &apply_label(&screen));
    let (tag, _) = one_write(&mut screen);
    model.apply(tag, Ok(Reply::ModeSet));
    assert!(model.review.is_none() && !model.is_dirty());
    answer(
        &mut screen,
        &mut model,
        workflow(WorkflowMode::Project, 5),
        &[],
    );
    let shown = screen.settle(&mut model);
    assert!(shown.shows(&screen.tr("shell.mode.project")));
}

#[test]
fn without_counts_the_mode_cannot_be_applied_and_is_retried_by_keyboard() {
    let (mut screen, mut model) = review_of(Language::En);
    screen.press(&mut model, &screen.tr("shell.mode.project"));
    model.invalidate();
    screen.settle(&mut model);
    for (tag, request) in sent(&mut screen) {
        if matches!(request, Request::Workflow) {
            model.apply(tag, failed(BackendError::Busy));
        }
    }
    let shown = screen.settle(&mut model);
    assert!(shown.shows(&screen.tr("settings.mode.counts_unavailable")));
    assert!(model.is_dirty(), "the draft stays");
    screen.press(&mut model, &screen.tr("shell.state.retry"));
    let queued = sent(&mut screen);
    assert!(
        queued
            .iter()
            .any(|(_, request)| matches!(request, Request::Workflow))
    );
}

fn fill_new_status(screen: &mut Screen, model: &mut Model, name: &str) {
    screen.press(model, &screen.tr("settings.status.new"));
    let field = screen.required("field.special_status.name");
    screen.enter(model, &field, name);
    let colour = screen.required("field.special_status.colour");
    screen.press(model, &colour);
    screen.press(model, &screen.tr("settings.colour.violet"));
}

#[test]
fn a_duplicate_status_name_is_shown_beside_the_field() {
    for language in [Language::It, Language::En] {
        let (mut screen, mut model) = loaded(language, Vec::new());
        fill_new_status(&mut screen, &mut model, "On hold");
        screen.press(&mut model, &screen.tr("shell.commit.save"));
        let (tag, request) = one_write(&mut screen);
        assert_eq!(performed(request), "define On hold Violet Both");
        model.apply(stale(tag), Ok(Reply::Written));
        assert!(model.is_saving() && model.is_dirty());
        model.apply(
            tag,
            failed(BackendError::Rule(RuleViolation::DuplicateName)),
        );
        let open = model.edit.open.as_ref().expect("the draft stays");
        assert_eq!(
            open.draft.error(FieldId::SpecialStatusName),
            Some(FieldReason::Duplicate)
        );
        let shown = screen.settle(&mut model);
        assert!(shown.shows(&screen.tr("field_reason.duplicate")));
        assert!(shown.shows("On hold"));
        assert_eq!(shown.focused, screen.required("field.special_status.name"));
    }
}

#[test]
fn a_blank_name_and_no_colour_send_nothing() {
    let (mut screen, mut model) = loaded(Language::En, Vec::new());
    screen.press(&mut model, &screen.tr("settings.status.new"));
    screen.press(&mut model, &screen.tr("shell.commit.save"));
    assert!(sent(&mut screen).is_empty());
    let open = model.edit.open.as_ref().expect("open");
    for field in [FieldId::SpecialStatusName, FieldId::SpecialStatusColour] {
        assert_eq!(open.draft.error(field), Some(FieldReason::Required));
    }
}

#[test]
fn a_status_is_shown_with_its_colour_in_words_and_edited_at_its_revision() {
    let (mut screen, mut model) = loaded(Language::En, vec![status(1, "Waiting", false)]);
    assert!(
        screen
            .settle(&mut model)
            .shows(&screen.tr("settings.colour.amber"))
    );
    screen.press(&mut model, "Waiting");
    screen.press(&mut model, &screen.tr("settings.status.edit"));
    let field = screen.required("field.special_status.name");
    screen.enter(&mut model, &field, "!");
    screen.press(&mut model, &screen.tr("shell.commit.save"));
    let (tag, request) = one_write(&mut screen);
    let done = performed(request);
    assert!(done.starts_with("update ") && done.contains('!') && done.ends_with(" 3"));
    model.apply(tag, Ok(Reply::Written));
    assert!(model.edit.open.is_none() && !model.is_saving());
    screen.settle(&mut model);
    let queued = sent(&mut screen);
    assert!(
        queued
            .iter()
            .any(|(_, request)| matches!(request, Request::Statuses(_)))
    );
}

#[test]
fn a_status_changed_elsewhere_is_read_again_to_compare() {
    let (mut screen, mut model) = loaded(Language::En, vec![status(1, "Waiting", false)]);
    screen.press(&mut model, "Waiting");
    screen.press(&mut model, &screen.tr("settings.status.edit"));
    let field = screen.required("field.special_status.name");
    screen.enter(&mut model, &field, "!");
    screen.press(&mut model, &screen.tr("shell.commit.save"));
    let (tag, _) = one_write(&mut screen);
    model.apply(tag, failed(BackendError::Conflict));
    screen.settle(&mut model);
    for (tag, request) in sent(&mut screen) {
        if matches!(request, Request::Current(found) if found == id(1)) {
            model.apply(tag, Ok(Reply::Current(status(1, "Paused", false))));
        }
    }
    let shown = screen.settle(&mut model);
    assert!(shown.shows("Paused"));
    screen.press(&mut model, &screen.tr("shell.conflict.reload"));
    assert!(!model.is_dirty());
}

#[test]
fn archiving_is_confirmed_with_cancel_focused_and_cancel_writes_nothing() {
    let (mut screen, mut model) = loaded(Language::En, vec![status(1, "Waiting", false)]);
    screen.press(&mut model, "Waiting");
    screen.press(&mut model, &screen.tr("settings.status.archive"));
    let dialog = screen.settle(&mut model);
    assert_eq!(dialog.focused, screen.tr("policy.confirm.cancel"));
    screen.press(&mut model, &screen.tr("policy.confirm.cancel"));
    assert!(sent(&mut screen).is_empty());

    screen.press(&mut model, &screen.tr("settings.status.archive"));
    screen.press(&mut model, &screen.tr("settings.status.archive_accept"));
    let (tag, request) = one_write(&mut screen);
    assert_eq!(performed(request), "archive 3");
    model.apply(stale(tag), Ok(Reply::Written));
    assert!(model.is_saving());
    model.apply(tag, failed(BackendError::Storage));
    assert!(!model.is_saving());
    let message = Failure::from(BackendError::Storage).message(crate::i18n::catalog(Language::En));
    assert!(screen.settle(&mut model).shows(message));
}

#[test]
fn the_archived_filter_is_chosen_by_keyboard_and_archived_rows_are_read_only() {
    let (mut screen, mut model) = loaded(Language::En, Vec::new());
    screen.press(&mut model, &screen.tr("catalog.filter.all"));
    let queued = sent(&mut screen);
    let [(tag, Request::Statuses(ArchivedFilter::All))] = &queued[..] else {
        panic!("one list of all: {queued:?}");
    };
    let rows = vec![status(1, "Old", true)];
    model.apply(*tag, Ok(Reply::Statuses(rows)));
    screen.press(&mut model, "Old");
    let shown = screen.settle(&mut model);
    assert!(shown.shows(&screen.tr("catalog.status.archived")));
    assert!(!shown.shows(&screen.tr("settings.status.edit")));
}

#[test]
fn a_new_epoch_keeps_the_drafts_and_fails_a_save_in_flight() {
    let (mut screen, mut model) = loaded(Language::En, Vec::new());
    fill_new_status(&mut screen, &mut model, "On hold");
    screen.press(&mut model, &screen.tr("shell.commit.save"));
    let (tag, _) = one_write(&mut screen);
    model.invalidate();
    assert!(!model.is_saving() && model.is_dirty());
    model.apply(tag, Ok(Reply::Written));
    assert!(model.is_dirty());
}

#[test]
fn the_worker_reads_every_page_and_reports_a_missing_status() {
    let owner = Owner {
        statuses: vec![status(1, "A", false), status(2, "B", false)],
        ..Owner::default()
    };
    let all = handle(&owner, &owner, Request::Statuses(ArchivedFilter::All));
    assert!(matches!(all, Ok(Reply::Statuses(rows)) if rows.len() == 2));
    let missing = handle(&owner, &owner, Request::Current(id(9)));
    assert!(matches!(
        missing,
        Err(Failure::Backend(BackendError::NotFound))
    ));
    let mode = handle(&owner, &owner, Request::Workflow);
    assert!(matches!(mode, Ok(Reply::Workflow(view)) if view.revision == 4));
}

#[test]
fn cancelling_the_editor_by_keyboard_leaves_through_the_guard() {
    let (mut screen, mut model) = loaded(Language::En, Vec::new());
    fill_new_status(&mut screen, &mut model, "On hold");
    screen.press(&mut model, &screen.tr("shell.commit.cancel"));
    assert_eq!(screen.left, Some(Leave::Editor));
    assert!(model.is_dirty(), "the guard decides");
    model.close_editor();
    assert!(!model.is_dirty());
    assert!(sent(&mut screen).is_empty());
}

#[test]
fn a_failed_list_is_an_error_and_is_retried_by_keyboard() {
    let (mut screen, mut model) = (Screen::new(Language::En), Model::default());
    screen.settle(&mut model);
    for (tag, request) in sent(&mut screen) {
        model.apply(stale(tag), Ok(Reply::Statuses(Vec::new())));
        match request {
            Request::Workflow => {
                let view = workflow(WorkflowMode::Mixed, 4);
                model.apply(tag, Ok(Reply::Workflow(view)));
            }
            _ => model.apply(tag, failed(BackendError::Busy)),
        }
    }
    let shown = screen.settle(&mut model);
    assert!(!shown.shows(&screen.tr("shell.state.no_data")));
    screen.press(&mut model, &screen.tr("shell.state.retry"));
    let queued = sent(&mut screen);
    assert!(
        queued
            .iter()
            .any(|(_, request)| matches!(request, Request::Statuses(_)))
    );
}

/// The folders group on its own.
#[derive(Default)]
struct FoldersSection(super::folders::Model);

impl Feature for FoldersSection {
    fn show(&mut self, ui: &mut eframe::egui::Ui, cx: &mut crate::features::Context) {
        self.0.show(ui, cx);
    }

    fn invalidate(&mut self) {
        self.0.invalidate();
    }
}

fn folder_requests(screen: &mut Screen) -> Vec<(RequestTag, super::folders::Request)> {
    screen
        .commands
        .drain(..)
        .filter_map(|command| match command {
            Command::Folders(tag, request) => Some((tag, request)),
            _ => None,
        })
        .collect()
}

#[test]
fn refreshing_the_folders_view_reads_again_and_keeps_what_was_typed_and_written() {
    use super::folders::{Reply, Request};

    let (mut screen, mut section) = (Screen::new(Language::En), FoldersSection::default());
    screen.settle(&mut section);
    for (tag, request) in folder_requests(&mut screen) {
        let reply = match request {
            Request::Settings => Reply::Settings(FolderSettingsView {
                root: None,
                create_on_record_creation: false,
            }),
            _ => Reply::Templates(Vec::new()),
        };
        section.0.apply(tag, Ok(reply));
    }
    screen.settle(&mut section);
    let choose = screen.tr("settings.folders.choose_root");
    screen.press(&mut section, &choose);
    let path = screen.tr("settings.folders.root_path");
    screen.enter(&mut section, &path, "/synthetic/business");
    let apply = screen.tr("settings.folders.use_folder");
    screen.press(&mut section, &apply);
    let mut writes = folder_requests(&mut screen);
    let (write, request) = writes.pop().expect("the root is written");
    assert!(matches!(request, Request::SetRoot(_)), "{request:?}");
    assert!(section.0.is_saving());

    section.0.refresh_view();
    screen.settle(&mut section);

    let again = folder_requests(&mut screen);
    assert!(
        again
            .iter()
            .any(|(_, request)| matches!(request, Request::Settings)),
        "the settings are read again: {again:?}"
    );
    assert!(section.0.is_saving(), "the pending write is kept");
    assert!(section.0.is_dirty(), "the typed path is kept");
    section.0.apply(write, Ok(Reply::RootSet));
    assert!(
        !section.0.is_saving(),
        "the write completed with its result"
    );
}

#[test]
fn ctrl_s_in_the_mode_review_applies_once_and_the_bar_orders_apply_before_cancel() {
    use super::groups_tests::layout::{CASES, opened};
    let mode = CASES
        .iter()
        .find(|case| case.name == "mode")
        .expect("the mode case");
    let (mut desk, mut model) = opened(mode, 900.0, 640.0);
    let stops = desk.tab_cycle(&mut model);
    let (apply, cancel) = (
        desk.tr("settings.mode.apply"),
        desk.tr("shell.commit.cancel"),
    );
    let at = |name: &String| stops.iter().position(|stop| stop == name).expect("a stop");
    assert!(at(&apply) < at(&cancel), "{stops:?}");
    desk.sent(&mut model);

    desk.ctrl_s(&mut model);

    let commands = desk.sent(&mut model);
    let applied = commands
        .iter()
        .filter(|command| matches!(command, Command::Settings(_, Request::SetMode { .. })));
    assert_eq!(applied.count(), 1);
}

/// FR-27: removing the validator is destructive; changing it is not.
mod validator_roles {
    use wl_backend_api::{Language, ValidatorState, ValidatorStatus};

    use crate::features::Context;
    use crate::features::settings::documents::{Model, Reply, Request};
    use crate::i18n::catalog;
    use crate::widgets::grid::view_bar::role_probe::{
        THEMES, assert_destructive, assert_not_destructive, drawn,
    };
    use crate::worker::{Command, Tags};

    #[test]
    fn removing_the_validator_is_destructive_and_changing_it_is_not() {
        let texts = catalog(Language::En);
        for dark in THEMES {
            let (mut model, mut tags) = (Model::default(), Tags::default());
            let mut show = |model: &mut Model| {
                let mut commands = Vec::new();
                let shapes = drawn(dark, |ui| {
                    let mut cx = Context::new(Language::En, &mut tags, &mut commands);
                    model.show(ui, &mut cx);
                });
                (shapes, commands)
            };
            let (_, mut commands) = show(&mut model);
            let Some(Command::DocumentSettings(tag, Request::Status)) = commands.pop() else {
                panic!("the status is read first");
            };
            let status = ValidatorStatus {
                state: ValidatorState::Ready,
                executable_display: Some("/synthetic/verapdf".to_owned()),
                version: Some("1.0".to_owned()),
            };
            model.apply(tag, Ok(Reply::Status(status)));
            let (shapes, _) = show(&mut model);
            assert_destructive(&shapes, dark, texts.tr("settings.validator.remove"));
            assert_not_destructive(&shapes, dark, texts.tr("settings.validator.change"));
        }
    }
}
