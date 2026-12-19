//! The job and project operations of the mock.

use super::*;

impl WorkBackend for MockBackend {
    fn list_jobs(&self, q: &JobQuery, p: &PageRequest) -> Result<Page<JobRow>> {
        let state = self.lock()?;
        let mut page = state.jobs.page(p, |view| job_matches(view, q), job_row)?;
        // The job list reports the count of its whole query, as the store does.
        let matching = state.jobs.rows.values().filter(|view| job_matches(view, q));
        page.total = Some(u64::try_from(matching.count()).map_err(|_| BackendError::Storage)?);
        Ok(page)
    }

    fn job(&self, id: JobId) -> Result<JobView> {
        self.lock()?.jobs.get(id.0).cloned()
    }

    fn create_job(&self, r: &NewJob, key: Option<&IdempotencyKey>) -> Result<JobView> {
        let mut state = self.lock()?;
        if let Some(original) = state.jobs.replay(r, key)? {
            return Ok(original);
        }
        let currency = state.clients.get(r.client.0)?.currency.clone();
        let id = state.next_id();
        let view = job_view(id, state.jobs.next_code()?, &currency, r)?;
        state.jobs.insert(id, &view, r, key);
        Ok(view)
    }

    fn update_job(&self, id: JobId, rev: i64, p: &JobPatch) -> Result<JobView> {
        let mut state = self.lock()?;
        let mut view = state.jobs.get(id.0)?.clone();
        require_revision(view.revision, rev)?;
        patch_job(&mut view, p)?;
        view.revision += 1;
        state.jobs.rows.insert(id.0, view.clone());
        Ok(view)
    }

    listed! {
        fn list_special_statuses(q: &CatalogQuery, p: &PageRequest) -> Page<SpecialStatusView>;
        fn list_projects(q: &ProjectQuery, p: &PageRequest) -> Page<ProjectRow>;
    }

    by_id! {
        fn project(id: ProjectId) -> ProjectView;
    }

    by_revision! {
        fn update_project(id: ProjectId, rev: i64, p: &ProjectPatch) -> ProjectView;
        fn complete_project(id: ProjectId, rev: i64, at: CivilDateTime) -> ProjectView;
        fn reopen_project(id: ProjectId, rev: i64) -> ProjectView;
        fn cancel_project(id: ProjectId, rev: i64, ex: Execution) -> Outcome<ProjectView>;
        fn complete_job(id: JobId, rev: i64, at: CivilDateTime) -> JobView;
        fn reopen_job(id: JobId, rev: i64) -> JobView;
        fn reassign_job(id: JobId, rev: i64, to: Membership) -> JobView;
        fn cancel_job(id: JobId, rev: i64, ex: Execution) -> Outcome<JobView>;
    }

    scripted! {
        fn workflow() -> WorkflowView;
        fn create_project(r: &NewProject, key: Option<&IdempotencyKey>) -> ProjectView;
    }
}
