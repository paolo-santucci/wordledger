//! V76: moving the Business root, renaming the existing folders and the
//! clean-up of what a relocation leaves. Each starts with a dry run the owner
//! reads, applies only with the token of that plan after a confirmation (C51),
//! and a blocked plan cannot be started.
// <!-- CANON GAP: V76 shows one row for every path with its collision and
// rollback status. The backend plans a relocation as counts of what it would
// copy, rename or trash, and refuses the whole plan with a typed reason, so the
// table has one row, the root, and a blocked row is the refusal. -->
// <!-- CANON GAP: the target of a relocation is a typed path, as no chooser
// reaches the GUI (C34). -->
// <!-- CANON GAP: the clean-up of a relocation is offered only for the one that
// finished in this window: no read lists the clean-ups still planned, so after
// a restart the originals stay where they are. -->

use eframe::egui;
use wl_backend_api::{
    BackendError, BulkRename, CancelToken, CleanupReport, ConsequenceCode, FolderKind,
    FolderTemplateView, FsOperationId, FsOperationKind, FsOperationReport, FsOperationState,
    IdempotencyKey, Plan, UserChosenPath,
};

use super::common::{Call, refusal, warning};
use super::worker::{Reply, Request};
use crate::features::Context;
use crate::forms::key::new_key;
use crate::i18n::Catalog;
use crate::messages::Failure;
use crate::widgets::dialog::{self, Confirmation};
use crate::widgets::form::{self, Field};
use crate::widgets::metrics::{FIELD_GAP, SECTION_GAP};
use crate::widgets::paged::Remote;
use crate::widgets::status::{self, Tone};
use crate::worker::{Command, RequestTag};

pub const OPERATION: &str = "files_operation";
pub const TEMPLATES: &str = "files_templates";

/// The folders a pattern can rename; the Business root has no name pattern.
const RENAMEABLE: [(FolderKind, &str); 3] = [
    (FolderKind::Client, "files.rename.client"),
    (FolderKind::Project, "files.rename.project"),
    (FolderKind::Job, "files.rename.job"),
];

/// What a dry run answered for what was typed when it was asked.
struct Planned<T> {
    typed: T,
    key: IdempotencyKey,
    plan: Result<Plan, Failure>,
}

enum Asking {
    Relocate,
    Rename,
    Cleanup,
}

/// What the operation in flight will answer.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Step {
    PlanRelocation,
    Relocate,
    PlanRename,
    Rename,
    PlanCleanup,
    Cleanup,
    Recover,
}

struct Renaming {
    kind: FolderKind,
    pattern: String,
}

pub struct Relocate {
    target: String,
    relocation: Option<Planned<String>>,
    renaming: Renaming,
    rename: Option<Planned<(FolderKind, String)>>,
    cleanup: Option<FsOperationId>,
    cleanup_plan: Option<Result<Plan, Failure>>,
    templates: Remote<Vec<FolderTemplateView>>,
    call: Call,
    step: Option<Step>,
    cancel: Option<CancelToken>,
    asking: Option<(Asking, bool)>,
    report: Option<FsOperationReport>,
    renamed: Option<FsOperationReport>,
    cleaned: Option<CleanupReport>,
    recovered: Option<usize>,
    failure: Option<Failure>,
}

impl Default for Relocate {
    fn default() -> Self {
        Self {
            target: String::new(),
            relocation: None,
            renaming: Renaming {
                kind: FolderKind::Client,
                pattern: String::new(),
            },
            rename: None,
            cleanup: None,
            cleanup_plan: None,
            templates: Remote::default(),
            call: Call::default(),
            step: None,
            cancel: None,
            asking: None,
            report: None,
            renamed: None,
            cleaned: None,
            recovered: None,
            failure: None,
        }
    }
}

impl Relocate {
    pub fn is_saving(&self) -> bool {
        self.call.is_busy()
    }

    /// Whether the owner may start the relocation that was previewed.
    pub fn can_start(&self) -> bool {
        let current = self.relocation.as_ref();
        let clean = current
            .is_some_and(|planned| planned.plan.is_ok() && planned.typed == self.target.trim());
        clean && !self.call.is_busy()
    }

    pub fn invalidate(&mut self) {
        self.templates.invalidate();
        if self.call.forget() {
            self.failure = Some(Failure::BackendUnavailable);
        }
        self.cancel = None;
        self.asking = None;
    }

    /// `true` when the root changed.
    pub fn apply(&mut self, tag: RequestTag, result: Result<Reply, Failure>) -> bool {
        if tag.view == TEMPLATES {
            let templates = result.and_then(|reply| match reply {
                Reply::Templates(templates) => Ok(templates),
                _ => Err(Failure::BackendUnavailable),
            });
            self.templates.accept(tag, templates);
            return false;
        }
        if !self.call.answered(tag) {
            return false;
        }
        self.cancel = None;
        let step = self.step.take();
        match (step, result) {
            (Some(step), Ok(reply)) => self.answered(step, reply),
            (Some(Step::PlanRelocation), Err(failure)) => {
                self.relocation_refused(failure);
                false
            }
            (Some(Step::PlanRename), Err(failure)) => {
                self.rename_refused(failure);
                false
            }
            (Some(Step::PlanCleanup), Err(failure)) => {
                self.cleanup_plan = Some(Err(failure));
                false
            }
            (_, Err(failure)) => {
                self.failure = Some(failure);
                false
            }
            (None, Ok(_)) => false,
        }
    }

    fn relocation_refused(&mut self, failure: Failure) {
        let typed = self.target.trim().to_owned();
        self.relocation = Some(Planned {
            typed,
            key: new_key(),
            plan: Err(failure),
        });
    }

    fn rename_refused(&mut self, failure: Failure) {
        let typed = (self.renaming.kind, self.renaming.pattern.trim().to_owned());
        self.rename = Some(Planned {
            typed,
            key: new_key(),
            plan: Err(failure),
        });
    }

    fn answered(&mut self, step: Step, reply: Reply) -> bool {
        match (step, reply) {
            (Step::PlanRelocation, Reply::RelocationPlan(plan)) => self.keep_relocation_plan(plan),
            (Step::Relocate, Reply::Relocated(report)) => {
                let done = report.state == FsOperationState::Done;
                self.cleanup =
                    (done && report.kind == FsOperationKind::Relocate).then_some(report.id);
                self.cleanup_plan = None;
                self.cleaned = None;
                self.relocation = None;
                self.report = Some(report);
                return done;
            }
            (Step::PlanRename, Reply::RenamePlan(plan)) => self.keep_rename_plan(plan),
            (Step::Rename, Reply::Renamed(report)) => {
                self.rename = None;
                self.renamed = Some(report);
            }
            (Step::PlanCleanup, Reply::CleanupPlan(plan)) => self.cleanup_plan = Some(Ok(plan)),
            (Step::Cleanup, Reply::CleanedUp(report)) => {
                self.cleanup = None;
                self.cleanup_plan = None;
                self.cleaned = Some(report);
            }
            (Step::Recover, Reply::Recovered(reports)) => {
                self.recovered = Some(reports.len());
                self.failure = None;
            }
            _ => self.failure = Some(Failure::BackendUnavailable),
        }
        false
    }

    fn keep_relocation_plan(&mut self, plan: Plan) {
        let typed = self.target.trim().to_owned();
        let key = self.relocation.take().map_or_else(new_key, |old| old.key);
        self.relocation = Some(Planned {
            typed,
            key,
            plan: Ok(plan),
        });
    }

    fn keep_rename_plan(&mut self, plan: Plan) {
        let typed = (self.renaming.kind, self.renaming.pattern.trim().to_owned());
        let key = self.rename.take().map_or_else(new_key, |old| old.key);
        self.rename = Some(Planned {
            typed,
            key,
            plan: Ok(plan),
        });
    }

    fn start(&mut self, step: Step, request: Request, cx: &mut Context) {
        if self.call.is_busy() {
            return;
        }
        self.failure = None;
        self.recovered = None;
        self.step = Some(step);
        self.call.send(cx, OPERATION, request);
    }

    fn load(&mut self, cx: &mut Context) {
        if self.templates.needs_load() {
            let tag = self.templates.begin(cx.tags, TEMPLATES);
            cx.send(Command::Files(tag, Request::Templates));
        }
    }

    /// The saved pattern of a kind, until the owner types another.
    fn prefill(&mut self) {
        if !self.renaming.pattern.is_empty() {
            return;
        }
        let kind = self.renaming.kind;
        let saved = self
            .templates
            .value()
            .and_then(|templates| templates.iter().find(|template| template.kind == kind));
        if let Some(template) = saved {
            self.renaming.pattern.clone_from(&template.name_pattern);
        }
    }

    pub fn show(&mut self, ui: &mut egui::Ui, cx: &mut Context, root: &str) {
        self.load(cx);
        self.prefill();
        let texts = cx.texts;
        ui.strong(texts.tr("files.relocate.title"));
        self.relocation_section(ui, cx, root);
        if self.cleanup.is_some() {
            self.cleanup_section(ui, cx);
        }
        ui.add_space(SECTION_GAP);
        self.rename_section(ui, cx);
        self.status(ui, cx);
        self.ask(ui.ctx(), cx);
    }

    fn relocation_section(&mut self, ui: &mut egui::Ui, cx: &mut Context, root: &str) {
        let texts = cx.texts;
        ui.label(texts.tr("files.relocate.intro"));
        let field = Field {
            label: texts.tr("files.relocate.target"),
            required: false,
            error: None,
            focus: false,
        };
        form::text(ui, field, &mut self.target, texts);
        let typed = self.target.trim().to_owned();
        let idle = !self.call.is_busy();
        ui.horizontal(|ui| {
            let preview = egui::Button::new(texts.tr("files.relocate.preview"));
            if ui.add_enabled(idle && !typed.is_empty(), preview).clicked() {
                let key = self
                    .relocation
                    .as_ref()
                    .map_or_else(new_key, |old| old.key.clone());
                let target = UserChosenPath::new(typed.clone().into());
                self.start(
                    Step::PlanRelocation,
                    Request::PlanRelocation { target, key },
                    cx,
                );
            }
            let start = egui::Button::new(texts.tr("files.relocate.start"));
            if ui.add_enabled(self.can_start(), start).clicked() {
                self.asking = Some((Asking::Relocate, true));
            }
        });
        if let Some(planned) = &self.relocation {
            table(ui, texts, root, planned);
        }
        if let Some(report) = &self.report {
            outcome(ui, texts, report, "files.relocate.done");
        }
    }

    fn cleanup_section(&mut self, ui: &mut egui::Ui, cx: &mut Context) {
        let texts = cx.texts;
        let Some(operation) = self.cleanup else {
            return;
        };
        ui.add_space(SECTION_GAP);
        ui.strong(texts.tr("files.cleanup.title"));
        ui.label(texts.tr("files.cleanup.explain"));
        let idle = !self.call.is_busy();
        let preview = egui::Button::new(texts.tr("files.cleanup.preview"));
        if ui.add_enabled(idle, preview).clicked() {
            self.start(Step::PlanCleanup, Request::PlanCleanup(operation), cx);
        }
        match &self.cleanup_plan {
            Some(Ok(plan)) => {
                let n = count(plan, ConsequenceCode::FilesTrashed).to_string();
                ui.label(texts.tr_args("files.cleanup.count", &[("n", &n)]));
                let start = egui::Button::new(texts.tr("files.cleanup.start"));
                if ui.add_enabled(idle, start).clicked() {
                    self.asking = Some((Asking::Cleanup, true));
                }
            }
            Some(Err(failure)) => refusal(ui, *failure, texts),
            None => {}
        }
    }

    fn rename_section(&mut self, ui: &mut egui::Ui, cx: &mut Context) {
        let texts = cx.texts;
        ui.strong(texts.tr("files.rename.title"));
        ui.label(texts.tr("files.rename.intro"));
        let before = self.renaming.kind;
        for (kind, name) in RENAMEABLE {
            ui.radio_value(&mut self.renaming.kind, kind, texts.tr(name));
        }
        if before != self.renaming.kind {
            self.renaming.pattern.clear();
        }
        let field = Field {
            label: texts.tr("files.rename.pattern"),
            required: false,
            error: None,
            focus: false,
        };
        form::text(ui, field, &mut self.renaming.pattern, texts);
        let idle = !self.call.is_busy();
        let typed = (self.renaming.kind, self.renaming.pattern.trim().to_owned());
        ui.horizontal(|ui| {
            let preview = egui::Button::new(texts.tr("files.rename.preview"));
            if ui
                .add_enabled(idle && !typed.1.is_empty(), preview)
                .clicked()
            {
                let key = self
                    .rename
                    .as_ref()
                    .map_or_else(new_key, |old| old.key.clone());
                let rename = BulkRename {
                    kind: typed.0,
                    name_pattern: typed.1.clone(),
                };
                self.start(Step::PlanRename, Request::PlanRename { rename, key }, cx);
            }
            let ready = self
                .rename
                .as_ref()
                .is_some_and(|planned| planned.plan.is_ok() && planned.typed == typed);
            let start = egui::Button::new(texts.tr("files.rename.start"));
            if ui.add_enabled(idle && ready, start).clicked() {
                self.asking = Some((Asking::Rename, true));
            }
        });
        match self.rename.as_ref().map(|planned| &planned.plan) {
            Some(Ok(plan)) => {
                ui.label(texts.tr("files.rename.valid"));
                let n = count(plan, ConsequenceCode::FoldersRenamed).to_string();
                ui.label(texts.tr_args("files.rename.count", &[("n", &n)]));
            }
            Some(Err(failure)) => {
                status::label(ui, Tone::Danger, texts.tr("files.relocate.blocked"));
                refusal(ui, *failure, texts);
            }
            None => {}
        }
        if let Some(report) = &self.renamed {
            outcome(ui, texts, report, "files.rename.done");
        }
    }

    /// What is in flight, what refused it and how an interrupted operation is
    /// taken up again.
    fn status(&mut self, ui: &mut egui::Ui, cx: &mut Context) {
        let texts = cx.texts;
        if self.call.is_busy() {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label(texts.tr("files.relocate.running"));
                if let Some(token) = &self.cancel
                    && ui.button(texts.tr("files.relocate.cancel")).clicked()
                {
                    token.cancel();
                }
            });
        }
        if let Some(cleaned) = &self.cleaned {
            let args = [
                ("removed", cleaned.removed.to_string()),
                ("kept", cleaned.kept.to_string()),
            ];
            let line = texts.tr_args(
                "files.cleanup.result",
                &[("removed", &args[0].1), ("kept", &args[1].1)],
            );
            ui.label(line);
        }
        if let Some(count) = self.recovered {
            let n = count.to_string();
            ui.label(texts.tr_args("files.recover.result", &[("n", &n)]));
        }
        if let Some(failure) = self.failure {
            refusal(ui, failure, texts);
            self.recovery(ui, failure, cx);
        }
        let pending = matches!(
            self.relocation.as_ref().map(|planned| &planned.plan),
            Some(Err(Failure::Backend(BackendError::FsOperationPending)))
        );
        if pending {
            self.recovery(ui, Failure::Backend(BackendError::FsOperationPending), cx);
        }
    }

    fn recovery(&mut self, ui: &mut egui::Ui, failure: Failure, cx: &mut Context) {
        let texts = cx.texts;
        if failure != Failure::Backend(BackendError::FsOperationPending) {
            return;
        }
        ui.label(texts.tr("files.recover.pending"));
        let idle = !self.call.is_busy();
        let recover = egui::Button::new(texts.tr("files.recover.action"));
        if ui.add_enabled(idle, recover).clicked() {
            self.start(Step::Recover, Request::Recover, cx);
        }
    }

    fn ask(&mut self, ctx: &egui::Context, cx: &mut Context) {
        let texts = cx.texts;
        let Some((asking, focus)) = &mut self.asking else {
            return;
        };
        let (title, effect, accept, id) = match asking {
            Asking::Relocate => (
                "files.relocate.confirm_title",
                "files.relocate.confirm_effect",
                "files.relocate.accept",
                "files-relocate",
            ),
            Asking::Rename => (
                "files.rename.confirm_title",
                "files.rename.confirm_effect",
                "files.rename.accept",
                "files-rename",
            ),
            Asking::Cleanup => (
                "files.cleanup.confirm_title",
                "files.cleanup.confirm_effect",
                "files.cleanup.accept",
                "files-cleanup",
            ),
        };
        let lines = [texts.tr(effect)];
        let confirmation = Confirmation {
            id,
            title: texts.tr(title),
            consequences: &lines,
            accept: texts.tr(accept),
            role: crate::widgets::button::ActionRole::Primary,
        };
        let Some(accepted) = dialog::show(ctx, &confirmation, focus, texts) else {
            return;
        };
        let asked = self.asking.take().map(|(asking, _)| asking);
        if accepted && let Some(asked) = asked {
            self.run(asked, cx);
        }
    }

    /// The confirmed operation, bound to the plan that was shown.
    fn run(&mut self, asked: Asking, cx: &mut Context) {
        let cancel = CancelToken::default();
        self.cancel = Some(cancel.clone());
        match asked {
            Asking::Relocate => {
                let Some(Planned {
                    typed,
                    key,
                    plan: Ok(plan),
                }) = &self.relocation
                else {
                    return;
                };
                let target = UserChosenPath::new(typed.clone().into());
                let request = Request::Relocate {
                    target,
                    token: plan.token.clone(),
                    key: key.clone(),
                    cancel,
                };
                self.start(Step::Relocate, request, cx);
            }
            Asking::Rename => {
                let Some(Planned {
                    typed: (kind, pattern),
                    key,
                    plan: Ok(plan),
                }) = &self.rename
                else {
                    return;
                };
                let rename = BulkRename {
                    kind: *kind,
                    name_pattern: pattern.clone(),
                };
                let request = Request::Rename {
                    rename,
                    token: plan.token.clone(),
                    key: key.clone(),
                    cancel,
                };
                self.start(Step::Rename, request, cx);
            }
            Asking::Cleanup => {
                let (Some(operation), Some(Ok(plan))) = (self.cleanup, &self.cleanup_plan) else {
                    return;
                };
                let token = plan.token.clone();
                self.start(Step::Cleanup, Request::Cleanup { operation, token }, cx);
            }
        }
    }
}

fn count(plan: &Plan, code: ConsequenceCode) -> u32 {
    plan.consequences
        .iter()
        .filter(|consequence| consequence.code == code)
        .map(|consequence| consequence.count)
        .sum()
}

/// The preview as the table of V76: current path, proposed path, validation and
/// rollback status, with the words of a state and never its colour alone.
fn table(ui: &mut egui::Ui, texts: &'static Catalog, root: &str, planned: &Planned<String>) {
    egui::Grid::new("relocation-table")
        .striped(true)
        .show(ui, |ui| {
            for title in [
                "files.relocate.col_current",
                "files.relocate.col_proposed",
                "files.relocate.col_validation",
                "files.relocate.col_rollback",
            ] {
                ui.weak(texts.tr(title));
            }
            ui.end_row();
            ui.label(root);
            ui.label(&planned.typed);
            match &planned.plan {
                Ok(plan) => {
                    let n = count(plan, ConsequenceCode::FilesCopied).to_string();
                    let line = format!(
                        "{} {}",
                        texts.tr("files.relocate.valid"),
                        texts.tr_args("files.relocate.count", &[("n", &n)])
                    );
                    status::label(ui, Tone::Neutral, &line);
                    ui.label(texts.tr("files.relocate.rollback"));
                }
                Err(_) => {
                    status::label(ui, Tone::Danger, texts.tr("files.relocate.blocked"));
                    ui.label(texts.tr("files.relocate.not_started"));
                }
            }
            ui.end_row();
        });
    if let Err(failure) = &planned.plan {
        refusal(ui, *failure, texts);
    }
    ui.add_space(FIELD_GAP);
}

/// How a journaled operation ended. A rolled-back or failed one changed
/// nothing the owner has to undo.
fn outcome(ui: &mut egui::Ui, texts: &'static Catalog, report: &FsOperationReport, done: &str) {
    let steps = [
        ("done", report.done_steps.to_string()),
        ("total", report.total_steps.to_string()),
    ];
    let args = [
        ("done", steps[0].1.as_str()),
        ("total", steps[1].1.as_str()),
    ];
    let (tone, context) = match report.state {
        FsOperationState::Done => (Tone::Success, done.to_owned()),
        FsOperationState::RolledBack => (Tone::Warning, "files.relocate.rolled_back".to_owned()),
        FsOperationState::Failed => (Tone::Danger, "files.relocate.failed".to_owned()),
        FsOperationState::Planned | FsOperationState::Running => {
            (Tone::Warning, "files.relocate.interrupted".to_owned())
        }
    };
    status::label(ui, tone, &texts.tr_args(&context, &args));
    if tone == Tone::Warning {
        warning(ui, texts.tr("files.relocate.originals_kept"));
    }
}
