//! V127 with C89: what a scan of the Business root found, and what the owner
//! decides about each finding. Nothing is applied by itself, nothing is deleted,
//! and an altered or missing protected copy is an integrity incident that can
//! be restored and never accepted as a new version.
// <!-- CANON GAP: C89 lists a modified file as a row; the backend has already
// captured its new version when it reports it, so the row informs and offers no
// action. -->
// <!-- CANON GAP: the new location of a missing file (relink) is a typed path,
// as no chooser reaches the GUI (C34). -->

use eframe::egui;
use wl_backend_api::{
    CancelToken, FileEntryId, FileEntryRow, FileMode, FileResolution, FoundFile, IncidentSubject,
    PossibleMove, RecoveryRoute, RescanReport, UserChosenPath,
};

use super::common::{Call, record_text, refusal, row_button, warning};
use super::worker::{IncidentRow, Reply, Request};
use crate::features::Context;
use crate::i18n::Catalog;
use crate::messages::Failure;
use crate::widgets::form::{self, Field};
use crate::widgets::metrics::{FIELD_GAP, SECTION_GAP};
use crate::widgets::paged::Remote;
use crate::widgets::state::{self, PanelAction};
use crate::widgets::status::{self, Tone};
use crate::worker::{Command, RequestTag};

pub const ENTRIES: &str = "files_entries";
pub const INCIDENTS: &str = "files_incidents";
pub const SCAN: &str = "files_scan";
pub const RESOLVE: &str = "files_resolve";

/// What the last scan found, or why it failed.
pub type Found = Option<Result<RescanReport, Failure>>;

/// The finding an answer of the owner is about.
#[derive(Clone, PartialEq, Eq)]
enum Item {
    New(String),
    Missing(FileEntryId),
    Moved(FileEntryId),
    Incident(FileEntryId),
}

struct Relink {
    entry: FileEntryId,
    name: String,
    path: String,
    focus: bool,
}

enum Action {
    Resolve(Item, FileResolution),
    StartRelink(FileEntryId, String),
    Restore { id: FileEntryId, revision: i64 },
}

#[derive(Default)]
pub struct Reconcile {
    names: Remote<Vec<FileEntryRow>>,
    incidents: Remote<(Vec<IncidentRow>, bool)>,
    scan: Call,
    cancel: Option<CancelToken>,
    scan_failure: Option<Failure>,
    resolve: Call,
    resolving: Option<Item>,
    relink: Option<Relink>,
    refused: bool,
    failure: Option<Failure>,
}

impl Reconcile {
    pub fn is_saving(&self) -> bool {
        self.resolve.is_busy()
    }

    /// A report arrived: the names of its entries are read again.
    pub fn report_changed(&mut self) {
        self.names.invalidate();
    }

    pub fn invalidate(&mut self) {
        self.names.invalidate();
        self.incidents.invalidate();
        let lost = self.scan.forget() | self.resolve.forget();
        self.cancel = None;
        if lost {
            self.failure = Some(Failure::BackendUnavailable);
        }
    }

    /// `true` when a file changed.
    pub fn apply(
        &mut self,
        tag: RequestTag,
        result: Result<Reply, Failure>,
        found: &mut Found,
    ) -> bool {
        match tag.view {
            ENTRIES => {
                let rows = result.and_then(|reply| match reply {
                    Reply::Entries(rows) => Ok(rows),
                    _ => Err(Failure::BackendUnavailable),
                });
                self.names.accept(tag, rows);
                false
            }
            INCIDENTS => {
                let rows = result.and_then(|reply| match reply {
                    Reply::Incidents { rows, more } => Ok((rows, more)),
                    _ => Err(Failure::BackendUnavailable),
                });
                self.incidents.accept(tag, rows);
                false
            }
            SCAN => self.apply_scan(tag, result, found),
            _ => self.apply_resolution(tag, result, found),
        }
    }

    fn apply_scan(
        &mut self,
        tag: RequestTag,
        result: Result<Reply, Failure>,
        found: &mut Found,
    ) -> bool {
        if !self.scan.answered(tag) {
            return false;
        }
        self.cancel = None;
        match result {
            Ok(Reply::Rescanned(report)) => {
                *found = Some(Ok(report));
                self.names.invalidate();
                self.incidents.invalidate();
                true
            }
            Ok(_) => {
                self.scan_failure = Some(Failure::BackendUnavailable);
                false
            }
            Err(failure) => {
                self.scan_failure = Some(failure);
                false
            }
        }
    }

    fn apply_resolution(
        &mut self,
        tag: RequestTag,
        result: Result<Reply, Failure>,
        found: &mut Found,
    ) -> bool {
        if !self.resolve.answered(tag) {
            return false;
        }
        let item = self.resolving.take();
        match result {
            Ok(Reply::Reconciled(report)) if !report.refused.is_empty() => {
                self.refused = true;
                false
            }
            Ok(Reply::Reconciled(_) | Reply::Detail(_)) => {
                if let (Some(item), Some(Ok(report))) = (item, found.as_mut()) {
                    settle(report, &item);
                }
                self.incidents.invalidate();
                self.relink = None;
                true
            }
            Ok(_) => {
                self.failure = Some(Failure::BackendUnavailable);
                false
            }
            Err(failure) => {
                self.failure = Some(failure);
                false
            }
        }
    }

    pub fn show(&mut self, ui: &mut egui::Ui, cx: &mut Context, found: &Found) {
        self.load(cx, found);
        let texts = cx.texts;
        ui.strong(texts.tr("files.reconcile.title"));
        ui.label(texts.tr("files.reconcile.intro"));
        self.scan_bar(ui, cx);
        if self.refused {
            warning(ui, texts.tr("files.reconcile.refused"));
        }
        if let Some(failure) = self.failure {
            refusal(ui, failure, texts);
        }
        let mut action = self.findings(ui, texts, found);
        ui.add_space(SECTION_GAP);
        action = self.incident_rows(ui, texts).or(action);
        self.relink_editor(ui, texts, &mut action);
        if let Some(action) = action {
            self.act(action, cx);
        }
    }

    fn load(&mut self, cx: &mut Context, found: &Found) {
        if self.incidents.needs_load() {
            let tag = self.incidents.begin(cx.tags, INCIDENTS);
            cx.send(Command::Files(tag, Request::Incidents));
        }
        let ids = match found {
            Some(Ok(report)) => identifiers(report),
            _ => Vec::new(),
        };
        if !ids.is_empty() && self.names.needs_load() {
            let tag = self.names.begin(cx.tags, ENTRIES);
            cx.send(Command::Files(tag, Request::Entries(ids)));
        }
    }

    /// C48: the scan has no percentage, and cancelling it is safe.
    fn scan_bar(&mut self, ui: &mut egui::Ui, cx: &mut Context) {
        let texts = cx.texts;
        ui.horizontal(|ui| {
            if self.scan.is_busy() {
                ui.spinner();
                ui.label(texts.tr("files.reconcile.scanning"));
                if ui.button(texts.tr("files.reconcile.cancel_scan")).clicked()
                    && let Some(token) = &self.cancel
                {
                    token.cancel();
                }
            } else if ui.button(texts.tr("files.reconcile.rescan")).clicked() {
                let cancel = CancelToken::default();
                self.cancel = Some(cancel.clone());
                self.scan_failure = None;
                self.scan.send(cx, SCAN, Request::Rescan { cancel });
            }
        });
        if let Some(failure) = self.scan_failure {
            refusal(ui, failure, texts);
        }
    }

    fn name_of(&self, id: FileEntryId, texts: &'static Catalog) -> String {
        let known = self
            .names
            .value()
            .and_then(|rows| rows.iter().find(|row| row.id == id));
        known.map_or_else(
            || texts.tr("files.reconcile.unnamed").to_owned(),
            |row| row.name.clone(),
        )
    }

    fn entry(&self, id: FileEntryId) -> Option<&FileEntryRow> {
        self.names.value()?.iter().find(|row| row.id == id)
    }

    fn findings(
        &mut self,
        ui: &mut egui::Ui,
        texts: &'static Catalog,
        found: &Found,
    ) -> Option<Action> {
        let report = match found {
            None => {
                ui.weak(texts.tr("files.reconcile.not_scanned"));
                return None;
            }
            Some(Err(failure)) => {
                refusal(ui, *failure, texts);
                return None;
            }
            Some(Ok(report)) => report,
        };
        if identifiers(report).is_empty() && report.new.is_empty() {
            ui.label(texts.tr("files.reconcile.nothing"));
            return None;
        }
        if let Some(failure) = self.names.failure()
            && let Some(PanelAction::Retry) = state::error(ui, failure, texts)
        {
            self.names.invalidate();
        }
        let busy = self.resolve.is_busy();
        let mut action = None;
        for file in &report.new {
            action = self.new_row(ui, texts, file, busy).or(action);
        }
        for id in &report.modified {
            self.modified_row(ui, texts, *id);
        }
        for id in &report.missing {
            action = self.missing_row(ui, texts, *id, busy).or(action);
        }
        for moved in &report.moved {
            action = self.moved_row(ui, texts, moved, busy).or(action);
        }
        action
    }

    fn new_row(
        &self,
        ui: &mut egui::Ui,
        texts: &'static Catalog,
        file: &FoundFile,
        busy: bool,
    ) -> Option<Action> {
        let mut action = None;
        ui.horizontal_wrapped(|ui| {
            status::label(ui, Tone::Neutral, texts.tr("files.reconcile.new"));
            ui.strong(&file.relative_path);
            let Some(record) = &file.record else {
                ui.label(texts.tr("files.reconcile.new_unassigned"));
                return;
            };
            ui.label(record_text(record, texts));
            let adopt = ui.add_enabled(!busy, egui::Button::new(texts.tr("files.reconcile.adopt")));
            if adopt.clicked() {
                let resolution = FileResolution::Adopt {
                    found: file.relative_path.clone(),
                    record: record.clone(),
                };
                action = Some(Action::Resolve(
                    Item::New(file.relative_path.clone()),
                    resolution,
                ));
            }
        });
        action
    }

    fn modified_row(&self, ui: &mut egui::Ui, texts: &'static Catalog, id: FileEntryId) {
        ui.horizontal_wrapped(|ui| {
            status::label(ui, Tone::Warning, texts.tr("files.reconcile.modified"));
            ui.strong(self.name_of(id, texts));
            ui.label(texts.tr("files.reconcile.modified_note"));
        });
    }

    fn missing_row(
        &self,
        ui: &mut egui::Ui,
        texts: &'static Catalog,
        id: FileEntryId,
        busy: bool,
    ) -> Option<Action> {
        let name = self.name_of(id, texts);
        let managed = self
            .entry(id)
            .is_some_and(|row| row.mode == FileMode::Managed);
        let mut action = None;
        ui.horizontal_wrapped(|ui| {
            status::label(ui, Tone::Warning, texts.tr("files.reconcile.missing"));
            ui.strong(&name);
            ui.label(texts.tr("files.reconcile.missing_note"));
            ui.add_enabled_ui(!busy, |ui| {
                if row_button(ui, texts.tr("files.reconcile.relink"), &name) {
                    action = Some(Action::StartRelink(id, name.clone()));
                }
                if row_button(ui, texts.tr("files.reconcile.keep_missing"), &name) {
                    let resolution = FileResolution::KeepMissing(id);
                    action = Some(Action::Resolve(Item::Missing(id), resolution));
                }
                if managed && row_button(ui, texts.tr("files.reconcile.restore_store"), &name) {
                    let resolution = FileResolution::RestoreFromStore(id);
                    action = Some(Action::Resolve(Item::Missing(id), resolution));
                }
            });
        });
        action
    }

    fn moved_row(
        &self,
        ui: &mut egui::Ui,
        texts: &'static Catalog,
        moved: &PossibleMove,
        busy: bool,
    ) -> Option<Action> {
        let name = self.name_of(moved.missing, texts);
        let mut action = None;
        ui.horizontal_wrapped(|ui| {
            status::label(ui, Tone::Warning, texts.tr("files.reconcile.moved"));
            ui.strong(&name);
            ui.label(texts.tr_args("files.reconcile.moved_to", &[("found", &moved.found)]));
            ui.add_enabled_ui(!busy, |ui| {
                if row_button(ui, texts.tr("files.reconcile.accept_move"), &name) {
                    let resolution = FileResolution::AcceptMove {
                        missing: moved.missing,
                        found: moved.found.clone(),
                    };
                    action = Some(Action::Resolve(Item::Moved(moved.missing), resolution));
                }
                if row_button(ui, texts.tr("files.reconcile.keep_missing"), &name) {
                    let resolution = FileResolution::KeepMissing(moved.missing);
                    action = Some(Action::Resolve(Item::Moved(moved.missing), resolution));
                }
            });
        });
        action
    }

    /// The integrity incidents the backend holds open, with the expected hash
    /// and the way back. There is no action that accepts the altered file.
    fn incident_rows(&mut self, ui: &mut egui::Ui, texts: &'static Catalog) -> Option<Action> {
        if let Some(failure) = self.incidents.failure() {
            if let Some(PanelAction::Retry) = state::error(ui, failure, texts) {
                self.incidents.invalidate();
            }
            return None;
        }
        let (rows, more) = self.incidents.value()?;
        if rows.is_empty() {
            return None;
        }
        ui.strong(texts.tr("files.reconcile.incidents"));
        let busy = self.resolve.is_busy();
        let mut action = None;
        for row in rows {
            action = incident_row(ui, texts, row, busy).or(action);
        }
        if *more {
            ui.weak(texts.tr("files.reconcile.more_incidents"));
        }
        action
    }

    fn relink_editor(
        &mut self,
        ui: &mut egui::Ui,
        texts: &'static Catalog,
        action: &mut Option<Action>,
    ) {
        let busy = self.resolve.is_busy();
        let Some(relink) = &mut self.relink else {
            return;
        };
        ui.add_space(FIELD_GAP);
        ui.strong(texts.tr_args("files.reconcile.relink_title", &[("name", &relink.name)]));
        let field = Field {
            label: texts.tr("files.reconcile.relink_path"),
            required: false,
            error: None,
            focus: std::mem::take(&mut relink.focus),
        };
        form::text(ui, field, &mut relink.path, texts);
        let usable = !busy && !relink.path.trim().is_empty();
        let mut cancel = false;
        ui.horizontal(|ui| {
            let apply = egui::Button::new(texts.tr("files.reconcile.relink_apply"));
            if ui.add_enabled(usable, apply).clicked() {
                let path = UserChosenPath::new(relink.path.trim().into());
                let resolution = FileResolution::Relink {
                    entry: relink.entry,
                    path,
                };
                *action = Some(Action::Resolve(Item::Missing(relink.entry), resolution));
            }
            cancel = ui
                .button(texts.tr("files.reconcile.relink_cancel"))
                .clicked();
        });
        if cancel {
            self.relink = None;
        }
    }

    fn act(&mut self, action: Action, cx: &mut Context) {
        if self.resolve.is_busy() {
            return;
        }
        match action {
            Action::StartRelink(entry, name) => {
                self.relink = Some(Relink {
                    entry,
                    name,
                    path: String::new(),
                    focus: true,
                });
            }
            Action::Resolve(item, resolution) => {
                self.send(item, Request::Reconcile(vec![resolution]), cx)
            }
            Action::Restore { id, revision } => {
                self.send(
                    Item::Incident(id),
                    Request::RestoreCopy { id, revision },
                    cx,
                );
            }
        }
    }

    fn send(&mut self, item: Item, request: Request, cx: &mut Context) {
        self.refused = false;
        self.failure = None;
        self.resolving = Some(item);
        self.resolve.send(cx, RESOLVE, request);
    }
}

/// The entries a report names, in the order the rows show them.
fn identifiers(report: &RescanReport) -> Vec<FileEntryId> {
    let moved = report.moved.iter().map(|moved| moved.missing);
    let all = report
        .modified
        .iter()
        .copied()
        .chain(report.missing.iter().copied());
    all.chain(moved).collect()
}

/// Drops the finding the owner has just answered.
fn settle(report: &mut RescanReport, item: &Item) {
    match item {
        Item::New(path) => report.new.retain(|file| &file.relative_path != path),
        Item::Missing(id) => report.missing.retain(|found| found != id),
        Item::Moved(id) => report.moved.retain(|moved| moved.missing != *id),
        Item::Incident(_) => {}
    }
}

fn incident_row(
    ui: &mut egui::Ui,
    texts: &'static Catalog,
    row: &IncidentRow,
    busy: bool,
) -> Option<Action> {
    let incident = &row.incident;
    let name = match (&row.entry, incident.subject) {
        (Some(entry), _) => entry.name.clone(),
        (None, IncidentSubject::Blob) => texts.tr("files.reconcile.stored_copy").to_owned(),
        (None, IncidentSubject::FileEntry(_)) => texts.tr("files.reconcile.unnamed").to_owned(),
    };
    let mut action = None;
    ui.group(|ui| {
        ui.horizontal_wrapped(|ui| {
            status::label(ui, Tone::Danger, texts.tr("files.reconcile.incident"));
            ui.strong(&name);
        });
        let expected = texts.tr_args(
            "files.reconcile.expected",
            &[("hash", &incident.expected_sha256)],
        );
        ui.add(egui::Label::new(expected).selectable(true));
        match &incident.observed_sha256 {
            Some(hash) => {
                let found = texts.tr_args("files.reconcile.observed", &[("hash", hash)]);
                ui.add(egui::Label::new(found).selectable(true));
            }
            None => {
                ui.label(texts.tr("files.reconcile.observed_missing"));
            }
        }
        let route = match incident.recovery {
            RecoveryRoute::RestoreArchive => "files.recovery.restore_archive",
            RecoveryRoute::RestoreWorkingCopy => "files.recovery.restore_working_copy",
            RecoveryRoute::Relink => "files.recovery.relink",
        };
        ui.label(texts.tr(route));
        if let (Some(entry), RecoveryRoute::RestoreWorkingCopy) = (&row.entry, incident.recovery) {
            ui.add_enabled_ui(!busy, |ui| {
                if row_button(ui, texts.tr("files.reconcile.restore_copy"), &name) {
                    action = Some(Action::Restore {
                        id: entry.id,
                        revision: entry.revision,
                    });
                }
            });
        }
    });
    action
}
