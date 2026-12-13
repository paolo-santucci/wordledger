//! What a view has asked for and received. A reply counts only for the latest
//! request, and a failure is never shown as an empty result.

use wl_backend_api::{Cursor, Page};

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
                self.loaded = true;
            }
            Err(failure) => self.failure = Some(failure),
        }
        true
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
