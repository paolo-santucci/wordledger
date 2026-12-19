//! `dashboard`: the counts and per-currency totals, read at the business date
//! the answer names (FR-81).

use wl_backend_api::DashboardBackend;

use crate::exit::Failure;
use crate::output::Reply;

#[derive(Debug, clap::Args)]
pub struct Dashboard {}

#[cfg(test)]
impl Dashboard {
    pub const OPERATIONS: &[wl_backend_api::OperationId] =
        &[wl_backend_api::OperationId::DashboardGet];
}

pub fn run<B: DashboardBackend>(backend: &B, _: Dashboard) -> Result<Reply, Failure> {
    Reply::of(&backend.dashboard()?)
}
