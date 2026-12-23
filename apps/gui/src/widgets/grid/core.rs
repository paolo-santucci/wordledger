//! The query-free state of one grid (C38 to C42, AM-05): column layout,
//! selection by record id, cursor (focused row), load state and footer count.
//!
//! It holds no egui type, no query and no row data: a list tells it which ids
//! are loaded, in the backend's order, and it never sorts or counts the rows
//! themselves (FR-03, NFR-06).

#![allow(
    dead_code,
    reason = "core_view draws it and the query layer wraps it; no list does yet"
)]

use std::collections::BTreeSet;

use wl_backend_api::{ColumnId, ColumnState};

use super::layout::{ColumnDef, ColumnIntent, ColumnLayout, LayoutRefusal};
use super::selection::{Selection, SelectionRefusal};

/// Most that the default column widths may sum to, without the 36pt lead
/// column, so that the minimum window shows every default column (AM-05).
const MAX_DEFAULT_WIDTH: u32 = 750;

/// What a list lets the user select.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SelectionMode {
    /// Rows without a stable backend key: read-only.
    None,
    /// One record at a time.
    Single,
    /// C41 multi-selection, capped.
    Multi,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SelectRefusal {
    /// The list is [`SelectionMode::None`].
    NotSelectable,
    /// The selection would pass the cap; the view shows the notice.
    CapReached { cap: usize },
}

impl From<SelectionRefusal> for SelectRefusal {
    fn from(refusal: SelectionRefusal) -> Self {
        let SelectionRefusal::CapReached { cap } = refusal;
        Self::CapReached { cap }
    }
}

/// How the footer states the count (C42). The loaded count is never shown as
/// the total: `OfTotal` exists only when the backend supplied one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FooterCount {
    Loaded(usize),
    OfTotal { loaded: usize, total: u64 },
}

#[derive(Debug, Clone)]
pub struct GridCore<I> {
    layout: ColumnLayout,
    mode: SelectionMode,
    selection: Selection<I>,
    cursor: Option<I>,
    /// The count of the last page that arrived; a later page that is pending
    /// or failed leaves it, because its rows stay on screen (AM-05).
    counted: Option<FooterCount>,
    failed: bool,
    reveal_cursor: bool,
}

impl<I: Ord + Clone> GridCore<I> {
    /// Refuses, as an invalid catalogue, default widths over 750pt.
    pub fn new(columns: Vec<ColumnDef>, mode: SelectionMode) -> Result<Self, LayoutRefusal> {
        let width: u32 = columns
            .iter()
            .map(|def| u32::from(def.default_width.max(def.min_width)))
            .sum();
        if width > MAX_DEFAULT_WIDTH {
            return Err(LayoutRefusal::InvalidCatalogue);
        }
        Self::without_width_limit(columns, mode)
    }

    /// For the query layer only, whose catalogues may be wider than the limit
    /// and scroll sideways.
    pub(super) fn without_width_limit(
        columns: Vec<ColumnDef>,
        mode: SelectionMode,
    ) -> Result<Self, LayoutRefusal> {
        Ok(Self {
            layout: ColumnLayout::new(columns)?,
            mode,
            selection: Selection::default(),
            cursor: None,
            counted: None,
            failed: false,
            reveal_cursor: false,
        })
    }

    pub fn mode(&self) -> SelectionMode {
        self.mode
    }

    pub fn layout(&self) -> &ColumnLayout {
        &self.layout
    }

    pub fn apply_column(
        &mut self,
        column: &ColumnId,
        intent: ColumnIntent,
    ) -> Result<(), LayoutRefusal> {
        self.layout.apply(column, intent)
    }

    pub fn resize_column(&mut self, column: &ColumnId, width: u16) -> Result<u16, LayoutRefusal> {
        self.layout.resize(column, width)
    }

    /// Applies a stored layout; returns the columns the catalogue lost.
    pub fn restore_layout(
        &mut self,
        stored: &[ColumnState],
    ) -> Result<Vec<ColumnId>, LayoutRefusal> {
        self.layout.restore(stored)
    }

    pub fn selection(&self) -> &Selection<I> {
        &self.selection
    }

    /// For the grid widgets, which toggle and select all (C41).
    pub(super) fn selection_mut(&mut self) -> &mut Selection<I> {
        &mut self.selection
    }

    /// Single replaces the selection, Multi adds to it.
    pub fn select(&mut self, id: I) -> Result<(), SelectRefusal> {
        match self.mode {
            SelectionMode::None => return Err(SelectRefusal::NotSelectable),
            SelectionMode::Single => self.selection.only(id),
            SelectionMode::Multi => self.selection.select(id)?,
        }
        Ok(())
    }

    pub fn clear_selection(&mut self) {
        self.selection.clear();
    }

    pub fn cursor(&self) -> Option<&I> {
        self.cursor.as_ref()
    }

    pub fn set_cursor(&mut self, id: Option<I>) {
        self.cursor = id;
    }

    /// A page arrived, with the ids of every loaded row: selected ids and the
    /// cursor that are not among them are dropped (FR-06).
    pub fn loaded(&mut self, ids: &[I], total: Option<u64>) {
        let kept: BTreeSet<&I> = ids
            .iter()
            .filter(|id| self.selection.contains(id))
            .collect();
        self.selection.retain(|id| kept.contains(id));
        if self.cursor.as_ref().is_some_and(|id| !ids.contains(id)) {
            self.cursor = None;
        }
        self.count_loaded(ids.len(), total);
    }

    /// A page arrived of which only the size is known; selection and cursor
    /// stay.
    pub(super) fn count_loaded(&mut self, loaded: usize, total: Option<u64>) {
        self.counted = Some(match total {
            Some(total) => FooterCount::OfTotal { loaded, total },
            None => FooterCount::Loaded(loaded),
        });
        self.failed = false;
    }

    pub fn load_failed(&mut self) {
        self.failed = true;
    }

    pub fn load_pending(&mut self) {
        self.failed = false;
    }

    pub fn has_failed(&self) -> bool {
        self.failed
    }

    /// `None` before the first page and when no row is loaded.
    pub fn footer(&self) -> Option<FooterCount> {
        self.counted.filter(|count| {
            !matches!(
                count,
                FooterCount::Loaded(0) | FooterCount::OfTotal { loaded: 0, .. }
            )
        })
    }

    /// The last count as received, zero included.
    pub(super) fn counted(&self) -> Option<FooterCount> {
        self.counted
    }

    /// Asks the next frame to scroll the cursor row into view (FR-13).
    pub fn reveal_cursor_on_return(&mut self) {
        self.reveal_cursor = true;
    }

    /// The row to scroll to, once. Nothing when the cursor was dropped.
    pub fn take_reveal(&mut self) -> Option<I> {
        let asked = std::mem::take(&mut self.reveal_cursor);
        self.cursor.clone().filter(|_| asked)
    }
}
