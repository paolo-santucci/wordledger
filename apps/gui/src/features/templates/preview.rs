//! The preview of a template (C36, C48): the latest request wins, the last valid
//! page stays on a failure and is marked stale, and recent answers are kept in
//! a bounded cache.

use eframe::egui;
use wl_backend_api::{BackendError, PreviewPages, PreviewRequest};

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

/// The pages held and the first page of the range they were asked for.
struct Window {
    first: u32,
    pages: PreviewPages,
}

/// The first page of the window that holds `page`; pages are numbered from 1.
fn window_of(page: u32) -> u32 {
    page.saturating_sub(1) / WINDOW * WINDOW + 1
}

#[derive(Default)]
pub struct Preview {
    expected: Expected,
    /// What the pending request was for, kept with its answer.
    asked: Option<PreviewRequest>,
    cache: PageCache<PreviewRequest, PreviewPages>,
    shown: Option<Window>,
    /// The page the reader wants.
    page: u32,
    /// The page drawn and labelled: the last wanted one that was held.
    visible: u32,
    /// The window holding `page` has to be asked for.
    refetch: bool,
    failure: Option<Failure>,
    stale: bool,
    textures: Vec<Option<egui::TextureHandle>>,
}

impl Preview {
    /// Waits for the reply of this request, and only for it.
    pub fn ask(&mut self, tag: RequestTag, request: PreviewRequest) {
        self.expected.ask(tag);
        self.asked = Some(request);
        self.failure = None;
    }

    /// The first page a new request has to ask for, so that it holds the page
    /// the reader is on.
    pub fn window(&self) -> u32 {
        window_of(self.page)
    }

    /// Shows the answer to `request` from the cache, or sends it to the preview
    /// thread, which renders the latest one after a quiet moment.
    pub fn request(&mut self, cx: &mut Context, request: PreviewRequest) {
        if let Some(pages) = self.cache.get(&request).cloned() {
            self.expected = Expected::default();
            self.asked = None;
            self.failure = None;
            self.show_pages(request.first_page, pages);
            return;
        }
        let tag = cx.tags.next(TAG);
        self.ask(tag, request.clone());
        cx.send(Command::Preview(tag, Box::new(request)));
    }

    /// `false` for a stale reply, which changes nothing.
    pub fn apply(&mut self, tag: RequestTag, result: Result<PreviewPages, Failure>) -> bool {
        if !self.expected.accept(tag) {
            return false;
        }
        let Some(request) = self.asked.take() else {
            return false;
        };
        match result.and_then(|pages| usable(&request, pages)) {
            Ok(pages) => {
                self.failure = None;
                let bytes = pages.pages.iter().map(|page| page.rgba.len()).sum();
                self.cache.insert(request.clone(), pages.clone(), bytes);
                self.show_pages(request.first_page, pages);
            }
            Err(failure) => {
                self.failure = Some(failure);
                self.stale = self.shown.is_some();
                self.stay();
            }
        }
        true
    }

    /// Takes the window only when it holds the wanted page, clamped to the new
    /// page count; else the last valid page stays until the right one is asked.
    fn show_pages(&mut self, first: u32, pages: PreviewPages) {
        self.page = self.page.clamp(1, pages.page_count.max(1));
        if window_of(self.page) != first {
            self.stale = self.shown.is_some();
            self.refetch = true;
            return;
        }
        self.visible = self.page;
        self.textures = Vec::new();
        self.stale = false;
        self.refetch = false;
        self.shown = Some(Window { first, pages });
    }

    /// Gives up on the wanted page: the reader is on the one drawn.
    fn stay(&mut self) {
        if self.shown.is_some() {
            self.page = self.visible;
        }
    }

    /// Drops what was rendered from a draft that has since been written: the
    /// page stays on screen, but no cached or pending answer is used again.
    pub fn forget(&mut self) {
        self.cache.clear();
        self.expected = Expected::default();
        self.asked = None;
        self.refetch = false;
        self.stay();
    }

    #[cfg(test)]
    pub fn is_stale(&self) -> bool {
        self.stale
    }

    #[cfg(test)]
    pub fn page_count(&self) -> Option<u32> {
        self.shown.as_ref().map(|window| window.pages.page_count)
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
        let moved = self.navigation(ui, texts);
        self.draw_page(ui, texts);
        let wanted = moved.or_else(|| std::mem::take(&mut self.refetch).then(|| self.window()));
        if wanted.is_some() {
            // The answer may come from the cache, after this pane was drawn.
            ui.ctx().request_repaint();
        }
        wanted
    }

    fn navigation(&mut self, ui: &mut egui::Ui, texts: &'static Catalog) -> Option<u32> {
        let count = self.shown.as_ref()?.pages.page_count;
        let mut target = None;
        ui.horizontal(|ui| {
            let previous = egui::Button::new(texts.tr("templates.preview.previous"));
            if ui.add_enabled(self.visible > 1, previous).clicked() {
                target = Some(self.visible - 1);
            }
            let (page, total) = (self.visible.to_string(), count.to_string());
            let args = [("page", page.as_str()), ("count", total.as_str())];
            ui.label(texts.tr_args("templates.preview.page", &args));
            let next = egui::Button::new(texts.tr("templates.preview.next"));
            if ui.add_enabled(self.visible < count, next).clicked() {
                target = Some(self.visible + 1);
            }
        });
        self.go_to(target?)
    }

    /// The window to ask for, when `page` is not held and not already asked.
    fn go_to(&mut self, page: u32) -> Option<u32> {
        let asked = std::mem::replace(&mut self.page, page);
        let first = self.shown.as_ref()?.first;
        if window_of(page) == first {
            self.visible = page;
            return None;
        }
        (asked != page).then(|| window_of(page))
    }

    fn draw_page(&mut self, ui: &mut egui::Ui, texts: &'static Catalog) {
        let Some(Window { first, pages }) = &self.shown else {
            return;
        };
        let Some(page) = pages.pages.iter().find(|page| page.index == self.visible) else {
            return;
        };
        let Some(slot) = self.visible.checked_sub(*first) else {
            return;
        };
        let slot = slot as usize;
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
            let name = format!("templates-preview-{}", self.visible);
            ui.ctx()
                .load_texture(name, image, egui::TextureOptions::LINEAR)
        });
        let count = pages.page_count.to_string();
        let number = self.visible.to_string();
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

/// A reply with no pages, or with pages outside the range asked for, is a
/// failure and never a blank success. A range that begins after the last page
/// of a document that became shorter rightly has no raster.
fn usable(request: &PreviewRequest, pages: PreviewPages) -> Result<PreviewPages, Failure> {
    let range = request.first_page..=request.last_page;
    let inside = pages.pages.iter().all(|page| range.contains(&page.index));
    let blank = pages.pages.is_empty() && request.first_page <= pages.page_count;
    if pages.page_count == 0 || !inside || blank {
        return Err(Failure::Backend(BackendError::RenderFailed));
    }
    Ok(pages)
}
