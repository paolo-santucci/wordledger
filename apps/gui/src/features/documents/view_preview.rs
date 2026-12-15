//! V29: the toolbar over the page of the draft. The page is a raster of the
//! same layout as the PDF, light on a neutral canvas in either theme (C36).
// <!-- CANON GAP: C36 asks for print and export in the toolbar, but a draft has
// no stored PDF: they are offered from the archive of an issued document, and
// the toolbar says so. The raster has no text layer, so its text alternative
// names the page and points to the PDF. -->

use eframe::egui;
use wl_backend_api::Language;

use super::options::TemplateChoice;
use super::preview::Preview;
use crate::i18n::Catalog;
use crate::messages::Failure;
use crate::widgets::metrics::SECTION_GAP;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Intent {
    Back,
    Retry,
    Previous,
    Next,
    ZoomIn,
    ZoomOut,
    Fit(f32),
    Language(Language),
    Template(Option<wl_backend_api::TemplateVersionId>),
}

/// The neutral canvas behind the paper.
const CANVAS: egui::Color32 = egui::Color32::from_gray(0xD8);

pub fn show(ui: &mut egui::Ui, preview: &mut Preview, texts: &'static Catalog) -> Vec<Intent> {
    let mut intents = Vec::new();
    ui.heading(texts.tr("documents.preview.title"));
    if ui.button(texts.tr("documents.back")).clicked() {
        intents.push(Intent::Back);
    }
    toolbar(ui, preview, texts, &mut intents);
    options(ui, preview, texts, &mut intents);
    ui.label(texts.tr("documents.preview.no_export"));
    if let Some(failure) = preview.failure {
        failed(ui, failure, preview.stale, texts, &mut intents);
    }
    match &preview.shown {
        Some(_) => page(ui, preview, texts),
        None if preview.failure.is_none() => {
            ui.spinner();
            ui.label(texts.tr("documents.preview.rendering"));
        }
        None => {}
    }
    intents
}

fn toolbar(
    ui: &mut egui::Ui,
    preview: &Preview,
    texts: &'static Catalog,
    intents: &mut Vec<Intent>,
) {
    ui.horizontal_wrapped(|ui| {
        let count = preview
            .shown
            .as_ref()
            .map_or(1, |shown| shown.pages.page_count.max(1));
        let rendered = preview.shown.is_some();
        let previous = egui::Button::new(texts.tr("documents.preview.previous"));
        if ui.add_enabled(preview.page > 0, previous).clicked() {
            intents.push(Intent::Previous);
        }
        if rendered {
            ui.label(format!("{} / {count}", preview.page + 1));
        }
        let next = egui::Button::new(texts.tr("documents.preview.next"));
        if ui.add_enabled(preview.page + 1 < count, next).clicked() {
            intents.push(Intent::Next);
        }
        if ui.button(texts.tr("documents.preview.zoom_out")).clicked() {
            intents.push(Intent::ZoomOut);
        }
        let percent = preview.zoom_percent().to_string();
        ui.label(texts.tr_args("documents.preview.zoom", &[("percent", &percent)]));
        if ui.button(texts.tr("documents.preview.zoom_in")).clicked() {
            intents.push(Intent::ZoomIn);
        }
        let available = ui.ctx().content_rect().width();
        if ui.button(texts.tr("documents.preview.fit")).clicked() {
            intents.push(Intent::Fit(available));
        }
        if preview.is_waiting() {
            ui.spinner();
            ui.label(texts.tr("documents.preview.rendering"));
        }
    });
}

/// The template and the language of the document, apart from the interface.
fn options(
    ui: &mut egui::Ui,
    preview: &mut Preview,
    texts: &'static Catalog,
    intents: &mut Vec<Intent>,
) {
    ui.label(texts.tr("documents.preview.template"));
    let mut template = preview.template;
    ui.radio_value(&mut template, None, texts.tr("documents.template.default"));
    let language = preview.language;
    let choices: &[TemplateChoice] = preview.choices.value().map_or(&[], Vec::as_slice);
    for choice in choices {
        ui.radio_value(&mut template, Some(choice.version), choice.label(language));
    }
    if template != preview.template {
        intents.push(Intent::Template(template));
    }
    ui.label(texts.tr("documents.preview.language"));
    let mut language = preview.language;
    ui.radio_value(
        &mut language,
        Language::It,
        texts.tr("documents.language.it"),
    );
    ui.radio_value(
        &mut language,
        Language::En,
        texts.tr("documents.language.en"),
    );
    if language != preview.language {
        intents.push(Intent::Language(language));
    }
}

fn failed(
    ui: &mut egui::Ui,
    failure: Failure,
    stale: bool,
    texts: &'static Catalog,
    intents: &mut Vec<Intent>,
) {
    if stale {
        let color = ui.visuals().warn_fg_color;
        ui.colored_label(color, format!("⚠ {}", texts.tr("documents.preview.stale")));
    }
    if crate::widgets::state::error(ui, failure, texts).is_some() {
        intents.push(Intent::Retry);
    }
}

/// The page, light on the canvas, with its text alternative.
fn page(ui: &mut egui::Ui, preview: &mut Preview, texts: &'static Catalog) {
    let Some(shown) = &preview.shown else {
        return;
    };
    let Some(raster) = shown
        .pages
        .pages
        .iter()
        .find(|raster| raster.index == preview.page)
    else {
        return;
    };
    ui.add_space(SECTION_GAP);
    if shown.pages.draft {
        let color = ui.visuals().warn_fg_color;
        ui.colored_label(color, format!("⚠ {}", texts.tr("documents.preview.draft")));
    }
    let key = (shown.generation, raster.index);
    let ctx = ui.ctx().clone();
    let size = [raster.width as usize, raster.height as usize];
    let image = egui::ColorImage::from_rgba_unmultiplied(size, &raster.rgba);
    let bytes = raster.rgba.len();
    if preview.textures.get(&key).is_none() {
        let texture = ctx.load_texture("document-page", image, egui::TextureOptions::LINEAR);
        preview.textures.insert(key, texture, bytes);
    }
    let Some(texture) = preview.textures.get(&key) else {
        return;
    };
    let count = shown.pages.page_count.to_string();
    let number = (raster.index + 1).to_string();
    let alt = texts.tr_args(
        "documents.preview.alt",
        &[("page", &number), ("count", &count)],
    );
    let scale = 1.0 / ctx.pixels_per_point();
    let size = egui::vec2(raster.width as f32, raster.height as f32) * scale;
    egui::Frame::new()
        .fill(CANVAS)
        .inner_margin(12.0)
        .show(ui, |ui| {
            ui.add(
                egui::Image::new(egui::load::SizedTexture::new(texture.id(), size)).alt_text(alt),
            );
        });
}
