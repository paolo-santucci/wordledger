//! Column order, width and visibility of one grid (C38, C39, C71).
//!
//! Every change the pointer can make has a keyboard intent, and the layout
//! refuses what would leave the grid unusable: no visible column. Widths are
//! whole points so a layout round-trips through a stored view (`ColumnState`).

use std::collections::HashSet;

use wl_backend_api::{ColumnId, ColumnState};

/// What one Alt+arrow, or one arrow key on a focused resizer, changes.
pub const RESIZE_STEP: u16 = 8;

/// One column of a module's catalogue.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ColumnDef {
    pub id: ColumnId,
    /// The width never goes below this.
    pub min_width: u16,
    pub default_width: u16,
}

/// A column change a keyboard (or a menu) can ask for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ColumnIntent {
    /// Alt+Left: swap with the previous visible column.
    MoveLeft,
    /// Alt+Right: swap with the next visible column.
    MoveRight,
    /// Alt+Right on the resizer: one step wider.
    Widen,
    /// One step narrower, down to the minimum.
    Narrow,
    Hide,
    Show,
    /// The catalogue width.
    ResetWidth,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LayoutRefusal {
    UnknownColumn,
    /// At least one column stays visible.
    LastVisible,
    /// The column is already first or last.
    AtEdge,
    /// A catalogue needs one column, each with its own id.
    InvalidCatalogue,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ColumnEntry {
    pub id: ColumnId,
    pub width: u16,
    pub visible: bool,
}

#[derive(Debug, Clone)]
pub struct ColumnLayout {
    defs: Vec<ColumnDef>,
    entries: Vec<ColumnEntry>,
}

impl ColumnLayout {
    pub fn new(defs: Vec<ColumnDef>) -> Result<Self, LayoutRefusal> {
        let mut seen = HashSet::new();
        if defs.is_empty() || !defs.iter().all(|def| seen.insert(&def.id)) {
            return Err(LayoutRefusal::InvalidCatalogue);
        }
        let entries = defs.iter().map(default_entry).collect();
        Ok(Self { defs, entries })
    }

    /// Every column, in display order, hidden ones included.
    pub fn entries(&self) -> &[ColumnEntry] {
        &self.entries
    }

    pub fn visible(&self) -> impl Iterator<Item = &ColumnEntry> {
        self.entries.iter().filter(|entry| entry.visible)
    }

    #[cfg(test)]
    pub fn width(&self, id: &ColumnId) -> Option<u16> {
        self.position(id).map(|index| self.entries[index].width)
    }

    pub fn apply(&mut self, id: &ColumnId, intent: ColumnIntent) -> Result<(), LayoutRefusal> {
        let index = self.position(id).ok_or(LayoutRefusal::UnknownColumn)?;
        match intent {
            ColumnIntent::MoveLeft => self.swap_with_visible(index, Side::Before),
            ColumnIntent::MoveRight => self.swap_with_visible(index, Side::After),
            ColumnIntent::Widen => {
                let wider = self.entries[index].width.saturating_add(RESIZE_STEP);
                self.resize(id, wider).map(drop)
            }
            ColumnIntent::Narrow => {
                let narrower = self.entries[index].width.saturating_sub(RESIZE_STEP);
                self.resize(id, narrower).map(drop)
            }
            ColumnIntent::Hide => self.hide(index),
            ColumnIntent::Show => {
                self.entries[index].visible = true;
                Ok(())
            }
            ColumnIntent::ResetWidth => {
                self.entries[index].width = self.defs[self.def_index(id)].default_width;
                Ok(())
            }
        }
    }

    /// Sets the width, not below the catalogue minimum; returns what applied.
    pub fn resize(&mut self, id: &ColumnId, width: u16) -> Result<u16, LayoutRefusal> {
        let index = self.position(id).ok_or(LayoutRefusal::UnknownColumn)?;
        let minimum = self.defs[self.def_index(id)].min_width;
        let applied = width.max(minimum);
        self.entries[index].width = applied;
        Ok(applied)
    }

    /// The state a saved view stores, one row per column in display order.
    pub fn states(&self) -> Vec<ColumnState> {
        let rows = self.entries.iter().zip(0u16..);
        rows.map(|(entry, order)| ColumnState {
            id: entry.id.clone(),
            width: entry.width,
            visible: entry.visible,
            order,
        })
        .collect()
    }

    /// Applies a stored layout. Columns the catalogue no longer has are
    /// dropped and returned; catalogue columns the view lacks go last with
    /// their defaults. A layout with no visible column is refused and changes
    /// nothing.
    pub fn restore(&mut self, states: &[ColumnState]) -> Result<Vec<ColumnId>, LayoutRefusal> {
        let mut known: Vec<&ColumnState> = Vec::new();
        let mut dropped = Vec::new();
        for state in states {
            if self.def_position(&state.id).is_some() {
                known.push(state);
            } else {
                dropped.push(state.id.clone());
            }
        }
        known.sort_by_key(|state| state.order);
        let mut entries: Vec<ColumnEntry> = known.iter().map(|state| self.stored(state)).collect();
        let stored: HashSet<&ColumnId> = known.iter().map(|state| &state.id).collect();
        let missing = self.defs.iter().filter(|def| !stored.contains(&def.id));
        entries.extend(missing.map(default_entry));
        if !entries.iter().any(|entry| entry.visible) {
            return Err(LayoutRefusal::LastVisible);
        }
        self.entries = entries;
        Ok(dropped)
    }

    fn stored(&self, state: &ColumnState) -> ColumnEntry {
        let minimum = self.defs[self.def_index(&state.id)].min_width;
        ColumnEntry {
            id: state.id.clone(),
            width: state.width.max(minimum),
            visible: state.visible,
        }
    }

    fn hide(&mut self, index: usize) -> Result<(), LayoutRefusal> {
        let others_visible = self
            .entries
            .iter()
            .enumerate()
            .any(|(other, entry)| other != index && entry.visible);
        if !others_visible {
            return Err(LayoutRefusal::LastVisible);
        }
        self.entries[index].visible = false;
        Ok(())
    }

    fn swap_with_visible(&mut self, index: usize, side: Side) -> Result<(), LayoutRefusal> {
        let neighbour = match side {
            Side::Before => (0..index).rev().find(|&i| self.entries[i].visible),
            Side::After => (index + 1..self.entries.len()).find(|&i| self.entries[i].visible),
        };
        let neighbour = neighbour.ok_or(LayoutRefusal::AtEdge)?;
        self.entries.swap(index, neighbour);
        Ok(())
    }

    fn position(&self, id: &ColumnId) -> Option<usize> {
        self.entries.iter().position(|entry| &entry.id == id)
    }

    fn def_position(&self, id: &ColumnId) -> Option<usize> {
        self.defs.iter().position(|def| &def.id == id)
    }

    /// The catalogue row of a column the layout already holds.
    fn def_index(&self, id: &ColumnId) -> usize {
        self.def_position(id).unwrap_or_default()
    }
}

#[derive(Clone, Copy)]
enum Side {
    Before,
    After,
}

fn default_entry(def: &ColumnDef) -> ColumnEntry {
    ColumnEntry {
        id: def.id.clone(),
        width: def.default_width.max(def.min_width),
        visible: true,
    }
}
