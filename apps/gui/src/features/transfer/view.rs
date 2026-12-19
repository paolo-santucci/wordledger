//! The three tools of the module: the import wizard, the export dialog and the
//! account statement. Views draw what the models hold and return what was asked
//! for.
// <!-- CANON GAP: C34 asks for a native chooser for the file and for the
// destination; none reaches the GUI yet, so a path is typed (the backend checks
// access). -->
// <!-- CANON GAP: V56 offers "selected rows / all matches"; no list hands its
// query to this module and the contract has no saved-query hash, so an export
// holds every record of the module. -->

use eframe::egui;
use wl_backend_api::{DesktopOutcome, DesktopUnavailable, Language};

use super::export::{Export, Module, Outcome as Exported};
use super::import::FORMATS;
use super::statement::{Outcome as Generated, Statement};
use super::view_import;
use super::{Act, Model, Tab};
use crate::features::{Context, Feature};
use crate::forms::flow::failed;
use crate::i18n::Catalog;
use crate::widgets::form::{self, Field};
use crate::widgets::metrics::SECTION_GAP;
use crate::widgets::scroll;
use crate::widgets::status::{self, Tone};

impl Feature for Model {
    fn show(&mut self, ui: &mut egui::Ui, cx: &mut Context) {
        let texts = cx.texts;
        let mut acts = Vec::new();
        ui.heading(texts.tr("transfer.title"));
        tabs(ui, &mut self.tab, texts);
        ui.separator();
        let page = egui::ScrollArea::vertical()
            .scroll_source(scroll::SOURCE)
            .id_salt("transfer")
            .show(ui, |ui| match self.tab {
                Tab::Import => view_import::show(ui, &mut self.import, texts, &mut acts),
                Tab::Export => export(ui, &mut self.export, texts, &mut acts),
                Tab::Statement => statement(ui, &mut self.statement, cx.language, texts, &mut acts),
            });
        scroll::unfocusable(ui, page.id);
        let title = texts.tr("transfer.statement.picker");
        if let Some(event) = self.statement.picker.show(ui.ctx(), title, None, texts) {
            acts.push(Act::Pick(event));
        }
        if !acts.is_empty() {
            ui.ctx().request_repaint();
        }
        for act in acts {
            self.act(act, cx);
        }
    }

    fn invalidate(&mut self) {
        self.import.invalidate();
        self.export.invalidate();
        self.statement.invalidate();
    }

    /// A run, an export or a statement whose answer is still to come.
    fn is_saving(&self) -> bool {
        self.import.is_running() || self.export.is_pending() || self.statement.is_pending()
    }
}

impl Model {
    fn act(&mut self, act: Act, cx: &mut Context) {
        match act {
            Act::Import(intent) => self.import.act(intent, cx),
            Act::Export => self.export.act(cx),
            Act::ChooseClient => self.statement.open_picker(cx),
            Act::Pick(event) => self.statement.pick(event, cx),
            Act::Generate => self.statement.generate(cx.language, cx),
        }
    }
}

fn tabs(ui: &mut egui::Ui, current: &mut Tab, texts: &'static Catalog) {
    ui.horizontal_wrapped(|ui| {
        for (tab, name) in [
            (Tab::Import, "transfer.tab.import"),
            (Tab::Export, "transfer.tab.export"),
            (Tab::Statement, "transfer.tab.statement"),
        ] {
            if ui
                .selectable_label(*current == tab, texts.tr(name))
                .clicked()
            {
                *current = tab;
            }
        }
    });
}

/// A finite choice (C18): the group is named, each option is a button, and the
/// chosen one is marked by its selection and not by colour.
pub fn choose<T: Copy + PartialEq>(
    ui: &mut egui::Ui,
    label: &str,
    options: &[(T, &'static str)],
    current: Option<T>,
    texts: &'static Catalog,
) -> Option<T> {
    let mut picked = None;
    ui.label(label);
    ui.horizontal_wrapped(|ui| {
        for &(value, context) in options {
            let chosen = current == Some(value);
            if ui.selectable_label(chosen, texts.tr(context)).clicked() && !chosen {
                picked = Some(value);
            }
        }
    });
    ui.add_space(crate::widgets::metrics::FIELD_GAP);
    picked
}

fn field(label: &str, required: bool) -> Field<'_> {
    Field {
        label,
        required,
        error: None,
        focus: false,
    }
}

fn export(ui: &mut egui::Ui, export: &mut Export, texts: &'static Catalog, acts: &mut Vec<Act>) {
    ui.strong(texts.tr("transfer.tab.export"));
    if export.is_denied() {
        status::label(ui, Tone::Warning, texts.tr("transfer.export.denied"));
        ui.label(texts.tr("transfer.export.denied_detail"));
        return;
    }
    let modules: Vec<_> = Module::ALL.iter().map(|m| (*m, m.label())).collect();
    let label = texts.tr("transfer.export.module");
    if let Some(module) = choose(ui, label, &modules, Some(export.module), texts) {
        export.module = module;
    }
    let label = texts.tr("transfer.format.label");
    if let Some(format) = choose(ui, label, &FORMATS, Some(export.format), texts) {
        export.format = format;
    }
    form::read_only(
        ui,
        texts.tr("transfer.export.scope"),
        texts.tr("transfer.export.scope_all"),
    );
    let columns = texts.tr("transfer.export.columns");
    form::text(ui, field(columns, false), &mut export.columns, texts);
    if !export.columns_valid() {
        status::label(
            ui,
            Tone::Danger,
            texts.tr("transfer.export.columns_invalid"),
        );
    }
    let folder = texts.tr("transfer.export.folder");
    form::text(ui, field(folder, true), &mut export.folder, texts);
    ui.weak(texts.tr("transfer.export.folder_hint"));
    if !export.has_folder() {
        ui.label(texts.tr("transfer.export.needs_folder"));
    }
    ui.add_space(SECTION_GAP);
    let button = egui::Button::new(texts.tr("transfer.export.run"));
    if ui.add_enabled(export.can_export(), button).clicked() {
        acts.push(Act::Export);
    }
    export_outcome(ui, export, texts);
}

fn export_outcome(ui: &mut egui::Ui, export: &Export, texts: &'static Catalog) {
    match &export.outcome {
        Exported::Idle => {}
        Exported::Pending(_) => {
            ui.spinner();
            ui.label(texts.tr("transfer.export.working"));
        }
        Exported::Saved(saved) => {
            let bytes = saved.bytes.to_string();
            let args = [
                ("name", saved.file_name.as_str()),
                ("bytes", bytes.as_str()),
            ];
            status::label(
                ui,
                Tone::Neutral,
                &texts.tr_args("transfer.export.saved", &args),
            );
        }
        Exported::Failed(failure) => failed(ui, *failure, texts),
    }
}

fn statement(
    ui: &mut egui::Ui,
    statement: &mut Statement,
    window: Language,
    texts: &'static Catalog,
    acts: &mut Vec<Act>,
) {
    ui.strong(texts.tr("transfer.tab.statement"));
    ui.label(texts.tr("transfer.statement.help"));
    ui.add_space(crate::widgets::metrics::FIELD_GAP);
    match &statement.client {
        Some((_, name)) => form::read_only(ui, texts.tr("transfer.statement.client"), name),
        None => {
            ui.weak(texts.tr("transfer.statement.none"));
        }
    }
    if ui.button(texts.tr("transfer.statement.choose")).clicked() {
        acts.push(Act::ChooseClient);
    }
    ui.add_space(crate::widgets::metrics::FIELD_GAP);
    let languages = [
        (Language::It, "transfer.language.it"),
        (Language::En, "transfer.language.en"),
    ];
    let current = statement.language.unwrap_or(window);
    let label = texts.tr("transfer.statement.language");
    if let Some(language) = choose(ui, label, &languages, Some(current), texts) {
        statement.language = Some(language);
        statement.edited();
    }
    ui.add_space(SECTION_GAP);
    let button = egui::Button::new(texts.tr("transfer.statement.generate"));
    if ui.add_enabled(statement.can_generate(), button).clicked() {
        acts.push(Act::Generate);
    }
    if statement.client.is_none() {
        ui.label(texts.tr("transfer.statement.needs_client"));
    }
    statement_outcome(ui, statement, texts);
}

fn unavailable(reason: DesktopUnavailable) -> &'static str {
    match reason {
        DesktopUnavailable::NoHandler => "transfer.statement.no_handler",
        DesktopUnavailable::PortalMissing => "transfer.statement.portal_missing",
        DesktopUnavailable::Cancelled => "transfer.statement.cancelled",
    }
}

fn statement_outcome(ui: &mut egui::Ui, statement: &Statement, texts: &'static Catalog) {
    match &statement.outcome {
        Generated::Idle => {}
        Generated::Pending(_) => {
            ui.spinner();
            ui.label(texts.tr("transfer.statement.working"));
        }
        Generated::Failed(failure) => failed(ui, *failure, texts),
        Generated::Generated(Ok(DesktopOutcome::Done)) => {
            status::label(ui, Tone::Success, texts.tr("transfer.statement.opened"));
        }
        Generated::Generated(opened) => {
            status::label(ui, Tone::Neutral, texts.tr("transfer.statement.generated"));
            match opened {
                Ok(DesktopOutcome::Unavailable(reason)) => {
                    status::label(ui, Tone::Warning, texts.tr(unavailable(*reason)));
                }
                Err(failure) => failed(ui, *failure, texts),
                Ok(DesktopOutcome::Done) => {}
            }
        }
    }
}
