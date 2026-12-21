//! V30: the source editor of a draft (C37). One file is edited at a time, saved
//! as the draft, validated, previewed and, once it compiles, promoted to an
//! immutable version. A draft can also be checked out to a folder, edited there
//! and reloaded on an explicit action, with a choice per file that changed on
//! both sides. No operation of the library is called twice at once.
// <!-- CANON GAP: C37 names a variable picker; the reference is a searchable,
// read-only list the reader copies from, since the template data root is not a
// name this view may spell. -->
// <!-- CANON GAP: C37 syntax roles have no palette in the canon; the colours below
// are the egui visuals' own, picked for contrast in both themes. -->
// <!-- CANON GAP: V30 gives a narrow window a source and a preview tab; both
// stack in one column instead. Tab leaves the source (it is not a focus trap),
// so the keyboard can always reach the other controls. -->

use std::time::{Duration, Instant};

use eframe::egui;
use wl_backend_api::{
    Checkout, DocumentType, DraftFileConflict, DraftSide, FileChoice, HighlightSpan, Language,
    PreviewRequest, PreviewSource, RenderDiagnostic, Severity, TemplateId, TemplateVersionRef,
    TemplateVersionView, TemplateView, VariableReference, VirtualPath,
};

use super::labels;
use super::preview::{Preview, WINDOW};
use super::worker::{Reply, Request};
use crate::features::Context;
use crate::i18n::Catalog;
use crate::messages::Failure;
use crate::widgets::button::ActionRole;
use crate::widgets::dialog::{self, Confirmation};
use crate::widgets::paged::Remote;
use crate::worker::{Command, RequestTag};

pub const FILE: &str = "templates_file";
pub const EDIT: &str = "templates_edit";
pub const HIGHLIGHT: &str = "templates_highlight";
pub const VARIABLES: &str = "templates_variables";
pub const REREAD: &str = "templates_reread";

/// How long the text must be quiet before it is highlighted again.
const QUIET: Duration = Duration::from_millis(300);
const SOURCE_ROWS: usize = 24;
const SOURCE_FONT: f32 = 13.0;
const SOURCE_LINE: f32 = 20.0;
const HASH_CHARS: usize = 8;
/// The extension of the file the editor opens first.
const ENTRY_EXTENSION: &str = ".typ";

/// The one call in flight.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Op {
    /// The text it saves.
    Save(String),
    Check,
    Checkout,
    Reload,
    Promote,
    Discard,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Ask {
    CheckoutAgain,
    Discard,
}

struct Conflict {
    file: DraftFileConflict,
    keep: Option<DraftSide>,
}

#[derive(Default)]
struct Highlights {
    spans: Vec<HighlightSpan>,
    /// The text revision the request in flight is for.
    asked: Option<(RequestTag, u64)>,
    /// The last text revision answered or refused.
    done: Option<u64>,
    failed: bool,
}

/// What a reply changes beyond the editor.
pub enum Outcome {
    Nothing,
    /// The files of the draft were written: its previews are out of date.
    Rewritten,
    Promoted(Box<TemplateVersionView>),
    Discarded,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Intent {
    Back,
}

pub struct Editor {
    template: TemplateId,
    draft: TemplateVersionRef,
    doc_type: DocumentType,
    languages: Vec<Language>,
    files: Vec<VirtualPath>,
    revision: i64,
    current: Option<VirtualPath>,
    text: String,
    saved: String,
    text_revision: u64,
    edited_at: Option<Instant>,
    highlights: Highlights,
    variables: Remote<VariableReference>,
    filter: String,
    check: Option<Result<wl_backend_api::CheckReport, Failure>>,
    checkout: Option<Checkout>,
    /// The folder may hold edits not reloaded yet.
    disk_unreloaded: bool,
    conflicts: Vec<Conflict>,
    pending: Option<(RequestTag, Op)>,
    loading_file: Option<RequestTag>,
    /// The file is to be read again, as a reload applied it.
    reopen: bool,
    /// The revision is to be read again, as a reload changes it even when it
    /// applies nothing.
    reread_due: bool,
    rereading: Option<RequestTag>,
    failure: Option<Failure>,
    ask: Option<Ask>,
    ask_focus: bool,
}

impl Editor {
    pub fn open(view: &TemplateView, draft: &TemplateVersionView) -> Self {
        Self {
            template: view.row.id,
            draft: draft.reference,
            doc_type: view.row.doc_type,
            languages: draft.languages.clone(),
            files: draft.files.clone(),
            revision: draft.revision,
            current: None,
            text: String::new(),
            saved: String::new(),
            text_revision: 0,
            edited_at: None,
            highlights: Highlights::default(),
            variables: Remote::default(),
            filter: String::new(),
            check: None,
            checkout: None,
            disk_unreloaded: false,
            conflicts: Vec::new(),
            pending: None,
            loading_file: None,
            reopen: false,
            reread_due: false,
            rereading: None,
            failure: None,
            ask: None,
            ask_focus: false,
        }
    }

    #[cfg(test)]
    pub fn revision(&self) -> i64 {
        self.revision
    }

    pub fn is_dirty(&self) -> bool {
        self.text != self.saved
    }

    pub fn is_saving(&self) -> bool {
        matches!(self.pending, Some((_, Op::Save(_))))
    }

    /// A call is in flight, or the revision is not known yet.
    pub fn is_busy(&self) -> bool {
        self.pending.is_some()
            || self.loading_file.is_some()
            || self.rereading.is_some()
            || self.reread_due
    }

    /// Only a saved draft with no unresolved file is promoted.
    pub fn can_promote(&self) -> bool {
        !self.is_busy() && !self.is_dirty() && self.conflicts.is_empty() && self.current.is_some()
    }

    pub fn discard_edits(&mut self) {
        self.text.clone_from(&self.saved);
        self.text_revision += 1;
    }

    pub fn invalidate(&mut self) {
        if self.pending.take().is_some() {
            self.failure = Some(Failure::BackendUnavailable);
        }
        self.loading_file = None;
        self.rereading = None;
        self.reread_due = true;
    }

    fn language_for(&self, ui_language: Language) -> Language {
        if self.languages.contains(&ui_language) {
            ui_language
        } else {
            self.languages.first().copied().unwrap_or(ui_language)
        }
    }

    // --- the calls ---------------------------------------------------------------

    fn send(&mut self, cx: &mut Context, op: Op, request: Request) {
        if self.is_busy() {
            return;
        }
        let tag = cx.tags.next(EDIT);
        self.pending = Some((tag, op));
        self.failure = None;
        cx.send(Command::Templates(tag, request));
    }

    pub fn save(&mut self, cx: &mut Context) {
        let Some(path) = self.current.clone() else {
            return;
        };
        if !self.is_dirty() {
            return;
        }
        let text = self.text.clone();
        let request = Request::SaveFile {
            draft: self.draft.version,
            revision: self.revision,
            path,
            text: text.clone(),
        };
        self.send(cx, Op::Save(text), request);
    }

    fn check_now(&mut self, cx: &mut Context) {
        let request = Request::Check(self.draft.version);
        self.send(cx, Op::Check, request);
    }

    fn checkout_now(&mut self, cx: &mut Context) {
        let request = Request::Checkout {
            draft: self.draft.version,
            revision: self.revision,
        };
        self.send(cx, Op::Checkout, request);
    }

    fn reload_now(&mut self, cx: &mut Context) {
        let choices = self
            .conflicts
            .iter()
            .filter_map(|conflict| {
                let keep = conflict.keep?;
                Some(FileChoice {
                    path: conflict.file.path.clone(),
                    keep,
                })
            })
            .collect();
        let request = Request::Reload {
            draft: self.draft.version,
            revision: self.revision,
            choices,
        };
        self.send(cx, Op::Reload, request);
    }

    fn promote_now(&mut self, cx: &mut Context) {
        if !self.can_promote() {
            return;
        }
        let request = Request::Promote {
            draft: self.draft.version,
            revision: self.revision,
        };
        self.send(cx, Op::Promote, request);
    }

    fn discard_now(&mut self, cx: &mut Context) {
        let request = Request::Discard {
            draft: self.draft.version,
            revision: self.revision,
        };
        self.send(cx, Op::Discard, request);
    }

    fn preview_request(&self, first_page: u32, ui_language: Language) -> PreviewRequest {
        PreviewRequest {
            source: PreviewSource::Sample(self.doc_type),
            doc_type: Some(self.doc_type),
            period: None,
            template: Some(self.draft.version),
            params: None,
            language: self.language_for(ui_language),
            first_page,
            last_page: first_page + WINDOW - 1,
            pixels_per_pt: "1".to_owned(),
        }
    }

    /// The reads this editor is missing: the file, the variables, a fresh
    /// highlight and the revision after a reload.
    fn requests(&mut self, ctx: &egui::Context, cx: &mut Context) {
        if self.reread_due && self.pending.is_none() && self.rereading.is_none() {
            self.reread_due = false;
            let tag = cx.tags.next(REREAD);
            self.rereading = Some(tag);
            cx.send(Command::Templates(tag, Request::Get(self.template)));
        }
        if self.loading_file.is_none() && (self.current.is_none() || self.reopen) {
            self.open_file(cx);
        }
        if self.variables.needs_load() {
            let tag = self.variables.begin(cx.tags, VARIABLES);
            cx.send(Command::Templates(tag, Request::Variables(self.doc_type)));
        }
        self.highlight_if_quiet(ctx, cx);
    }

    fn open_file(&mut self, cx: &mut Context) {
        self.reopen = false;
        let wanted = self.current.clone().or_else(|| self.first_file());
        let Some(path) = wanted else {
            return;
        };
        let tag = cx.tags.next(FILE);
        self.loading_file = Some(tag);
        let request = Request::OpenFile {
            draft: self.draft.version,
            path,
        };
        cx.send(Command::Templates(tag, request));
    }

    fn first_file(&self) -> Option<VirtualPath> {
        let entry = self
            .files
            .iter()
            .find(|path| path.0.ends_with(ENTRY_EXTENSION));
        entry.or(self.files.first()).cloned()
    }

    fn highlight_if_quiet(&mut self, ctx: &egui::Context, cx: &mut Context) {
        let wanted = self.text_revision;
        let up_to_date = self.highlights.done == Some(wanted);
        if self.current.is_none() || self.highlights.asked.is_some() || up_to_date {
            return;
        }
        let quiet = self.edited_at.map_or(QUIET, |at| at.elapsed());
        if quiet < QUIET {
            ctx.request_repaint_after(QUIET - quiet);
            return;
        }
        let tag = cx.tags.next(HIGHLIGHT);
        self.highlights.asked = Some((tag, wanted));
        cx.send(Command::Templates(
            tag,
            Request::Highlight(self.text.clone()),
        ));
    }

    // --- the answers -------------------------------------------------------------

    pub fn apply(&mut self, tag: RequestTag, result: Result<Reply, Failure>) -> Outcome {
        match tag.view {
            FILE => self.file_read(tag, result),
            HIGHLIGHT => self.highlighted(tag, result),
            VARIABLES => {
                let result = result.and_then(|reply| match reply {
                    Reply::Variables(reference) => Ok(reference),
                    _ => Err(Failure::BackendUnavailable),
                });
                self.variables.accept(tag, result);
            }
            REREAD => self.reread(tag, result),
            EDIT => return self.operation(tag, result),
            _ => {}
        }
        Outcome::Nothing
    }

    fn file_read(&mut self, tag: RequestTag, result: Result<Reply, Failure>) {
        if self.loading_file.take_if(|asked| *asked == tag).is_none() {
            return;
        }
        match result {
            Ok(Reply::File(file)) => {
                self.current = Some(file.path);
                self.saved = file.text.clone();
                self.text = file.text;
                self.text_revision += 1;
            }
            Ok(_) => self.failure = Some(Failure::BackendUnavailable),
            Err(failure) => self.failure = Some(failure),
        }
    }

    fn highlighted(&mut self, tag: RequestTag, result: Result<Reply, Failure>) {
        let Some((asked, revision)) = self.highlights.asked else {
            return;
        };
        if asked != tag {
            return;
        }
        self.highlights.asked = None;
        self.highlights.done = Some(revision);
        match result {
            Ok(Reply::Highlighted(spans)) => {
                self.highlights.spans = spans;
                self.highlights.failed = false;
            }
            _ => self.highlights.failed = true,
        }
    }

    fn reread(&mut self, tag: RequestTag, result: Result<Reply, Failure>) {
        if self.rereading.take_if(|asked| *asked == tag).is_none() {
            return;
        }
        let draft = match result {
            Ok(Reply::Template(view)) => view
                .versions
                .into_iter()
                .find(|version| version.reference.version == self.draft.version),
            Ok(_) => None,
            Err(failure) => {
                self.failure = Some(failure);
                return;
            }
        };
        match draft {
            Some(draft) => {
                self.revision = draft.revision;
                self.files = draft.files;
            }
            None => self.failure = Some(Failure::BackendUnavailable),
        }
    }

    fn operation(&mut self, tag: RequestTag, result: Result<Reply, Failure>) -> Outcome {
        let Some((_, op)) = self.pending.take_if(|(asked, _)| *asked == tag) else {
            return Outcome::Nothing;
        };
        let reply = match result {
            Ok(reply) => reply,
            Err(failure) => {
                self.failed(op, failure);
                return Outcome::Nothing;
            }
        };
        match (op, reply) {
            (Op::Save(text), Reply::Version(view)) => {
                self.revision = view.revision;
                self.files = view.files;
                self.saved = text;
                return Outcome::Rewritten;
            }
            (Op::Check, Reply::Checked(report)) => self.check = Some(Ok(report)),
            (Op::Checkout, Reply::CheckedOut(checkout)) => {
                self.checkout = Some(checkout);
                self.disk_unreloaded = true;
            }
            (Op::Reload, Reply::Reloaded(report)) => {
                self.reloaded(report);
                return Outcome::Rewritten;
            }
            (Op::Promote, Reply::Version(view)) => return Outcome::Promoted(view),
            (Op::Discard, Reply::Discarded) => return Outcome::Discarded,
            _ => self.failure = Some(Failure::BackendUnavailable),
        }
        Outcome::Nothing
    }

    fn failed(&mut self, op: Op, failure: Failure) {
        if op == Op::Check {
            self.check = Some(Err(failure));
        } else {
            self.failure = Some(failure);
        }
    }

    /// A reload changes the revision of the draft even when it applies nothing.
    fn reloaded(&mut self, report: wl_backend_api::ReloadReport) {
        self.conflicts = report
            .conflicts
            .into_iter()
            .map(|file| Conflict { file, keep: None })
            .collect();
        self.disk_unreloaded = !self.conflicts.is_empty();
        self.reread_due = true;
        let current = self.current.as_ref();
        self.reopen = current.is_some_and(|path| report.applied.contains(&path.0));
        self.check = None;
    }

    // --- drawing ---------------------------------------------------------------

    pub fn show(
        &mut self,
        ui: &mut egui::Ui,
        preview: &mut Preview,
        cx: &mut Context,
    ) -> Option<Intent> {
        let texts = cx.texts;
        let mut intent = None;
        if ui.button(texts.tr("templates.editor.back")).clicked() {
            intent = Some(Intent::Back);
        }
        let number = self.draft.version_no.to_string();
        let title = texts.tr_args("templates.editor.title", &[("version", &number)]);
        ui.heading(title);
        if let Some(failure) = self.failure {
            labels::failure(ui, failure, texts);
            self.stale_revision(ui, failure, texts);
        }
        self.actions(ui, preview, cx);
        self.conflict_table(ui, cx);
        self.ask_dialog(ui.ctx(), cx);
        super::preview::panes(
            ui,
            &mut (&mut *self, &mut *preview, &mut *cx),
            |(this, _, _), ui| this.source_pane(ui, texts),
            |(this, preview, cx), ui| this.side_pane(ui, preview, cx),
        );
        self.requests(ui.ctx(), cx);
        intent
    }

    fn actions(&mut self, ui: &mut egui::Ui, preview: &mut Preview, cx: &mut Context) {
        let texts = cx.texts;
        let synced = !self.is_busy() && !self.is_dirty();
        ui.horizontal_wrapped(|ui| {
            let mut button = |enabled: bool, context: &'static str| {
                ui.add_enabled(enabled, egui::Button::new(texts.tr(context)))
                    .clicked()
            };
            if button(
                self.is_dirty() && !self.is_busy(),
                "templates.editor.save_file",
            ) {
                self.save(cx);
            }
            if button(synced, "templates.editor.validate") {
                self.check_now(cx);
            }
            if button(synced, "templates.editor.preview") {
                preview.request(cx, self.preview_request(preview.window(), cx.language));
            }
            if button(synced, "templates.editor.checkout") {
                self.checkout_clicked(cx);
            }
            if button(synced && self.checkout.is_some(), "templates.editor.reload") {
                self.reload_now(cx);
            }
            if button(self.can_promote(), "templates.editor.save_version") {
                self.promote_now(cx);
            }
            let discard = texts.tr("templates.editor.discard");
            let enabled = !self.is_busy();
            if crate::widgets::button::add(ui, ActionRole::Destructive, enabled, discard).clicked()
            {
                self.ask = Some(Ask::Discard);
                self.ask_focus = true;
            }
        });
        self.status_lines(ui, texts);
    }

    /// A refused revision is read again, and the text typed is kept.
    fn stale_revision(&mut self, ui: &mut egui::Ui, failure: Failure, texts: &'static Catalog) {
        let conflict = Failure::Backend(wl_backend_api::BackendError::Conflict);
        if failure == conflict && ui.button(texts.tr("templates.editor.reread")).clicked() {
            self.failure = None;
            self.reread_due = true;
        }
    }

    fn checkout_clicked(&mut self, cx: &mut Context) {
        if self.disk_unreloaded {
            self.ask = Some(Ask::CheckoutAgain);
            self.ask_focus = true;
        } else {
            self.checkout_now(cx);
        }
    }

    fn status_lines(&self, ui: &mut egui::Ui, texts: &'static Catalog) {
        if self.is_dirty() {
            ui.weak(texts.tr("templates.editor.save_first"));
        }
        if self.is_busy() {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label(texts.tr("shell.state.loading"));
            });
        }
        if let Some(checkout) = &self.checkout {
            let args = [("folder", checkout.directory_display.as_str())];
            ui.label(texts.tr_args("templates.editor.checked_out", &args));
        }
    }

    fn ask_dialog(&mut self, ctx: &egui::Context, cx: &mut Context) {
        let Some(ask) = self.ask else {
            return;
        };
        let texts = cx.texts;
        let (id, title, accept) = match ask {
            Ask::CheckoutAgain => (
                "templates-checkout-again",
                texts.tr("templates.editor.checkout_warning"),
                texts.tr("templates.editor.checkout_again"),
            ),
            Ask::Discard => (
                "templates-discard-draft",
                texts.tr("templates.editor.discard_title"),
                texts.tr("templates.editor.discard"),
            ),
        };
        let lines = match ask {
            Ask::CheckoutAgain => [texts.tr("templates.editor.checkout_consequence")],
            Ask::Discard => [texts.tr("templates.editor.discard_consequence")],
        };
        // Both end the checked-out copy or the draft: the owner's edits are
        // overwritten or dropped.
        let dialog = Confirmation {
            id,
            title,
            consequences: &lines,
            accept,
            role: ActionRole::Destructive,
        };
        match dialog::show(ctx, &dialog, &mut self.ask_focus, texts) {
            Some(true) => {
                self.ask = None;
                match ask {
                    Ask::CheckoutAgain => self.checkout_now(cx),
                    Ask::Discard => self.discard_now(cx),
                }
            }
            Some(false) => self.ask = None,
            None => {}
        }
    }

    fn conflict_table(&mut self, ui: &mut egui::Ui, cx: &mut Context) {
        if self.conflicts.is_empty() {
            return;
        }
        let texts = cx.texts;
        let color = ui.visuals().warn_fg_color;
        ui.colored_label(
            color,
            format!("⚠ {}", texts.tr("templates.editor.conflict_title")),
        );
        egui::Grid::new("templates-conflicts")
            .striped(true)
            .show(ui, |ui| {
                for header in ["file", "base", "app", "folder"] {
                    ui.weak(texts.tr(conflict_header(header)));
                }
                ui.weak(texts.tr("templates.editor.conflict_keep"));
                ui.end_row();
                for conflict in &mut self.conflicts {
                    conflict_row(ui, conflict, texts);
                    ui.end_row();
                }
            });
        let all = self
            .conflicts
            .iter()
            .all(|conflict| conflict.keep.is_some());
        let resolve = egui::Button::new(texts.tr("templates.editor.resolve"));
        if ui.add_enabled(all && !self.is_busy(), resolve).clicked() {
            self.reload_now(cx);
        }
    }

    fn source_pane(&mut self, ui: &mut egui::Ui, texts: &'static Catalog) {
        self.file_list(ui, texts);
        let label = ui.label(texts.tr("templates.editor.source"));
        let spans = &self.highlights.spans;
        let mut layouter = |ui: &egui::Ui, text: &dyn egui::TextBuffer, wrap: f32| {
            let job = layout_job(text.as_str(), spans, ui.visuals(), wrap);
            ui.fonts_mut(|fonts| fonts.layout_job(job))
        };
        let edit = egui::TextEdit::multiline(&mut self.text)
            .id_salt("templates-source")
            .font(egui::FontId::monospace(SOURCE_FONT))
            .desired_rows(SOURCE_ROWS)
            .desired_width(f32::INFINITY)
            .layouter(&mut layouter);
        let response = ui.add(edit).labelled_by(label.id);
        if response.changed() {
            self.text_revision += 1;
            self.edited_at = Some(Instant::now());
        }
        if self.highlights.failed {
            ui.weak(texts.tr("templates.editor.highlight_failed"));
        }
        self.diagnostics(ui, texts);
    }

    fn file_list(&mut self, ui: &mut egui::Ui, texts: &'static Catalog) {
        ui.weak(texts.tr("templates.editor.files"));
        ui.horizontal_wrapped(|ui| {
            for path in &self.files {
                let selected = self.current.as_ref() == Some(path);
                let response = ui.selectable_label(selected, &path.0);
                if response.clicked()
                    && !selected
                    && !self.is_dirty()
                    && self.loading_file.is_none()
                {
                    self.current = Some(path.clone());
                    self.reopen = true;
                }
            }
        });
        if self.is_dirty() {
            ui.weak(texts.tr("templates.editor.save_first"));
        }
    }

    fn diagnostics(&self, ui: &mut egui::Ui, texts: &'static Catalog) {
        match &self.check {
            None => {}
            Some(Err(failure)) => labels::failure(ui, *failure, texts),
            Some(Ok(report)) => {
                ui.strong(texts.tr("templates.editor.diagnostics"));
                if report.ok {
                    ui.label(texts.tr("templates.editor.valid"));
                }
                for diagnostic in &report.diagnostics {
                    diagnostic_line(ui, diagnostic, texts);
                }
            }
        }
    }

    fn side_pane(&mut self, ui: &mut egui::Ui, preview: &mut Preview, cx: &mut Context) {
        let texts = cx.texts;
        self.variable_reference(ui, texts);
        if let Some(first) = preview.show(ui, texts) {
            preview.request(cx, self.preview_request(first, cx.language));
        }
    }

    fn variable_reference(&mut self, ui: &mut egui::Ui, texts: &'static Catalog) {
        ui.strong(texts.tr("templates.editor.variables"));
        if let Some(failure) = self.variables.failure() {
            labels::failure(ui, failure, texts);
        }
        let Some(reference) = self.variables.value() else {
            return;
        };
        let label = ui.label(texts.tr("templates.editor.variable_search"));
        ui.add(crate::widgets::form::line(&mut self.filter))
            .labelled_by(label.id);
        let wanted = self.filter.trim().to_lowercase();
        egui::ScrollArea::vertical()
            .id_salt("templates-variables")
            .max_height(240.0)
            .show(ui, |ui| {
                for variable in &reference.variables {
                    if !wanted.is_empty() && !variable.path.to_lowercase().contains(&wanted) {
                        continue;
                    }
                    let optional = if variable.optional {
                        texts.tr("templates.editor.optional")
                    } else {
                        ""
                    };
                    let text = format!("{} ({}) {optional}", variable.path, variable.kind);
                    ui.add(egui::Label::new(text).selectable(true));
                    ui.weak(&variable.description);
                }
            });
    }
}

fn conflict_header(column: &str) -> &'static str {
    match column {
        "file" => "templates.editor.conflict_file",
        "base" => "templates.editor.conflict_base",
        "app" => "templates.editor.conflict_app",
        _ => "templates.editor.conflict_folder",
    }
}

fn short(hash: Option<&String>, texts: &'static Catalog) -> String {
    match hash {
        Some(hash) => hash.chars().take(HASH_CHARS).collect(),
        None => texts.tr("templates.editor.absent").to_owned(),
    }
}

fn conflict_row(ui: &mut egui::Ui, conflict: &mut Conflict, texts: &'static Catalog) {
    let file = &conflict.file;
    ui.label(&file.path.0);
    ui.label(short(file.base_sha256.as_ref(), texts));
    ui.label(short(file.app_sha256.as_ref(), texts));
    ui.label(short(file.disk_sha256.as_ref(), texts));
    ui.horizontal(|ui| {
        let app = texts.tr("templates.editor.keep_app");
        ui.radio_value(&mut conflict.keep, Some(DraftSide::App), app);
        let folder = texts.tr("templates.editor.keep_folder");
        ui.radio_value(&mut conflict.keep, Some(DraftSide::Disk), folder);
    });
}

/// "file:line:column message", with what the library knows of the place.
fn diagnostic_line(ui: &mut egui::Ui, diagnostic: &RenderDiagnostic, texts: &'static Catalog) {
    let place = match (&diagnostic.path, diagnostic.line, diagnostic.column) {
        (Some(path), Some(line), Some(column)) => format!("{path}:{line}:{column} "),
        (Some(path), Some(line), None) => format!("{path}:{line} "),
        (Some(path), None, _) => format!("{path} "),
        _ => String::new(),
    };
    let (mark, color) = match diagnostic.severity {
        Severity::Error => (
            texts.tr("templates.editor.error"),
            ui.visuals().error_fg_color,
        ),
        Severity::Warning => (
            texts.tr("templates.editor.warning"),
            ui.visuals().warn_fg_color,
        ),
    };
    ui.colored_label(color, format!("⚠ {mark}: {place}{}", diagnostic.message));
}

// --- highlighting -------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Role {
    Plain,
    Comment,
    Keyword,
    Text,
    Number,
    Function,
    Error,
}

fn role_of(tag: &str) -> Role {
    match tag {
        "comment" => Role::Comment,
        "keyword" | "operator" | "marker" => Role::Keyword,
        "string" | "raw" | "escape" => Role::Text,
        "number" => Role::Number,
        "function" | "interpolated" | "label" | "ref" => Role::Function,
        "error" => Role::Error,
        _ => Role::Plain,
    }
}

fn color_of(role: Role, visuals: &egui::Visuals) -> egui::Color32 {
    let dark = visuals.dark_mode;
    let pick = |light: (u8, u8, u8), night: (u8, u8, u8)| {
        let (r, g, b) = if dark { night } else { light };
        egui::Color32::from_rgb(r, g, b)
    };
    match role {
        Role::Plain => visuals.text_color(),
        Role::Comment => pick((90, 100, 110), (150, 160, 170)),
        Role::Keyword => pick((120, 40, 160), (205, 160, 240)),
        Role::Text => pick((20, 110, 50), (140, 205, 150)),
        Role::Number => pick((150, 70, 0), (235, 175, 105)),
        Role::Function => pick((0, 80, 160), (125, 185, 245)),
        Role::Error => visuals.error_fg_color,
    }
}

/// The text in runs of one role. A later span lies inside or after an earlier
/// one, so painting them in order leaves the innermost role. A span that does
/// not fit the text, as one for older text, is skipped.
fn layout_job(
    text: &str,
    spans: &[HighlightSpan],
    visuals: &egui::Visuals,
    wrap_width: f32,
) -> egui::text::LayoutJob {
    let mut roles = vec![Role::Plain; text.len()];
    for span in spans {
        let (start, end) = (span.start as usize, span.end as usize);
        let fits = start <= end && end <= text.len();
        if fits && text.is_char_boundary(start) && text.is_char_boundary(end) {
            roles[start..end].fill(role_of(&span.tag));
        }
    }
    let mut job = egui::text::LayoutJob::default();
    job.wrap.max_width = wrap_width;
    let mut flush = |from: usize, to: usize, role: Role| {
        let format = egui::TextFormat {
            font_id: egui::FontId::monospace(SOURCE_FONT),
            color: color_of(role, visuals),
            line_height: Some(SOURCE_LINE),
            ..Default::default()
        };
        job.append(&text[from..to], 0.0, format);
    };
    let mut run: Option<(usize, Role)> = None;
    for (index, _) in text.char_indices() {
        let role = roles[index];
        match run {
            Some((from, held)) if held != role => {
                flush(from, index, held);
                run = Some((index, role));
            }
            None => run = Some((index, role)),
            Some(_) => {}
        }
    }
    if let Some((from, role)) = run {
        flush(from, text.len(), role);
    }
    job
}
