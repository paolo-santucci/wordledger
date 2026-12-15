//! The preview of a template (C36, C48): the latest request wins, the last valid
//! page stays on a failure and is marked stale, and recent answers are kept in
//! a bounded cache.

use eframe::egui;
use wl_backend_api::{PreviewPages, PreviewRequest};

use crate::i18n::Catalog;
use crate::messages::Failure;
use crate::preview_thread::{Expected, PageCache};
use crate::worker::{Command, RequestTag};

use super::{Context, labels};

pub const TAG: &str = "templates_preview";

/// The pages one request asks for: at most 8 after the first.
pub const WINDOW: u32 = 8;

/// Two panes side by side when the content is wide enough, else one under the
/// other in the same reading and Tab order (C26). One closure per pane, both
/// working on the same state.
pub fn panes<T>(
    ui: &mut egui::Ui,
    state: &mut T,
    first: impl FnOnce(&mut T, &mut egui::Ui),
    second: impl FnOnce(&mut T, &mut egui::Ui),
) {
    if ui.available_width() >= crate::widgets::metrics::TWO_COLUMNS {
        ui.columns(2, |columns| {
            first(state, &mut columns[0]);
            second(state, &mut columns[1]);
        });
    } else {
        first(state, ui);
        second(state, ui);
    }
}

#[derive(Default)]
pub struct Preview {
    expected: Expected,
    /// What the pending request was for, kept with its answer.
    asked: Option<PreviewRequest>,
    cache: PageCache<PreviewRequest, PreviewPages>,
    shown: Option<PreviewPages>,
    /// The first page of the window `shown` holds.
    first: u32,
    page: u32,
    failure: Option<Failure>,
    stale: bool,
    textures: Vec<Option<egui::TextureHandle>>,
}

impl Preview {
    /// Waits for the reply of this request, and only for it.
    pub fn ask(&mut self, tag: RequestTag) {
        self.expected.ask(tag);
        self.failure = None;
    }

    /// Shows the answer to `request` from the cache, or sends it to the preview
    /// thread, which renders the latest one after a quiet moment.
    pub fn request(&mut self, cx: &mut Context, request: PreviewRequest) {
        if let Some(pages) = self.cache.get(&request).cloned() {
            self.expected = Expected::default();
            self.show_pages(request.first_page, pages);
            return;
        }
        let tag = cx.tags.next(TAG);
        self.ask(tag);
        self.first = request.first_page;
        self.asked = Some(request.clone());
        cx.send(Command::Preview(tag, Box::new(request)));
    }

    /// `false` for a stale reply, which changes nothing.
    pub fn apply(&mut self, tag: RequestTag, result: Result<PreviewPages, Failure>) -> bool {
        if !self.expected.accept(tag) {
            return false;
        }
        let asked = self.asked.take();
        match result {
            Ok(pages) => {
                self.failure = None;
                if let Some(request) = asked {
                    let bytes = pages.pages.iter().map(|page| page.rgba.len()).sum();
                    self.cache.insert(request.clone(), pages.clone(), bytes);
                    self.first = request.first_page;
                }
                self.show_pages(self.first, pages);
            }
            Err(failure) => {
                self.failure = Some(failure);
                self.stale = self.shown.is_some();
            }
        }
        true
    }

    fn show_pages(&mut self, first: u32, pages: PreviewPages) {
        self.first = first;
        self.page = self.page.clamp(0, pages.page_count.saturating_sub(1));
        self.textures = Vec::new();
        self.stale = false;
        self.shown = Some(pages);
    }

    pub fn is_stale(&self) -> bool {
        self.stale
    }

    pub fn page_count(&self) -> Option<u32> {
        self.shown.as_ref().map(|pages| pages.page_count)
    }

    pub fn is_waiting(&self) -> bool {
        self.expected.is_waiting()
    }

    pub fn clear(&mut self) {
        *self = Self::default();
    }

    /// Draws the pane. Returns the first page of the window the owner has to ask
    /// for, when the reader moved out of the one shown.
    pub fn show(&mut self, ui: &mut egui::Ui, texts: &'static Catalog) -> Option<u32> {
        ui.strong(texts.tr("templates.preview.title"));
        if self.expected.is_waiting() {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label(texts.tr("templates.preview.rendering"));
            });
        }
        if let Some(failure) = self.failure {
            labels::failure(ui, failure, texts);
        }
        if self.stale {
            let color = ui.visuals().warn_fg_color;
            ui.colored_label(color, format!("⚠ {}", texts.tr("templates.preview.stale")));
        }
        let wanted = self.navigation(ui, texts);
        self.draw_page(ui, texts);
        wanted
    }

    fn navigation(&mut self, ui: &mut egui::Ui, texts: &'static Catalog) -> Option<u32> {
        let count = self.shown.as_ref()?.page_count;
        let before = self.page;
        ui.horizontal(|ui| {
            let previous = egui::Button::new(texts.tr("templates.preview.previous"));
            if ui.add_enabled(self.page > 0, previous).clicked() {
                self.page -= 1;
            }
            let (page, total) = ((self.page + 1).to_string(), count.to_string());
            let args = [("page", page.as_str()), ("count", total.as_str())];
            ui.label(texts.tr_args("templates.preview.page", &args));
            let next = egui::Button::new(texts.tr("templates.preview.next"));
            if ui.add_enabled(self.page + 1 < count, next).clicked() {
                self.page += 1;
            }
        });
        let inside = self.page >= self.first && self.page < self.first + WINDOW;
        (before != self.page && !inside).then_some(self.page / WINDOW * WINDOW)
    }

    fn draw_page(&mut self, ui: &mut egui::Ui, texts: &'static Catalog) {
        let Some(pages) = &self.shown else {
            return;
        };
        let Some(page) = pages.pages.iter().find(|page| page.index == self.page) else {
            return;
        };
        let slot = (self.page - self.first) as usize;
        if self.textures.len() <= slot {
            self.textures.resize_with(slot + 1, || None);
        }
        let (width, height) = (page.width as usize, page.height as usize);
        if page.rgba.len() != width * height * 4 || width == 0 || height == 0 {
            ui.label(texts.tr("templates.preview.unreadable"));
            return;
        }
        let texture = self.textures[slot].get_or_insert_with(|| {
            let image = egui::ColorImage::from_rgba_unmultiplied([width, height], &page.rgba);
            let name = format!("templates-preview-{}", self.page);
            ui.ctx()
                .load_texture(name, image, egui::TextureOptions::LINEAR)
        });
        let count = pages.page_count.to_string();
        let number = (self.page + 1).to_string();
        let alt = texts.tr_args(
            "templates.preview.page",
            &[("page", &number), ("count", &count)],
        );
        let shown = egui::Image::new(&*texture)
            .max_width(ui.available_width())
            .alt_text(alt);
        ui.add(shown);
    }
}
