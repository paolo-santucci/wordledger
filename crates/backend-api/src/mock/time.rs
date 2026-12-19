//! The time-tracking operations of the mock. The mock keeps one timer as a
//! plain record and no clock: starting it is the only change the mock makes.
//! The other methods check the shared contract (a known session, its revision)
//! and answer what a test queued, else `UNSUPPORTED`.

use super::*;

/// The mock reads no clock, so a started timer has run for no time.
fn started_timer(session: RecordId, job: JobId) -> Result<TimerView> {
    Ok(TimerView {
        session: TimeSessionId(session),
        revision: 0,
        job,
        state: SessionState::Running,
        elapsed_seconds: 0,
        running_since: Some(created_at()?),
        clock_went_back: false,
    })
}

impl TimeBackend for MockBackend {
    fn active_timer(&self) -> Result<Option<TimerView>> {
        Ok(self.lock()?.timer.clone())
    }

    fn start_timer(&self, job: JobId) -> Result<TimerView> {
        self.known_revision(job.0)?;
        let mut state = self.lock()?;
        if state.timer.is_some() {
            return Err(BackendError::TimerActive);
        }
        let session = state.next_id();
        let view = started_timer(session, job)?;
        state.known.insert(session, view.revision);
        state.timer = Some(view.clone());
        Ok(view)
    }

    fn list_time_entries(
        &self,
        q: &TimeEntryQuery,
        p: &PageRequest,
    ) -> Result<Page<TimeEntryView>> {
        self.scripted_page("list_time_entries", p, &(q, p))
    }

    fn correct_time_entry(&self, req: &CorrectTimeEntry) -> Result<Outcome<TimeEntryView>> {
        req.validate()?;
        self.at_revision(req.entry.0, req.expected_revision)?;
        self.scripted("correct_time_entry", &(req,))
    }

    by_revision! {
        fn pause_timer(id: TimeSessionId, rev: i64) -> TimerView;
        fn resume_timer(id: TimeSessionId, rev: i64) -> TimerView;
        fn stop_timer(id: TimeSessionId, rev: i64) -> TimeEntryView;
    }
}

impl TimeAdmin for MockBackend {
    fn recover_timer(
        &self,
        id: TimeSessionId,
        choice: Recovery,
        rev: i64,
    ) -> Result<RecoveryOutcome> {
        self.at_revision(id.0, rev)?;
        self.scripted("recover_timer", &(id, choice, rev))
    }

    fn apply_time(&self, req: &ApplyTime) -> Result<Outcome<JobView>> {
        self.known_revision(req.entry.0)?;
        self.at_revision(req.job_line.0, req.expected_job_revision)?;
        self.scripted("apply_time", &(req,))
    }
}
