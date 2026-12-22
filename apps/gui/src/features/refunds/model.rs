//! What the refunds module has loaded. Views return intents; the model turns
//! them into tagged requests and applies only the latest replies.

use wl_backend_api::{
    Amount, BackendError, ClientId, ColumnId, CreditNoteId, CreditNoteRow, DocumentTarget, FieldId,
    IdempotencyKey, Language, LegRole, RecordKind, RefundId, RuleViolation, SettlementId,
};

use super::worker::{Line, Record, Reply, Request};
use crate::features::Context;
use crate::forms::cash::{AllocationEntries, AllocationRow, Entries, ReversalEntries};
use crate::forms::flow::{Flow, Typed, outdated, resolve};
use crate::forms::key::new_key;
use crate::messages::Failure;
use crate::widgets::amount::amount;
use crate::widgets::grid::layout::ColumnDef;
use crate::widgets::grid::{GridCore, SelectionMode};
use crate::widgets::paged::{PagedList, Remote};
use crate::widgets::picker::{Choice, Picker, PickerEvent};
use crate::widgets::state::Panel;
use crate::worker::{Command, RequestTag};

const LIST: &str = "refunds_list";
const RECORD: &str = "refunds_record";
const TODAY: &str = "refunds_today";
const COMMIT: &str = "refunds_commit";
const PICKER: &str = "refunds_picker";
const CREDITS: &str = "refunds_credits";
const REVISION: &str = "refunds_revision";

/// What another module asks: a refund of one credit note.
pub struct RefundStart {
    pub client: ClientId,
    pub client_name: String,
    pub note: CreditNoteRow,
}

pub fn note_name(note: &CreditNoteRow) -> String {
    let name = note.id.number.as_ref().or(note.id.code.as_ref());
    name.cloned().unwrap_or_default()
}

/// An allocation row without amounts: none is suggested.
fn row_of(note: &CreditNoteRow) -> AllocationRow {
    let open = note.unrefunded.as_ref();
    AllocationRow::new(
        DocumentTarget::CreditNote(CreditNoteId(note.id.id)),
        note_name(note),
        open.map_or_else(String::new, |open| open.currency.clone()),
    )
}

/// The choice of a credit note to refund.
#[derive(Default)]
pub struct Credits {
    pub picker: Picker<CreditNoteId>,
    /// Every credit note offered so far, for the split of the chosen ones.
    pub offered: Vec<CreditNoteRow>,
    /// The figures shown may no longer hold.
    outdated: bool,
}

impl Credits {
    fn ask(
        &self,
        client: ClientId,
        tag: RequestTag,
        cursor: Option<wl_backend_api::Cursor>,
    ) -> Command {
        let search = self.picker.search.clone();
        let request = Request::Credits {
            client,
            search,
            cursor,
        };
        Command::Refunds(tag, request)
    }

    /// A request for the next credit notes, or the row of the chosen one.
    fn handle(
        &mut self,
        event: PickerEvent<CreditNoteId>,
        client: ClientId,
        cx: &mut Context,
    ) -> Option<AllocationRow> {
        match event {
            PickerEvent::Search => {
                let filtered = !self.picker.search.is_empty();
                let tag = self.picker.choices.refresh(cx.tags, CREDITS, filtered);
                cx.send(self.ask(client, tag, None));
            }
            PickerEvent::More => {
                if let Some((tag, cursor)) = self.picker.choices.more(cx.tags, CREDITS) {
                    cx.send(self.ask(client, tag, Some(cursor)));
                }
            }
            PickerEvent::Create => {}
            PickerEvent::Chosen(chosen) => {
                let found = self.offered.iter().find(|note| note.id.id == chosen.0);
                return found.map(row_of);
            }
        }
        None
    }

    fn accept(&mut self, tag: RequestTag, result: Result<Reply, Failure>, language: Language) {
        let offered = &mut self.offered;
        let page = result.and_then(|reply| match reply {
            Reply::Credits(page) => Ok(wl_backend_api::Page {
                rows: page
                    .rows
                    .into_iter()
                    .map(|note| {
                        let open = note.unrefunded.as_ref();
                        let choice = Choice {
                            id: CreditNoteId(note.id.id),
                            name: note_name(&note),
                            detail: open.map_or_else(String::new, |open| amount(open, language)),
                        };
                        offered.retain(|found| found.id.id != note.id.id);
                        offered.push(note);
                        choice
                    })
                    .collect(),
                next: page.next,
                total: None,
            }),
            _ => Err(Failure::BackendUnavailable),
        });
        self.picker.choices.accept(tag, page);
    }
}

/// The record form and its review.
pub struct Recording {
    pub flow: Flow<Entries>,
    pub picker: Picker<ClientId>,
    pub client_name: String,
    pub credits: Credits,
    /// Kept until the refund is stored, so that a retry cannot record twice.
    key: IdempotencyKey,
}

impl Recording {
    fn new(flow: Flow<Entries>) -> Self {
        Self {
            flow,
            picker: Picker::default(),
            client_name: String::new(),
            credits: Credits::default(),
            key: new_key(),
        }
    }
}

/// The reversal of the refund shown, at the revision last read.
pub struct Reversing {
    pub id: RefundId,
    revision: i64,
    pub flow: Flow<ReversalEntries>,
}

/// The allocation of the refund shown, at the revision last read.
pub struct Allocating {
    id: RefundId,
    revision: i64,
    client: ClientId,
    pub currency: String,
    pub code: String,
    pub unallocated: Amount,
    pub flow: Flow<AllocationEntries>,
    pub credits: Credits,
    key: IdempotencyKey,
}

/// The reversal of one allocation of the refund shown.
pub struct Undoing {
    settlement: SettlementId,
    note: CreditNoteId,
    /// The credit note and the amount the allocation refunded.
    pub name: String,
    pub amount: Amount,
    /// That of the credit note.
    pub revision: Remote<i64>,
    pub flow: Flow<ReversalEntries>,
}

#[derive(Debug, Clone, Copy)]
pub enum Intent {
    Select(RefundId),
    Open(RefundId),
    More,
    Retry,
    Back,
    New,
    Reverse,
    ChooseClient,
    Picker(PickerEvent<ClientId>),
    /// Asks for the plan of a refund, an allocation or a reversal.
    Plan,
    /// Confirms the plan shown.
    Commit,
    /// From the review back to the entries.
    Amend,
    /// Leaves the form or the reversal.
    Close,
    /// After a conflict, keeps the entries.
    Keep,
    /// After a conflict, drops them.
    Reload,
    /// Allocates the refund shown.
    Allocate,
    /// Reverses the allocation of the refund shown at this position.
    ReverseAllocation(usize),
    AddCredit,
    CreditPicker(PickerEvent<CreditNoteId>),
    RemoveAllocation(usize),
}

// <!-- CANON GAP: the V25 column minimums sum to more than the 750pt that the
// grid allows (AM-05), so the amounts and the date start narrower. -->
/// The columns of the V25 grid: id, narrowest and default width.
pub const COLUMNS: [(&str, u16, u16); 7] = [
    ("refund", 104, 104),
    ("client", 144, 144),
    ("date", 96, 96),
    ("gross", 96, 96),
    ("net", 96, 96),
    ("unallocated", 96, 96),
    ("status", 112, 112),
];

fn grid() -> GridCore<RefundId> {
    let columns = COLUMNS.map(|(id, min_width, default_width)| ColumnDef {
        id: ColumnId::new(id).expect("a lowercase column id"),
        min_width,
        default_width,
    });
    GridCore::new(columns.to_vec(), SelectionMode::Single).expect("the refund columns fit the grid")
}

/// The cash movement a row shows.
pub fn line_id(line: &Line) -> RefundId {
    RefundId(line.row.id.id)
}

pub struct Model {
    pub list: PagedList<Line>,
    /// Selection and cursor by refund id; the rows stay in `list`.
    pub grid: GridCore<RefundId>,
    /// The following page is on its way.
    pub loading_more: bool,
    pub shown: Option<RefundId>,
    pub record: Remote<Box<Record>>,
    pub recording: Option<Recording>,
    pub reversing: Option<Reversing>,
    pub allocating: Option<Allocating>,
    pub undoing: Option<Undoing>,
    language: Option<Language>,
}

impl Default for Model {
    fn default() -> Self {
        Self {
            list: PagedList::default(),
            grid: grid(),
            loading_more: false,
            shown: None,
            record: Remote::default(),
            recording: None,
            reversing: None,
            allocating: None,
            undoing: None,
            language: None,
        }
    }
}

/// A refusal of the amounts allocated: it is shown beside them and, as no plan
/// can follow it, the commit is off.
pub fn refused_amount(failure: Failure) -> bool {
    matches!(
        failure,
        Failure::Backend(BackendError::Rule(
            RuleViolation::RefundExceedsCredit
                | RuleViolation::OverAllocatedDocument
                | RuleViolation::OverAllocatedCash
        ))
    )
}

/// Takes the commit away from a plan the amounts no longer allow and puts the
/// focus on them.
fn mark_amounts<E: Typed>(flow: &mut Flow<E>) {
    if flow.failure.is_some_and(refused_amount) {
        flow.drop_plan();
        flow.focus = Some(FieldId::AllocationDocumentAmount);
    }
}

impl Model {
    pub fn language(&self) -> Language {
        self.language.unwrap_or(Language::It)
    }

    /// Opens the record form on one credit note, with nothing typed yet.
    pub fn start_for(&mut self, start: RefundStart) {
        self.close_forms();
        self.shown = None;
        self.record.invalidate();
        let row = row_of(&start.note);
        let entries = Entries {
            client: Some(start.client),
            currency: row.currency.clone(),
            allocations: vec![row],
            ..Entries::default()
        };
        let mut recording = Recording::new(Flow::prefilled(entries));
        recording.client_name = start.client_name;
        recording.credits.offered.push(start.note);
        self.recording = Some(recording);
    }

    pub(super) fn close_forms(&mut self) {
        self.recording = None;
        self.reversing = None;
        self.allocating = None;
        self.undoing = None;
    }

    /// A stale tag, or a reply of another kind of request, changes nothing.
    pub fn apply(&mut self, tag: RequestTag, result: Result<Reply, Failure>) {
        const OTHER: Failure = Failure::BackendUnavailable;
        match tag.view {
            LIST => {
                let page = result.and_then(|reply| match reply {
                    Reply::Page(page) => Ok(page),
                    _ => Err(OTHER),
                });
                if self.list.accept(tag, page) {
                    self.loading_more = false;
                    self.keep_loaded();
                }
            }
            RECORD => {
                let record = result.and_then(|reply| match reply {
                    Reply::Record(record) => Ok(record),
                    _ => Err(OTHER),
                });
                self.record.accept(tag, record);
                // An open allocation shows what was read last.
                if let Some(allocating) = &mut self.allocating
                    && let Some(record) = self.record.value()
                {
                    allocating.unallocated = record.view.row.unallocated.clone();
                }
            }
            TODAY => {
                let today = result.and_then(|reply| match reply {
                    Reply::Today(today) => Ok(today),
                    _ => Err(OTHER),
                });
                let language = self.language();
                if let Some(undoing) = &mut self.undoing {
                    undoing.flow.date_today(tag, today, language);
                } else if let Some(reversing) = &mut self.reversing {
                    reversing.flow.date_today(tag, today, language);
                } else if let Some(recording) = &mut self.recording {
                    recording.flow.date_today(tag, today, language);
                }
            }
            PICKER => {
                let page = result.and_then(|reply| match reply {
                    Reply::Clients(page) => Ok(wl_backend_api::Page {
                        rows: page
                            .rows
                            .into_iter()
                            .map(|(id, name, detail)| Choice { id, name, detail })
                            .collect(),
                        next: page.next,
                        total: None,
                    }),
                    _ => Err(OTHER),
                });
                if let Some(recording) = &mut self.recording {
                    recording.picker.choices.accept(tag, page);
                }
            }
            CREDITS => {
                let language = self.language();
                let credits = match (&mut self.allocating, &mut self.recording) {
                    (Some(allocating), _) => Some(&mut allocating.credits),
                    (None, recording) => recording.as_mut().map(|found| &mut found.credits),
                };
                if let Some(credits) = credits {
                    credits.accept(tag, result, language);
                }
            }
            REVISION => {
                let revision = result.and_then(|reply| match reply {
                    Reply::Revision(revision) => Ok(revision),
                    _ => Err(OTHER),
                });
                if let Some(undoing) = &mut self.undoing {
                    undoing.revision.accept(tag, revision);
                }
            }
            COMMIT => self.apply_commit(tag, result),
            _ => {}
        }
    }

    fn apply_commit(&mut self, tag: RequestTag, result: Result<Reply, Failure>) {
        let mut saved = None;
        let mut posted = false;
        let answered = result.and_then(|reply| match reply {
            Reply::Planned(plan) => Ok(Some(plan)),
            Reply::Saved(id) => {
                saved = Some(id);
                Ok(None)
            }
            Reply::Posted => {
                posted = true;
                Ok(None)
            }
            _ => Err(Failure::BackendUnavailable),
        });
        if let Some(undoing) = &mut self.undoing {
            let answer = undoing.flow.answer(tag, answered);
            if outdated(&mut undoing.flow) {
                undoing.revision.invalidate();
                self.reread();
            } else if answer.is_some() && posted {
                self.undoing = None;
                self.reread();
            }
        } else if let Some(allocating) = &mut self.allocating {
            let answer = allocating.flow.answer(tag, answered);
            mark_amounts(&mut allocating.flow);
            if outdated(&mut allocating.flow) {
                allocating.credits.outdated = true;
                self.reread();
            } else if answer.is_some() && posted {
                self.allocating = None;
                self.reread();
            }
        } else if let Some(reversing) = &mut self.reversing {
            let answer = reversing.flow.answer(tag, answered);
            if outdated(&mut reversing.flow) {
                self.reread();
            } else if answer.is_some()
                && let Some(id) = saved
            {
                self.reversing = None;
                self.open_record(id);
            }
        } else if let Some(recording) = &mut self.recording {
            let answer = recording.flow.answer(tag, answered);
            mark_amounts(&mut recording.flow);
            if outdated(&mut recording.flow) {
                recording.credits.outdated = true;
            } else if answer.is_some()
                && let Some(id) = saved
            {
                self.recording = None;
                self.open_record(id);
            }
        }
    }

    /// A page arrived: the selection keeps only the refunds still listed.
    fn keep_loaded(&mut self) {
        if self.list.failure().is_none() && self.list.panel() != Some(Panel::Loading) {
            let ids: Vec<_> = self.list.rows().iter().map(line_id).collect();
            self.grid.loaded(&ids, self.list.total());
        }
    }

    /// The selected refund, while it is listed.
    pub fn selected(&self) -> Option<RefundId> {
        let selection = self.grid.selection();
        let mut ids = self.list.rows().iter().map(line_id);
        ids.find(|id| selection.contains(id))
    }

    fn select(&mut self, id: RefundId) {
        // A Single list refuses nothing.
        let _ = self.grid.select(id);
        self.grid.set_cursor(Some(id));
    }

    /// The list, or a record form still being typed, offers New.
    pub fn offers_new(&self) -> bool {
        let idle = |form: &Recording| !form.flow.is_committing() && form.flow.plan().is_none();
        self.shown.is_none() && self.recording.as_ref().is_none_or(idle)
    }

    pub(super) fn start_new(&mut self) {
        self.close_forms();
        self.shown = None;
        self.record.invalidate();
        self.recording = Some(Recording::new(Flow::default()));
    }

    /// The record and the list are read again before they are shown.
    fn reread(&mut self) {
        self.record.invalidate();
        self.list.invalidate();
        self.loading_more = false;
    }

    fn open_record(&mut self, id: RefundId) {
        self.shown = Some(id);
        self.reread();
    }

    /// Asks for what the current view has not loaded.
    pub(super) fn load(&mut self, cx: &mut Context) {
        self.language = Some(cx.language);
        if let Some(undoing) = &mut self.undoing
            && undoing.revision.needs_load()
        {
            let tag = undoing.revision.begin(cx.tags, REVISION);
            let note = undoing.note;
            cx.send(Command::Refunds(tag, Request::Revision(note)));
        }
        self.refresh_credits(cx);
        let today = match (&mut self.undoing, &mut self.reversing, &mut self.recording) {
            (Some(undoing), ..) => Some(&mut undoing.flow.today),
            (None, Some(reversing), _) => Some(&mut reversing.flow.today),
            (None, None, Some(recording)) => Some(&mut recording.flow.today),
            (None, None, None) => None,
        };
        if let Some(today) = today {
            if today.needs_load() {
                let tag = today.begin(cx.tags, TODAY);
                cx.send(Command::Refunds(tag, Request::Today));
            }
            if self.recording.is_some() {
                return;
            }
        }
        if let Some(id) = self.shown {
            if self.record.needs_load() {
                let tag = self.record.begin(cx.tags, RECORD);
                cx.send(Command::Refunds(tag, Request::Record(id)));
            }
        } else if self.list.needs_load() {
            let tag = self.list.refresh(cx.tags, LIST, false);
            cx.send(Command::Refunds(tag, Request::List { cursor: None }));
        }
    }

    /// After a conflict the remaining credit is read again.
    fn refresh_credits(&mut self, cx: &mut Context) {
        let open = match (&mut self.allocating, &mut self.recording) {
            (Some(allocating), _) => Some((allocating.client, &mut allocating.credits)),
            (None, Some(recording)) => {
                let client = recording.flow.entries.client;
                client.map(|client| (client, &mut recording.credits))
            }
            (None, None) => None,
        };
        if let Some((client, credits)) = open
            && std::mem::take(&mut credits.outdated)
        {
            credits.handle(PickerEvent::Search, client, cx);
        }
    }

    pub fn act(&mut self, intent: Intent, cx: &mut Context) {
        match intent {
            Intent::Select(id) => self.select(id),
            Intent::Open(id) => {
                self.select(id);
                self.shown = Some(id);
                self.record.invalidate();
            }
            Intent::More => {
                if let Some((tag, cursor)) = self.list.more(cx.tags, LIST) {
                    self.loading_more = true;
                    let cursor = Some(cursor);
                    cx.send(Command::Refunds(tag, Request::List { cursor }));
                }
            }
            Intent::Retry if self.undoing.is_some() => {
                if let Some(undoing) = &mut self.undoing {
                    undoing.revision.invalidate();
                }
            }
            Intent::Retry if self.shown.is_some() => self.record.invalidate(),
            Intent::Retry => self.list.invalidate(),
            Intent::Back => {
                self.shown = None;
                self.record.invalidate();
                self.grid.reveal_cursor_on_return();
            }
            Intent::New => self.start_new(),
            Intent::Reverse => self.start_reversal(),
            Intent::Allocate => self.start_allocation(),
            Intent::ReverseAllocation(index) => self.start_undo(index),
            Intent::AddCredit => self.add_credit(cx),
            Intent::CreditPicker(event) => self.credit_picked(event, cx),
            Intent::RemoveAllocation(index) => {
                if let Some(rows) = self.rows_mut()
                    && index < rows.len()
                {
                    rows.remove(index);
                }
            }
            Intent::ChooseClient => {
                if let Some(recording) = &mut self.recording {
                    recording.picker.open();
                    self.picked(PickerEvent::Search, cx);
                }
            }
            Intent::Picker(event) => self.picked(event, cx),
            Intent::Plan => self.send(false, cx),
            Intent::Commit => self.send(true, cx),
            Intent::Amend => {
                if let Some(allocating) = &mut self.allocating {
                    allocating.flow.withdraw();
                }
                if let Some(recording) = &mut self.recording {
                    recording.flow.withdraw();
                }
            }
            Intent::Close => cx.leave_editor(),
            Intent::Keep | Intent::Reload => {
                let reload = matches!(intent, Intent::Reload);
                if let Some(undoing) = &mut self.undoing {
                    resolve(&mut undoing.flow, reload);
                } else if let Some(allocating) = &mut self.allocating {
                    resolve(&mut allocating.flow, reload);
                } else if let Some(reversing) = &mut self.reversing {
                    resolve(&mut reversing.flow, reload);
                } else if let Some(recording) = &mut self.recording {
                    resolve(&mut recording.flow, reload);
                }
            }
        }
    }

    fn start_reversal(&mut self) {
        let Some(record) = self.record.value() else {
            return;
        };
        let row = &record.view.row;
        self.reversing = Some(Reversing {
            id: RefundId(row.id.id),
            revision: row.revision,
            flow: Flow::default(),
        });
    }

    fn start_allocation(&mut self) {
        let Some(record) = self.record.value() else {
            return;
        };
        let row = &record.view.row;
        let net_only = matches!(row.gross, wl_backend_api::Availability::Unavailable(_));
        self.allocating = Some(Allocating {
            id: RefundId(row.id.id),
            revision: row.revision,
            client: row.client,
            currency: row.currency.clone(),
            code: record.view.code.clone(),
            unallocated: row.unallocated.clone(),
            flow: Flow::prefilled(AllocationEntries {
                rows: Vec::new(),
                net_only,
            }),
            credits: Credits::default(),
            key: new_key(),
        });
    }

    fn start_undo(&mut self, index: usize) {
        let Some(record) = self.record.value() else {
            return;
        };
        let Some(settlement) = record.view.settlements.get(index) else {
            return;
        };
        let target = settlement
            .legs
            .iter()
            .find(|leg| leg.role == LegRole::Target && leg.record.kind == RecordKind::CreditNote);
        if let (Some(id), Some(leg)) = (settlement.id, target) {
            let name = leg.record.number.as_ref().or(leg.record.code.as_ref());
            self.undoing = Some(Undoing {
                settlement: id,
                note: CreditNoteId(leg.record.id),
                name: name.cloned().unwrap_or_default(),
                amount: leg.amount.clone(),
                revision: Remote::default(),
                flow: Flow::default(),
            });
        }
    }

    /// The allocation rows of the form that is open.
    fn rows_mut(&mut self) -> Option<&mut Vec<AllocationRow>> {
        match (&mut self.allocating, &mut self.recording) {
            (Some(allocating), _) => Some(&mut allocating.flow.entries.rows),
            (None, Some(recording)) => Some(&mut recording.flow.entries.allocations),
            (None, None) => None,
        }
    }

    fn add_credit(&mut self, cx: &mut Context) {
        let credits = match (&mut self.allocating, &mut self.recording) {
            (Some(allocating), _) => &mut allocating.credits,
            (None, Some(recording)) => &mut recording.credits,
            (None, None) => return,
        };
        credits.picker.open();
        self.credit_picked(PickerEvent::Search, cx);
    }

    fn credit_picked(&mut self, event: PickerEvent<CreditNoteId>, cx: &mut Context) {
        let chosen = match (&mut self.allocating, &mut self.recording) {
            (Some(allocating), _) => allocating.credits.handle(event, allocating.client, cx),
            (None, Some(recording)) => recording
                .flow
                .entries
                .client
                .and_then(|client| recording.credits.handle(event, client, cx)),
            (None, None) => None,
        };
        if let Some(row) = chosen
            && let Some(rows) = self.rows_mut()
            && rows.iter().all(|found| found.document != row.document)
        {
            rows.push(row);
        }
    }

    fn picked(&mut self, event: PickerEvent<ClientId>, cx: &mut Context) {
        let Some(recording) = &mut self.recording else {
            return;
        };
        let picker = &mut recording.picker;
        let search = picker.search.clone();
        let asked = match event {
            PickerEvent::Search => {
                let filtered = !search.is_empty();
                let tag = picker.choices.refresh(cx.tags, PICKER, filtered);
                Some((tag, None))
            }
            PickerEvent::More => {
                let more = picker.choices.more(cx.tags, PICKER);
                more.map(|(tag, cursor)| (tag, Some(cursor)))
            }
            PickerEvent::Create => None,
            PickerEvent::Chosen(client) => {
                let rows = picker.choices.rows();
                let name = rows.iter().find(|choice| choice.id == client);
                recording.client_name = name.map(|c| c.name.clone()).unwrap_or_default();
                // Credit notes belong to the client they were chosen for.
                if recording.flow.entries.client != Some(client) {
                    recording.flow.entries.allocations.clear();
                    recording.credits = Credits::default();
                }
                recording.flow.entries.client = Some(client);
                None
            }
        };
        if let Some((tag, cursor)) = asked {
            cx.send(Command::Refunds(tag, Request::Clients { search, cursor }));
        }
    }

    /// A dry run, or the confirmation of the plan now shown.
    pub(super) fn send(&mut self, confirm: bool, cx: &mut Context) {
        // The record names the revision a reversal is checked against.
        let revision = self.record.value().map(|record| record.view.row.revision);
        let language = cx.language;
        if let Some(undoing) = &mut self.undoing {
            // The reversal waits for the revision of its credit note.
            let Some(&revision) = undoing.revision.value() else {
                return;
            };
            let Some(execution) = undoing.flow.execution(confirm) else {
                return;
            };
            match undoing.flow.entries.reversal(language) {
                Ok(reversal) => {
                    let tag = cx.tags.next(COMMIT);
                    undoing.flow.sent(tag, confirm);
                    let request = Request::ReverseAllocation(
                        undoing.settlement,
                        revision,
                        reversal,
                        execution,
                    );
                    cx.send(Command::Refunds(tag, request));
                }
                Err(errors) => undoing.flow.unreadable(errors),
            }
        } else if let Some(allocating) = &mut self.allocating {
            allocating.revision = revision.unwrap_or(allocating.revision);
            let Some(execution) = allocating.flow.execution(confirm) else {
                return;
            };
            let entries = &allocating.flow.entries;
            match entries.inputs(&allocating.currency, language) {
                Ok(inputs) => {
                    let tag = cx.tags.next(COMMIT);
                    allocating.flow.sent(tag, confirm);
                    let request = Request::Allocate(
                        allocating.id,
                        allocating.revision,
                        inputs,
                        allocating.key.clone(),
                        execution,
                    );
                    cx.send(Command::Refunds(tag, request));
                }
                Err(errors) => allocating.flow.unreadable(errors),
            }
        } else if let Some(reversing) = &mut self.reversing {
            reversing.revision = revision.unwrap_or(reversing.revision);
            let Some(execution) = reversing.flow.execution(confirm) else {
                return;
            };
            match reversing.flow.entries.reversal(language) {
                Ok(reversal) => {
                    let tag = cx.tags.next(COMMIT);
                    reversing.flow.sent(tag, confirm);
                    let request =
                        Request::Reverse(reversing.id, reversing.revision, reversal, execution);
                    cx.send(Command::Refunds(tag, request));
                }
                Err(errors) => reversing.flow.unreadable(errors),
            }
        } else if let Some(recording) = &mut self.recording {
            let Some(execution) = recording.flow.execution(confirm) else {
                return;
            };
            match recording.flow.entries.movement(language) {
                Ok(movement) => {
                    let tag = cx.tags.next(COMMIT);
                    recording.flow.sent(tag, confirm);
                    let key = recording.key.clone();
                    let request = Request::Pay(Box::new(movement), key, execution);
                    cx.send(Command::Refunds(tag, request));
                }
                Err(errors) => recording.flow.unreadable(errors),
            }
        }
    }

    pub(super) fn drop_reads(&mut self) {
        self.reread();
        if let Some(recording) = &mut self.recording {
            recording.flow.invalidate();
        }
        if let Some(reversing) = &mut self.reversing {
            reversing.flow.invalidate();
        }
        if let Some(allocating) = &mut self.allocating {
            allocating.flow.invalidate();
        }
        if let Some(undoing) = &mut self.undoing {
            undoing.revision.invalidate();
            undoing.flow.invalidate();
        }
    }
}
