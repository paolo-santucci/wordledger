//! The grid catalogues of the modules that keep saved views. A catalogue is
//! code: the module knows its columns and the typed query a stored filter or sort
//! must be. A module without a catalogue keeps no views.

use wl_backend_api::{JobQuery, JobSortKey, ModuleId, SortSpec, ViewProblem};

use super::{ColumnCatalog, ColumnSpec};

/// One module's catalogue: its columns, and the parsers that say whether a
/// stored filter or sort is of that module.
struct ModuleCatalog {
    module: ModuleId,
    columns: Vec<ColumnSpec>,
    filter_is_valid: fn(&str) -> bool,
    sort_is_valid: fn(&str) -> bool,
}

impl ColumnCatalog for ModuleCatalog {
    fn module(&self) -> &ModuleId {
        &self.module
    }

    fn columns(&self) -> &[ColumnSpec] {
        &self.columns
    }

    fn check_filter(&self, filter: &str) -> Result<(), ViewProblem> {
        (self.filter_is_valid)(filter)
            .then_some(())
            .ok_or(ViewProblem::UnknownFilter)
    }

    fn check_sort(&self, sort: &str) -> Result<(), ViewProblem> {
        (self.sort_is_valid)(sort)
            .then_some(())
            .ok_or(ViewProblem::UnknownSortKey)
    }
}

fn columns(specs: &[(&str, u16)]) -> Vec<ColumnSpec> {
    specs
        .iter()
        .filter_map(|(id, min_width)| {
            Some(ColumnSpec {
                id: wl_backend_api::ColumnId::new(id)?,
                min_width: *min_width,
            })
        })
        .collect()
}

fn module(code: &str) -> ModuleId {
    ModuleId::new(code).expect("a catalogue names its module in the identifier alphabet")
}

fn jobs() -> ModuleCatalog {
    ModuleCatalog {
        module: module("jobs"),
        columns: columns(&[
            ("code", 48),
            ("name", 64),
            ("client", 64),
            ("project", 64),
            ("deadline_at", 64),
            ("status", 48),
            ("total", 64),
        ]),
        filter_is_valid: |text| serde_json::from_str::<JobQuery>(text).is_ok(),
        sort_is_valid: |text| serde_json::from_str::<SortSpec<JobSortKey>>(text).is_ok(),
    }
}

/// The dashboard keeps its widget order only: it has no grid, no filter and no
/// sort of its own.
fn dashboard() -> ModuleCatalog {
    ModuleCatalog {
        module: module("dashboard"),
        columns: Vec::new(),
        filter_is_valid: |text| text == "{}",
        sort_is_valid: |_| false,
    }
}

/// The catalogues of every module that keeps saved views.
pub fn builtin_catalogs() -> Vec<Box<dyn ColumnCatalog>> {
    vec![Box::new(jobs()), Box::new(dashboard())]
}
