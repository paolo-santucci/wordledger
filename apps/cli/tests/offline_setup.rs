//! Prepares the throwaway profile that `scripts/ci/offline.sh` traces. The CLI is
//! disabled by default and cannot enable itself, so the owner-side backend does it.

use wl_backend_api::{AccessMode, DatasetAdmin, ExternalInterface, PolicyAdmin, UserConfirmed};
use wl_backend_local::GuiBackend;

#[test]
#[ignore = "offline job: run by scripts/ci/offline.sh against its temporary profile"]
fn prepare_offline_profile() {
    let name = std::env::var("WORDLEGGER_DEV_PROFILE").expect("WORDLEGGER_DEV_PROFILE");
    assert_eq!(name, "ci-offline", "refusing to change any other profile");
    let gui = GuiBackend::open_profile(&name).unwrap();
    gui.create_dataset(UserConfirmed::by_owner()).unwrap();
    let policy = gui.policy(ExternalInterface::Cli).unwrap();
    gui.set_policy(
        ExternalInterface::Cli,
        AccessMode::ReadOnly,
        policy.revision,
        true,
    )
    .unwrap();
}
