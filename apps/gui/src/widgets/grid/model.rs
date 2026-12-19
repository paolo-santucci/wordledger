//! The state of one shared grid: the typed query it asks the backend, the
//! column layout, the selection and the footer count (C38 to C42).
//!
//! The model never receives the loaded rows. Sorting, grouping and filtering
//! change the query and bump the generation; the rows that answer come from
//! the backend in the order it chose. Rendering and strings belong to the grid
//! widget.

use std::collections::BTreeSet;

use wl_backend_api::{
    ColumnId, ColumnState, Direction, InvoiceQuery, InvoiceSortKey, JobQuery, JobSortKey,
    ListQuery, SortSpec,
};

use super::layout::{ColumnDef, ColumnIntent, ColumnLayout, LayoutRefusal};
use super::selection::{AllMatches, QueryScope, Selection};

/// A list query the grid can drive: one sort key type and a sort it owns.
pub trait GridQuery: ListQuery + Clone + PartialEq {
    type Key: Copy + Eq;

    fn sort(&self) -> SortSpec<Self::Key>;
    fn set_sort(&mut self, sort: SortSpec<Self::Key>);
    /// What "no column sorted" means for this list.
    fn default_sort() -> SortSpec<Self::Key>;
}

impl GridQuery for JobQuery {
    type Key = JobSortKey;

    fn sort(&self) -> SortSpec<JobSortKey> {
        self.sort
    }

    fn set_sort(&mut self, sort: SortSpec<JobSortKey>) {
        self.sort = sort;
    }

    fn default_sort() -> SortSpec<JobSortKey> {
        SortSpec::default()
    }
}

impl GridQuery for InvoiceQuery {
    type Key = InvoiceSortKey;

    fn sort(&self) -> SortSpec<InvoiceSortKey> {
        self.sort
    }

    fn set_sort(&mut self, sort: SortSpec<InvoiceSortKey>) {
        self.sort = sort;
    }

    fn default_sort() -> SortSpec<InvoiceSortKey> {
        SortSpec::default()
    }
}

/// A column of the catalogue and the backend key that sorts it, if any.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ColumnSpec<K> {
    pub def: ColumnDef,
    /// `None`: the backend cannot order by this column; it is not sortable.
    pub sort: Option<K>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SortRefusal {
    UnknownColumn,
    NotSortable,
}

/// How the footer states the count (C42). The loaded count is never shown as
/// the total: `OfTotal` exists only when the backend supplied one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FooterCount {
    Loaded(usize),
    OfTotal { loaded: usize, total: u64 },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Load {
    Pending,
    Loaded { count: usize, total: Option<u64> },
    Failed,
}

pub struct GridModel<Q: GridQuery, I> {
    columns: Vec<(ColumnId, Option<Q::Key>)>,
    layout: ColumnLayout,
    query: Q,
    group: Option<ColumnId>,
    collapsed: BTreeSet<String>,
    selection: Selection<I>,
    generation: u64,
    load: Load,
}

impl<Q: GridQuery, I: Ord + Clone> GridModel<Q, I> {
    pub fn new(columns: Vec<ColumnSpec<Q::Key>>, query: Q) -> Result<Self, LayoutRefusal> {
        let keys = columns
            .iter()
            .map(|column| (column.def.id.clone(), column.sort))
            .collect();
        let defs = columns.into_iter().map(|column| column.def).collect();
        Ok(Self {
            columns: keys,
            layout: ColumnLayout::new(defs)?,
            query,
            group: None,
            collapsed: BTreeSet::new(),
            selection: Selection::default(),
            generation: 0,
            load: Load::Pending,
        })
    }

    /// The query to send for the first page of the current state.
    pub fn query(&self) -> &Q {
        &self.query
    }

    /// Bumped by every change of the query. A reply tagged with an older
    /// generation answers a question nobody asks any more.
    #[cfg(test)]
    pub fn generation(&self) -> u64 {
        self.generation
    }

    #[cfg(test)]
    pub fn is_current(&self, generation: u64) -> bool {
        self.generation == generation
    }

    /// The direction a column is sorted in, for its header indicator.
    pub fn sort_state(&self, column: &ColumnId) -> Option<Direction> {
        let key = self.key_of(column).ok()?;
        let sort = self.query.sort();
        (sort.key == key).then_some(sort.direction)
    }

    /// One header activation: ascending, descending, then the list default.
    /// The default column alternates between its default direction and the
    /// opposite one.
    pub fn toggle_sort(&mut self, column: &ColumnId) -> Result<Q, SortRefusal> {
        let key = self.key_of(column)?;
        let current = self.query.sort();
        let default = Q::default_sort();
        let next = if current.key != key {
            sorted(current.group, key, Direction::Asc)
        } else if key == default.key {
            sorted(current.group, key, opposite(current.direction))
        } else if current.direction == Direction::Asc {
            sorted(current.group, key, Direction::Desc)
        } else {
            sorted(current.group, default.key, default.direction)
        };
        Ok(self.emit_sort(next))
    }

    /// Groups by a column: its key becomes the primary backend sort, so
    /// groups are contiguous across pages.
    pub fn set_group(&mut self, column: &ColumnId) -> Result<Q, SortRefusal> {
        let key = self.key_of(column)?;
        let current = self.query.sort();
        self.group = Some(column.clone());
        self.collapsed.clear();
        Ok(self.emit_sort(sorted(Some(key), current.key, current.direction)))
    }

    /// Ungroups. The selection stays.
    pub fn clear_group(&mut self) -> Q {
        let current = self.query.sort();
        self.group = None;
        self.collapsed.clear();
        self.emit_sort(sorted(None, current.key, current.direction))
    }

    pub fn group(&self) -> Option<&ColumnId> {
        self.group.as_ref()
    }

    pub fn toggle_group_collapsed(&mut self, group_value: &str) {
        if !self.collapsed.remove(group_value) {
            self.collapsed.insert(group_value.to_owned());
        }
    }

    pub fn is_group_collapsed(&self, group_value: &str) -> bool {
        self.collapsed.contains(group_value)
    }

    /// Whether the backend can order by this column.
    pub fn is_sortable(&self, column: &ColumnId) -> bool {
        self.key_of(column).is_ok()
    }

    /// Applies a saved view: its query, with the sort it carries, replaces the
    /// current one and `group` is the column that sort is grouped by.
    pub fn apply_saved(&mut self, query: Q, group: Option<ColumnId>) -> Q {
        let grouped = query.sort().group.is_some();
        self.group = group.filter(|column| grouped && self.is_sortable(column));
        self.collapsed.clear();
        self.query = query;
        self.generation += 1;
        self.query.clone()
    }

    /// Lets the caller change filters; the sort is the model's, so it is put
    /// back afterwards. `None` when nothing changed.
    pub fn edit_filters(&mut self, change: impl FnOnce(&mut Q)) -> Option<Q> {
        let before = self.query.clone();
        let sort = self.query.sort();
        change(&mut self.query);
        self.query.set_sort(sort);
        if self.query == before {
            return None;
        }
        self.generation += 1;
        Some(self.query.clone())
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

    /// Applies a saved view's columns; returns the ones the catalogue lost.
    pub fn restore_layout(
        &mut self,
        states: &[ColumnState],
    ) -> Result<Vec<ColumnId>, LayoutRefusal> {
        self.layout.restore(states)
    }

    pub fn selection(&self) -> &Selection<I> {
        &self.selection
    }

    pub fn selection_mut(&mut self) -> &mut Selection<I> {
        &mut self.selection
    }

    /// "All matches", for export only; valid while the query is unchanged.
    pub fn export_all_matches(&self) -> AllMatches {
        AllMatches {
            scope: self.scope(),
        }
    }

    pub fn is_current_scope(&self, token: &AllMatches) -> bool {
        token.scope == self.scope()
    }

    /// A page arrived: how many rows are loaded and what the backend counted.
    pub fn loaded(&mut self, count: usize, total: Option<u64>) {
        self.load = Load::Loaded { count, total };
    }

    pub fn load_failed(&mut self) {
        self.load = Load::Failed;
    }

    /// `None` before the first page and after a failed query.
    pub fn footer(&self) -> Option<FooterCount> {
        match self.load {
            Load::Loaded {
                count,
                total: Some(total),
            } => Some(FooterCount::OfTotal {
                loaded: count,
                total,
            }),
            Load::Loaded { count, total: None } => Some(FooterCount::Loaded(count)),
            Load::Pending | Load::Failed => None,
        }
    }

    fn scope(&self) -> QueryScope {
        QueryScope(self.query.canonical())
    }

    fn key_of(&self, column: &ColumnId) -> Result<Q::Key, SortRefusal> {
        let (_, key) = self
            .columns
            .iter()
            .find(|(id, _)| id == column)
            .ok_or(SortRefusal::UnknownColumn)?;
        key.ok_or(SortRefusal::NotSortable)
    }

    fn emit_sort(&mut self, sort: SortSpec<Q::Key>) -> Q {
        self.query.set_sort(sort);
        self.generation += 1;
        self.query.clone()
    }
}

fn sorted<K>(group: Option<K>, key: K, direction: Direction) -> SortSpec<K> {
    SortSpec {
        group,
        key,
        direction,
    }
}

fn opposite(direction: Direction) -> Direction {
    match direction {
        Direction::Asc => Direction::Desc,
        Direction::Desc => Direction::Asc,
    }
}
