//! What the dashboard has loaded and decided. Every figure is the backend's and
//! no figure is computed here: a card keeps its currencies apart. A reply counts
//! only for the latest request of its kind.

use wl_backend_api::{DashboardView, SavedView, ViewId, Widget, WidgetId};

use super::intent::{Intent, Step};
use super::worker::{Reply, Request};
use crate::features::Context;
use crate::messages::Failure;
use crate::shell::Route;
use crate::widgets::paged::Remote;
use crate::worker::{Command, RequestTag};

const FIGURES: &str = "dashboard_figures";
const LAYOUT: &str = "dashboard_layout";
const WRITE: &str = "dashboard_write";

/// The code of a card: its identifier in a saved order, the tag of the backend's JSON.
pub fn code(widget: &Widget) -> &'static str {
    match widget {
        Widget::OpenJobs { .. } => "open_jobs",
        Widget::DueThisWeek { .. } => "due_this_week",
        Widget::OverdueInvoices { .. } => "overdue_invoices",
        Widget::Outstanding { .. } => "outstanding",
        Widget::RevenueThisYear { .. } => "revenue_this_year",
        Widget::UpcomingReminders { .. } => "upcoming_reminders",
    }
}

/// The cards in the saved order: the listed ones first, then the rest in the
/// backend's order. An id that names no card is ignored.
pub fn arranged<'a>(widgets: &'a [Widget], saved: &[WidgetId]) -> Vec<&'a Widget> {
    let mut rest: Vec<&Widget> = widgets.iter().collect();
    let mut shown = Vec::with_capacity(rest.len());
    for id in saved {
        if let Some(at) = rest.iter().position(|widget| code(widget) == id.as_str()) {
            shown.push(rest.remove(at));
        }
    }
    shown.extend(rest);
    shown
}

/// A dataset with nothing to show: no count, no amount and no reminder.
pub fn is_empty(view: &DashboardView) -> bool {
    view.widgets.iter().all(|widget| match widget {
        Widget::OpenJobs { count }
        | Widget::DueThisWeek { count }
        | Widget::OverdueInvoices { count } => *count == 0,
        Widget::Outstanding { totals } | Widget::RevenueThisYear { totals } => totals.is_empty(),
        Widget::UpcomingReminders { reminders } => reminders.is_empty(),
    })
}

#[derive(Default)]
pub struct Model {
    figures: Remote<Box<DashboardView>>,
    /// The dashboard views the backend holds; `None` until they are read.
    layout: Option<Vec<SavedView>>,
    reading_layout: Option<RequestTag>,
    writing: Option<RequestTag>,
    /// Why the saved order could not be read or written.
    notice: Option<Failure>,
    arranging: bool,
}

impl Model {
    /// A stale tag must change nothing.
    pub fn apply(&mut self, tag: RequestTag, result: Result<Reply, Failure>) {
        match tag.view {
            FIGURES => {
                let result = result.and_then(|reply| match reply {
                    Reply::Dashboard(view) => Ok(view),
                    Reply::Layout(_) => Err(Failure::BackendUnavailable),
                });
                self.figures.accept(tag, result);
            }
            LAYOUT if self.reading_layout == Some(tag) => {
                self.reading_layout = None;
                self.layout = Some(match result {
                    Ok(Reply::Layout(views)) => views,
                    Ok(Reply::Dashboard(_)) => self.fail(Failure::BackendUnavailable),
                    Err(failure) => self.fail(failure),
                });
            }
            WRITE if self.writing == Some(tag) => self.apply_write(result),
            _ => {}
        }
    }

    /// An order that cannot be read leaves the backend's own order and says why.
    fn fail(&mut self, failure: Failure) -> Vec<SavedView> {
        self.notice = Some(failure);
        Vec::new()
    }

    /// The order is the backend's once it confirms; a refusal reads it again.
    fn apply_write(&mut self, result: Result<Reply, Failure>) {
        self.writing = None;
        match result {
            Ok(Reply::Layout(views)) => {
                self.layout = Some(views);
                self.notice = None;
            }
            Ok(Reply::Dashboard(_)) => self.refuse(Failure::BackendUnavailable),
            Err(failure) => self.refuse(failure),
        }
    }

    fn refuse(&mut self, failure: Failure) {
        self.notice = Some(failure);
        self.layout = None;
    }

    /// A new activation epoch: nothing in flight or kept is of this dataset.
    pub fn invalidate(&mut self) {
        *self = Self::default();
    }

    pub fn view(&self) -> Option<&DashboardView> {
        self.figures.value().map(|view| &**view)
    }

    pub fn failure(&self) -> Option<Failure> {
        self.figures.failure()
    }

    pub fn notice(&self) -> Option<Failure> {
        self.notice
    }

    pub fn is_arranging(&self) -> bool {
        self.arranging
    }

    pub fn is_saving(&self) -> bool {
        self.writing.is_some()
    }

    /// Whether a saved order exists to reset.
    pub fn has_saved_order(&self) -> bool {
        self.saved().is_some()
    }

    fn saved(&self) -> Option<&SavedView> {
        self.layout.as_ref()?.first()
    }

    /// The cards in the order they are shown.
    pub fn cards(&self) -> Vec<&Widget> {
        let saved = self
            .saved()
            .map_or(&[][..], |view| &view.definition.widgets[..]);
        self.view()
            .map_or_else(Vec::new, |view| arranged(&view.widgets, saved))
    }

    /// The identifiers of the cards in the order they are shown.
    pub fn order(&self) -> Vec<WidgetId> {
        self.cards()
            .into_iter()
            .filter_map(|widget| WidgetId::new(code(widget)))
            .collect()
    }

    /// Sends what the view is missing.
    pub fn load(&mut self, cx: &mut Context) {
        if self.figures.needs_load() {
            let tag = self.figures.begin(cx.tags, FIGURES);
            cx.send(Command::Dashboard(tag, Request::Load));
        }
        if self.layout.is_none() && self.reading_layout.is_none() {
            let tag = cx.tags.next(LAYOUT);
            self.reading_layout = Some(tag);
            cx.send(Command::Dashboard(tag, Request::Layout));
        }
    }

    pub fn act(&mut self, intent: Intent, cx: &mut Context) {
        match intent {
            Intent::Arrange(on) => {
                self.arranging = on;
                self.notice = None;
            }
            Intent::Move(index, step) => self.shift(index, step, cx),
            Intent::Reset => self.reset(cx),
            Intent::Retry => self.figures.invalidate(),
            Intent::OpenJobs => cx.navigate(Route::Jobs),
        }
    }

    /// Sends the whole order with the card moved, one write at a time.
    fn shift(&mut self, index: usize, step: Step, cx: &mut Context) {
        let mut widgets = self.order();
        let other = match step {
            Step::Earlier => index.checked_sub(1),
            Step::Later => index.checked_add(1),
        };
        let Some(other) = other.filter(|other| index < widgets.len() && *other < widgets.len())
        else {
            return;
        };
        if self.writing.is_some() {
            return;
        }
        widgets.swap(index, other);
        let existing = self.saved().map(|view| (view.id, view.revision));
        self.write(Request::Save { existing, widgets }, cx);
    }

    fn reset(&mut self, cx: &mut Context) {
        let Some(view) = self.saved() else {
            return;
        };
        let (id, revision): (ViewId, i64) = (view.id, view.revision);
        if self.writing.is_none() {
            self.write(Request::Reset { id, revision }, cx);
        }
    }

    fn write(&mut self, request: Request, cx: &mut Context) {
        let tag = cx.tags.next(WRITE);
        self.writing = Some(tag);
        cx.send(Command::Dashboard(tag, request));
    }
}
