//! The preview of a draft (V29): the page asked for, the last valid page when
//! a render fails, and the replies of requests that were superseded dropped.
//! The preview thread renders; this holds what the view shows.

use eframe::egui;
use wl_backend_api::{
    BackendError, DocumentType, Language, PreviewPages, PreviewRequest, PreviewSource, RasterPage,
    RecordRef, TemplateVersionId,
};

use super::options::TemplateChoice;
use crate::features::Context;
use crate::messages::Failure;
use crate::preview_thread::{Expected, PageCache};
use crate::widgets::paged::Remote;
use crate::worker::{Command, RequestTag};

pub const VIEW: &str = "documents_preview";
pub const CHOICES: &str = "documents_choices";

/// The zoom steps in percent, each with the scale the renderer takes
/// (0.25 to 2).
const ZOOMS: [(u32, &str); 7] = [
    (25, "0.25"),
    (50, "0.5"),
    (75, "0.75"),
    (100, "1"),
    (125, "1.25"),
    (150, "1.5"),
    (200, "2"),
];

const NORMAL: usize = 3;

/// Pages are counted from 1, as the preview contract does.
const FIRST_PAGE: u32 = 1;

/// The last page that rendered.
pub struct Shown {
    pub pages: PreviewPages,
    /// The reply it came with, which names its textures.
    pub generation: u64,
    /// The page of `pages` that was asked for and is drawn, counted from 1. It
    /// is the label of the page while a later page is pending or has failed.
    pub number: u32,
}

pub struct Preview {
    pub record: RecordRef,
    pub doc_type: DocumentType,
    pub language: Language,
    pub template: Option<TemplateVersionId>,
    /// The page wanted, counted from 1. `shown` may still hold another.
    pub page: u32,
    /// The page of the request in flight, counted from 1.
    asked: u32,
    /// The pages of the draft at the last valid reply; 0 before any.
    count: u32,
    zoom: usize,
    pub choices: Remote<Vec<TemplateChoice>>,
    expected: Expected,
    /// The request has to be sent again.
    due: bool,
    generation: u64,
    pub shown: Option<Shown>,
    /// A newer request failed, so `shown` is not what the draft is now.
    pub stale: bool,
    pub failure: Option<Failure>,
    pub textures: PageCache<(u64, u32), egui::TextureHandle>,
}

impl Preview {
    pub fn new(record: RecordRef, doc_type: DocumentType, language: Language) -> Self {
        Self {
            record,
            doc_type,
            language,
            template: None,
            page: FIRST_PAGE,
            asked: FIRST_PAGE,
            count: 0,
            zoom: NORMAL,
            choices: Remote::default(),
            expected: Expected::default(),
            due: true,
            generation: 0,
            shown: None,
            stale: false,
            failure: None,
            textures: PageCache::default(),
        }
    }

    /// The pages of the draft as far as known, at least 1.
    pub fn page_count(&self) -> u32 {
        self.count.max(FIRST_PAGE)
    }

    pub fn zoom_percent(&self) -> u32 {
        ZOOMS[self.zoom].0
    }

    fn request(&self) -> PreviewRequest {
        PreviewRequest {
            source: PreviewSource::Record(self.record.clone()),
            doc_type: Some(self.doc_type),
            period: None,
            template: self.template,
            params: None,
            language: self.language,
            first_page: self.page,
            last_page: self.page,
            pixels_per_pt: ZOOMS[self.zoom].1.to_owned(),
        }
    }

    /// Sends the request that is due, once.
    pub fn send(&mut self, cx: &mut Context) {
        if !std::mem::take(&mut self.due) {
            return;
        }
        let tag = cx.tags.next(VIEW);
        self.expected.ask(tag);
        self.asked = self.page;
        cx.send(Command::Preview(tag, Box::new(self.request())));
    }

    pub fn is_waiting(&self) -> bool {
        self.expected.is_waiting()
    }

    /// Asks again, as at the first time.
    pub fn retry(&mut self) {
        self.due = true;
    }

    pub fn set_language(&mut self, language: Language) {
        if self.language != language {
            self.language = language;
            self.page = FIRST_PAGE;
            self.due = true;
        }
    }

    pub fn set_template(&mut self, template: Option<TemplateVersionId>) {
        if self.template != template {
            self.template = template;
            self.page = FIRST_PAGE;
            self.due = true;
        }
    }

    pub fn zoom_in(&mut self) {
        self.zoom_to((self.zoom + 1).min(ZOOMS.len() - 1));
    }

    pub fn zoom_out(&mut self) {
        self.zoom_to(self.zoom.saturating_sub(1));
    }

    /// Fits the page shown to `available` points, when one is shown.
    pub fn fit_page(&mut self, available: f32) {
        let raster = self.shown.as_ref().and_then(|shown| {
            let number = shown.number;
            shown.pages.pages.iter().find(|page| page.index == number)
        });
        let Some(raster) = raster else {
            return;
        };
        let scale: f32 = ZOOMS[self.zoom].1.parse().unwrap_or(1.0);
        self.fit(raster.width as f32 / scale, available);
    }

    /// The largest step at which a page of `page_width_pt` fits `available` points.
    pub fn fit(&mut self, page_width_pt: f32, available: f32) {
        if page_width_pt <= 0.0 {
            return;
        }
        let fits =
            |(percent, _): &(u32, &str)| page_width_pt * *percent as f32 / 100.0 <= available;
        let step = ZOOMS.iter().rposition(fits).unwrap_or(0);
        self.zoom_to(step);
    }

    fn zoom_to(&mut self, step: usize) {
        if step != self.zoom {
            self.zoom = step;
            self.due = true;
        }
    }

    pub fn go_to(&mut self, page: u32) {
        let page = page.clamp(FIRST_PAGE, self.page_count());
        if page != self.page {
            self.page = page;
            self.due = true;
        }
    }

    /// The reply of the preview thread. Only the request asked last counts.
    pub fn apply(&mut self, tag: RequestTag, result: Result<PreviewPages, Failure>) {
        if !self.expected.accept(tag) {
            return;
        }
        match result {
            Ok(pages) => self.receive(pages),
            Err(failure) => self.fail(failure),
        }
    }

    /// The last valid page stays, marked as out of date.
    fn fail(&mut self, failure: Failure) {
        self.stale = self.shown.is_some();
        self.failure = Some(failure);
    }

    fn receive(&mut self, pages: PreviewPages) {
        let count = pages.page_count;
        if count == 0 {
            return self.fail(Failure::Backend(BackendError::RenderFailed));
        }
        self.count = count;
        self.page = self.page.min(count);
        if self.asked > count {
            // The draft is shorter than the page asked for: ask for the last one.
            self.due = true;
            self.stale = self.shown.is_some();
            self.failure = None;
            return;
        }
        let asked = self.asked;
        let is_asked = |raster: &RasterPage| raster.index == asked;
        if pages.pages.is_empty() || !pages.pages.iter().all(is_asked) {
            return self.fail(Failure::Backend(BackendError::RenderFailed));
        }
        self.generation += 1;
        self.textures.clear();
        self.shown = Some(Shown {
            pages,
            generation: self.generation,
            number: asked,
        });
        self.stale = false;
        self.failure = None;
    }

    /// A new dataset: what was rendered may not be what the draft is now.
    pub fn invalidate(&mut self) {
        self.choices.invalidate();
        self.stale = self.shown.is_some();
        self.due = true;
    }
}
