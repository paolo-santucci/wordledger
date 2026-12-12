//! Which work the workflow mode and the owning client allow. Only new
//! membership is checked: updates, completion, reopening and cancelling work in
//! every mode (FR-16).

use wl_backend_api::{
    BackendError, ClientId, ConversionTarget, Membership, PartyKind, Result, RuleViolation,
    WorkflowMode,
};
use wl_domain::Coded;

use crate::{PartyRef, StoredSettings};

/// The stored mode. A mode this version does not know allows no new work.
pub fn workflow_mode(settings: &StoredSettings) -> Result<WorkflowMode> {
    Ok(Coded::from_stored(&settings.workflow_mode).require_known()?)
}

pub fn check_new_project(mode: WorkflowMode) -> Result<()> {
    allow(
        mode != WorkflowMode::Independent,
        RuleViolation::ModeForbidsProject,
    )
}

/// A job created in `membership`.
pub fn check_new_job(mode: WorkflowMode, membership: &Membership) -> Result<()> {
    match membership {
        Membership::Project(_) => check_project_job(mode),
        Membership::Independent => allow(
            mode != WorkflowMode::Project,
            RuleViolation::ModeRequiresProject,
        ),
    }
}

/// A job attached or moved to a project, or detached from one.
pub fn check_reassign(mode: WorkflowMode, to: &Membership) -> Result<()> {
    match to {
        Membership::Project(_) => check_project_job(mode),
        Membership::Independent => allow(
            mode != WorkflowMode::Project,
            RuleViolation::ModeForbidsDetach,
        ),
    }
}

/// A quote converted to a new project with its jobs, or to independent jobs.
pub fn check_conversion(mode: WorkflowMode, target: &ConversionTarget) -> Result<()> {
    match target {
        ConversionTarget::Project { .. } => check_new_project(mode),
        ConversionTarget::Independent => check_new_job(mode, &Membership::Independent),
    }
}

/// `owner` is the client of the project or contact a job or quote of `client`
/// refers to.
pub fn check_same_client(client: ClientId, owner: ClientId) -> Result<()> {
    allow(client == owner, RuleViolation::ClientMismatch)
}

/// Whether new work can be opened for `party`.
pub fn check_new_work_client(party: &PartyRef) -> Result<()> {
    allow(!party.archived, RuleViolation::ArchivedReference)?;
    let kind: PartyKind = Coded::from_stored(&party.kind).require_known()?;
    allow(kind == PartyKind::Client, RuleViolation::ProspectNotAllowed)
}

fn check_project_job(mode: WorkflowMode) -> Result<()> {
    allow(
        mode != WorkflowMode::Independent,
        RuleViolation::ModeForbidsProjectJob,
    )
}

fn allow(allowed: bool, rule: RuleViolation) -> Result<()> {
    if allowed {
        Ok(())
    } else {
        Err(BackendError::Rule(rule))
    }
}

#[cfg(test)]
mod tests {
    use wl_backend_api::{
        BackendError, ClientId, ConversionTarget, Membership, ProjectId, RecordId, Result,
        RuleViolation, WorkflowMode,
    };

    use super::*;
    use crate::{PartyRef, StoredSettings};

    fn refused(rule: RuleViolation) -> Result<()> {
        Err(BackendError::Rule(rule))
    }

    fn project(byte: u8) -> Membership {
        Membership::Project(ProjectId(RecordId::from_bytes([byte; 16])))
    }

    #[test]
    fn each_mode_allows_or_names_the_rule_for_new_membership() {
        use RuleViolation::*;
        use WorkflowMode::*;
        // mode, create project, job in a project, job without, detach
        let table = [
            (
                Project,
                None,
                None,
                Some(ModeRequiresProject),
                Some(ModeForbidsDetach),
            ),
            (
                Independent,
                Some(ModeForbidsProject),
                Some(ModeForbidsProjectJob),
                None,
                None,
            ),
            (Mixed, None, None, None, None),
        ];
        for (mode, new_project, with_project, without, detach) in table {
            let expected = |rule: Option<RuleViolation>| rule.map_or(Ok(()), refused);
            let into = project(1);
            let alone = Membership::Independent;
            let named = ConversionTarget::Project { name: None };

            assert_eq!(check_new_project(mode), expected(new_project), "{mode:?}");
            assert_eq!(
                check_new_job(mode, &into),
                expected(with_project),
                "{mode:?}"
            );
            assert_eq!(check_new_job(mode, &alone), expected(without), "{mode:?}");
            // Attaching and moving are both a reassignment to a project.
            assert_eq!(
                check_reassign(mode, &into),
                expected(with_project),
                "{mode:?}"
            );
            assert_eq!(check_reassign(mode, &alone), expected(detach), "{mode:?}");
            assert_eq!(
                check_conversion(mode, &named),
                expected(new_project),
                "{mode:?}"
            );
            assert_eq!(
                check_conversion(mode, &ConversionTarget::Independent),
                expected(without),
                "{mode:?}"
            );
        }
    }

    #[test]
    fn an_unknown_stored_mode_allows_nothing() {
        let settings = |code: &str| StoredSettings {
            workflow_mode: code.into(),
            default_currency: "EUR".into(),
            revision: 0,
        };

        assert_eq!(workflow_mode(&settings("mixed")), Ok(WorkflowMode::Mixed));
        assert_eq!(
            workflow_mode(&settings("from-the-future")),
            Err(BackendError::NeedsReview)
        );
    }

    #[test]
    fn a_project_or_contact_of_another_client_is_a_mismatch() {
        let [client, other] = [1, 2].map(|byte| ClientId(RecordId::from_bytes([byte; 16])));

        assert_eq!(check_same_client(client, client), Ok(()));
        assert_eq!(
            check_same_client(client, other),
            refused(RuleViolation::ClientMismatch)
        );
    }

    #[test]
    fn new_work_needs_an_active_client() {
        let party = |kind: &str, archived| PartyRef {
            kind: kind.into(),
            archived,
            currency: "EUR".into(),
            minimum_fee: None,
            minimum_fee_scope: None,
        };

        assert_eq!(check_new_work_client(&party("client", false)), Ok(()));
        assert_eq!(
            check_new_work_client(&party("client", true)),
            refused(RuleViolation::ArchivedReference)
        );
        assert_eq!(
            check_new_work_client(&party("prospect", false)),
            refused(RuleViolation::ProspectNotAllowed)
        );
        assert_eq!(
            check_new_work_client(&party("from-the-future", false)),
            Err(BackendError::NeedsReview)
        );
    }
}
