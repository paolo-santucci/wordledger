//! What a view has asked for and received. A reply counts only for the latest
//! request, and a failure is never shown as an empty result.

use wl_backend_api::{BackendError, Cursor, Page};

use super::state::Panel;
use crate::messages::Failure;
pub use crate::worker::{RequestTag, Tags};

/// One record or value read from the backend.
pub struct Remote<T> {
    pending: Option<RequestTag>,
    reply: Option<Result<T, Failure>>,
}

impl<T> Default for Remote<T> {
    fn default() -> Self {
        Self {
            pending: None,
            reply: None,
        }
    }
}

impl<T> Remote<T> {
    /// The tag to send with the request.
    pub fn begin(&mut self, tags: &mut Tags, view: &'static str) -> RequestTag {
        let tag = tags.next(view);
        self.pending = Some(tag);
        self.reply = None;
        tag
    }

    /// `false` for a stale reply, which changes nothing.
    pub fn accept(&mut self, tag: RequestTag, result: Result<T, Failure>) -> bool {
        if self.pending != Some(tag) {
            return false;
        }
        self.pending = None;
        self.reply = Some(result);
        true
    }

    pub fn value(&self) -> Option<&T> {
        self.reply.as_ref()?.as_ref().ok()
    }

    pub fn failure(&self) -> Option<Failure> {
        self.reply.as_ref()?.as_ref().err().copied()
    }

    pub fn is_loading(&self) -> bool {
        self.pending.is_some()
    }

    pub fn needs_load(&self) -> bool {
        self.pending.is_none() && self.reply.is_none()
    }

    pub fn invalidate(&mut self) {
        *self = Self::default();
    }
}

/// The pages of one list received so far.
pub struct PagedList<T> {
    rows: Vec<T>,
    next: Option<Cursor>,
    loaded: bool,
    filtered: bool,
    /// What the backend counted for the whole query, when it counts.
    total: Option<u64>,
    /// The cursor no longer fits the query: the list starts over at page 1.
    restart: bool,
    pending: Option<RequestTag>,
    failure: Option<Failure>,
}

impl<T> Default for PagedList<T> {
    fn default() -> Self {
        Self {
            rows: Vec::new(),
            next: None,
            loaded: false,
            filtered: false,
            total: None,
            restart: false,
            pending: None,
            failure: None,
        }
    }
}

impl<T> PagedList<T> {
    /// Asks for the first page. `filtered` says whether a search or a filter
    /// narrows the list, which decides how an empty result reads.
    pub fn refresh(&mut self, tags: &mut Tags, view: &'static str, filtered: bool) -> RequestTag {
        *self = Self::default();
        self.filtered = filtered;
        let tag = tags.next(view);
        self.pending = Some(tag);
        tag
    }

    /// Asks for the following page, unless there is none or one is on its way.
    pub fn more(&mut self, tags: &mut Tags, view: &'static str) -> Option<(RequestTag, Cursor)> {
        if self.pending.is_some() {
            return None;
        }
        let cursor = self.next.clone()?;
        let tag = tags.next(view);
        self.pending = Some(tag);
        self.failure = None;
        Some((tag, cursor))
    }

    /// `false` for a stale reply, which changes nothing.
    pub fn accept(&mut self, tag: RequestTag, result: Result<Page<T>, Failure>) -> bool {
        if self.pending != Some(tag) {
            return false;
        }
        self.pending = None;
        match result {
            Ok(page) => {
                self.rows.extend(page.rows);
                self.next = page.next;
                self.total = page.total;
                self.loaded = true;
            }
            Err(Failure::Backend(BackendError::CursorMismatch)) => self.abandon_pages(),
            Err(failure) => self.failure = Some(failure),
        }
        true
    }

    /// Pages of one query are never mixed with the rows of another: the rows
    /// go, and [`Self::restart`] asks for page 1 of the current query.
    fn abandon_pages(&mut self) {
        self.rows.clear();
        self.next = None;
        self.total = None;
        self.loaded = false;
        self.failure = None;
        self.restart = true;
    }

    /// Starts over at page 1 after a CURSOR_MISMATCH; `None` when none is due.
    #[cfg(test)]
    pub fn restart(&mut self, tags: &mut Tags, view: &'static str) -> Option<RequestTag> {
        if !self.restart {
            return None;
        }
        let filtered = self.filtered;
        Some(self.refresh(tags, view, filtered))
    }

    pub fn total(&self) -> Option<u64> {
        self.total
    }

    pub fn rows(&self) -> &[T] {
        &self.rows
    }

    pub fn has_more(&self) -> bool {
        self.next.is_some()
    }

    pub fn failure(&self) -> Option<Failure> {
        self.failure
    }

    /// What to show in place of the rows. `None` while there are rows.
    pub fn panel(&self) -> Option<Panel> {
        if !self.rows.is_empty() {
            return None;
        }
        Some(match self.failure {
            Some(failure) => Panel::Error(failure),
            None if !self.loaded => Panel::Loading,
            None if self.filtered => Panel::NoMatches,
            None => Panel::NoData,
        })
    }

    pub fn needs_load(&self) -> bool {
        !self.loaded && self.pending.is_none() && self.failure.is_none()
    }

    /// Drops the pages; a reply still on its way is then stale.
    pub fn invalidate(&mut self) {
        *self = Self::default();
    }
}
