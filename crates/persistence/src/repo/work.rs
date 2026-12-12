//! Not implemented yet: every method answers `Unsupported`.

use wl_application::{
    StatusOwner, StoredJob, StoredMembershipChange, StoredProject, StoredSpecialStatus, WorkTx,
    query::Keyset,
};
use wl_backend_api::{
    BackendError, CatalogQuery, JobId, JobQuery, ProjectId, ProjectQuery, Result, SpecialStatusId,
};

use crate::SqliteBusinessTx;

impl WorkTx for SqliteBusinessTx<'_> {
    fn project(&mut self, _id: ProjectId) -> Result<Option<StoredProject>> {
        Err(BackendError::Unsupported)
    }

    fn list_projects(
        &mut self,
        _query: &ProjectQuery,
        _after: Option<&Keyset>,
        _limit: u16,
    ) -> Result<Vec<StoredProject>> {
        Err(BackendError::Unsupported)
    }

    fn insert_project(&mut self, _project: &StoredProject) -> Result<()> {
        Err(BackendError::Unsupported)
    }

    fn update_project(&mut self, _project: &StoredProject) -> Result<()> {
        Err(BackendError::Unsupported)
    }

    fn count_projects(&mut self) -> Result<u64> {
        Err(BackendError::Unsupported)
    }

    fn job(&mut self, _id: JobId) -> Result<Option<StoredJob>> {
        Err(BackendError::Unsupported)
    }

    fn list_jobs(
        &mut self,
        _query: &JobQuery,
        _after: Option<&Keyset>,
        _limit: u16,
    ) -> Result<Vec<StoredJob>> {
        Err(BackendError::Unsupported)
    }

    fn insert_job(&mut self, _job: &StoredJob) -> Result<()> {
        Err(BackendError::Unsupported)
    }

    fn update_job(&mut self, _job: &StoredJob) -> Result<()> {
        Err(BackendError::Unsupported)
    }

    fn count_jobs(&mut self) -> Result<u64> {
        Err(BackendError::Unsupported)
    }

    fn insert_membership_change(&mut self, _change: &StoredMembershipChange) -> Result<()> {
        Err(BackendError::Unsupported)
    }

    fn special_status(&mut self, _id: SpecialStatusId) -> Result<Option<StoredSpecialStatus>> {
        Err(BackendError::Unsupported)
    }

    fn list_special_statuses(
        &mut self,
        _query: &CatalogQuery,
        _after: Option<&Keyset>,
        _limit: u16,
    ) -> Result<Vec<StoredSpecialStatus>> {
        Err(BackendError::Unsupported)
    }

    fn insert_special_status(&mut self, _status: &StoredSpecialStatus) -> Result<()> {
        Err(BackendError::Unsupported)
    }

    fn update_special_status(&mut self, _status: &StoredSpecialStatus) -> Result<()> {
        Err(BackendError::Unsupported)
    }

    fn special_statuses_of(&mut self, _owner: StatusOwner) -> Result<Vec<SpecialStatusId>> {
        Err(BackendError::Unsupported)
    }

    fn replace_special_statuses(
        &mut self,
        _owner: StatusOwner,
        _statuses: &[SpecialStatusId],
    ) -> Result<()> {
        Err(BackendError::Unsupported)
    }
}
