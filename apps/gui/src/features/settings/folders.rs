//! V35: the Business root, the folder names and creating folders automatically.
//! Every name is checked by the backend; here only a blank one is refused, so
//! that a draft is never sent half typed and never lost.

// <!-- CANON GAP: C34 has a Browse button, but no chooser reaches the GUI, so
// the root is a typed path as in V124. -->
// UI-CANON-0.7 amendment AM-04 (awaiting ratification, docs/canon/ui-design-bible.md
// section 22): V35 lists the client and Business-root subfolders as C27 fields; a
// subfolder is renamed, not added or removed.
// UI-CANON-0.7 amendment AM-04 (awaiting ratification, docs/canon/ui-design-bible.md
// section 22): the unavailable root is a warning line under the path.

use eframe::egui;
use wl_backend_api::{
    BackendError, BulkRename, CancelToken, ConsequenceCode, Execution, FieldReason, FileAdmin,
    FileBackend, FolderKind, FolderSettingsAdmin, FolderSettingsView, FolderTemplateInput,
    FolderTemplateView, IdempotencyKey, Outcome, UserChosenPath,
};

use crate::features::Context;
use crate::i18n::Catalog;
use crate::messages::Failure;
use crate::shell::Route;
use crate::widgets::button::{self, ActionRole};
use crate::widgets::dialog::{self, Confirmation};
use crate::widgets::form::{self, Field};
use crate::widgets::metrics::{FIELD_GAP, SECTION_GAP};
use crate::widgets::paged::Remote;
use crate::widgets::state;
use crate::worker::{Command, RequestTag};

use super::view::{action_row, save_key, state_text};

const SETTINGS: &str = "folders_settings";
const TEMPLATES: &str = "folders_templates";
const WRITE: &str = "folders_write";

/// What the views ask for.
#[derive(Debug)]
pub enum Request {
    Settings,
    Templates,
    /// The first choice of the root; a later change is a relocation.
    SetRoot(UserChosenPath),
    SetCreate(bool),
    Save(Vec<Change>),
    /// What renaming the existing folders would change. Changes nothing.
    Preview(Vec<BulkRename>),
}

/// The new names of one kind of folder, at the revision last read.
#[derive(Debug, Clone)]
pub struct Change {
    pub kind: FolderKind,
    pub revision: Option<i64>,
    pub input: FolderTemplateInput,
}

/// What the backend answered.
pub enum Reply {
    Settings(FolderSettingsView),
    Templates(Vec<FolderTemplateView>),
    RootSet,
    CreateSet,
    /// What was saved, and the kind that was refused: nothing after it is sent.
    Saved(Vec<FolderTemplateView>, Option<(FolderKind, Failure)>),
    /// The folders each new pattern would rename.
    Preview(Vec<(FolderKind, u32)>),
}

pub fn handle(
    backend: &(impl FileBackend + FileAdmin + FolderSettingsAdmin),
    request: Request,
) -> Result<Reply, Failure> {
    Ok(match request {
        Request::Settings => Reply::Settings(backend.folder_settings()?),
        Request::Templates => Reply::Templates(backend.folder_templates()?),
        Request::SetRoot(path) => {
            backend.business_root_set(&path)?;
            Reply::RootSet
        }
        Request::SetCreate(create) => {
            backend.set_create_folders_on_record_creation(create)?;
            Reply::CreateSet
        }
        Request::Save(changes) => save_all(backend, changes),
        Request::Preview(renames) => Reply::Preview(preview(backend, &renames)?),
    })
}

fn save_all(backend: &impl FileAdmin, changes: Vec<Change>) -> Reply {
    let mut saved = Vec::new();
    for change in changes {
        match backend.folder_template_save(change.kind, change.revision, &change.input) {
            Ok(view) => saved.push(view),
            Err(error) => return Reply::Saved(saved, Some((change.kind, error.into()))),
        }
    }
    Reply::Saved(saved, None)
}

fn preview(
    backend: &impl FileAdmin,
    renames: &[BulkRename],
) -> Result<Vec<(FolderKind, u32)>, Failure> {
    let key = IdempotencyKey("folder-preview".to_owned());
    let cancel = CancelToken::default();
    renames
        .iter()
        .map(|rename| {
            match backend.folders_bulk_rename(rename, Execution::DryRun, &key, &cancel)? {
                Outcome::Planned(plan) => {
                    let renamed = plan
                        .consequences
                        .iter()
                        .filter(|one| one.code == ConsequenceCode::FoldersRenamed)
                        .map(|one| one.count)
                        .sum();
                    Ok((rename.kind, renamed))
                }
                // A dry run that applied something broke the contract.
                Outcome::Applied(_) => Err(Failure::BackendUnavailable),
            }
        })
        .collect()
}

/// The name of one kind of folder.
fn kind_name(kind: FolderKind) -> &'static str {
    match kind {
        FolderKind::Client => "settings.folders.client",
        FolderKind::Project => "settings.folders.project",
        FolderKind::Job => "settings.folders.job",
        FolderKind::Root => "settings.folders.business",
    }
}

fn pattern_label(kind: FolderKind) -> &'static str {
    match kind {
        FolderKind::Client => "settings.folders.client_pattern",
        FolderKind::Project => "settings.folders.project_pattern",
        FolderKind::Job => "settings.folders.job_pattern",
        // The root has no name of its own; no field shows this.
        FolderKind::Root => "settings.folders.business",
    }
}

/// One field of the editor.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Spot {
    Pattern,
    Subfolder(usize),
}

#[derive(Clone, Copy)]
struct Refusal {
    kind: FolderKind,
    spot: Spot,
    /// `None`: the field is blank.
    failure: Option<Failure>,
}

/// The typed names of one kind over the template they started from.
struct Draft {
    stored: FolderTemplateView,
    pattern: String,
    subfolders: Vec<String>,
}

impl Draft {
    fn new(stored: FolderTemplateView) -> Self {
        Self {
            pattern: stored.name_pattern.clone(),
            subfolders: stored.subfolders.clone(),
            stored,
        }
    }

    fn pattern_changed(&self) -> bool {
        self.pattern != self.stored.name_pattern
    }

    fn is_dirty(&self) -> bool {
        self.pattern_changed() || self.subfolders != self.stored.subfolders
    }

    fn blank(&self) -> Option<Spot> {
        if self.stored.kind != FolderKind::Root && self.pattern.trim().is_empty() {
            return Some(Spot::Pattern);
        }
        let subfolder = self
            .subfolders
            .iter()
            .position(|name| name.trim().is_empty());
        subfolder.map(Spot::Subfolder)
    }

    /// The backend names no field: it is the first changed one.
    fn refused_at(&self) -> Spot {
        if self.pattern_changed() {
            return Spot::Pattern;
        }
        let changed = (self.subfolders.iter())
            .zip(&self.stored.subfolders)
            .position(|(typed, stored)| typed != stored);
        changed.map_or(Spot::Pattern, Spot::Subfolder)
    }

    fn change(&self) -> Change {
        Change {
            kind: self.stored.kind,
            revision: self.stored.revision,
            input: FolderTemplateInput {
                name_pattern: self.pattern.clone(),
                subfolders: self.subfolders.clone(),
            },
        }
    }
}

/// The folder names being edited.
pub struct Editor {
    drafts: Vec<Draft>,
    refused: Option<Refusal>,
    /// The refused field takes the focus once.
    focus: bool,
    /// The C51 review is open; `true` while Cancel still has to be focused.
    review: Option<bool>,
    preview: Option<Vec<(FolderKind, u32)>>,
    /// The patterns the preview was asked for; its counts are for them only.
    previewed: Vec<BulkRename>,
    failure: Option<Failure>,
}

impl Editor {
    fn new(templates: &[FolderTemplateView]) -> Self {
        Self {
            drafts: templates.iter().cloned().map(Draft::new).collect(),
            refused: None,
            focus: false,
            review: None,
            preview: None,
            previewed: Vec::new(),
            failure: None,
        }
    }

    #[cfg(test)]
    pub fn set_pattern(&mut self, kind: FolderKind, pattern: &str) {
        for draft in self.drafts.iter_mut().filter(|d| d.stored.kind == kind) {
            pattern.clone_into(&mut draft.pattern);
        }
    }

    fn is_dirty(&self) -> bool {
        self.drafts.iter().any(Draft::is_dirty)
    }

    fn changes(&self) -> Vec<Change> {
        let changed = self.drafts.iter().filter(|draft| draft.is_dirty());
        changed.map(Draft::change).collect()
    }

    fn renames(&self) -> Vec<BulkRename> {
        let changed = self.drafts.iter().filter(|draft| draft.pattern_changed());
        changed
            .map(|draft| BulkRename {
                kind: draft.stored.kind,
                name_pattern: draft.pattern.clone(),
            })
            .collect()
    }

    /// Marks the first blank field; `true` when every draft can be sent.
    fn check(&mut self) -> bool {
        let blank = (self.drafts.iter())
            .filter(|draft| draft.is_dirty())
            .find_map(|draft| draft.blank().map(|spot| (draft.stored.kind, spot)));
        self.refused = blank.map(|(kind, spot)| Refusal {
            kind,
            spot,
            failure: None,
        });
        self.focus = blank.is_some();
        blank.is_none()
    }

    fn refuse(&mut self, kind: FolderKind, failure: Failure) {
        self.failure = Some(failure);
        let draft = self.drafts.iter().find(|draft| draft.stored.kind == kind);
        self.refused = draft.map(|draft| Refusal {
            kind,
            spot: draft.refused_at(),
            failure: Some(failure),
        });
        self.focus = true;
    }

    /// New stored values under the typed ones: a field the owner did not
    /// change takes what is stored now.
    fn rebase(&mut self, templates: &[FolderTemplateView]) {
        for template in templates {
            let kind = template.kind;
            for draft in self.drafts.iter_mut().filter(|d| d.stored.kind == kind) {
                if !draft.pattern_changed() {
                    draft.pattern.clone_from(&template.name_pattern);
                }
                if draft.subfolders == draft.stored.subfolders {
                    draft.subfolders.clone_from(&template.subfolders);
                }
                draft.stored = template.clone();
            }
        }
    }

    /// What was saved is no longer a change.
    fn saved(&mut self, templates: Vec<FolderTemplateView>) {
        for template in templates {
            let kind = template.kind;
            for draft in self.drafts.iter_mut().filter(|d| d.stored.kind == kind) {
                *draft = Draft::new(template.clone());
            }
        }
    }
}

/// The path of a root being typed.
#[derive(Default)]
struct RootEntry {
    path: String,
    focus: bool,
}

enum Intent {
    ChooseRoot,
    CancelRoot,
    UseRoot,
    SetCreate(bool),
    EditNames,
    Relocate,
    Retry,
    Preview,
    Review,
    Answer(bool),
}

#[derive(Default)]
pub struct Model {
    settings: Remote<FolderSettingsView>,
    /// The last settings read, shown while they are read again.
    shown: Option<FolderSettingsView>,
    templates: Remote<Vec<FolderTemplateView>>,
    root_entry: Option<RootEntry>,
    editor: Option<Editor>,
    pending: Option<RequestTag>,
    failure: Option<Failure>,
    /// The owner asked to move the root, which the files module does (V76).
    pub relocation_asked: bool,
}

impl Model {
    /// A stale tag must change nothing.
    pub fn apply(&mut self, tag: RequestTag, result: Result<Reply, Failure>) {
        let wrong = Failure::BackendUnavailable;
        match tag.view {
            SETTINGS => {
                let result = result.and_then(|reply| match reply {
                    Reply::Settings(view) => Ok(view),
                    _ => Err(wrong),
                });
                if self.settings.accept(tag, result) {
                    self.shown = self.settings.value().cloned();
                }
            }
            TEMPLATES => {
                let result = result.and_then(|reply| match reply {
                    Reply::Templates(templates) => Ok(templates),
                    _ => Err(wrong),
                });
                if self.templates.accept(tag, result)
                    && let (Some(editor), Some(templates)) =
                        (&mut self.editor, self.templates.value())
                {
                    editor.rebase(templates);
                }
            }
            WRITE => self.apply_write(tag, result),
            _ => {}
        }
    }

    fn apply_write(&mut self, tag: RequestTag, result: Result<Reply, Failure>) {
        if self.pending != Some(tag) {
            return;
        }
        self.pending = None;
        match result {
            Ok(Reply::RootSet) => {
                self.root_entry = None;
                self.shown = None;
                self.settings.invalidate();
                self.templates.invalidate();
            }
            Ok(Reply::CreateSet) => self.settings.invalidate(),
            Ok(Reply::Preview(counts)) => {
                if let Some(editor) = &mut self.editor {
                    editor.preview = Some(counts);
                }
            }
            Ok(Reply::Saved(saved, refused)) => self.apply_saved(saved, refused),
            Ok(Reply::Settings(_) | Reply::Templates(_)) => {
                self.refused(Failure::BackendUnavailable);
            }
            Err(failure) => self.refused(failure),
        }
    }

    fn apply_saved(
        &mut self,
        saved: Vec<FolderTemplateView>,
        refused: Option<(FolderKind, Failure)>,
    ) {
        let Some((kind, failure)) = refused else {
            self.editor = None;
            self.templates.invalidate();
            return;
        };
        if let Some(editor) = &mut self.editor {
            editor.saved(saved);
            editor.refuse(kind, failure);
        }
        // The names changed elsewhere: read them again under the typed ones.
        if failure == Failure::Backend(BackendError::Conflict) {
            self.templates.invalidate();
        }
    }

    fn refused(&mut self, failure: Failure) {
        match &mut self.editor {
            Some(editor) => editor.failure = Some(failure),
            None => self.failure = Some(failure),
        }
    }

    /// The root or its folders changed elsewhere: the settings and the names
    /// are read again. Drops what was read; keeps what was typed and every
    /// pending write.
    pub fn refresh_view(&mut self) {
        self.settings.invalidate();
        self.shown = None;
        self.templates.invalidate();
    }

    /// A new epoch: what was read is dropped, what was typed stays.
    pub fn invalidate(&mut self) {
        if self.pending.take().is_some() {
            self.refused(Failure::BackendUnavailable);
        }
        self.settings.invalidate();
        self.shown = None;
        self.templates.invalidate();
    }

    pub fn is_dirty(&self) -> bool {
        let typed = self.root_entry.as_ref();
        self.editor.as_ref().is_some_and(Editor::is_dirty)
            || typed.is_some_and(|entry| !entry.path.is_empty())
    }

    pub fn is_saving(&self) -> bool {
        self.pending.is_some()
    }

    pub fn is_editing(&self) -> bool {
        self.editor.is_some()
    }

    #[cfg(test)]
    pub fn editor_mut(&mut self) -> Option<&mut Editor> {
        self.editor.as_mut()
    }

    /// The Save of the V43 guard: the choice is explicit, so no review follows.
    pub fn save(&mut self, cx: &mut Context) {
        if self.editor.is_some() {
            self.commit(cx);
        } else {
            self.use_root(cx);
        }
    }

    pub fn close(&mut self) {
        self.editor = None;
        self.root_entry = None;
        self.failure = None;
    }

    fn load(&mut self, cx: &mut Context) {
        if self.settings.needs_load() {
            let tag = self.settings.begin(cx.tags, SETTINGS);
            cx.send(Command::Folders(tag, Request::Settings));
        }
        if self.templates.needs_load() {
            let tag = self.templates.begin(cx.tags, TEMPLATES);
            cx.send(Command::Folders(tag, Request::Templates));
        }
    }

    fn send(&mut self, request: Request, cx: &mut Context) {
        if self.pending.is_some() {
            return;
        }
        let tag = cx.tags.next(WRITE);
        self.pending = Some(tag);
        self.failure = None;
        cx.send(Command::Folders(tag, request));
    }

    fn use_root(&mut self, cx: &mut Context) {
        let Some(entry) = &self.root_entry else {
            return;
        };
        if entry.path.is_empty() {
            return;
        }
        let path = UserChosenPath::new(entry.path.clone().into());
        self.send(Request::SetRoot(path), cx);
    }

    fn commit(&mut self, cx: &mut Context) {
        let Some(editor) = &mut self.editor else {
            return;
        };
        if self.pending.is_some() || !editor.check() {
            return;
        }
        editor.failure = None;
        let changes = editor.changes();
        if changes.is_empty() {
            self.editor = None;
        } else {
            self.send(Request::Save(changes), cx);
        }
    }

    fn act(&mut self, intent: Intent, cx: &mut Context) {
        match intent {
            Intent::ChooseRoot => {
                self.root_entry = Some(RootEntry {
                    focus: true,
                    ..RootEntry::default()
                });
            }
            Intent::CancelRoot => self.close(),
            Intent::UseRoot => self.use_root(cx),
            Intent::SetCreate(create) => self.send(Request::SetCreate(create), cx),
            Intent::EditNames => {
                let templates = self.templates.value();
                self.editor = templates.map(|templates| Editor::new(templates));
            }
            Intent::Relocate => {
                self.relocation_asked = true;
                cx.navigate(Route::Files);
            }
            Intent::Retry => {
                self.settings.invalidate();
                self.templates.invalidate();
            }
            Intent::Preview => {
                let saving = self.pending.is_some();
                if let Some(editor) = &mut self.editor
                    && !saving
                {
                    let renames = editor.renames();
                    editor.preview = None;
                    editor.previewed.clone_from(&renames);
                    if !renames.is_empty() {
                        self.send(Request::Preview(renames), cx);
                    }
                }
            }
            Intent::Review => {
                let saving = self.pending.is_some();
                if let Some(editor) = &mut self.editor
                    && !saving
                    && editor.check()
                    && editor.is_dirty()
                {
                    editor.review = Some(true);
                }
            }
            Intent::Answer(accepted) => {
                if let Some(editor) = &mut self.editor {
                    editor.review = None;
                }
                if accepted {
                    self.commit(cx);
                }
            }
        }
    }

    /// The group of the settings page.
    pub fn show(&mut self, ui: &mut egui::Ui, cx: &mut Context) {
        self.load(cx);
        let texts = cx.texts;
        ui.strong(texts.tr("settings.folders.title"));
        if let Some(intent) = self.group(ui, texts) {
            self.act(intent, cx);
            ui.ctx().request_repaint();
        }
    }

    fn group(&mut self, ui: &mut egui::Ui, texts: &'static Catalog) -> Option<Intent> {
        if let Some(failure) = self.settings.failure() {
            return state::error(ui, failure, texts).map(|_| Intent::Retry);
        }
        let Some(settings) = &self.shown else {
            ui.spinner();
            ui.label(texts.tr("shell.state.loading"));
            return None;
        };
        let intent = match &settings.root {
            None => no_root(ui, self.root_entry.as_mut(), self.pending.is_some(), texts),
            Some(root) => {
                form::read_only(ui, texts.tr("settings.folders.root"), &root.path_display);
                if !root.available {
                    warning(ui, texts.tr("settings.folders.unavailable"));
                }
                let relocate = ui.button(texts.tr("settings.folders.relocate")).clicked();
                let mut create = settings.create_on_record_creation;
                let label = texts.tr("settings.folders.create_automatically");
                let toggle = egui::Checkbox::new(&mut create, label);
                let toggled = ui.add_enabled(self.pending.is_none(), toggle).changed();
                ui.add_space(FIELD_GAP);
                let edit = egui::Button::new(texts.tr("settings.folders.edit_names"));
                let ready = self.templates.value().is_some();
                let edit = ui.add_enabled(ready, edit).clicked();
                let failed = self.templates.failure();
                let retry = failed.and_then(|failure| state::error(ui, failure, texts));
                (retry.map(|_| Intent::Retry))
                    .or(edit.then_some(Intent::EditNames))
                    .or(toggled.then_some(Intent::SetCreate(create)))
                    .or(relocate.then_some(Intent::Relocate))
            }
        };
        if let Some(failure) = self.failure {
            refusal(ui, failure, texts);
        }
        intent
    }

    /// The editor, which takes the page.
    pub fn show_editor(&mut self, ui: &mut egui::Ui, cx: &mut Context) {
        // After a conflict the names are read again under the editor.
        self.load(cx);
        let texts = cx.texts;
        let saving = self.pending.is_some();
        let Some(editor) = &mut self.editor else {
            return;
        };
        let state = BarState {
            dirty: editor.is_dirty(),
            saving,
            can_preview: !saving && editor.drafts.iter().any(Draft::pattern_changed),
        };
        // The fields, the failure and the dry run scroll above the fixed bar
        // (`PageLayout::OwnScroll`).
        let body = |ui: &mut egui::Ui| {
            ui.strong(texts.tr("settings.folders.edit_names"));
            ui.label(texts.tr("settings.folders.pattern_help"));
            fields(ui, editor, texts);
            if let Some(failure) = editor.failure {
                refusal(ui, failure, texts);
            }
            let current = editor.renames() == editor.previewed;
            for (kind, count) in editor.preview.iter().filter(|_| current).flatten() {
                let (folder, count) = (texts.tr(kind_name(*kind)), count.to_string());
                let args = [("folder", folder), ("count", count.as_str())];
                ui.label(texts.tr_args("settings.folders.would_rename", &args));
            }
        };
        let id = egui::Id::new("settings-folders-editor");
        let bar = |ui: &mut egui::Ui| bar(ui, state, texts, cx);
        let (_, mut intent) = form::editor(ui, id, body, bar);
        if let Some(focus) = &mut editor.review {
            let answer = review(ui.ctx(), editor.drafts.as_slice(), focus, texts);
            intent = answer.map(Intent::Answer).or(intent);
        }
        if let Some(intent) = intent {
            self.act(intent, cx);
            ui.ctx().request_repaint();
        }
    }
}

fn warning(ui: &mut egui::Ui, text: &str) {
    let color = ui.visuals().warn_fg_color;
    ui.colored_label(color, format!("⚠ {text}"));
}

fn refusal(ui: &mut egui::Ui, failure: Failure, texts: &'static Catalog) {
    let color = ui.visuals().error_fg_color;
    ui.colored_label(color, format!("⚠ {}", failure.message(texts)));
    if let Some(detail) = failure.detail(texts) {
        ui.label(detail);
    }
}

/// C47 with its one action, then the path it asks for.
fn no_root(
    ui: &mut egui::Ui,
    entry: Option<&mut RootEntry>,
    saving: bool,
    texts: &'static Catalog,
) -> Option<Intent> {
    ui.strong(texts.tr("settings.folders.no_root"));
    let Some(entry) = entry else {
        let choose = ui
            .button(texts.tr("settings.folders.choose_root"))
            .clicked();
        return choose.then_some(Intent::ChooseRoot);
    };
    let field = Field {
        label: texts.tr("settings.folders.root_path"),
        required: false,
        error: None,
        focus: std::mem::take(&mut entry.focus),
    };
    form::text(ui, field, &mut entry.path, texts);
    ui.horizontal(|ui| {
        let usable = !saving && !entry.path.is_empty();
        let apply = egui::Button::new(texts.tr("settings.folders.use_folder"));
        let apply = ui.add_enabled(usable, apply).clicked();
        let cancel = ui.button(texts.tr("shell.commit.cancel")).clicked();
        let cancel = cancel.then_some(Intent::CancelRoot);
        apply.then_some(Intent::UseRoot).or(cancel)
    })
    .inner
}

fn fields(ui: &mut egui::Ui, editor: &mut Editor, texts: &'static Catalog) {
    let refused = editor.refused;
    let mut focus = std::mem::take(&mut editor.focus);
    for draft in &mut editor.drafts {
        let kind = draft.stored.kind;
        ui.add_space(SECTION_GAP);
        ui.strong(texts.tr(kind_name(kind)));
        let here = |spot| refused.filter(|one| one.kind == kind && one.spot == spot);
        if kind != FolderKind::Root {
            let label = texts.tr(pattern_label(kind));
            entry(
                ui,
                label,
                &mut draft.pattern,
                here(Spot::Pattern),
                &mut focus,
                texts,
            );
        }
        for (index, name) in draft.subfolders.iter_mut().enumerate() {
            let number = (index + 1).to_string();
            let args = [("folder", texts.tr(kind_name(kind))), ("n", &number)];
            let label = texts.tr_args("settings.folders.subfolder", &args);
            let spot = here(Spot::Subfolder(index));
            entry(ui, &label, name, spot, &mut focus, texts);
        }
    }
}

fn entry(
    ui: &mut egui::Ui,
    label: &str,
    value: &mut String,
    refused: Option<Refusal>,
    focus: &mut bool,
    texts: &'static Catalog,
) {
    let blank = refused.is_some_and(|one| one.failure.is_none());
    let field = Field {
        label,
        required: true,
        error: blank.then_some(FieldReason::Required),
        focus: refused.is_some() && std::mem::take(focus),
    };
    form::text(ui, field, value, texts);
    if let Some(failure) = refused.and_then(|one| one.failure) {
        refusal(ui, failure, texts);
    }
}

/// What the bar of the names editor shows of it.
#[derive(Clone, Copy)]
struct BarState {
    dirty: bool,
    saving: bool,
    /// A pattern changed, so that there is something to rename.
    can_preview: bool,
}

/// Review (also Ctrl+S), the dry run of the renames and Cancel rightmost
/// (AM-13).
fn bar(
    ui: &mut egui::Ui,
    state: BarState,
    texts: &'static Catalog,
    cx: &mut Context,
) -> Option<Intent> {
    let shortcut = save_key(ui);
    let chosen = action_row(
        ui,
        |ui| state_text(ui, state.dirty, state.saving, texts),
        |ui| {
            let review = texts.tr("settings.folders.review");
            let review = button::add(ui, ActionRole::Primary, !state.saving, review);
            let preview = egui::Button::new(texts.tr("settings.folders.preview"));
            let preview = ui.add_enabled(state.can_preview, preview).clicked();
            if ui.button(texts.tr("shell.commit.cancel")).clicked() {
                cx.leave_editor();
            }
            review
                .clicked()
                .then_some(Intent::Review)
                .or(preview.then_some(Intent::Preview))
        },
    );
    chosen.or(shortcut.then_some(Intent::Review))
}

/// C51 over what is about to be saved.
fn review(
    ctx: &egui::Context,
    drafts: &[Draft],
    focus: &mut bool,
    texts: &'static Catalog,
) -> Option<bool> {
    let changed = drafts.iter().filter(|draft| draft.is_dirty());
    let mut lines: Vec<String> = changed
        .map(|draft| {
            let folder = texts.tr(kind_name(draft.stored.kind));
            texts.tr_args("settings.folders.changed", &[("folder", folder)])
        })
        .collect();
    lines.push(texts.tr("settings.folders.kept").to_owned());
    let lines: Vec<&str> = lines.iter().map(String::as_str).collect();
    let confirmation = Confirmation {
        id: "folder-names",
        title: texts.tr("settings.folders.review"),
        consequences: &lines,
        accept: texts.tr("settings.folders.save_names"),
        role: crate::widgets::button::ActionRole::Primary,
    };
    dialog::show(ctx, &confirmation, focus, texts)
}
