//! What the three template lists share to draw on the grid core.

use std::hash::Hash;

use wl_backend_api::ColumnId;

use crate::i18n::Catalog;
use crate::widgets::grid::core::{GridCore, SelectionMode};
use crate::widgets::grid::layout::ColumnDef;
use crate::widgets::grid::view::ColumnInfo;

/// A column as its id, the context of its title and its width.
pub type Spec = (&'static str, &'static str, u16);

/// Narrowest a column of these lists is resized to.
const MIN_WIDTH: u16 = 64;

/// The grid state of a list; the widths of `columns` fit the minimum window.
pub fn core<I: Ord + Clone + Hash>(columns: &[Spec], mode: SelectionMode) -> GridCore<I> {
    let defs = columns.iter().map(|(id, _, width)| ColumnDef {
        id: column(id),
        min_width: MIN_WIDTH,
        default_width: *width,
    });
    GridCore::new(defs.collect(), mode).expect("the columns of a template list fit")
}

pub fn infos(columns: &[Spec], texts: &'static Catalog) -> Vec<ColumnInfo> {
    let infos = columns.iter().map(|(id, context, _)| ColumnInfo {
        id: column(id),
        title: texts.tr(context).to_owned(),
        numeric: *id == "offset",
    });
    infos.collect()
}

fn column(id: &str) -> ColumnId {
    ColumnId::new(id).expect("a valid column id")
}
