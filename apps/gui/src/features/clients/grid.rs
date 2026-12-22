//! The three lists of the module on the grid core (V05, V08, V92): their
//! column catalogues, the loaded rows as the grid reads them, and the grid
//! state each one owns. A cell is a value the backend returned, formatted;
//! nothing here sorts, filters or counts.

use std::ops::{Deref, DerefMut};

use wl_backend_api::{
    ClientId, ClientRow, ColumnId, ContactId, ContactView, HistoryEntryId, HistoryEntryView,
    HistoryKind,
    input::{RegionalFormat, format_date},
};

use super::view::{coded, record_status};
use super::view_form::HISTORY_KINDS;
use crate::i18n::Catalog;
use crate::widgets::grid::layout::ColumnDef;
use crate::widgets::grid::view::{Cell, ColumnInfo, GridRows};
use crate::widgets::grid::{GridCore, SelectionMode};
use crate::widgets::paged::PagedList;
use crate::widgets::state::Panel;
use crate::widgets::status::Tone;

/// A column: its id, the context of its title and its default width.
type Column = (&'static str, &'static str, u16);

/// The narrowest a column can be made.
const MIN_WIDTH: u16 = 64;

const CLIENTS: [Column; 5] = [
    ("code", "clients.column.code", 120),
    ("name", "field.client.name", 220),
    ("company", "field.client.company", 200),
    ("country", "field.client.country", 80),
    ("status", "clients.column.status", 130),
];

const CONTACTS: [Column; 5] = [
    ("name", "field.contact.name", 190),
    ("role", "field.contact.role", 130),
    ("email", "field.contact.emails", 190),
    ("phone", "field.contact.phones", 120),
    ("status", "clients.column.status", 120),
];

const HISTORY: [Column; 5] = [
    ("occurred", "field.history.occurred_on", 110),
    ("kind", "field.history.kind", 100),
    ("text", "field.history.text", 260),
    ("due", "field.history.due_on", 110),
    ("status", "clients.column.status", 130),
];

/// The state of one list: column layout, selection and cursor by record id.
pub struct ListGrid<I>(GridCore<I>);

impl<I> Deref for ListGrid<I> {
    type Target = GridCore<I>;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl<I> DerefMut for ListGrid<I> {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
}

impl<I: Ord + Clone> ListGrid<I> {
    fn over(columns: &[Column]) -> Self {
        let def = |&(id, _, width): &Column| ColumnDef {
            id: column_id(id),
            min_width: MIN_WIDTH,
            default_width: width,
        };
        let defs = columns.iter().map(def).collect();
        // The catalogues above are constants within the width limit.
        Self(
            GridCore::new(defs, SelectionMode::Single)
                .unwrap_or_else(|_| unreachable!("the client columns are a valid catalogue")),
        )
    }

    /// The one selected record.
    pub fn selected(&self) -> Option<I> {
        self.selection().ids().next().cloned()
    }

    /// Follows a reply the list took: a page drops the ids it no longer holds,
    /// a failure keeps them with their rows.
    pub fn follow<T>(&mut self, list: &PagedList<T>, id: impl Fn(&T) -> I) {
        if list.failure().is_some() {
            self.load_failed();
        } else if list.panel() != Some(Panel::Loading) {
            let ids: Vec<I> = list.rows().iter().map(id).collect();
            self.loaded(&ids, list.total());
        }
    }
}

impl Default for ListGrid<ClientId> {
    fn default() -> Self {
        Self::over(&CLIENTS)
    }
}

impl Default for ListGrid<ContactId> {
    fn default() -> Self {
        Self::over(&CONTACTS)
    }
}

impl Default for ListGrid<HistoryEntryId> {
    fn default() -> Self {
        Self::over(&HISTORY)
    }
}

fn column_id(id: &str) -> ColumnId {
    ColumnId::new(id).unwrap_or_else(|| unreachable!("{id} is a valid column identifier"))
}

fn infos(columns: &[Column], texts: &'static Catalog) -> Vec<ColumnInfo> {
    let info = |&(id, title, _): &Column| ColumnInfo {
        id: column_id(id),
        title: texts.tr(title).to_owned(),
        numeric: false,
    };
    columns.iter().map(info).collect()
}

pub fn client_columns(texts: &'static Catalog) -> Vec<ColumnInfo> {
    infos(&CLIENTS, texts)
}

pub fn contact_columns(texts: &'static Catalog) -> Vec<ColumnInfo> {
    infos(&CONTACTS, texts)
}

pub fn history_columns(texts: &'static Catalog) -> Vec<ColumnInfo> {
    infos(&HISTORY, texts)
}

pub struct ClientRows<'a> {
    pub rows: &'a [ClientRow],
    pub texts: &'static Catalog,
}

impl GridRows<ClientId> for ClientRows<'_> {
    fn len(&self) -> usize {
        self.rows.len()
    }

    fn id(&self, index: usize) -> ClientId {
        self.rows[index].id
    }

    fn cell(&self, index: usize, column: &ColumnId) -> Cell {
        let client = &self.rows[index];
        match column.as_str() {
            "code" => Cell::text(client.code.clone()),
            "name" => Cell::text(client.name.clone()),
            "company" => Cell::text(client.company.clone().unwrap_or_default()),
            "country" => Cell::text(client.country.clone().unwrap_or_default()),
            _ => {
                let review = client.kind.needs_review;
                let (tone, status) = record_status(client.archived, review, self.texts);
                Cell::status(tone, status)
            }
        }
    }
}

pub struct ContactRows<'a> {
    pub rows: &'a [ContactView],
    pub texts: &'static Catalog,
}

impl GridRows<ContactId> for ContactRows<'_> {
    fn len(&self) -> usize {
        self.rows.len()
    }

    fn id(&self, index: usize) -> ContactId {
        self.rows[index].id
    }

    fn cell(&self, index: usize, column: &ColumnId) -> Cell {
        let contact = &self.rows[index];
        match column.as_str() {
            "name" => Cell::text(contact.name.clone()),
            "role" => Cell::text(contact.role.clone().unwrap_or_default()),
            "email" => Cell::text(primary(&contact.emails)),
            "phone" => Cell::text(primary(&contact.phones)),
            _ => {
                let archived = contact.archived_at.is_some();
                let (tone, status) = record_status(archived, false, self.texts);
                Cell::status(tone, status)
            }
        }
    }
}

fn primary(channels: &[wl_backend_api::ChannelInput]) -> String {
    let primary = channels.iter().find(|channel| channel.primary);
    primary
        .map(|channel| channel.value.clone())
        .unwrap_or_default()
}

pub struct HistoryRows<'a> {
    pub rows: &'a [HistoryEntryView],
    pub format: RegionalFormat,
    pub texts: &'static Catalog,
}

impl GridRows<HistoryEntryId> for HistoryRows<'_> {
    fn len(&self) -> usize {
        self.rows.len()
    }

    fn id(&self, index: usize) -> HistoryEntryId {
        self.rows[index].id
    }

    fn cell(&self, index: usize, column: &ColumnId) -> Cell {
        let entry = &self.rows[index];
        let date = |date| format_date(self.format, date);
        match column.as_str() {
            "occurred" => Cell::text(date(entry.occurred_on)),
            "kind" => Cell::text(coded(&entry.kind, &HISTORY_KINDS, self.texts)),
            "text" => Cell::text(entry.text.lines().next().unwrap_or_default()),
            "due" => Cell::text(entry.due_on.map(date).unwrap_or_default()),
            // Only a follow-up is open or done.
            _ if entry.kind.value != Some(HistoryKind::FollowUp) => Cell::text(""),
            _ if entry.done_at.is_some() => {
                Cell::status(Tone::Success, self.texts.tr("clients.status.done"))
            }
            _ => Cell::status(Tone::Warning, self.texts.tr("clients.status.open")),
        }
    }
}
