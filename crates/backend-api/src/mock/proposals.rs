//! The proposal operations of the mock: an in-memory map of inert records.
//!
//! The mock holds no business rule. A proposal is stored as prepared, with an
//! empty plan: whether its target would succeed is proven against the local
//! backend only. The review, approval and execution of a proposal are the
//! graphical interface's `ProposalAdmin`, which the mock does not implement.

use super::*;

/// Dry-run plans carry a token of 64 hexadecimal digits; the mock binds nothing.
const EMPTY_TOKEN: &str = "0000000000000000000000000000000000000000000000000000000000000000";

fn empty_plan(operation: OperationId) -> Plan {
    Plan {
        operation,
        affected: Vec::new(),
        consequences: Vec::new(),
        financial: None,
        provisional: Vec::new(),
        token: PlanToken(EMPTY_TOKEN.to_owned()),
    }
}

fn proposal_view(id: RecordId, request: &CreateProposal) -> Result<ProposalView> {
    let kind = request.action.target();
    let created_at = created_at()?;
    Ok(ProposalView {
        id: ProposalId(id),
        revision: 0,
        kind,
        state: ProposalState::Prepared,
        reason: None,
        source: ExternalInterface::Cli,
        created_at,
        expires_at: wl_domain::proposal::expires_at(created_at)
            .ok_or(BackendError::InvalidValue)?,
        reviewed_at: None,
        executed_at: None,
        targets: Vec::new(),
        preview: empty_plan(kind),
        last_failure: None,
        result: None,
    })
}

fn proposal_matches(view: &ProposalView, query: &ProposalQuery) -> bool {
    query.state.is_none_or(|state| view.state == state)
        && query.source.is_none_or(|source| view.source == source)
}

impl ProposalBackend for MockBackend {
    fn simulate_proposal(&self, req: &CreateProposal) -> Result<Plan> {
        req.validate()?;
        Ok(empty_plan(req.action.target()))
    }

    fn create_proposal(&self, req: &CreateProposal) -> Result<ProposalView> {
        req.validate()?;
        let mut state = self.lock()?;
        let key = Some(&req.idempotency_key);
        if let Some(original) = state.proposals.replay(req, key)? {
            return Ok(original);
        }
        let id = state.next_id();
        let view = proposal_view(id, req)?;
        state.proposals.insert(id, &view, req, key);
        Ok(view)
    }

    fn list_proposals(&self, q: &ProposalQuery) -> Result<Page<ProposalView>> {
        let state = self.lock()?;
        state.proposals.page(
            &q.page,
            |view| proposal_matches(view, q),
            ProposalView::clone,
        )
    }

    fn get_proposal(&self, id: ProposalId) -> Result<ProposalView> {
        self.lock()?.proposals.get(id.0).cloned()
    }
}
