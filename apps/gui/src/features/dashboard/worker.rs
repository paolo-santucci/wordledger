//! The dashboard requests, run on the worker thread. The figures are the
//! backend's answer to `dashboard.get`; the widget order is a saved view of
//! kind `dashboard`, which `ViewAdmin` (the owner's side) keeps.

use wl_backend_api::{
    BackendError, DashboardBackend, DashboardView, ModuleId, SaveView, SavedView, ViewAdmin,
    ViewDefinition, ViewId, ViewKind, WidgetId,
};

use crate::messages::Failure;
use crate::widgets::grid::view_bar::{ViewCall, execute};

/// The module of the catalogue that holds dashboard views.
const MODULE: &str = "dashboard";
/// The one saved order of the dashboard. The owner never sees the name.
const LAYOUT_NAME: &str = "layout";

/// What the views ask for. Only the last two write.
#[derive(Debug, PartialEq, Eq)]
pub enum Request {
    /// The figures.
    Load,
    /// The saved order.
    Layout,
    /// The order of every card, replacing the saved view when there is one.
    Save {
        existing: Option<(ViewId, i64)>,
        widgets: Vec<WidgetId>,
    },
    /// Back to the backend's own order: the saved view goes.
    Reset { id: ViewId, revision: i64 },
}

/// What the backend answered.
pub enum Reply {
    Dashboard(Box<DashboardView>),
    /// The dashboard views the backend holds, after a read or a write.
    Layout(Vec<SavedView>),
}

/// Whether the request only reads, which sends it to the read lane. A new
/// request that is not named here takes the write lane.
pub fn is_read(request: &Request) -> bool {
    matches!(request, Request::Load | Request::Layout)
}

pub fn handle(
    dashboard: &impl DashboardBackend,
    views: &impl ViewAdmin,
    request: Request,
) -> Result<Reply, Failure> {
    let module = ModuleId::new(MODULE).ok_or(BackendError::InvalidValue)?;
    let kind = ViewKind::Dashboard;
    let call = match request {
        Request::Load => return Ok(Reply::Dashboard(Box::new(dashboard.dashboard()?))),
        Request::Layout => return Ok(Reply::Layout(views.list_views(module, kind)?)),
        Request::Save { existing, widgets } => ViewCall::Save(SaveView {
            id: existing.map(|(id, _)| id),
            expected_revision: existing.map(|(_, revision)| revision),
            module: module.clone(),
            kind,
            name: LAYOUT_NAME.to_owned(),
            definition: ViewDefinition {
                v: ViewDefinition::VERSION,
                // The dashboard has no filter of its own: the catalogue takes the empty object.
                filter: "{}".to_owned(),
                sort: None,
                columns: Vec::new(),
                group_by: None,
                widgets,
            },
        }),
        Request::Reset { id, revision } => ViewCall::Delete {
            id,
            expected_revision: revision,
        },
    };
    Ok(Reply::Layout(execute(views, &module, kind, call)?))
}
