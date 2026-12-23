//! What the prices module has loaded and is editing.

use std::ops::{Deref, DerefMut};

use wl_backend_api::{
    ArchivedFilter, ClientId, ColumnId, CopyPrices, Cursor, FieldError, FieldId, FieldReason,
    Language, NewPrice, Page, PriceId, PriceKey, PricePatch, PriceResolution, PriceScope,
    PriceView, ServiceGroupView, ServiceId, ServiceView, UnitId, UnitView,
};

use super::worker::{Reply, Request};
use crate::features::Context;
use crate::features::catalog::editing::{EditIntent, Editing, Finished, Form, Target, refused};
use crate::forms::pricing_editor::{canonical, localized};
use crate::messages::Failure;
use crate::widgets::grid::layout::ColumnDef;
use crate::widgets::grid::{GridCore, SelectionMode};
use crate::widgets::paged::{PagedList, Remote};
use crate::widgets::picker::{Choice, Picker, PickerEvent};
use crate::worker::{Command, RequestTag};

const LIST: &str = "prices_list";
const NAMES: &str = "prices_names";
const CLIENTS: &str = "prices_clients";
const WRITE: &str = "prices_write";
const CURRENT: &str = "prices_current";
const LOOKUP: &str = "prices_lookup";
const DEFAULT_CURRENCY: &str = "EUR";
/// The bound of one copy request.
const MAX_COPIES: usize = 500;

/// A price with the name of its client, if it has one.
#[derive(Debug, Clone)]
pub struct PriceRow {
    pub price: PriceView,
    pub client_name: Option<String>,
}

/// The records a price points at, archived ones too.
#[derive(Debug, Clone, Default)]
pub struct Names {
    pub groups: Vec<ServiceGroupView>,
    pub services: Vec<ServiceView>,
    pub units: Vec<UnitView>,
}

/// The key and the rate as typed. Without a client it is a general price.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PriceForm {
    pub client: Option<(ClientId, String)>,
    pub service: Option<ServiceId>,
    pub unit: Option<UnitId>,
    pub currency: String,
    pub unit_price: String,
}

impl Default for PriceForm {
    fn default() -> Self {
        Self {
            client: None,
            service: None,
            unit: None,
            currency: DEFAULT_CURRENCY.to_owned(),
            unit_price: String::new(),
        }
    }
}

#[derive(Debug, Clone)]
pub enum Write {
    Create(NewPrice),
    Update(PriceId, i64, PricePatch),
    Archive(Target),
    Unarchive(Target),
    Copy(CopyPrices),
}

impl PriceForm {
    /// The key of the price, or what is missing of it.
    pub fn key(&self) -> Result<PriceKey, Vec<FieldError>> {
        let currency = self.currency.trim().to_uppercase();
        let missing = [
            (self.service.is_none(), FieldId::PriceService),
            (self.unit.is_none(), FieldId::PriceUnit),
            (currency.is_empty(), FieldId::PriceCurrency),
        ];
        match (self.service, self.unit) {
            (Some(service), Some(unit)) if !currency.is_empty() => Ok(PriceKey {
                client: self.client.as_ref().map(|(id, _)| *id),
                service,
                unit,
                currency,
            }),
            _ => Err(missing
                .into_iter()
                .filter(|(absent, _)| *absent)
                .map(|(_, field)| refused(field, FieldReason::Required))
                .collect()),
        }
    }

    fn rate(&self, language: Language) -> Result<String, FieldError> {
        let reason = if self.unit_price.trim().is_empty() {
            FieldReason::Required
        } else {
            FieldReason::Malformed
        };
        canonical(language, &self.unit_price).ok_or(refused(FieldId::PriceUnitPrice, reason))
    }
}

impl Form for PriceForm {
    type Write = Write;

    fn write(&self, target: Option<Target>, language: Language) -> Result<Write, Vec<FieldError>> {
        let rate = self.rate(language);
        if let Some(Target { id, revision }) = target {
            let unit_price = Some(rate.map_err(|error| vec![error])?);
            return Ok(Write::Update(
                PriceId(id),
                revision,
                PricePatch { unit_price },
            ));
        }
        match (self.key(), rate) {
            (Ok(key), Ok(unit_price)) => Ok(Write::Create(NewPrice {
                client: key.client,
                service: key.service,
                unit: key.unit,
                currency: key.currency,
                unit_price,
            })),
            (key, rate) => {
                let mut errors = key.err().unwrap_or_default();
                errors.extend(rate.err());
                Err(errors)
            }
        }
    }

    /// Every price write is one the owner confirms.
    fn confirms(_: &Write) -> bool {
        true
    }

    /// The key is immutable, so only the rate can differ.
    fn entries(&self) -> Vec<(FieldId, String)> {
        vec![(FieldId::PriceUnitPrice, self.unit_price.clone())]
    }

    fn take(&mut self, current: &Self, _: FieldId) {
        self.unit_price.clone_from(&current.unit_price);
    }
}

fn form_of(row: &PriceRow, language: Language) -> PriceForm {
    let price = &row.price;
    let name = row.client_name.clone().unwrap_or_default();
    PriceForm {
        client: price.client.map(|id| (id, name)),
        service: Some(price.service),
        unit: Some(price.unit),
        currency: price.currency.clone(),
        unit_price: localized(language, &price.unit_price),
    }
}

/// The V41 rate lookup. It writes nothing.
#[derive(Default)]
pub struct Lookup {
    pub form: PriceForm,
    pub errors: Vec<FieldError>,
    pub result: Remote<PriceResolution>,
    asked: Option<PriceKey>,
}

impl Lookup {
    /// A changed key drops the rate that answered another one.
    pub fn follow_key(&mut self) {
        if self.asked.is_some() && self.asked != self.form.key().ok() {
            self.asked = None;
            self.result.invalidate();
        }
    }
}

/// Why the client picker is open.
#[derive(Debug, Clone, Default)]
pub enum Pick {
    #[default]
    Scope,
    Form,
    /// The general prices to copy.
    Copy(Vec<PriceId>),
}

/// Id, title, default width and whether it is an amount; 750pt in all
/// (AM-05).
pub const COLUMNS: [(&str, &str, u16, bool); 8] = [
    ("group", "field.job.service_group", 100, false),
    ("service", "field.price.service", 130, false),
    ("unit", "field.price.unit", 80, false),
    ("unit_price", "field.price.unit_price", 90, true),
    ("currency", "field.price.currency", 70, false),
    ("source", "prices.column.source", 90, false),
    ("client", "field.price.client", 100, false),
    ("status", "catalog.column.status", 90, false),
];

/// The grid of the price list: columns, selection and cursor by price id.
pub struct PriceGrid(GridCore<PriceId>);

impl Default for PriceGrid {
    fn default() -> Self {
        let columns = COLUMNS.map(|(name, _, width, _)| ColumnDef {
            id: ColumnId::new(name).expect("a valid column id"),
            min_width: 64,
            default_width: width,
        });
        let core = GridCore::new(columns.into(), SelectionMode::Single);
        Self(core.expect("a valid column catalogue"))
    }
}

impl Deref for PriceGrid {
    type Target = GridCore<PriceId>;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl DerefMut for PriceGrid {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
}

#[derive(Debug, Clone)]
pub enum Intent {
    ShowAll,
    ShowGeneral,
    Filter(ArchivedFilter),
    Select(PriceId),
    New,
    Edit(PriceId),
    Archive(PriceId),
    Unarchive(PriceId),
    /// The selected general price, or every listed one.
    Copy(Option<PriceId>),
    ClearFilters,
    Choose(Pick),
    Picker(PickerEvent<ClientId>),
    ClearClient,
    OpenLookup,
    RunLookup,
    CloseLookup,
    More,
    Retry,
    Editor(EditIntent),
}

#[derive(Default)]
pub struct Model {
    pub scope: PriceScope,
    /// The name of the client the list is narrowed to.
    pub scope_name: String,
    pub filter: ArchivedFilter,
    pub list: PagedList<PriceRow>,
    pub names: Remote<Names>,
    pub grid: PriceGrid,
    /// A following page is on its way.
    pub loading_more: bool,
    pub edit: Editing<PriceForm>,
    pub lookup: Option<Lookup>,
    pub picker: Picker<ClientId>,
    pick: Pick,
    /// How many prices the copy under review holds, and for whom.
    pub copying: (usize, String),
    current: Remote<PriceRow>,
    wanted: Option<PriceId>,
    language: Language,
}

impl Model {
    #[cfg(test)]
    pub fn rows(&self) -> &[PriceRow] {
        self.list.rows()
    }

    pub fn language(&self) -> Language {
        self.language
    }

    /// The selected price, while it is loaded.
    pub fn selected(&self) -> Option<&PriceRow> {
        let selection = self.grid.selection();
        if selection.is_empty() {
            return None;
        }
        let mut rows = self.list.rows().iter();
        rows.find(|row| selection.contains(&row.price.id))
    }

    fn find(&self, id: PriceId) -> Option<&PriceRow> {
        self.list.rows().iter().find(|row| row.price.id == id)
    }

    /// Tells the grid what the list now holds (FR-06).
    fn sync_grid(&mut self) {
        self.loading_more = false;
        if self.list.failure().is_some() {
            self.grid.load_failed();
        } else if !self.list.needs_load() {
            let ids: Vec<_> = self.list.rows().iter().map(|row| row.price.id).collect();
            self.grid.loaded(&ids, self.list.total());
        }
    }

    /// A stale tag must change nothing.
    pub fn apply(&mut self, tag: RequestTag, result: Result<Reply, Failure>) {
        // A reply of the wrong kind is a failure of the worker, never data.
        let wrong = Failure::BackendUnavailable;
        match tag.view {
            LIST => {
                let result = result.and_then(|reply| match reply {
                    Reply::Page(page) => Ok(page),
                    _ => Err(wrong),
                });
                if self.list.accept(tag, result) {
                    self.sync_grid();
                }
            }
            NAMES => {
                let result = result.and_then(|reply| match reply {
                    Reply::Names(names) => Ok(names),
                    _ => Err(wrong),
                });
                self.names.accept(tag, result);
            }
            CLIENTS => {
                let result = result.and_then(|reply| match reply {
                    Reply::Clients(page) => Ok(choices(page)),
                    _ => Err(wrong),
                });
                self.picker.choices.accept(tag, result);
            }
            WRITE => self.apply_write(tag, result.map(drop)),
            CURRENT => self.apply_current(tag, result),
            LOOKUP => {
                let result = result.and_then(|reply| match reply {
                    Reply::Resolved(resolution) => Ok(resolution),
                    _ => Err(wrong),
                });
                if let Some(lookup) = &mut self.lookup {
                    lookup.result.accept(tag, result);
                }
            }
            _ => {}
        }
    }

    fn apply_write(&mut self, tag: RequestTag, result: Result<(), Failure>) {
        match self.edit.finished(tag, result) {
            Finished::Stale => {}
            Finished::Done => self.reload(),
            Finished::Conflict(target) => {
                self.wanted = Some(PriceId(target.id));
                self.current.invalidate();
            }
            Finished::Failed => {
                if self.edit.open.is_none() {
                    self.reload();
                }
            }
        }
    }

    fn apply_current(&mut self, tag: RequestTag, result: Result<Reply, Failure>) {
        let result = result.and_then(|reply| match reply {
            Reply::Current(row) => Ok(row),
            _ => Err(Failure::BackendUnavailable),
        });
        if !self.current.accept(tag, result) {
            return;
        }
        self.wanted = None;
        // Saving again meets the conflict again, which reads the record again.
        self.edit.failure = self.current.failure().or(self.edit.failure);
        if let Some(row) = self.current.value() {
            let target = Target {
                id: row.price.id.0,
                revision: row.price.revision,
            };
            let form = form_of(row, self.language);
            self.edit.compare(target, form);
        }
    }

    pub fn reload(&mut self) {
        self.list.invalidate();
        self.names.invalidate();
        self.loading_more = false;
    }

    /// A new epoch: what was read is dropped, what was typed stays.
    pub fn invalidate_all(&mut self) {
        self.reload();
        self.edit.invalidate();
        self.current.invalidate();
        self.picker = Picker::default();
        if let Some(lookup) = &mut self.lookup {
            lookup.result.invalidate();
            lookup.asked = None;
        }
    }

    /// Sends what the view is missing.
    pub fn load(&mut self, cx: &mut Context) {
        self.language = cx.language;
        if self.list.needs_load() {
            let filtered = self.scope != PriceScope::All || self.filter != ArchivedFilter::Active;
            let tag = self.list.refresh(cx.tags, LIST, filtered);
            self.send_list(tag, None, cx);
        }
        if self.names.needs_load() {
            let tag = self.names.begin(cx.tags, NAMES);
            cx.send(Command::Prices(tag, Request::Names));
        }
        if let Some(id) = self.wanted
            && self.current.needs_load()
        {
            let tag = self.current.begin(cx.tags, CURRENT);
            cx.send(Command::Prices(tag, Request::Current(id)));
        }
    }

    fn send_list(&self, tag: RequestTag, cursor: Option<Cursor>, cx: &mut Context) {
        let request = Request::List {
            scope: self.scope,
            archived: self.filter,
            cursor,
        };
        cx.send(Command::Prices(tag, request));
    }

    pub fn act(&mut self, intent: Intent, cx: &mut Context) {
        match intent {
            Intent::ShowAll => self.narrow(PriceScope::All),
            Intent::ShowGeneral => self.narrow(PriceScope::General),
            Intent::Filter(filter) => {
                self.filter = filter;
                self.reload();
            }
            // The grid is Single and offers every loaded row.
            Intent::Select(id) => drop(self.grid.select(id)),
            Intent::New => self.start_new(),
            Intent::Edit(id) => self.open(id, cx.language),
            Intent::Archive(id) => self.ask(id, Write::Archive),
            Intent::Unarchive(id) => self.ask(id, Write::Unarchive),
            Intent::Copy(id) => self.copy(id, cx),
            Intent::ClearFilters => {
                self.filter = ArchivedFilter::default();
                self.narrow(PriceScope::All);
            }
            Intent::Choose(pick) => self.choose(pick, cx),
            Intent::Picker(event) => self.picked(event, cx),
            Intent::ClearClient => {
                if let Some(form) = self.form_mut() {
                    form.client = None;
                }
            }
            Intent::OpenLookup => self.lookup = Some(Lookup::default()),
            Intent::RunLookup => self.run_lookup(cx),
            Intent::CloseLookup => self.lookup = None,
            Intent::More => {
                if let Some((tag, cursor)) = self.list.more(cx.tags, LIST) {
                    self.loading_more = true;
                    self.grid.load_pending();
                    self.send_list(tag, Some(cursor), cx);
                }
            }
            Intent::Retry => self.reload(),
            Intent::Editor(intent) => {
                if let Some((tag, write)) = self.edit.act(intent, cx, WRITE) {
                    cx.send(Command::Prices(tag, Request::Write(write)));
                }
            }
        }
    }

    fn narrow(&mut self, scope: PriceScope) {
        self.scope = scope;
        self.reload();
    }

    /// The form that shows the client field.
    fn form_mut(&mut self) -> Option<&mut PriceForm> {
        match &mut self.edit.open {
            Some(open) => Some(open.draft.value_mut()),
            None => self.lookup.as_mut().map(|lookup| &mut lookup.form),
        }
    }

    /// The New action of the list, by its button or by Ctrl+N.
    pub fn start_new(&mut self) {
        self.edit.start(None, PriceForm::default());
    }

    fn open(&mut self, id: PriceId, language: Language) {
        let Some(row) = self.find(id) else {
            return;
        };
        if row.price.archived_at.is_some() {
            return;
        }
        let target = Target {
            id: row.price.id.0,
            revision: row.price.revision,
        };
        let form = form_of(row, language);
        self.edit.start(Some(target), form);
        self.grid.reveal_cursor_on_return();
    }

    fn ask(&mut self, id: PriceId, write: fn(Target) -> Write) {
        if let Some(row) = self.find(id) {
            let target = Target {
                id: row.price.id.0,
                revision: row.price.revision,
            };
            self.edit.ask(write(target));
        }
    }

    /// Picks the client of a copy of the general prices.
    fn copy(&mut self, id: Option<PriceId>, cx: &mut Context) {
        let rows = self.list.rows();
        let sources: Vec<_> = rows
            .iter()
            .filter(|row| id.is_none_or(|id| row.price.id == id))
            .filter(|row| can_copy(row))
            .map(|row| row.price.id)
            .take(MAX_COPIES)
            .collect();
        if !sources.is_empty() {
            self.choose(Pick::Copy(sources), cx);
        }
    }

    fn choose(&mut self, pick: Pick, cx: &mut Context) {
        self.pick = pick;
        self.picker.open();
        self.search(cx);
    }

    fn search(&mut self, cx: &mut Context) {
        let filtered = !self.picker.search.is_empty();
        let tag = self.picker.choices.refresh(cx.tags, CLIENTS, filtered);
        let request = Request::Clients {
            search: self.picker.search.clone(),
            cursor: None,
        };
        cx.send(Command::Prices(tag, request));
    }

    fn picked(&mut self, event: PickerEvent<ClientId>, cx: &mut Context) {
        match event {
            PickerEvent::Search => self.search(cx),
            PickerEvent::More => {
                if let Some((tag, cursor)) = self.picker.choices.more(cx.tags, CLIENTS) {
                    let request = Request::Clients {
                        search: self.picker.search.clone(),
                        cursor: Some(cursor),
                    };
                    cx.send(Command::Prices(tag, request));
                }
            }
            // Clients are created in their own module.
            PickerEvent::Create => {}
            PickerEvent::Chosen(id) => self.chosen(id),
        }
    }

    fn chosen(&mut self, id: ClientId) {
        let found = self.picker.choices.rows().iter().find(|row| row.id == id);
        let name = found.map(|row| row.name.clone()).unwrap_or_default();
        match std::mem::take(&mut self.pick) {
            Pick::Scope => {
                self.scope_name = name;
                self.narrow(PriceScope::Client(id));
            }
            Pick::Form => {
                if let Some(form) = self.form_mut() {
                    form.client = Some((id, name));
                }
            }
            Pick::Copy(sources) => {
                self.copying = (sources.len(), name);
                let copy = CopyPrices {
                    client: id,
                    sources,
                };
                self.edit.ask(Write::Copy(copy));
            }
        }
    }

    fn run_lookup(&mut self, cx: &mut Context) {
        let Some(lookup) = &mut self.lookup else {
            return;
        };
        match lookup.form.key() {
            Ok(key) => {
                lookup.errors.clear();
                lookup.asked = Some(key.clone());
                let tag = lookup.result.begin(cx.tags, LOOKUP);
                cx.send(Command::Prices(tag, Request::Resolve(key)));
            }
            Err(errors) => lookup.errors = errors,
        }
    }
}

/// Only an active general price is copied to a client.
pub fn can_copy(row: &PriceRow) -> bool {
    row.price.client.is_none() && row.price.archived_at.is_none()
}

fn choices(page: Page<(ClientId, String, String)>) -> Page<Choice<ClientId>> {
    let rows = page.rows.into_iter();
    Page {
        rows: rows
            .map(|(id, name, detail)| Choice { id, name, detail })
            .collect(),
        next: page.next,
        total: None,
    }
}
