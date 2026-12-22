//! What the rates module has loaded and is typing. A rate reaches the catalogue
//! only by the confirmation of the plan shown for the entries as they are.

use wl_backend_api::input::{ForLanguage, RegionalFormat, format_decimal};
use wl_backend_api::{
    BackendError, ColumnId, ExchangeRateId, ExchangeRateView, Execution, FieldError, FieldId,
    FieldReason, Language, NewExchangeRate, Page, RateQuery,
};

use super::worker::{Reply, Request, Write};
use crate::features::Context;
use crate::features::handoff::Handoff;
use crate::forms::flow::{Answer, Dated, Flow, outdated, refused, shown_date};
use crate::forms::input::Input;
use crate::forms::key::new_key;
use crate::messages::Failure;
use crate::widgets::grid::layout::ColumnDef;
use crate::widgets::grid::{GridCore, SelectionMode};
use crate::widgets::paged::PagedList;
use crate::widgets::state::Panel;
use crate::worker::{Command, RequestTag};

const LIST: &str = "rates_list";
const TODAY: &str = "rates_today";
const WRITE: &str = "rates_write";

/// The entries of one rate as typed.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Entries {
    pub currency: String,
    pub rate: String,
    pub on: String,
    pub note: String,
}

impl Dated for Entries {
    fn on_mut(&mut self) -> &mut String {
        &mut self.on
    }
}

/// What a commit of the form does.
pub enum Target {
    Add(wl_backend_api::IdempotencyKey),
    Supersede { id: ExchangeRateId, revision: i64 },
}

pub struct Editor {
    pub flow: Flow<Entries>,
    pub target: Target,
}

#[derive(Debug, Clone, Copy)]
pub enum Intent {
    Filter,
    Select(ExchangeRateId),
    ClearFilter,
    Retry,
    New,
    Supersede(ExchangeRateId),
    /// A dry run, or with `true` the confirmation of the plan shown.
    Send(bool),
    /// The C53 answer: keep the draft or drop it.
    Keep,
    Reload,
    Cancel,
}

/// The columns of the V95 grid: id, narrowest and default width.
pub const COLUMNS: [(&str, u16, u16); 5] = [
    ("source", 104, 120),
    ("target", 104, 120),
    ("rate", 112, 136),
    ("date", 120, 144),
    ("status", 116, 128),
];

fn grid() -> GridCore<ExchangeRateId> {
    let columns = COLUMNS.map(|(id, min_width, default_width)| ColumnDef {
        id: ColumnId::new(id).expect("a lowercase column id"),
        min_width,
        default_width,
    });
    GridCore::new(columns.to_vec(), SelectionMode::Single).expect("the rate columns fit the grid")
}

pub struct Model {
    pub list: PagedList<ExchangeRateView>,
    /// The currency typed in the filter and the one asked for.
    pub filter: String,
    asked: Option<String>,
    /// Selection and cursor by rate id; the rows stay in `list`.
    pub grid: GridCore<ExchangeRateId>,
    pub editor: Option<Editor>,
    language: Language,
}

impl Default for Model {
    fn default() -> Self {
        Self {
            list: PagedList::default(),
            filter: String::new(),
            asked: None,
            grid: grid(),
            editor: None,
            language: Language::default(),
        }
    }
}

/// A code as the backend names it.
fn code(text: &str) -> String {
    text.trim().to_uppercase()
}

impl Model {
    /// A stale tag must change nothing.
    pub fn apply(&mut self, tag: RequestTag, result: Result<Reply, Failure>) {
        // A reply of the wrong kind is a failure of the worker, never data.
        let wrong = Failure::BackendUnavailable;
        match tag.view {
            LIST => {
                let result = result.and_then(|reply| match reply {
                    Reply::Rates(rows) => Ok(Page {
                        rows,
                        next: None,
                        total: None,
                    }),
                    _ => Err(wrong),
                });
                if self.list.accept(tag, result) {
                    self.keep_loaded();
                    self.follow_target();
                }
            }
            TODAY => {
                let result = result.and_then(|reply| match reply {
                    Reply::Today(today) => Ok(today),
                    _ => Err(wrong),
                });
                if let Some(editor) = &mut self.editor {
                    editor.flow.date_today(tag, result, self.language);
                }
            }
            WRITE => self.apply_write(tag, result),
            _ => {}
        }
    }

    fn apply_write(&mut self, tag: RequestTag, result: Result<Reply, Failure>) {
        let Some(editor) = &mut self.editor else {
            return;
        };
        let result = result.and_then(|reply| match reply {
            Reply::Planned(plan) => Ok(Some(plan)),
            Reply::Saved => Ok(None),
            _ => Err(Failure::BackendUnavailable),
        });
        match editor.flow.answer(tag, result) {
            Some(Answer::Saved) => {
                self.editor = None;
                self.reload();
            }
            Some(Answer::Planned(_)) => {}
            // What the plan was made of is read again.
            None => {
                if matches!(
                    editor.flow.failure,
                    Some(Failure::Backend(
                        BackendError::PlanStale | BackendError::Conflict
                    ))
                ) {
                    outdated(&mut editor.flow);
                    self.reload();
                }
            }
        }
    }

    /// A page arrived: the selection keeps only the rates still listed.
    fn keep_loaded(&mut self) {
        if self.list.failure().is_none() && self.list.panel() != Some(Panel::Loading) {
            let ids: Vec<_> = self.list.rows().iter().map(|row| row.id).collect();
            self.grid.loaded(&ids, self.list.total());
        }
    }

    /// The row being replaced is taken at the revision now listed.
    fn follow_target(&mut self) {
        if let Some(Editor {
            target: Target::Supersede { id, revision },
            ..
        }) = &mut self.editor
            && let Some(row) = self.list.rows().iter().find(|row| row.id == *id)
        {
            *revision = row.revision;
        }
    }

    pub fn reload(&mut self) {
        self.list.invalidate();
    }

    /// Whether another listed rate replaced this one. The whole filtered
    /// catalogue is read, and a replacement keeps the currency.
    pub fn is_superseded(&self, id: ExchangeRateId) -> bool {
        self.list
            .rows()
            .iter()
            .any(|row| row.superseded == Some(id))
    }

    /// The selected rate, if it can be replaced: listed and current.
    pub fn replaceable(&self) -> Option<ExchangeRateId> {
        let selection = self.grid.selection();
        let row = self
            .list
            .rows()
            .iter()
            .find(|r| selection.contains(&r.id))?;
        (!self.is_superseded(row.id)).then_some(row.id)
    }

    /// The list, or an editor still being typed, offers New.
    pub fn offers_new(&self) -> bool {
        let idle = |editor: &Editor| !editor.flow.is_committing() && editor.flow.plan().is_none();
        self.editor.as_ref().is_none_or(idle)
    }

    /// What `Feature::receive` does here.
    pub fn accept(&mut self, handoff: Handoff) {
        match handoff {
            Handoff::New => self.start_new(),
            _ => debug_assert!(false, "unexpected hand-off for rates"),
        }
    }

    fn start_new(&mut self) {
        self.editor = Some(Editor {
            flow: Flow::default(),
            target: Target::Add(new_key()),
        });
    }

    /// Sends what the view is missing.
    pub fn load(&mut self, cx: &mut Context) {
        self.language = cx.language;
        if self.list.needs_load() {
            let tag = self.list.refresh(cx.tags, LIST, self.asked.is_some());
            let query = RateQuery {
                currency: self.asked.clone(),
            };
            cx.send(Command::Rates(tag, Request::List(query)));
        }
        if let Some(editor) = &mut self.editor
            && editor.flow.entries.on.is_empty()
            && editor.flow.today.needs_load()
        {
            let tag = editor.flow.today.begin(cx.tags, TODAY);
            cx.send(Command::Rates(tag, Request::Today));
        }
    }

    pub fn act(&mut self, intent: Intent, cx: &mut Context) {
        match intent {
            Intent::Filter => {
                self.asked = Some(code(&self.filter)).filter(|code| !code.is_empty());
                self.reload();
            }
            Intent::Select(id) => {
                // A Single list refuses nothing.
                let _ = self.grid.select(id);
                self.grid.set_cursor(Some(id));
            }
            Intent::ClearFilter => {
                self.filter.clear();
                self.asked = None;
                self.reload();
            }
            Intent::Retry => self.reload(),
            Intent::New => self.start_new(),
            Intent::Supersede(id) => self.supersede(id),
            Intent::Send(confirm) => self.send(confirm, cx),
            Intent::Keep | Intent::Reload => {
                if matches!(intent, Intent::Reload) {
                    self.editor = None;
                } else if let Some(editor) = &mut self.editor {
                    editor.flow.stale = false;
                }
            }
            Intent::Cancel => cx.leave_editor(),
        }
    }

    fn supersede(&mut self, id: ExchangeRateId) {
        let Some(row) = self.list.rows().iter().find(|row| row.id == id) else {
            return;
        };
        let shown = shown_rate(&row.rate, self.language);
        self.editor = Some(Editor {
            flow: Flow::prefilled(Entries {
                currency: row.currency.clone(),
                rate: shown,
                on: shown_date(row.rate_on, self.language),
                note: row.note.clone().unwrap_or_default(),
            }),
            target: Target::Supersede {
                id: row.id,
                revision: row.revision,
            },
        });
    }

    fn send(&mut self, confirm: bool, cx: &mut Context) {
        let language = self.language;
        let Some(editor) = &mut self.editor else {
            return;
        };
        let Some(execution) = editor.flow.execution(confirm) else {
            return;
        };
        match new_rate(&editor.flow.entries, language) {
            Ok(rate) => {
                let tag = cx.tags.next(WRITE);
                editor.flow.sent(tag, confirm);
                let write = match &editor.target {
                    Target::Add(key) => Write::Add(rate, key.clone()),
                    &Target::Supersede { id, revision } => Write::Supersede(id, revision, rate),
                };
                send(cx, tag, write, execution);
            }
            Err(errors) => editor.flow.unreadable(errors),
        }
    }
}

fn send(cx: &mut Context, tag: RequestTag, write: Write, execution: Execution) {
    cx.send(Command::Rates(tag, Request::Write { write, execution }));
}

/// The request, or why the entries cannot be read. Whether the rate is
/// positive is the backend's to say.
fn new_rate(entries: &Entries, language: Language) -> Result<NewExchangeRate, Vec<FieldError>> {
    let mut input = Input::new(language);
    let rate = input.decimal(FieldId::RateValue, &entries.rate);
    let on = input.date(FieldId::RateOn, &entries.on);
    let currency = code(&entries.currency);
    let note = Some(entries.note.clone()).filter(|note| !note.trim().is_empty());
    let unread = input.finish(()).err().unwrap_or_default();
    let blank = [
        (FieldId::RateCurrency, currency.is_empty()),
        (FieldId::RateValue, entries.rate.trim().is_empty()),
        (FieldId::RateOn, entries.on.trim().is_empty()),
    ];
    match (rate, on) {
        (Some(rate), Some(rate_on)) if !currency.is_empty() => Ok(NewExchangeRate {
            currency,
            rate,
            rate_on,
            note,
        }),
        _ => Err(blank
            .into_iter()
            .filter(|(_, missing)| *missing)
            .map(|(field, _)| refused(field, FieldReason::Required))
            .chain(unread)
            .collect()),
    }
}

/// A rate as the language writes it. Text that is not a decimal is shown as it
/// came.
pub fn shown_rate(rate: &str, language: Language) -> String {
    let format = RegionalFormat::for_language(language);
    format_decimal(format, rate).unwrap_or_else(|_| rate.to_owned())
}
