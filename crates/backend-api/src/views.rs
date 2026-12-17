//! Saved views: a named, versioned snapshot of a grid's state.
//!
//! Only the graphical interface keeps views, so [`ViewAdmin`] is not part of
//! [`crate::BusinessBackend`] and the `view.*` operations are hidden from the
//! command line and from MCP.

use serde::{Deserialize, Serialize};
use wl_domain::RecordId;

use crate::{BackendError, Result, ViewProblem};

const MAX_NAME_CHARS: usize = 80;
const MAX_COLUMNS: usize = 64;
const MAX_IDENTIFIER_BYTES: usize = 64;

macro_rules! identifiers {
    ($($(#[$meta:meta])* $name:ident),+ $(,)?) => {
        $(
            $(#[$meta])*
            #[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
            #[serde(try_from = "String", into = "String")]
            pub struct $name(String);

            impl $name {
                /// Lowercase ASCII letters, digits, `_` and `.`; 1..=64 bytes.
                pub fn new(text: &str) -> Option<Self> {
                    let fits = (1..=MAX_IDENTIFIER_BYTES).contains(&text.len())
                        && text.bytes().all(|b| {
                            b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_' || b == b'.'
                        });
                    fits.then(|| Self(text.to_owned()))
                }

                pub fn as_str(&self) -> &str {
                    &self.0
                }
            }

            impl TryFrom<String> for $name {
                type Error = BackendError;

                fn try_from(text: String) -> Result<Self> {
                    Self::new(&text).ok_or(BackendError::InvalidValue)
                }
            }

            impl From<$name> for String {
                fn from(id: $name) -> Self {
                    id.0
                }
            }
        )+
    };
}

identifiers!(
    /// A screen that has grids, by the code of its catalogue.
    ModuleId,
    /// A column of a module's catalogue.
    ColumnId,
    /// A dashboard widget of the catalogue.
    WidgetId,
);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct ViewId(pub RecordId);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ViewKind {
    View,
    Filter,
    Dashboard,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ColumnState {
    pub id: ColumnId,
    /// Not below the catalogue's minimum for the column.
    pub width: u16,
    pub visible: bool,
    pub order: u16,
}

/// Version 1 of what a view stores. The filter and the sort are JSON text of
/// the module's typed query; the view service parses and checks them against
/// the module's catalogue, which this crate does not know.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ViewDefinition {
    pub v: u16,
    pub filter: String,
    #[serde(default)]
    pub sort: Option<String>,
    pub columns: Vec<ColumnState>,
    #[serde(default)]
    pub group_by: Option<ColumnId>,
    /// Dashboards only.
    #[serde(default)]
    pub widgets: Vec<WidgetId>,
}

impl ViewDefinition {
    pub const VERSION: u16 = 1;

    /// The checks that need no catalogue: version, column count, duplicate
    /// columns and a grid left with no visible column.
    pub fn validate(&self) -> Result<()> {
        let refuse = |problem| Err(BackendError::ViewDefinitionInvalid(problem));
        if self.v != Self::VERSION {
            return refuse(ViewProblem::UnsupportedVersion);
        }
        if self.columns.len() > MAX_COLUMNS {
            return refuse(ViewProblem::TooManyColumns);
        }
        let mut seen = std::collections::HashSet::new();
        if !self.columns.iter().all(|column| seen.insert(&column.id)) {
            return refuse(ViewProblem::DuplicateColumn);
        }
        if !self.columns.is_empty() && self.columns.iter().all(|column| !column.visible) {
            return refuse(ViewProblem::NoVisibleColumn);
        }
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SavedView {
    pub id: ViewId,
    pub revision: i64,
    pub module: ModuleId,
    pub kind: ViewKind,
    pub name: String,
    pub definition: ViewDefinition,
    /// Columns the stored definition names that the catalogue no longer has.
    pub dropped_columns: Vec<String>,
}

/// Create a view, or replace one: `id` and `expected_revision` go together.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SaveView {
    pub id: Option<ViewId>,
    pub expected_revision: Option<i64>,
    pub module: ModuleId,
    pub kind: ViewKind,
    pub name: String,
    pub definition: ViewDefinition,
}

/// A view name is 1..=80 characters once trimmed.
pub fn validate_view_name(name: &str) -> Result<()> {
    if (1..=MAX_NAME_CHARS).contains(&name.trim().chars().count()) {
        Ok(())
    } else {
        Err(BackendError::ViewDefinitionInvalid(ViewProblem::Name))
    }
}

impl SaveView {
    pub fn validate(&self) -> Result<()> {
        validate_view_name(&self.name)?;
        self.definition.validate()
    }
}

/// Saved views of the graphical interface.
pub trait ViewAdmin {
    fn list_views(&self, module: ModuleId, kind: ViewKind) -> Result<Vec<SavedView>>;
    /// `VIEW_NAME_TAKEN` when another view of the module and kind has the same
    /// folded name; `VIEW_DEFINITION_INVALID` for a definition the module
    /// does not accept.
    fn save_view(&self, request: &SaveView) -> Result<SavedView>;
    fn rename_view(&self, id: ViewId, name: String, expected_revision: i64) -> Result<SavedView>;
    fn delete_view(&self, id: ViewId, expected_revision: i64) -> Result<()>;
}
