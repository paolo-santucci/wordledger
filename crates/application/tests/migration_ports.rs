//! The migration ports: run states as the staged table stores them, and
//! object-safe traits an adapter can hold as `dyn` (FR-91..FR-93, FR-96).

use wl_application::{
    DatasetOrigin, MigrationIdMap, MigrationPayloads, MigrationRunState, MigrationSignoffs,
    MigrationSkipLog, MigrationStaging,
};

/// The `CHECK` list of `mig_run.state` in `0007_m6.sql`.
const STORED_STATES: [&str; 6] = [
    "staged",
    "reconciled",
    "signed_off",
    "activated",
    "rejected",
    "abandoned",
];

#[test]
fn fr_mig_02_run_states_mirror_the_stored_check_list() {
    let codes: Vec<&str> = MigrationRunState::ALL.iter().map(|s| s.code()).collect();
    assert_eq!(codes, STORED_STATES);
    for state in MigrationRunState::ALL {
        assert_eq!(MigrationRunState::from_code(state.code()), Some(state));
    }
    for unknown in ["", "Staged", "signedoff", "active", "staged "] {
        assert_eq!(MigrationRunState::from_code(unknown), None, "{unknown:?}");
    }
}

#[test]
fn fr_mig_02_an_imported_dataset_has_its_own_origin() {
    let origins = [
        DatasetOrigin::Created,
        DatasetOrigin::Adopted,
        DatasetOrigin::Restored,
        DatasetOrigin::Fixture,
        DatasetOrigin::Imported,
    ];
    for (index, origin) in origins.iter().enumerate() {
        assert!(origins[index + 1..].iter().all(|other| other != origin));
    }
}

#[test]
fn fr_mig_02_every_port_is_object_safe() {
    #[allow(dead_code)]
    struct Ports<'a> {
        staging: &'a mut dyn MigrationStaging,
        ids: &'a mut dyn MigrationIdMap,
        payloads: &'a mut dyn MigrationPayloads,
        skipped: &'a mut dyn MigrationSkipLog,
        signoffs: &'a mut dyn MigrationSignoffs,
    }
}
