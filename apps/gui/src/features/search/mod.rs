//! The global search (FR-32, V39, C23): the entry in the shell, the results
//! grouped by kind, and the way from a hit to its record.
//!
//! The text goes to the backend as typed; this module never builds a query. A
//! query is sent once the typing has been quiet for [`DEBOUNCE`], and only the
//! answer to the latest query is kept (C23). The shell draws the entry and the
//! results list (`shell/search_box.rs`); the page of the route shows the same
//! list. A hit is opened, or a grid is filled, through [`open`].
// <!-- CANON GAP: C23 reserves Ctrl+F for the local search and Ctrl+Shift+F for
// the global one; the task also asks for Ctrl+K, so both open the global entry. -->

pub mod open;
#[cfg(test)]
mod search_tests;
pub mod view;
pub mod worker;

use std::time::Duration;

use eframe::egui;
use wl_backend_api::{BackendError, SearchHit, SearchKind, SearchQuery, SearchResults, SearchText};

use crate::features::{Context, Feature};
use crate::messages::Failure;
use crate::worker::{Command, RequestTag};

/// How long the typing is quiet before a query is sent (C23, 250 ms), in the
/// seconds of the egui clock.
pub const DEBOUNCE: f64 = 0.25;
/// What C23 lets the entry take; the backend refuses more.
pub const ENTRY_LIMIT: usize = 256;

const VIEW: &str = "search";

/// What the owner chose in the results; the shell carries it out, since it
/// reaches the other modules and the guard.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Ask {
    /// Open the record of a hit.
    Open { hit: SearchHit, text: String },
    /// Open the grid of the module of `kind` with the text of the query.
    Grid { kind: SearchKind, text: String },
}

/// What the results show.
#[derive(Debug, Default)]
pub enum State {
    /// Nothing typed, or what was read is dropped.
    #[default]
    Idle,
    Searching,
    Found(SearchResults),
    Failed(Failure),
}

#[derive(Default)]
pub struct Model {
    /// The entry; the shell binds it to the text field.
    pub text: String,
    /// The results list is shown under the entry.
    pub open: bool,
    state: State,
    /// The text of the latest query sent.
    searched: String,
    /// When the text last changed, in the clock of egui.
    edited: Option<f64>,
    /// The query whose answer is awaited; any other answer is stale.
    pending: Option<RequestTag>,
    /// The index is being rebuilt: the next completion sends the query again.
    awaiting_rebuild: bool,
    retry: bool,
    ask: Option<Ask>,
}

impl Model {
    pub fn state(&self) -> &State {
        &self.state
    }

    /// The text of the query the results answer.
    pub fn searched(&self) -> &str {
        &self.searched
    }

    /// Whether an answer is on its way.
    pub fn is_searching(&self) -> bool {
        self.pending.is_some()
    }

    /// The text changed at `now`: the query waits for the typing to stop.
    pub fn edit(&mut self, now: f64) {
        self.open = true;
        self.awaiting_rebuild = false;
        if self.text.trim().is_empty() {
            self.reset();
        } else {
            self.edited = Some(now);
        }
    }

    /// Enter: the query is sent at once.
    pub fn submit(&mut self) {
        self.open = true;
        if !self.text.trim().is_empty() {
            self.edited = Some(f64::NEG_INFINITY);
        }
    }

    pub fn clear(&mut self) {
        self.text.clear();
        self.reset();
    }

    /// Shows the list again, reading it again if it was dropped.
    pub fn reopen(&mut self) {
        self.open = true;
        let dropped = matches!(self.state, State::Idle);
        if dropped && self.pending.is_none() && !self.text.trim().is_empty() {
            self.retry = true;
        }
    }

    pub fn close(&mut self) {
        self.open = false;
    }

    /// The Retry of an error: the same text, once more.
    pub fn retry_now(&mut self) {
        self.retry = true;
    }

    pub fn ask(&mut self, ask: Ask) {
        self.ask = Some(ask);
    }

    pub fn take_ask(&mut self) -> Option<Ask> {
        self.ask.take()
    }

    fn reset(&mut self) {
        self.state = State::Idle;
        self.edited = None;
        self.pending = None;
        self.retry = false;
    }

    /// Sends the query once the debounce is over. Returns how long to wait
    /// for it when it is not.
    pub fn tick(&mut self, now: f64, cx: &mut Context) -> Option<Duration> {
        if self.retry {
            self.send(cx);
            return None;
        }
        let wait = self.edited? + DEBOUNCE - now;
        if wait <= 0.0 {
            self.send(cx);
            return None;
        }
        Some(Duration::from_secs_f64(wait))
    }

    fn send(&mut self, cx: &mut Context) {
        self.edited = None;
        self.retry = false;
        self.pending = None;
        let text = self.text.trim().to_owned();
        if text.is_empty() {
            self.state = State::Idle;
            return;
        }
        let text = match SearchText::new(&text) {
            Ok(text) => text,
            Err(error) => {
                self.state = State::Failed(Failure::from(error));
                return;
            }
        };
        let tag = cx.tags.next(VIEW);
        self.pending = Some(tag);
        self.searched = text.as_str().to_owned();
        // Rows already shown stay while the new ones are on their way (C48).
        if !matches!(self.state, State::Found(_)) {
            self.state = State::Searching;
        }
        let query = SearchQuery {
            text,
            kinds: Vec::new(),
            include_archived: false,
            limit: None,
        };
        cx.send(Command::Search(tag, worker::Request::Search(query)));
    }

    /// Applies the answer of a query. The answer of any but the latest is
    /// dropped (C23).
    pub fn apply(&mut self, tag: RequestTag, reply: Result<worker::Reply, Failure>) {
        if self.pending != Some(tag) {
            return;
        }
        self.pending = None;
        self.awaiting_rebuild = false;
        self.state = match reply {
            Ok(worker::Reply::Results(results)) => State::Found(results),
            Err(failure) => {
                self.awaiting_rebuild =
                    failure == Failure::Backend(BackendError::SearchIndexRebuilding);
                State::Failed(failure)
            }
        };
    }
}

impl Feature for Model {
    fn show(&mut self, ui: &mut egui::Ui, cx: &mut Context) {
        ui.heading(cx.texts.tr("search.title"));
        view::results(ui, self, cx.texts);
    }

    /// The index was rebuilt or a record changed: what was read is dropped.
    /// A query that failed for the rebuild is sent once more; a list the
    /// owner is looking at is read again.
    fn invalidate(&mut self) {
        self.pending = None;
        let wanted = self.awaiting_rebuild || (self.open && !self.text.trim().is_empty());
        self.awaiting_rebuild = false;
        if wanted {
            self.retry = true;
        } else {
            self.state = State::Idle;
        }
    }
}
