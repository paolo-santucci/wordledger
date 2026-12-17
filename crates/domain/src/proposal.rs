//! Proposal lifecycle (AD-25/AD-26): states, stale reasons, the transition
//! table and the effective-state rule. Pure: no I/O and no clock reads.

use crate::{AccessMode, RecordId, UtcTimestamp};
use serde::{Deserialize, Serialize};

const PROPOSAL_LIFETIME_MILLIS: i64 = 24 * 60 * 60 * 1_000;

/// Stable wire and SQL names of [`ProposalState`], in declaration order. The
/// SQL CHECK-mirror test compares the schema against this array.
pub const STATE_NAMES: [&str; 6] = [
    "prepared", "approved", "rejected", "executed", "stale", "expired",
];

/// Stable wire and SQL names of [`StaleReason`], in declaration order.
pub const REASON_NAMES: [&str; 5] = [
    "revision_changed",
    "plan_changed",
    "source_revoked",
    "policy_changed",
    "dataset_replaced",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProposalState {
    Prepared,
    Approved,
    Rejected,
    Executed,
    Stale,
    Expired,
}

impl ProposalState {
    pub fn as_str(self) -> &'static str {
        STATE_NAMES[self as usize]
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StaleReason {
    RevisionChanged,
    PlanChanged,
    SourceRevoked,
    PolicyChanged,
    DatasetReplaced,
}

impl StaleReason {
    #[cfg(test)]
    const ALL: [Self; 5] = [
        Self::RevisionChanged,
        Self::PlanChanged,
        Self::SourceRevoked,
        Self::PolicyChanged,
        Self::DatasetReplaced,
    ];

    pub fn as_str(self) -> &'static str {
        REASON_NAMES[self as usize]
    }
}

/// A refused state move; maps to the contract code `INVALID_TRANSITION`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InvalidTransition {
    pub from: ProposalState,
    pub to: ProposalState,
}

impl std::fmt::Display for InvalidTransition {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            formatter,
            "invalid proposal transition {} -> {}",
            self.from.as_str(),
            self.to.as_str()
        )
    }
}

impl std::error::Error for InvalidTransition {}

/// Total over all state pairs: `Ok(to)` for the seven permitted moves, an
/// error for everything else, including any move out of a closed state.
pub fn transition(
    from: ProposalState,
    to: ProposalState,
) -> Result<ProposalState, InvalidTransition> {
    use ProposalState::{Approved, Executed, Expired, Prepared, Rejected, Stale};
    match (from, to) {
        (Prepared, Approved | Rejected | Stale | Expired)
        | (Approved, Executed | Stale | Expired) => Ok(to),
        _ => Err(InvalidTransition { from, to }),
    }
}

/// `created_at + 24 h`; `None` only at the end of the representable years.
pub fn expires_at(created_at: UtcTimestamp) -> Option<UtcTimestamp> {
    created_at.checked_add_millis(PROPOSAL_LIFETIME_MILLIS)
}

/// A record revision captured at prepare time, or its current value.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ExpectedRevision {
    pub record: RecordId,
    pub revision: i64,
}

/// What a proposal stored when it was prepared.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredProposal<'a> {
    pub state: ProposalState,
    pub expires_at: UtcTimestamp,
    pub dataset_instance: &'a str,
    pub source_policy_revision: i64,
    pub expected_revisions: Vec<ExpectedRevision>,
}

/// The facts to compare against: the open dataset, the source interface's
/// current mode and policy revision, and the current record revisions.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CurrentContext<'a> {
    pub dataset_instance: &'a str,
    pub source_mode: AccessMode,
    pub source_policy_revision: i64,
    pub revisions: Vec<ExpectedRevision>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EffectiveState {
    /// The stored state still holds.
    Stored(ProposalState),
    Stale(StaleReason),
    Expired,
}

/// Effective state of an open (prepared or approved) proposal, evaluated in
/// the order of AD-26: expiry, dataset instance, source mode, policy
/// revision, record revisions; the first failing check wins. Closed states
/// are returned unchanged. The fresh dry-run digest check (`PlanChanged`)
/// needs I/O and belongs to execution, not to this read-time rule.
pub fn effective_state(
    stored: &StoredProposal<'_>,
    now: UtcTimestamp,
    current: &CurrentContext<'_>,
) -> EffectiveState {
    if !matches!(
        stored.state,
        ProposalState::Prepared | ProposalState::Approved
    ) {
        return EffectiveState::Stored(stored.state);
    }
    if now >= stored.expires_at {
        return EffectiveState::Expired;
    }
    match stale_reason(stored, current) {
        Some(reason) => EffectiveState::Stale(reason),
        None => EffectiveState::Stored(stored.state),
    }
}

fn stale_reason(stored: &StoredProposal<'_>, current: &CurrentContext<'_>) -> Option<StaleReason> {
    if stored.dataset_instance != current.dataset_instance {
        Some(StaleReason::DatasetReplaced)
    } else if current.source_mode != AccessMode::ReadWrite {
        Some(StaleReason::SourceRevoked)
    } else if stored.source_policy_revision != current.source_policy_revision {
        Some(StaleReason::PolicyChanged)
    } else if !stored
        .expected_revisions
        .iter()
        .all(|expected| current.revisions.contains(expected))
    {
        Some(StaleReason::RevisionChanged)
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Clock, FixedClock};
    use proptest::prelude::*;

    const ALL_STATES: [ProposalState; 6] = [
        ProposalState::Prepared,
        ProposalState::Approved,
        ProposalState::Rejected,
        ProposalState::Executed,
        ProposalState::Stale,
        ProposalState::Expired,
    ];

    fn at(text: &str) -> UtcTimestamp {
        UtcTimestamp::parse_rfc3339(text).expect("valid timestamp")
    }

    fn id(byte: u8) -> RecordId {
        RecordId::from_bytes([byte; 16])
    }

    fn stored(state: ProposalState) -> StoredProposal<'static> {
        StoredProposal {
            state,
            expires_at: at("2026-12-17T10:00:00.000Z"),
            dataset_instance: "instance-a",
            source_policy_revision: 4,
            expected_revisions: vec![ExpectedRevision {
                record: id(1),
                revision: 3,
            }],
        }
    }

    fn current() -> CurrentContext<'static> {
        CurrentContext {
            dataset_instance: "instance-a",
            source_mode: AccessMode::ReadWrite,
            source_policy_revision: 4,
            revisions: vec![ExpectedRevision {
                record: id(1),
                revision: 3,
            }],
        }
    }

    fn clock() -> FixedClock {
        FixedClock::new(at("2026-12-16T10:00:00.000Z"))
    }

    #[test]
    fn fr_prop_02_transition_table() {
        use ProposalState::*;
        let allowed = [
            (Prepared, Approved),
            (Prepared, Rejected),
            (Prepared, Stale),
            (Prepared, Expired),
            (Approved, Executed),
            (Approved, Stale),
            (Approved, Expired),
        ];
        let mut accepted = 0;
        for from in ALL_STATES {
            for to in ALL_STATES {
                let result = transition(from, to);
                if allowed.contains(&(from, to)) {
                    assert_eq!(result, Ok(to), "{from:?} -> {to:?}");
                    accepted += 1;
                } else {
                    assert_eq!(
                        result,
                        Err(InvalidTransition { from, to }),
                        "{from:?} -> {to:?}"
                    );
                }
            }
        }
        assert_eq!(accepted, 7);
    }

    #[test]
    fn fr_prop_02_expiry_is_created_plus_24_hours() {
        let created = at("2026-12-16T10:00:00.000Z");
        assert_eq!(expires_at(created), Some(at("2026-12-17T10:00:00.000Z")));
        let last = at("9999-12-31T23:59:59.999Z");
        assert_eq!(expires_at(last), None);
    }

    #[test]
    fn fr_prop_02_effective_state_unchanged_when_nothing_differs() {
        let now = clock().now();
        for state in ALL_STATES {
            assert_eq!(
                effective_state(&stored(state), now, &current()),
                EffectiveState::Stored(state)
            );
        }
    }

    #[test]
    fn fr_prop_02_effective_state_expires_exactly_at_expires_at() {
        let clock = FixedClock::new(at("2026-12-17T09:59:59.999Z"));
        let open = stored(ProposalState::Approved);
        assert_eq!(
            effective_state(&open, clock.now(), &current()),
            EffectiveState::Stored(ProposalState::Approved)
        );
        clock.advance(1).expect("in range");
        assert_eq!(clock.now(), open.expires_at);
        assert_eq!(
            effective_state(&open, clock.now(), &current()),
            EffectiveState::Expired
        );
    }

    #[test]
    fn fr_prop_02_effective_state_policy_revision_changed() {
        let mut now = current();
        now.source_policy_revision = 5;
        assert_eq!(
            effective_state(&stored(ProposalState::Approved), clock().now(), &now),
            EffectiveState::Stale(StaleReason::PolicyChanged)
        );
    }

    #[test]
    fn fr_prop_02_effective_state_source_mode_read_only() {
        for mode in [AccessMode::ReadOnly, AccessMode::Disabled] {
            let mut now = current();
            now.source_mode = mode;
            assert_eq!(
                effective_state(&stored(ProposalState::Prepared), clock().now(), &now),
                EffectiveState::Stale(StaleReason::SourceRevoked)
            );
        }
    }

    #[test]
    fn fr_prop_02_effective_state_instance_differs() {
        let mut now = current();
        now.dataset_instance = "instance-b";
        assert_eq!(
            effective_state(&stored(ProposalState::Approved), clock().now(), &now),
            EffectiveState::Stale(StaleReason::DatasetReplaced)
        );
    }

    #[test]
    fn fr_prop_02_effective_state_record_revision_changed_or_missing() {
        let mut changed = current();
        changed.revisions[0].revision = 4;
        let mut missing = current();
        missing.revisions.clear();
        for now in [changed, missing] {
            assert_eq!(
                effective_state(&stored(ProposalState::Approved), clock().now(), &now),
                EffectiveState::Stale(StaleReason::RevisionChanged)
            );
        }
    }

    #[test]
    fn fr_prop_02_effective_state_closed_states_returned_unchanged() {
        let mut now = current();
        now.dataset_instance = "instance-b";
        now.source_mode = AccessMode::Disabled;
        now.source_policy_revision = 9;
        now.revisions.clear();
        let late = at("2027-01-01T00:00:00.000Z");
        for state in [
            ProposalState::Executed,
            ProposalState::Rejected,
            ProposalState::Stale,
            ProposalState::Expired,
        ] {
            assert_eq!(
                effective_state(&stored(state), late, &now),
                EffectiveState::Stored(state)
            );
        }
    }

    #[test]
    fn fr_prop_02_effective_state_first_check_in_ad26_order_wins() {
        let late = at("2027-01-01T00:00:00.000Z");
        let mut now = current();
        now.dataset_instance = "instance-b";
        now.source_mode = AccessMode::ReadOnly;
        now.source_policy_revision = 9;
        now.revisions[0].revision = 8;
        let open = stored(ProposalState::Approved);
        let expected = [
            EffectiveState::Expired,
            EffectiveState::Stale(StaleReason::DatasetReplaced),
            EffectiveState::Stale(StaleReason::SourceRevoked),
            EffectiveState::Stale(StaleReason::PolicyChanged),
            EffectiveState::Stale(StaleReason::RevisionChanged),
        ];
        assert_eq!(effective_state(&open, late, &now), expected[0]);
        assert_eq!(effective_state(&open, clock().now(), &now), expected[1]);
        now.dataset_instance = "instance-a";
        assert_eq!(effective_state(&open, clock().now(), &now), expected[2]);
        now.source_mode = AccessMode::ReadWrite;
        assert_eq!(effective_state(&open, clock().now(), &now), expected[3]);
        now.source_policy_revision = 4;
        assert_eq!(effective_state(&open, clock().now(), &now), expected[4]);
    }

    #[test]
    fn fr_prop_02_name_arrays_match_serde_and_are_stable() {
        assert_eq!(
            STATE_NAMES,
            [
                "prepared", "approved", "rejected", "executed", "stale", "expired"
            ]
        );
        assert_eq!(
            REASON_NAMES,
            [
                "revision_changed",
                "plan_changed",
                "source_revoked",
                "policy_changed",
                "dataset_replaced"
            ]
        );
        for (state, name) in ALL_STATES.into_iter().zip(STATE_NAMES) {
            assert_eq!(state.as_str(), name);
            assert_eq!(
                serde_json::to_string(&state).expect("serialises"),
                format!("\"{name}\"")
            );
        }
        for (reason, name) in StaleReason::ALL.into_iter().zip(REASON_NAMES) {
            assert_eq!(reason.as_str(), name);
            assert_eq!(
                serde_json::to_string(&reason).expect("serialises"),
                format!("\"{name}\"")
            );
        }
    }

    fn any_state() -> impl Strategy<Value = ProposalState> {
        (0..ALL_STATES.len()).prop_map(|index| ALL_STATES[index])
    }

    fn any_mode() -> impl Strategy<Value = AccessMode> {
        prop_oneof![
            Just(AccessMode::Disabled),
            Just(AccessMode::ReadOnly),
            Just(AccessMode::ReadWrite)
        ]
    }

    proptest! {
        #[test]
        fn fr_prop_02_executed_only_from_stored_approved_or_executed(
            state in any_state(),
            now_millis in 1_700_000_000_000i64..1_900_000_000_000i64,
            mode in any_mode(),
            policy in 0i64..8,
            revision in 0i64..8,
            same_instance in any::<bool>(),
        ) {
            let mut context = current();
            context.source_mode = mode;
            context.source_policy_revision = policy;
            context.revisions[0].revision = revision;
            if !same_instance {
                context.dataset_instance = "instance-b";
            }
            let now = UtcTimestamp::from_unix_millis(now_millis).expect("in range");
            let effective = effective_state(&stored(state), now, &context);
            if effective == EffectiveState::Stored(ProposalState::Executed) {
                prop_assert_eq!(state, ProposalState::Executed);
            }
            if state != ProposalState::Approved && state != ProposalState::Prepared {
                prop_assert_eq!(effective, EffectiveState::Stored(state));
            }
        }
    }
}
