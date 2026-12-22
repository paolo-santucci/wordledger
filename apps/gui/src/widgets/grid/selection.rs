//! Multi-selection by stable record id (C40, C41).
//!
//! The set holds ids, never row positions, so it survives a refresh, a sort
//! and a page that recycles rows. "All matches" is a separate token that only
//! export may use and that dies with the query it was taken for.

use std::collections::BTreeSet;

/// Most rows one bulk action may name.
pub const MAX_SELECTED: usize = 500;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SelectionRefusal {
    /// The selection would pass [`MAX_SELECTED`]; the view shows the notice.
    CapReached { cap: usize },
}

#[derive(Debug, Clone)]
pub struct Selection<I> {
    ids: BTreeSet<I>,
}

impl<I> Default for Selection<I> {
    fn default() -> Self {
        Self {
            ids: BTreeSet::new(),
        }
    }
}

impl<I: Ord + Clone> Selection<I> {
    pub fn select(&mut self, id: I) -> Result<(), SelectionRefusal> {
        if !self.ids.contains(&id) && self.ids.len() >= MAX_SELECTED {
            return Err(SelectionRefusal::CapReached { cap: MAX_SELECTED });
        }
        self.ids.insert(id);
        Ok(())
    }

    /// All or none: a batch that would pass the cap changes nothing.
    pub fn select_all(&mut self, ids: impl IntoIterator<Item = I>) -> Result<(), SelectionRefusal> {
        let mut next = self.ids.clone();
        next.extend(ids);
        if next.len() > MAX_SELECTED {
            return Err(SelectionRefusal::CapReached { cap: MAX_SELECTED });
        }
        self.ids = next;
        Ok(())
    }

    /// Selects an unselected id, deselects a selected one.
    pub fn toggle(&mut self, id: I) -> Result<(), SelectionRefusal> {
        if self.ids.remove(&id) {
            return Ok(());
        }
        self.select(id)
    }

    /// Makes `id` the whole selection.
    pub fn only(&mut self, id: I) {
        self.ids.clear();
        self.ids.insert(id);
    }

    /// Deselects every id `keep` rejects; never adds one.
    pub fn retain(&mut self, keep: impl Fn(&I) -> bool) {
        self.ids.retain(|id| keep(id));
    }

    pub fn clear(&mut self) {
        self.ids.clear();
    }

    pub fn contains(&self, id: &I) -> bool {
        self.ids.contains(id)
    }

    pub fn len(&self) -> usize {
        self.ids.len()
    }

    pub fn is_empty(&self) -> bool {
        self.ids.is_empty()
    }

    pub fn ids(&self) -> impl Iterator<Item = &I> {
        self.ids.iter()
    }

    /// Selected ids that are not among `visible`, for the notice that a
    /// filter change hid selected rows. The selection itself is unchanged.
    pub fn missing_from(&self, visible: &[I]) -> Vec<I> {
        let visible: BTreeSet<&I> = visible.iter().collect();
        let hidden = self.ids.iter().filter(|id| !visible.contains(id));
        hidden.cloned().collect()
    }
}

/// The canonical text of the query an "all matches" choice was made under
/// (`ListQuery::canonical`). The backend hashes it where it issues cursors;
/// the GUI only compares it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QueryScope(pub(super) String);

/// Every row the query matches, not the loaded ones. Only export accepts it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AllMatches {
    pub(super) scope: QueryScope,
}
