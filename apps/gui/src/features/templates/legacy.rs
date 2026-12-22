//! V91: a legacy RTF template or document is catalogued byte for byte and
//! mapped to a draft. What cannot be mapped is listed with its byte offset, the
//! raw source is kept, and nothing is claimed to be a lossless conversion.
// <!-- CANON GAP: V91 rows carry no key (a construct is a name and a byte
// offset), so the report is read-only (FR-12, OQ-29). -->
// <!-- CANON GAP: C34 asks for a path chooser; the RTF path is typed. -->
// <!-- CANON GAP: V91 columns "Sample output" and "Preserve original" have no
// data in the mapping report; the original is kept as a whole and said so once. -->

use eframe::egui;
use wl_backend_api::{
    ColumnId, LegacyConstruct, LegacyKind, LegacyMappingReport, LegacySourceView, TemplateId,
    UserChosenPath,
};

use super::labels;
use super::lists::{self, Spec};
use super::worker::{Reply, Request};
use crate::features::Context;
use crate::i18n::Catalog;
use crate::messages::Failure;
use crate::widgets::form::{self, Field};
use crate::widgets::grid::core::{GridCore, SelectionMode};
use crate::widgets::grid::core_view::{self, CoreSpec};
use crate::widgets::grid::view::{Cell, GridRows};
use crate::widgets::paged::Remote;
use crate::widgets::state::{self, Panel};
use crate::widgets::status::Tone;
use crate::worker::Command;

pub const CATALOGUE: &str = "templates_legacy_catalogue";
pub const MAP: &str = "templates_legacy_map";
const SALT: &str = "templates-legacy";
const COLUMNS: [Spec; 3] = [
    ("construct", "templates.legacy.construct", 320),
    ("offset", "templates.legacy.offset", 120),
    ("status", "templates.legacy.status", 200),
];

/// Names a painted row, never a selection: the byte offset of the construct and
/// whether it was mapped.
type Line = (u64, bool);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Intent {
    /// Opens the versions of the template the draft belongs to.
    OpenDraft(TemplateId),
}

pub struct Legacy {
    pub(super) path: String,
    kind: LegacyKind,
    source: Remote<LegacySourceView>,
    report: Remote<LegacyMappingReport>,
    pub(super) core: GridCore<Line>,
}

impl Default for Legacy {
    fn default() -> Self {
        Self {
            path: String::new(),
            kind: LegacyKind::Template,
            source: Remote::default(),
            report: Remote::default(),
            core: lists::core(&COLUMNS, SelectionMode::None),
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
        if self.report.accept(tag, result)
            && let Some(report) = self.report.value()
        {
            let rows = Rows::of(report, None);
            let ids: Vec<Line> = (0..rows.len()).map(|index| rows.id(index)).collect();
            self.core.loaded(&ids, None);
        }
    }

    pub fn invalidate(&mut self) {
        self.source.invalidate();
        self.report.invalidate();
    }

    pub(super) fn catalogue(&mut self, cx: &mut Context) {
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
        report_grid(ui, &mut self.core, report, texts);
        opened.then_some(Intent::OpenDraft(report.draft.template))
    }
}

/// The constructs that could not be mapped first: they are what the owner has to
/// look at.
struct Rows<'a> {
    unmapped: &'a [LegacyConstruct],
    mapped: &'a [LegacyConstruct],
    /// Absent where only the ids are read.
    texts: Option<&'static Catalog>,
}

impl<'a> Rows<'a> {
    fn of(report: &'a LegacyMappingReport, texts: Option<&'static Catalog>) -> Self {
        Self {
            unmapped: &report.unmapped,
            mapped: &report.mapped,
            texts,
        }
    }

    fn entry(&self, index: usize) -> (&'a LegacyConstruct, bool) {
        match self.unmapped.get(index) {
            Some(construct) => (construct, false),
            None => (&self.mapped[index - self.unmapped.len()], true),
        }
    }
}

impl GridRows<Line> for Rows<'_> {
    fn len(&self) -> usize {
        self.unmapped.len() + self.mapped.len()
    }

    fn id(&self, index: usize) -> Line {
        let (construct, mapped) = self.entry(index);
        (construct.offset, mapped)
    }

    fn cell(&self, index: usize, column: &ColumnId) -> Cell {
        let (construct, mapped) = self.entry(index);
        match column.as_str() {
            "construct" => Cell::text(construct.construct.clone()),
            "offset" => Cell::text(construct.offset.to_string()),
            _ => {
                let (tone, context) = if mapped {
                    (Tone::Neutral, "templates.legacy.mapped")
                } else {
                    (Tone::Warning, "templates.legacy.unmapped")
                };
                Cell::status(tone, self.texts.map_or("", |texts| texts.tr(context)))
            }
        }
    }
}

fn report_grid(
    ui: &mut egui::Ui,
    core: &mut GridCore<Line>,
    report: &LegacyMappingReport,
    texts: &'static Catalog,
) {
    let rows = Rows::of(report, Some(texts));
    if rows.len() == 0 {
        let _ = state::show(ui, Panel::NoData, None, texts);
        return;
    }
    let columns = lists::infos(&COLUMNS, texts);
    let spec = CoreSpec {
        id_salt: SALT,
        columns: &columns,
        label: texts.tr("templates.title"),
        has_more: false,
        loading: false,
        texts,
    };
    // A read-only grid asks for nothing.
    core_view::show(ui, core, &rows, &spec);
}
