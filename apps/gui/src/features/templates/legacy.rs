//! V91: a legacy RTF template or document is catalogued byte for byte and
//! mapped to a draft. What cannot be mapped is listed with its byte offset, the
//! raw source is kept, and nothing is claimed to be a lossless conversion.
// <!-- CANON GAP: C34 asks for a path chooser; the RTF path is typed. -->
// <!-- CANON GAP: V91 columns "Sample output" and "Preserve original" have no
// data in the mapping report; the original is kept as a whole and said so once. -->

use eframe::egui;
use wl_backend_api::{
    LegacyKind, LegacyMappingReport, LegacySourceView, TemplateId, UserChosenPath,
};

use super::labels;
use super::worker::{Reply, Request};
use crate::features::Context;
use crate::i18n::Catalog;
use crate::messages::Failure;
use crate::widgets::form::{self, Field};
use crate::widgets::grid::{self, Column, Row};
use crate::widgets::paged::Remote;
use crate::widgets::status::Tone;
use crate::worker::Command;

pub const CATALOGUE: &str = "templates_legacy_catalogue";
pub const MAP: &str = "templates_legacy_map";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Intent {
    /// Opens the versions of the template the draft belongs to.
    OpenDraft(TemplateId),
}

pub struct Legacy {
    path: String,
    kind: LegacyKind,
    source: Remote<LegacySourceView>,
    report: Remote<LegacyMappingReport>,
}

impl Default for Legacy {
    fn default() -> Self {
        Self {
            path: String::new(),
            kind: LegacyKind::Template,
            source: Remote::default(),
            report: Remote::default(),
        }
    }
}

impl Legacy {
    pub fn apply_source(&mut self, tag: crate::worker::RequestTag, result: Result<Reply, Failure>) {
        let result = result.and_then(|reply| match reply {
            Reply::LegacySource(source) => Ok(source),
            _ => Err(Failure::BackendUnavailable),
        });
        if self.source.accept(tag, result) {
            self.report.invalidate();
        }
    }

    pub fn apply_report(&mut self, tag: crate::worker::RequestTag, result: Result<Reply, Failure>) {
        let result = result.and_then(|reply| match reply {
            Reply::LegacyMapped(report) => Ok(report),
            _ => Err(Failure::BackendUnavailable),
        });
        self.report.accept(tag, result);
    }

    pub fn invalidate(&mut self) {
        self.source.invalidate();
        self.report.invalidate();
    }

    fn catalogue(&mut self, cx: &mut Context) {
        if self.source.is_loading() || self.path.trim().is_empty() {
            return;
        }
        let rtf = UserChosenPath::new(self.path.trim().into());
        let tag = self.source.begin(cx.tags, CATALOGUE);
        self.report.invalidate();
        let kind = self.kind;
        cx.send(Command::Templates(
            tag,
            Request::CatalogueLegacy { rtf, kind },
        ));
    }

    fn map(&mut self, cx: &mut Context) {
        let Some(source) = self.source.value() else {
            return;
        };
        if self.report.is_loading() {
            return;
        }
        let id = source.id;
        let tag = self.report.begin(cx.tags, MAP);
        cx.send(Command::Templates(tag, Request::MapLegacy(id)));
    }

    pub fn show(&mut self, ui: &mut egui::Ui, cx: &mut Context) -> Option<Intent> {
        let texts = cx.texts;
        ui.label(texts.tr("templates.legacy.banner"));
        let warn = ui.visuals().warn_fg_color;
        ui.colored_label(
            warn,
            format!("⚠ {}", texts.tr("templates.legacy.not_lossless")),
        );
        let field = Field {
            label: texts.tr("templates.legacy.path"),
            required: false,
            error: None,
            focus: false,
        };
        form::text(ui, field, &mut self.path, texts);
        self.kind_choice(ui, texts);
        let ready = !self.source.is_loading() && !self.path.trim().is_empty();
        let catalogue = egui::Button::new(texts.tr("templates.legacy.catalogue"));
        if ui.add_enabled(ready, catalogue).clicked() {
            self.catalogue(cx);
        }
        self.source_summary(ui, texts);
        self.mapping(ui, cx)
    }

    fn kind_choice(&mut self, ui: &mut egui::Ui, texts: &'static Catalog) {
        ui.horizontal(|ui| {
            let template = texts.tr("templates.legacy.kind_template");
            ui.radio_value(&mut self.kind, LegacyKind::Template, template);
            let document = texts.tr("templates.legacy.kind_document");
            ui.radio_value(&mut self.kind, LegacyKind::Document, document);
        });
    }

    fn source_summary(&self, ui: &mut egui::Ui, texts: &'static Catalog) {
        if self.source.is_loading() {
            ui.spinner();
        }
        if let Some(failure) = self.source.failure() {
            labels::failure(ui, failure, texts);
        }
        let Some(source) = self.source.value() else {
            return;
        };
        form::read_only(ui, texts.tr("templates.legacy.file"), &source.original_name);
        let size = source.byte_len.to_string();
        form::read_only(ui, texts.tr("templates.legacy.size"), &size);
        form::read_only(ui, texts.tr("templates.legacy.hash"), &source.sha256);
        ui.label(texts.tr("templates.legacy.kept"));
    }

    fn mapping(&mut self, ui: &mut egui::Ui, cx: &mut Context) -> Option<Intent> {
        let texts = cx.texts;
        self.source.value()?;
        let map = egui::Button::new(texts.tr("templates.legacy.map"));
        if ui.add_enabled(!self.report.is_loading(), map).clicked() {
            self.map(cx);
        }
        if self.report.is_loading() {
            ui.spinner();
        }
        if let Some(failure) = self.report.failure() {
            labels::failure(ui, failure, texts);
        }
        let report = self.report.value()?;
        let opened = ui.button(texts.tr("templates.legacy.open_draft")).clicked();
        report_grid(ui, report, texts);
        opened.then_some(Intent::OpenDraft(report.draft.template))
    }
}

/// The constructs that could not be mapped first: they are what the owner has to
/// look at.
fn report_grid(ui: &mut egui::Ui, report: &LegacyMappingReport, texts: &'static Catalog) {
    let columns = [
        Column::text(texts.tr("templates.legacy.construct"), 240.0),
        Column::number(texts.tr("templates.legacy.offset"), 120.0),
        Column::text(texts.tr("templates.legacy.status"), 160.0),
    ];
    let entries: Vec<_> = report
        .unmapped
        .iter()
        .map(|construct| (construct, false))
        .chain(report.mapped.iter().map(|construct| (construct, true)))
        .collect();
    let row = |index: usize| {
        let (construct, mapped) = entries[index];
        let (tone, status) = if mapped {
            (Tone::Neutral, texts.tr("templates.legacy.mapped"))
        } else {
            (Tone::Warning, texts.tr("templates.legacy.unmapped"))
        };
        Row::new([construct.construct.clone(), construct.offset.to_string()]).status(tone, status)
    };
    grid::show(
        ui,
        "templates-legacy",
        &columns,
        entries.len(),
        None,
        false,
        row,
        texts,
    );
}
