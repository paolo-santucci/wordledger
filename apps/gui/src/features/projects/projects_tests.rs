//! Lifecycle, drafts, stale replies and the keyboard of the projects module.

use std::cell::RefCell;

use eframe::egui::{self, accesskit};
use wl_backend_api::*;

use super::Model;
use super::model::{Actions, Intent};
use super::worker::{ProjectLine, ProjectRecord, Reply, Request, handle};
use crate::features::catalog::harness::Screen;
use crate::features::catalog::worker::Clients;
use crate::features::{Context, Feature};
use crate::messages::Failure;
use crate::shell::Leave;
use crate::widgets::conflict::Resolution;
use crate::widgets::picker::PickerEvent;
use crate::worker::{Command, RequestTag};

fn id(number: u8) -> RecordId {
    RecordId::from_bytes([number; 16])
}

fn coded<T>(value: T, code: &str) -> Coded<T> {
    Coded {
        value: Some(value),
        code: code.to_owned(),
        needs_review: false,
    }
}

fn status(status: WorkStatus) -> Coded<WorkStatus> {
    let code = match status {
        WorkStatus::Open => "open",
        WorkStatus::Completed => "completed",
        WorkStatus::Cancelled => "cancelled",
    };
    coded(status, code)
}

fn view(work: WorkStatus) -> ProjectView {
    ProjectView {
        id: ProjectId(id(1)),
        code: "PJ-1".to_owned(),
        client: ClientId(id(2)),
        name: "Manuals".to_owned(),
        description: None,
        start_at: None,
        deadline_at: None,
        completed_at: None,
        cancelled_at: None,
        status: status(work),
        special_statuses: Vec::new(),
        origin_quote: None,
        created_at: UtcTimestamp::from_unix_millis(0).expect("a time"),
        revision: 3,
    }
}

fn record(view: ProjectView) -> Reply {
    Reply::Project(Box::new(ProjectRecord {
        view,
        client_name: "Acme".to_owned(),
    }))
}

fn line() -> ProjectLine {
    let view = view(WorkStatus::Open);
    ProjectLine {
        row: ProjectRow {
            id: view.id,
            code: view.code,
            name: view.name,
            client: view.client,
            deadline_at: None,
            status: view.status,
            revision: view.revision,
        },
        client_name: "Acme".to_owned(),
    }
}

fn special() -> SpecialStatusView {
    SpecialStatusView {
        id: SpecialStatusId(id(7)),
        name: "Waiting".to_owned(),
        colour: coded(StatusColour::Amber, "amber"),
        applies_to: coded(AppliesTo::Both, "both"),
        archived_at: None,
        revision: 1,
    }
}

fn job() -> JobRow {
    JobRow {
        id: JobId(id(9)),
        code: "JB-1".to_owned(),
        name: "Translate".to_owned(),
        client: ClientId(id(2)),
        project: Some(ProjectId(id(1))),
        deadline_at: None,
        status: status(WorkStatus::Open),
        total: Amount {
            currency: "EUR".to_owned(),
            amount: "0".to_owned(),
        },
        revision: 1,
        billing: JobBilling::Unbilled,
    }
}

fn page<T>(rows: Vec<T>) -> Page<T> {
    Page {
        rows,
        next: None,
        total: None,
    }
}

fn further<T>(rows: Vec<T>) -> Page<T> {
    Page {
        rows,
        next: Some(Cursor("next".to_owned())),
        total: None,
    }
}

struct Rig {
    model: Model,
    screen: Screen,
}

impl Rig {
    fn new() -> Self {
        Self::speaking(Language::En)
    }

    fn speaking(language: Language) -> Self {
        Self {
            model: Model::default(),
            screen: Screen::new(language),
        }
    }

    fn with<R>(&mut self, run: impl FnOnce(&mut Model, &mut Context) -> R) -> (R, Option<Leave>) {
        let screen = &mut self.screen;
        let mut cx = Context::new(screen.language, &mut screen.tags, &mut screen.commands);
        let result = run(&mut self.model, &mut cx);
        (result, cx.requested())
    }

    fn act(&mut self, intent: Intent) -> Option<Leave> {
        self.with(|model, cx| model.act(intent, cx)).1
    }

    fn load(&mut self) {
        self.with(|model, cx| model.load(cx));
    }

    fn save(&mut self) {
        self.with(|model, cx| model.save(cx));
    }

    fn requests(&mut self) -> Vec<(RequestTag, Request)> {
        std::mem::take(&mut self.screen.commands)
            .into_iter()
            .filter_map(|command| match command {
                Command::Projects(tag, request) => Some((tag, request)),
                _ => None,
            })
            .collect()
    }

    fn one(&mut self) -> (RequestTag, Request) {
        let mut requests = self.requests();
        assert_eq!(requests.len(), 1);
        requests.remove(0)
    }

    /// Answers the reads a view asks for with these values.
    fn answer(&mut self, view: &ProjectView) {
        self.load();
        for (tag, request) in self.requests() {
            let reply = match request {
                Request::List(..) => Reply::Projects(page(vec![line()])),
                Request::Project(_) => record(view.clone()),
                Request::Jobs(..) => Reply::Jobs(page(vec![job()])),
                Request::Statuses => Reply::Statuses(vec![special()]),
                _ => panic!("unexpected request"),
            };
            self.model.apply(tag, Ok(reply));
        }
    }

    /// Opens the record of a project with this status.
    fn open(&mut self, work: WorkStatus) -> ProjectView {
        let view = view(work);
        self.act(Intent::Open(view.id));
        self.answer(&view);
        view
    }

    fn form(&mut self) -> &mut super::form::Form {
        let editor = self.model.editor.as_mut().expect("an editor");
        editor.draft.value_mut()
    }

    fn tab_to(&mut self, name: &str) {
        self.screen.tab_to(&mut self.model, name);
    }

    fn key(&mut self, key: egui::Key) {
        let event = egui::Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::default(),
        };
        self.screen.frame(&mut self.model, vec![event]);
        self.settle();
    }

    fn press(&mut self, context: &'static str) {
        let name = self.screen.tr(context);
        self.screen.press(&mut self.model, &name);
    }

    fn enter(&mut self, context: &'static str, text: &str) {
        let name = self.screen.tr(context);
        self.screen.enter(&mut self.model, &name, text);
    }

    fn settle(&mut self) -> crate::features::catalog::harness::Frame {
        self.screen.settle(&mut self.model)
    }

    fn shows(&mut self, context: &'static str) -> bool {
        let text = self.screen.tr(context);
        self.settle().shows(&text)
    }

    /// The nodes of one frame of the module.
    fn nodes(&mut self) -> Vec<accesskit::Node> {
        let ctx = egui::Context::default();
        ctx.enable_accesskit();
        let screen = &mut self.screen;
        let mut nodes = Vec::new();
        for _ in 0..2 {
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    crate::layout_tests::Size::Min.dims(),
                )),
                ..Default::default()
            };
            let output = ctx.run(input, |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    let mut cx =
                        Context::new(screen.language, &mut screen.tags, &mut screen.commands);
                    self.model.show(ui, &mut cx);
                });
            });
            let update = output.platform_output.accesskit_update.expect("a tree");
            nodes = update.nodes.into_iter().map(|(_, node)| node).collect();
        }
        nodes
    }

    /// Whether the button of this message can be activated.
    fn enabled(&mut self, context: &'static str) -> bool {
        let name = self.screen.tr(context);
        let nodes = self.nodes();
        let button = nodes
            .iter()
            .find(|node| node.label() == Some(name.as_str()))
            .unwrap_or_else(|| panic!("no button {name}"));
        !button.is_disabled()
    }
}

const LIFECYCLE: [&str; 4] = [
    "projects.action.edit",
    "projects.action.complete",
    "projects.action.reopen",
    "projects.action.cancel",
];

#[test]
fn lifecycle_actions_are_enabled_by_status() {
    let cases = [
        (WorkStatus::Open, [true, true, false, true]),
        (WorkStatus::Completed, [true, false, true, false]),
        (WorkStatus::Cancelled, [false, false, false, false]),
    ];
    for (work, expected) in cases {
        let mut rig = Rig::new();
        rig.open(work);
        assert_eq!(
            LIFECYCLE.map(|action| rig.enabled(action)),
            expected,
            "{work:?}"
        );
    }
    let mut unknown = view(WorkStatus::Open);
    unknown.status = Coded {
        value: None,
        code: "paused".to_owned(),
        needs_review: true,
    };
    assert_eq!(Actions::of(&unknown), Actions::default());
}

#[test]
fn a_disallowed_action_sends_nothing() {
    let mut rig = Rig::new();
    rig.open(WorkStatus::Cancelled);
    for intent in [
        Intent::Edit,
        Intent::AskComplete,
        Intent::Reopen,
        Intent::AskCancel,
    ] {
        rig.act(intent);
    }
    assert!(rig.model.editor.is_none());
    assert!(rig.model.completion.is_none());
    assert!(rig.model.confirm.is_none());
    assert!(rig.requests().is_empty());
}

/// Records the cancellation with how it was authorised.
#[derive(Default)]
struct Owner {
    cancelled: RefCell<Vec<(ProjectId, i64, bool)>>,
}

impl Clients for Owner {
    fn search(&self, _: &str, _: Option<Cursor>) -> Result<Page<(ClientId, String, String)>> {
        Err(BackendError::Unsupported)
    }

    fn name_of(&self, _: ClientId) -> Result<String> {
        Ok("Acme".to_owned())
    }
}

macro_rules! unsupported {
    ($(fn $name:ident($($argument:ty),*) -> $output:ty;)*) => {
        $(
            fn $name(&self, $(_: $argument),*) -> Result<$output> {
                Err(BackendError::Unsupported)
            }
        )*
    };
}

impl WorkBackend for Owner {
    unsupported! {
        fn workflow() -> WorkflowView;
        fn list_special_statuses(&CatalogQuery, &PageRequest) -> Page<SpecialStatusView>;
        fn list_projects(&ProjectQuery, &PageRequest) -> Page<ProjectRow>;
        fn project(ProjectId) -> ProjectView;
        fn create_project(&NewProject, Option<&IdempotencyKey>) -> ProjectView;
        fn update_project(ProjectId, i64, &ProjectPatch) -> ProjectView;
        fn complete_project(ProjectId, i64, CivilDateTime) -> ProjectView;
        fn reopen_project(ProjectId, i64) -> ProjectView;
        fn list_jobs(&JobQuery, &PageRequest) -> Page<JobRow>;
        fn job(JobId) -> JobView;
        fn create_job(&NewJob, Option<&IdempotencyKey>) -> JobView;
        fn update_job(JobId, i64, &JobPatch) -> JobView;
        fn complete_job(JobId, i64, CivilDateTime) -> JobView;
        fn reopen_job(JobId, i64) -> JobView;
        fn reassign_job(JobId, i64, Membership) -> JobView;
        fn cancel_job(JobId, i64, Execution) -> Outcome<JobView>;
    }

    fn cancel_project(
        &self,
        id: ProjectId,
        revision: i64,
        execution: Execution,
    ) -> Result<Outcome<ProjectView>> {
        let by_owner = matches!(execution, Execution::Owner(_));
        self.cancelled.borrow_mut().push((id, revision, by_owner));
        Ok(Outcome::Applied(view(WorkStatus::Cancelled)))
    }
}

#[test]
fn cancelling_asks_first_and_is_sent_as_the_owners_confirmation() {
    let mut rig = Rig::new();
    let shown = rig.open(WorkStatus::Open);
    rig.press("projects.action.cancel");
    assert!(rig.requests().is_empty());
    assert!(rig.shows("projects.cancel.final"));
    let focused = rig.settle().focused;
    assert_eq!(focused, rig.screen.tr("policy.confirm.cancel"));
    rig.key(egui::Key::Enter);
    assert!(rig.requests().is_empty(), "Enter never accepts");
    assert!(rig.model.confirm.is_none());

    rig.act(Intent::AskCancel);
    rig.settle();
    rig.tab_to(&rig.screen.tr("projects.cancel.accept"));
    rig.key(egui::Key::Space);
    let (_, request) = rig.one();
    let backend = Owner::default();
    assert!(handle(&backend, request).is_ok());
    assert_eq!(*backend.cancelled.borrow(), [(shown.id, 3, true)]);
}

/// A new project form with a client and a name.
fn new_project(rig: &mut Rig) {
    rig.act(Intent::New);
    rig.answer(&view(WorkStatus::Open));
    let form = rig.form();
    form.client = Some(ClientId(id(2)));
    form.name = "Manuals".to_owned();
}

fn date_time(text: &str) -> Option<CivilDateTime> {
    Some(CivilDateTime::parse(text).expect("a date and time"))
}

#[test]
fn dates_typed_in_the_regional_format_are_sent_canonical() {
    for language in [Language::It, Language::En] {
        let mut rig = Rig::speaking(language);
        new_project(&mut rig);
        rig.enter("field.project.start_at", "02/03/2027 09:30");
        rig.enter("field.project.deadline_at", "31/03/2027 18:00");
        rig.press("shell.commit.save");
        let (_, request) = rig.one();
        let Request::Create(new) = request else {
            panic!("not a create");
        };
        assert_eq!(new.start_at, date_time("2027-03-02T09:30"));
        assert_eq!(new.deadline_at, date_time("2027-03-31T18:00"));
    }
}

#[test]
fn a_refused_deadline_is_said_beside_the_field_and_nothing_is_lost() {
    let mut rig = Rig::new();
    new_project(&mut rig);
    rig.form().start = "02/03/2027 09:30".to_owned();
    rig.form().deadline = "01/03/2027 09:30".to_owned();
    let before = rig.form().clone();
    rig.save();
    let (tag, _) = rig.one();
    rig.save();
    assert!(rig.requests().is_empty(), "one write in flight");
    let refused = BackendError::Validation(FieldError {
        field: FieldId::ProjectDeadlineAt,
        reason: FieldReason::DateOrder,
    });
    rig.model.apply(tag, Err(Failure::from(refused)));
    assert_eq!(rig.form().clone(), before);
    let frame = rig.settle();
    assert_eq!(frame.focused, rig.screen.tr("field.project.deadline_at"));
    assert!(frame.shows(&rig.screen.tr("field_reason.date_order")));
}

#[test]
fn an_unreadable_deadline_sends_nothing() {
    let mut rig = Rig::new();
    new_project(&mut rig);
    rig.form().deadline = "2027-03-01".to_owned();
    rig.save();
    assert!(rig.requests().is_empty());
    let editor = rig.model.editor.as_ref().expect("an editor");
    assert_eq!(
        editor.draft.error(FieldId::ProjectDeadlineAt),
        Some(FieldReason::Malformed)
    );
}

#[test]
fn a_project_without_a_client_sends_nothing() {
    let mut rig = Rig::new();
    rig.act(Intent::New);
    rig.requests();
    rig.save();
    assert!(rig.requests().is_empty());
    let editor = rig.model.editor.as_ref().expect("an editor");
    assert_eq!(
        editor.draft.error(FieldId::ProjectClient),
        Some(FieldReason::Required)
    );
}

#[test]
fn a_patch_holds_only_what_changed() {
    let mut rig = Rig::new();
    let mut stored = view(WorkStatus::Open);
    stored.description = Some("Old".to_owned());
    stored.deadline_at = date_time("2027-03-31T18:00");
    rig.act(Intent::Open(stored.id));
    rig.answer(&stored);
    rig.act(Intent::Edit);
    assert!(!rig.model.is_dirty());
    rig.form().description.clear();
    rig.act(Intent::ToggleStatus(special().id));
    rig.save();
    let (tag, request) = rig.one();
    let Request::Update(_, revision, patch) = request else {
        panic!("not an update");
    };
    assert_eq!(revision, 3);
    assert_eq!(
        *patch,
        ProjectPatch {
            description: Patch::Clear,
            special_statuses: Some(vec![special().id]),
            ..ProjectPatch::default()
        }
    );
    rig.model.apply(tag, Ok(Reply::Saved(Box::new(stored))));
    assert!(rig.model.editor.is_none());
    assert!(!rig.model.is_dirty());
}

#[test]
fn a_conflict_compares_and_keeping_the_draft_never_overwrites_others() {
    let mut rig = Rig::new();
    let shown = rig.open(WorkStatus::Open);
    rig.act(Intent::Edit);
    rig.form().name = "Mine".to_owned();
    rig.save();
    let (tag, _) = rig.one();
    rig.model
        .apply(tag, Err(Failure::from(BackendError::Conflict)));
    rig.load();
    let requests = rig.requests();
    let (tag, _) = requests
        .into_iter()
        .find(|(_, request)| matches!(request, Request::Project(_)))
        .expect("the stored record is read");
    let mut current = shown;
    current.description = Some("Theirs".to_owned());
    current.revision = 4;
    rig.model.apply(tag, Ok(record(current)));
    rig.save();
    assert!(rig.requests().is_empty(), "resolve first");
    rig.press("shell.conflict.keep");
    assert_eq!(rig.form().name, "Mine");
    assert_eq!(rig.form().description, "Theirs");
    rig.save();
    let (_, request) = rig.one();
    assert!(matches!(request, Request::Update(_, 4, patch) if patch.description.is_keep()));
}

#[test]
fn completion_keeps_what_was_typed_until_it_succeeds() {
    let mut rig = Rig::new();
    rig.open(WorkStatus::Open);
    rig.act(Intent::AskComplete);
    rig.save();
    let error = |rig: &Rig| {
        let completion = rig.model.completion.as_ref().expect("a prompt");
        completion.draft.error(FieldId::ProjectCompletedAt)
    };
    assert_eq!(error(&rig), Some(FieldReason::Required));
    let completed = rig.screen.required("field.project.completed_at");
    rig.screen
        .enter(&mut rig.model, &completed, "05/04/2027 12:00");
    assert!(rig.model.is_dirty());
    rig.press("projects.action.confirm_completion");
    let (tag, request) = rig.one();
    assert!(matches!(
        request,
        Request::Complete(_, 3, at) if Some(at) == date_time("2027-04-05T12:00")
    ));
    assert!(rig.model.is_saving());
    rig.act(Intent::Complete);
    assert!(rig.requests().is_empty(), "one write in flight");
    let refused = BackendError::Validation(FieldError {
        field: FieldId::ProjectCompletedAt,
        reason: FieldReason::DateOrder,
    });
    rig.model.apply(tag, Err(Failure::from(refused)));
    assert_eq!(error(&rig), Some(FieldReason::DateOrder));
    assert!(rig.model.is_dirty());
    assert!(rig.shows("field_reason.date_order"));
    rig.act(Intent::Complete);
    let (tag, _) = rig.one();
    let done = view(WorkStatus::Completed);
    rig.model.apply(tag, Ok(Reply::Saved(Box::new(done))));
    assert!(rig.model.completion.is_none());
    assert!(!rig.model.is_dirty());
}

#[test]
fn leaving_the_completion_prompt_goes_through_the_guard() {
    let mut rig = Rig::new();
    rig.open(WorkStatus::Open);
    rig.press("projects.action.complete");
    rig.press("projects.action.close_completion");
    assert_eq!(rig.screen.left, Some(Leave::Editor));
    rig.model.close_editor();
    assert!(rig.model.completion.is_none());
}

#[test]
fn discard_drops_what_was_typed() {
    let mut rig = Rig::new();
    rig.open(WorkStatus::Open);
    rig.act(Intent::Edit);
    rig.form().name = "Other".to_owned();
    assert!(rig.model.is_dirty());
    rig.model.discard();
    assert!(!rig.model.is_dirty());
}

#[test]
fn stale_replies_change_nothing() {
    let mut rig = Rig::new();
    rig.load();
    let (old_list, _) = rig.one();
    rig.act(Intent::Filter(Some(WorkStatus::Open)));
    rig.requests();
    rig.model
        .apply(old_list, Ok(Reply::Projects(page(vec![line()]))));
    assert!(rig.model.list.rows().is_empty());

    let shown = view(WorkStatus::Open);
    rig.act(Intent::Open(shown.id));
    let old = rig.requests();
    rig.act(Intent::Reload);
    rig.requests();
    for (tag, request) in old {
        let reply = match request {
            Request::Project(_) => record(shown.clone()),
            Request::Jobs(..) => Reply::Jobs(page(vec![job()])),
            _ => Reply::Statuses(vec![special()]),
        };
        rig.model.apply(tag, Ok(reply));
    }
    let open = rig.model.record.as_ref().expect("a record");
    assert!(open.project.value().is_none());
    assert!(open.jobs.rows().is_empty());

    let mut rig = Rig::new();
    rig.open(WorkStatus::Open);
    rig.act(Intent::Edit);
    rig.form().name = "Other".to_owned();
    rig.save();
    let (tag, _) = rig.one();
    rig.model.invalidate();
    let saved = Reply::Saved(Box::new(view(WorkStatus::Open)));
    rig.model.apply(tag, Ok(saved));
    assert!(rig.model.is_dirty(), "the draft is kept");
    assert!(!rig.model.is_saving());

    let mut rig = Rig::new();
    rig.open(WorkStatus::Open);
    rig.act(Intent::AskComplete);
    let completion = rig.model.completion.as_mut().expect("a prompt");
    *completion.draft.value_mut() = "05/04/2027 12:00".to_owned();
    rig.act(Intent::Complete);
    let (tag, _) = rig.one();
    rig.model.invalidate();
    let done = Reply::Saved(Box::new(view(WorkStatus::Completed)));
    rig.model.apply(tag, Ok(done));
    assert!(rig.model.completion.is_some() && !rig.model.is_saving());

    rig.answer(&view(WorkStatus::Completed));
    rig.act(Intent::CloseCompletion);
    rig.model.close_editor();
    rig.act(Intent::Reopen);
    let (tag, _) = rig.one();
    rig.model.invalidate();
    rig.model.apply(tag, Err(Failure::from(BackendError::Busy)));
    assert!(rig.model.failure.is_none());
}

#[test]
fn a_stale_client_choice_changes_nothing() {
    let mut rig = Rig::new();
    rig.act(Intent::New);
    rig.requests();
    rig.act(Intent::ChooseClient);
    let (old, _) = rig.one();
    rig.act(Intent::Pick(PickerEvent::Search));
    rig.requests();
    let found = page(vec![(
        ClientId(id(2)),
        "Acme".to_owned(),
        "CL-1".to_owned(),
    )]);
    rig.model.apply(old, Ok(Reply::Clients(found)));
    assert!(rig.model.picker.choices.rows().is_empty());
}

#[test]
fn the_list_is_filtered_paged_and_opened_from_the_keyboard() {
    let mut rig = Rig::new();
    rig.load();
    let (tag, _) = rig.one();
    rig.model
        .apply(tag, Ok(Reply::Projects(further(vec![line()]))));
    rig.press("grid.footer.more");
    let (tag, request) = rig.one();
    assert!(matches!(request, Request::List(_, page) if page.cursor.is_some()));
    rig.model.apply(tag, Ok(Reply::Projects(page(Vec::new()))));
    rig.press("projects.status.cancelled");
    let (tag, request) = rig.one();
    assert!(matches!(
        request,
        Request::List(query, _) if query.status == Some(WorkStatus::Cancelled)
    ));
    rig.model.apply(tag, Ok(Reply::Projects(page(Vec::new()))));
    assert!(rig.shows("shell.state.no_matches"));
    rig.press("projects.filter.all");
    let (tag, _) = rig.one();
    rig.model.apply(tag, Err(Failure::from(BackendError::Busy)));
    assert!(!rig.shows("shell.state.no_data"));
    rig.press("shell.state.retry");
    let (tag, _) = rig.one();
    rig.model
        .apply(tag, Ok(Reply::Projects(page(vec![line()]))));
    // The rows are one Tab stop: an arrow sets the cursor once it is reached.
    for _ in 0..40 {
        rig.key(egui::Key::Tab);
        if rig.settle().row.is_some() {
            rig.key(egui::Key::ArrowDown);
        }
        if rig.model.grid.core.cursor().is_some() {
            break;
        }
    }
    rig.key(egui::Key::Enter);
    assert!(rig.model.record.is_some());
}

#[test]
fn every_record_action_is_reachable_by_keyboard() {
    let mut rig = Rig::new();
    rig.open(WorkStatus::Completed);
    rig.press("projects.action.reopen");
    let (tag, request) = rig.one();
    assert!(matches!(request, Request::Reopen(_, 3)));
    let reopened = view(WorkStatus::Open);
    rig.model
        .apply(tag, Ok(Reply::Saved(Box::new(reopened.clone()))));
    rig.answer(&reopened);
    assert!(rig.settle().shows("JB-1"));
    rig.press("projects.action.edit");
    assert!(rig.model.editor.is_some());
    rig.answer(&reopened);
    rig.press("shell.commit.cancel");
    assert_eq!(rig.screen.left, Some(Leave::Editor));
    rig.model.close_editor();
    rig.press("projects.action.back");
    assert!(rig.model.record.is_none());
    rig.press("projects.action.new");
    assert!(rig.model.editor.is_some());
}

#[test]
fn every_field_of_the_form_is_reachable_and_labelled() {
    let mut rig = Rig::new();
    rig.act(Intent::New);
    rig.answer(&view(WorkStatus::Open));
    rig.press("projects.action.choose_client");
    let (tag, request) = rig.one();
    assert!(matches!(request, Request::Clients { .. }));
    let found = page(vec![(
        ClientId(id(2)),
        "Acme".to_owned(),
        "CL-1".to_owned(),
    )]);
    rig.model.apply(tag, Ok(Reply::Clients(found)));
    rig.screen.press(&mut rig.model, "Acme · CL-1");
    assert_eq!(rig.form().client, Some(ClientId(id(2))));
    let name = rig.screen.required("field.project.name");
    rig.screen.enter(&mut rig.model, &name, "Manuals");
    rig.enter("field.project.description", "Two books");
    rig.screen.press(&mut rig.model, "Waiting (Amber)");
    assert_eq!(rig.form().statuses, [special().id]);
    for node in rig.nodes() {
        let input = matches!(
            node.role(),
            accesskit::Role::TextInput | accesskit::Role::MultilineTextInput
        );
        assert!(!input || !node.labelled_by().is_empty(), "{node:?}");
    }
    rig.press("shell.commit.save");
    let (_, request) = rig.one();
    assert!(matches!(
        request,
        Request::Create(new) if new.name == "Manuals"
            && new.description.as_deref() == Some("Two books")
            && new.special_statuses == [special().id]
    ));
}

#[test]
fn the_record_reads_in_italian() {
    let mut rig = Rig::speaking(Language::It);
    let mut stored = view(WorkStatus::Cancelled);
    stored.deadline_at = date_time("2027-03-31T18:00");
    stored.special_statuses = vec![special().id];
    rig.act(Intent::Open(stored.id));
    rig.answer(&stored);
    let frame = rig.settle();
    for text in ["31/03/2027 18:00", "Annullato", "Acme", "Waiting (Ambra)"] {
        assert!(frame.shows(text), "{text}");
    }
    assert!(!rig.enabled("projects.action.edit"));
    assert!(rig.shows("projects.locked.cancelled"));
}

#[test]
fn a_resolution_without_a_conflict_changes_nothing() {
    let mut rig = Rig::new();
    rig.open(WorkStatus::Open);
    rig.act(Intent::Edit);
    rig.form().name = "Other".to_owned();
    rig.act(Intent::Resolve(Resolution::Reload));
    assert_eq!(rig.form().name, "Other");
}

#[test]
fn a_failed_record_and_further_jobs_are_reached_by_keyboard() {
    let mut rig = Rig::new();
    let shown = view(WorkStatus::Open);
    rig.act(Intent::Open(shown.id));
    for (tag, request) in rig.requests() {
        if matches!(request, Request::Project(_)) {
            rig.model.apply(tag, Err(Failure::from(BackendError::Busy)));
        }
    }
    rig.press("shell.state.retry");
    for (tag, request) in rig.requests() {
        let reply = match request {
            Request::Project(_) => record(shown.clone()),
            Request::Jobs(..) => Reply::Jobs(further(vec![job()])),
            _ => Reply::Statuses(vec![special()]),
        };
        rig.model.apply(tag, Ok(reply));
    }
    rig.press("grid.footer.more");
    let (_, request) = rig.one();
    assert!(matches!(request, Request::Jobs(_, page) if page.cursor.is_some()));
}

#[test]
fn a_stale_comparison_is_ignored() {
    let mut rig = Rig::new();
    let shown = rig.open(WorkStatus::Open);
    rig.act(Intent::Edit);
    rig.form().name = "Mine".to_owned();
    rig.save();
    let (tag, _) = rig.one();
    rig.model
        .apply(tag, Err(Failure::from(BackendError::Conflict)));
    rig.load();
    let old = rig.requests();
    rig.model.invalidate();
    for (tag, request) in old {
        if matches!(request, Request::Project(_)) {
            rig.model.apply(tag, Ok(record(shown.clone())));
        }
    }
    let editor = rig.model.editor.as_ref().expect("an editor");
    assert!(editor.conflict.is_none());
    assert_eq!(rig.form().name, "Mine");
}

use crate::features::PageLayout;

/// A headless window of a given size over one feature, laid out as the shell
/// lays out a page: in the shell's scroll area unless the feature scrolls itself.
mod window {
    use eframe::egui::{self, accesskit};
    use wl_backend_api::Language;

    use crate::features::{Context, Feature, PageLayout};
    use crate::widgets::scroll;
    use crate::worker::{Command, Tags};

    /// The two window sizes of NFR-08.
    pub const SIZES: [(f32, f32); 2] = [(900.0, 640.0), (1440.0, 900.0)];

    /// What one frame drew: the name and the bounds of every node.
    pub struct Seen {
        pub layout: PageLayout,
        pub focused: String,
        named: Vec<(String, accesskit::Rect)>,
    }

    impl Seen {
        pub fn rect(&self, name: &str) -> accesskit::Rect {
            let found = self.named.iter().find(|(own, _)| own == name);
            found
                .map(|(_, rect)| *rect)
                .unwrap_or_else(|| panic!("no {name:?}"))
        }

        /// The first node whose name contains `text`.
        pub fn rect_of_text(&self, text: &str) -> accesskit::Rect {
            let found = self.named.iter().find(|(own, _)| own.contains(text));
            found
                .map(|(_, rect)| *rect)
                .unwrap_or_else(|| panic!("no text {text:?}"))
        }
    }

    pub struct Window {
        ctx: egui::Context,
        size: egui::Vec2,
        language: Language,
        tags: Tags,
        commands: Vec<Command>,
    }

    fn name_of(update: &accesskit::TreeUpdate, node: &accesskit::Node) -> String {
        let own = node.label().or_else(|| node.value());
        let labelled = node.labelled_by().iter().find_map(|id| {
            let (_, label) = update.nodes.iter().find(|(found, _)| found == id)?;
            label.label().or_else(|| label.value())
        });
        labelled.or(own).unwrap_or_default().to_owned()
    }

    impl Window {
        pub fn new((width, height): (f32, f32), language: Language) -> Self {
            let ctx = egui::Context::default();
            ctx.enable_accesskit();
            Self {
                ctx,
                size: egui::vec2(width, height),
                language,
                tags: Tags::default(),
                commands: Vec::new(),
            }
        }

        pub fn frame(&mut self, feature: &mut impl Feature, events: Vec<egui::Event>) -> Seen {
            let layout = feature.page_layout();
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, self.size)),
                events,
                ..Default::default()
            };
            let (language, tags, commands) = (self.language, &mut self.tags, &mut self.commands);
            let output = self.ctx.run(input, |ctx| {
                scroll::pass_over(ctx);
                egui::CentralPanel::default().show(ctx, |ui| {
                    let mut cx = Context::new(language, tags, commands);
                    match layout {
                        PageLayout::ShellScroll => {
                            let area = egui::ScrollArea::vertical();
                            scroll::show(ui, area, |ui| feature.show(ui, &mut cx));
                        }
                        PageLayout::OwnScroll => feature.show(ui, &mut cx),
                    }
                });
            });
            self.commands.clear();
            let update = output.platform_output.accesskit_update.expect("a tree");
            let focus = update.nodes.iter().find(|(id, _)| *id == update.focus);
            let named = update.nodes.iter().filter_map(|(_, node)| {
                let name = name_of(&update, node);
                let bounds = node.bounds()?;
                (!name.is_empty()).then_some((name, bounds))
            });
            Seen {
                layout,
                focused: focus.map_or_else(String::new, |(_, node)| name_of(&update, node)),
                named: named.collect(),
            }
        }

        /// Quiet frames, so that layout, focus and scrolling have settled.
        pub fn settle(&mut self, feature: &mut impl Feature) -> Seen {
            for _ in 0..39 {
                self.frame(feature, Vec::new());
            }
            self.frame(feature, Vec::new())
        }

        pub fn key(
            &mut self,
            feature: &mut impl Feature,
            key: egui::Key,
            modifiers: egui::Modifiers,
        ) -> Seen {
            let event = egui::Event::Key {
                key,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers,
            };
            self.frame(feature, vec![event]);
            self.settle(feature)
        }

        /// Turns the mouse wheel over the page by `delta` points.
        pub fn scroll(&mut self, feature: &mut impl Feature, delta: f32) -> Seen {
            let over = egui::pos2(self.size.x / 2.0, 100.0);
            let wheel = egui::Event::MouseWheel {
                unit: egui::MouseWheelUnit::Point,
                delta: egui::vec2(0.0, -delta),
                modifiers: egui::Modifiers::default(),
            };
            self.frame(feature, vec![egui::Event::PointerMoved(over), wheel]);
            self.settle(feature)
        }

        pub fn tab(&mut self, feature: &mut impl Feature) -> Seen {
            self.key(feature, egui::Key::Tab, egui::Modifiers::default())
        }

        /// The names Tab visits from the start, until the first one comes back.
        pub fn tab_order(&mut self, feature: &mut impl Feature) -> Vec<String> {
            let mut order: Vec<String> = Vec::new();
            for _ in 0..120 {
                let name = self.tab(feature).focused;
                if order.contains(&name) {
                    return order;
                }
                order.push(name);
            }
            panic!("Tab never comes back: {order:?}");
        }

        /// Tabs to `name` and returns what that frame drew.
        pub fn tab_to(&mut self, feature: &mut impl Feature, name: &str) -> Seen {
            for _ in 0..120 {
                let seen = self.tab(feature);
                if seen.focused == name {
                    return seen;
                }
            }
            panic!("Tab never reaches {name:?}");
        }
    }
}

/// FR-17, FR-18, NFR-08 for one open editor: the commit actions lie inside the
/// viewport at the top, the middle and the bottom of the body, Save then Cancel
/// rightmost; Tab visits the fields, then Save, then Cancel; a focused low field
/// and its outline sit above the bar; the page scrolls itself while open.
fn assert_fixed_bar(open: &mut impl Feature, language: Language, (save, cancel): (&str, &str)) {
    for (width, height) in window::SIZES {
        let mut window = window::Window::new((width, height), language);
        let top = window.settle(open);
        assert_eq!(top.layout, PageLayout::OwnScroll, "{width}x{height}");
        let stops = [
            top,
            window.scroll(open, 300.0),
            window.scroll(open, 100_000.0),
        ];
        for seen in &stops {
            let (save, cancel) = (seen.rect(save), seen.rect(cancel));
            let at = format!("{width}x{height}");
            assert!(
                save.y0 >= 0.0 && save.y1 <= f64::from(height),
                "{at}: Save is in the window"
            );
            assert!(
                cancel.y0 >= 0.0 && cancel.y1 <= f64::from(height),
                "{at}: Cancel is in the window"
            );
            assert!(
                cancel.x1 <= f64::from(width),
                "{at}: Cancel is in the window"
            );
            assert!(save.x1 <= cancel.x0, "{at}: Cancel is rightmost");
        }
        let mut window = window::Window::new((width, height), language);
        let order = window.tab_order(open);
        let last = order.len() - 1;
        assert_eq!(
            (order[last - 1].as_str(), order[last].as_str()),
            (save, cancel),
            "{order:?}"
        );
        assert!(last >= 3, "fields come first: {order:?}");
        let low = order[last - 2].clone();
        let mut window = window::Window::new((width, height), language);
        let seen = window.tab_to(open, &low);
        let (field, bar) = (seen.rect(&low), seen.rect(save));
        let outline = 3.0;
        assert!(field.y0 >= 0.0, "{width}x{height}: {low:?} is in view");
        assert!(
            field.y1 + outline <= bar.y0,
            "{width}x{height}: {low:?} clears the bar"
        );
    }
}

#[test]
fn fr_17_the_project_editor_keeps_its_commit_bar_in_the_window() {
    for language in [Language::En, Language::It] {
        let mut rig = Rig::speaking(language);
        new_project(&mut rig);
        let save = rig.screen.tr("shell.commit.save");
        let cancel = rig.screen.tr("shell.commit.cancel");
        assert_fixed_bar(&mut rig.model, language, (&save, &cancel));
    }
}

#[test]
fn fr_17_the_project_page_scrolls_itself_only_while_its_editor_is_open() {
    let mut rig = Rig::new();
    assert_eq!(rig.model.page_layout(), PageLayout::ShellScroll);
    rig.open(WorkStatus::Open);
    assert_eq!(rig.model.page_layout(), PageLayout::ShellScroll);
    rig.act(Intent::Edit);
    assert_eq!(rig.model.page_layout(), PageLayout::OwnScroll);
    rig.model.close_editor();
    assert_eq!(rig.model.page_layout(), PageLayout::ShellScroll);
}

#[test]
fn ec_30_a_failed_project_save_and_its_comparison_are_told_in_the_body() {
    let mut rig = Rig::new();
    new_project(&mut rig);
    rig.save();
    let (tag, _) = rig.one();
    rig.model.apply(tag, Err(Failure::from(BackendError::Busy)));
    let texts = crate::i18n::catalog(Language::En);
    let message = Failure::from(BackendError::Busy).message(texts);
    let save = rig.screen.tr("shell.commit.save");
    for (width, height) in window::SIZES {
        let mut window = window::Window::new((width, height), Language::En);
        let seen = window.settle(&mut rig.model);
        let (said, bar) = (seen.rect_of_text(message), seen.rect(&save));
        assert!(
            said.y1 <= bar.y0,
            "{width}x{height}: the text is above the bar"
        );
        assert!(
            bar.y1 <= f64::from(height),
            "{width}x{height}: the bar is in the window"
        );
    }
}

#[test]
fn ec_30_the_c53_comparison_is_drawn_in_the_body_above_the_bar() {
    let mut rig = Rig::new();
    let shown = rig.open(WorkStatus::Open);
    rig.act(Intent::Edit);
    rig.form().name = "Mine".to_owned();
    rig.save();
    let (tag, _) = rig.one();
    rig.model
        .apply(tag, Err(Failure::from(BackendError::Conflict)));
    rig.load();
    let (tag, _) = rig
        .requests()
        .into_iter()
        .find(|(_, request)| matches!(request, Request::Project(_)))
        .expect("the stored record is read");
    let mut current = shown;
    current.description = Some("Theirs".to_owned());
    current.revision = 4;
    rig.model.apply(tag, Ok(record(current)));
    let title = rig.screen.tr("shell.conflict.title");
    let save = rig.screen.tr("shell.commit.save");
    for (width, height) in window::SIZES {
        let mut window = window::Window::new((width, height), Language::En);
        let seen = window.settle(&mut rig.model);
        let (compared, bar) = (seen.rect_of_text(&title), seen.rect(&save));
        assert!(
            compared.y1 <= bar.y0,
            "{width}x{height}: the comparison is above the bar"
        );
        assert!(
            bar.y1 <= f64::from(height),
            "{width}x{height}: the bar is in the window"
        );
    }
}

// --- TASK-20: the destructive role of record rows (FR-27) and the role of each C51 write (FR-28) ---

/// C11 and C12 as a test sees them: which buttons a feature paints with the
/// primary or the destructive fill, found where their accessible nodes are.
/// A disabled button is drawn faded, so only enabled ones are recognised.
mod roles {
    use eframe::egui::{self, accesskit};
    use wl_backend_api::Language;

    use crate::features::{Context, Feature};
    use crate::widgets::button::ActionRole;
    use crate::widgets::palette::{ColorRole, Role};
    use crate::worker::{Command, Tags};

    /// Light, then dark.
    pub const THEMES: [bool; 2] = [false, true];

    pub struct Drawn {
        pub name: String,
        pub role: Option<ActionRole>,
    }

    fn filled(shape: &egui::Shape, wanted: egui::Color32, found: &mut Vec<egui::Rect>) {
        match shape {
            egui::Shape::Rect(rect) if rect.fill == wanted => found.push(rect.rect),
            egui::Shape::Vec(inner) => inner.iter().for_each(|shape| filled(shape, wanted, found)),
            _ => {}
        }
    }

    /// Every button of `feature` in the light or the dark theme, with the role
    /// it is drawn in.
    pub fn buttons(
        feature: &mut impl Feature,
        (tags, commands): (&mut Tags, &mut Vec<Command>),
        language: Language,
        dark: bool,
    ) -> Vec<Drawn> {
        let ctx = egui::Context::default();
        ctx.enable_accesskit();
        ctx.set_theme(if dark {
            egui::Theme::Dark
        } else {
            egui::Theme::Light
        });
        let mut output = None;
        // Dialogs are measured in their first frames.
        for _ in 0..40 {
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    crate::layout_tests::Size::Min.dims(),
                )),
                ..Default::default()
            };
            output = Some(ctx.run(input, |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    let mut cx = Context::new(language, &mut *tags, &mut *commands);
                    feature.show(ui, &mut cx);
                });
            }));
        }
        let output = output.expect("a frame");
        let fills = [
            (ActionRole::Primary, ColorRole::Accent),
            (ActionRole::Destructive, ColorRole::DangerBg),
        ]
        .map(|(role, colour)| {
            let wanted = Role::of_role(colour).of(dark);
            let mut found = Vec::new();
            for clipped in &output.shapes {
                filled(&clipped.shape, wanted, &mut found);
            }
            (role, found)
        });
        let update = output.platform_output.accesskit_update.expect("a tree");
        let point = |x: f64, y: f64| egui::pos2(x as f32, y as f32);
        update
            .nodes
            .iter()
            .filter(|(_, node)| node.role() == accesskit::Role::Button)
            .filter_map(|(_, node)| {
                let bounds = node.bounds()?;
                let rect = egui::Rect::from_min_max(
                    point(bounds.x0, bounds.y0),
                    point(bounds.x1, bounds.y1),
                );
                let role = fills
                    .iter()
                    .find(|(_, found)| found.iter().any(|fill| fill.contains(rect.center())))
                    .map(|(role, _)| *role);
                Some(Drawn {
                    name: node.label()?.to_owned(),
                    role,
                })
            })
            .collect()
    }

    /// The names of the buttons in the destructive role.
    pub fn destructive(drawn: &[Drawn]) -> Vec<&str> {
        let found = drawn
            .iter()
            .filter(|button| button.role == Some(ActionRole::Destructive));
        found.map(|button| button.name.as_str()).collect()
    }

    /// The role of the button named `name`, which must be drawn.
    pub fn role_of(drawn: &[Drawn], name: &str) -> Option<ActionRole> {
        let found = drawn.iter().find(|button| button.name == name);
        found.unwrap_or_else(|| panic!("no button {name:?}")).role
    }
}

/// FR-27: cancelling a project is destructive; edit, complete and reopen are not.
#[test]
fn cancel_project_is_destructive_and_its_neighbours_are_not_in_both_themes() {
    for dark in roles::THEMES {
        let mut rig = Rig::new();
        rig.open(WorkStatus::Open);
        let language = rig.screen.language;
        let tags = (&mut rig.screen.tags, &mut rig.screen.commands);
        let buttons = roles::buttons(&mut rig.model, tags, language, dark);
        let texts = |context| rig.screen.tr(context);
        assert_eq!(
            roles::destructive(&buttons),
            [texts("projects.action.cancel")],
            "dark: {dark}"
        );
        for neighbour in ["projects.action.edit", "projects.action.complete"] {
            assert_eq!(
                roles::role_of(&buttons, &texts(neighbour)),
                None,
                "{neighbour}"
            );
        }
    }
}

/// TASK-33: every scene of the module draws without a layout violation at
/// both window sizes in both languages (FR-46, FR-47, NFR-02, NFR-03).
#[test]
fn every_project_scene_is_free_of_layout_violations() {
    use crate::layout_tests::{Size, Violation, run_scene};
    use crate::shell::Route;
    const SCENES: &[&str] = &[
        "projects",
        "project record",
        "new project",
        "project edit",
        "project completion",
        "project cancellation",
    ];
    let mut found: Vec<String> = Vec::new();
    for size in [Size::Min, Size::Wide] {
        for language in [Language::It, Language::En] {
            for scene in SCENES {
                let violations: Vec<Violation> = run_scene(Route::Projects, scene, size, language);
                found.extend(
                    violations
                        .iter()
                        .map(|v| format!("{scene} {size:?} {language:?}: {v:?}")),
                );
            }
        }
    }
    assert!(found.is_empty(), "layout violations:\n{}", found.join("\n"));
}
