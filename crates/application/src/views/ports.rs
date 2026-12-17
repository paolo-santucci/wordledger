//! The ports of the view use cases. All are object-safe, so the service holds
//! them as `&dyn` and the backend composes the concrete store and catalogues.

use wl_backend_api::{ColumnId, ModuleId, Result, ViewId, ViewKind, ViewProblem};
use wl_domain::UtcTimestamp;

use crate::AuditEntry;

/// What a view stores besides its identity: the part a save or a rename
/// replaces.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ViewContent {
    pub name: String,
    /// The folded name that is unique per module and kind.
    pub name_fold: String,
    /// Canonical JSON of the `ViewDefinition`.
    pub definition: String,
    pub definition_version: u16,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewView {
    pub id: ViewId,
    pub module: ModuleId,
    pub kind: ViewKind,
    pub created_at: UtcTimestamp,
    pub content: ViewContent,
}

/// A stored view. The definition is the JSON text that was saved; it is parsed
/// and checked against the catalogue on load, not here.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredView {
    pub id: ViewId,
    pub revision: i64,
    pub module: ModuleId,
    pub kind: ViewKind,
    pub created_at: UtcTimestamp,
    pub content: ViewContent,
}

/// View persistence. Writes are revision-checked: a stale `expected_revision`
/// is `REVISION_CONFLICT`, and each commits with its audit row.
pub trait ViewStore: Send + Sync {
    /// The views of one module and kind, in a stable order.
    fn list(&self, module: &ModuleId, kind: ViewKind) -> Result<Vec<StoredView>>;
    /// `NOT_FOUND` if there is no such view.
    fn get(&self, id: ViewId) -> Result<StoredView>;
    /// `VIEW_NAME_TAKEN` when the module and kind already have the folded name.
    fn insert(&self, new: &NewView, audit: AuditEntry) -> Result<StoredView>;
    /// Replaces the content and bumps the revision; the name rule of
    /// [`ViewStore::insert`] applies.
    fn replace(
        &self,
        id: ViewId,
        expected_revision: i64,
        content: &ViewContent,
        audit: AuditEntry,
    ) -> Result<StoredView>;
    fn delete(&self, id: ViewId, expected_revision: i64, audit: AuditEntry) -> Result<()>;
}

/// A column of a module's grid, as far as a stored layout is judged by it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ColumnSpec {
    pub id: ColumnId,
    /// A saved width is not below this.
    pub min_width: u16,
}

/// What one module's grid offers. The catalogue is code, not data: it is the
/// module that knows its columns and the typed query a filter or a sort names.
pub trait ColumnCatalog: Send + Sync {
    fn module(&self) -> &ModuleId;
    fn columns(&self) -> &[ColumnSpec];
    /// The filter JSON is not a query of this module (`UnknownFilter`).
    fn check_filter(&self, filter: &str) -> std::result::Result<(), ViewProblem>;
    /// The sort JSON names a key this module does not sort by
    /// (`UnknownSortKey`).
    fn check_sort(&self, sort: &str) -> std::result::Result<(), ViewProblem>;

    fn column(&self, id: &ColumnId) -> Option<&ColumnSpec> {
        self.columns().iter().find(|column| &column.id == id)
    }
}
