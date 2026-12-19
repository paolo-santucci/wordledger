use wl_backend_api::{ColumnId, ModuleId, Result, ViewId, ViewKind, ViewProblem};
use wl_domain::{RecordId, UtcTimestamp};

use super::{ColumnCatalog, ColumnSpec, NewView, StoredView, ViewContent, ViewStore};
use crate::AuditEntry;

fn stored(new: &NewView) -> StoredView {
    StoredView {
        id: new.id,
        revision: 0,
        module: new.module.clone(),
        kind: new.kind,
        created_at: new.created_at,
        content: new.content.clone(),
    }
}

/// Holds nothing: it only has to satisfy the port.
struct Fake;

impl ViewStore for Fake {
    fn list(&self, _: &ModuleId, _: ViewKind) -> Result<Vec<StoredView>> {
        Ok(Vec::new())
    }
    fn get(&self, _: ViewId) -> Result<StoredView> {
        Err(wl_backend_api::BackendError::NotFound)
    }
    fn insert(&self, new: &NewView, _: AuditEntry) -> Result<StoredView> {
        Ok(stored(new))
    }
    fn replace(
        &self,
        id: ViewId,
        _: i64,
        content: &ViewContent,
        _: AuditEntry,
    ) -> Result<StoredView> {
        Ok(StoredView {
            id,
            revision: 1,
            module: ModuleId::new("jobs").unwrap(),
            kind: ViewKind::View,
            created_at: UtcTimestamp::parse_rfc3339("2026-03-02T09:00:00.000Z").unwrap(),
            content: content.clone(),
        })
    }
    fn delete(&self, _: ViewId, _: i64, _: AuditEntry) -> Result<()> {
        Ok(())
    }
}

struct Jobs(Vec<ColumnSpec>);

impl ColumnCatalog for Jobs {
    fn module(&self) -> &ModuleId {
        unreachable!("not read by these tests")
    }
    fn columns(&self) -> &[ColumnSpec] {
        &self.0
    }
    fn check_filter(&self, _: &str) -> std::result::Result<(), ViewProblem> {
        Ok(())
    }
    fn check_sort(&self, _: &str) -> std::result::Result<(), ViewProblem> {
        Err(ViewProblem::UnknownSortKey)
    }
}

#[test]
fn fr_ux_02_view_store_is_object_safe() {
    let store: &dyn ViewStore = &Fake;
    let module = ModuleId::new("jobs").unwrap();
    assert!(store.list(&module, ViewKind::View).unwrap().is_empty());
    assert!(store.get(ViewId(RecordId::from_bytes([1; 16]))).is_err());
    let _: Box<dyn ViewStore> = Box::new(Fake);
}

#[test]
fn fr_ux_02_catalog_finds_a_column_by_id() {
    let code = ColumnId::new("code").unwrap();
    let catalog = Jobs(vec![ColumnSpec {
        id: code.clone(),
        min_width: 48,
    }]);
    let dynamic: &dyn ColumnCatalog = &catalog;
    assert_eq!(dynamic.column(&code).map(|c| c.min_width), Some(48));
    assert!(dynamic.column(&ColumnId::new("other").unwrap()).is_none());
    assert_eq!(dynamic.check_sort("x"), Err(ViewProblem::UnknownSortKey));
    let _ = UtcTimestamp::parse_rfc3339("2026-03-02T09:00:00.000Z");
}
