//! The proposal commands of the real binary: the interface is Read & write
//! to prepare one, and nothing here can decide one (FR-09, FR-10).

mod finance_profile;

use finance_profile::{Profile, refusal};
use serde_json::json;
use wl_backend_api::AccessMode;

const CLIENT: &str = "000000000000000000000000000000aa";

fn archive_request(profile: &Profile) -> String {
    profile.input(
        "archive-client",
        &json!({
            "action": {"kind": "client.archive", "payload": {"id": CLIENT, "expected_revision": 1}},
            "note": "synthetic note",
        }),
    )
}

#[test]
fn fr_prop_01_cli_a_read_only_interface_prepares_nothing() {
    let profile = Profile::new();
    let input = archive_request(&profile);
    profile.access(AccessMode::ReadOnly);

    let refused = profile.failure(&["proposal", "create", "--input", &input]);
    assert_eq!(refused, refusal(3, "ACCESS_DENIED", None));

    // The registry offers simulate as a read (Read-only included), so it is
    // judged on its request: the record in it does not exist.
    let judged = profile.failure(&["proposal", "simulate", "--input", &input]);
    assert_ne!(judged.1, "ACCESS_DENIED");
}

#[test]
fn fr_prop_01_cli_approve_reject_and_execute_are_usage_errors() {
    let profile = Profile::new();

    for verb in ["approve", "reject", "execute"] {
        let refused = profile.failure(&["proposal", verb, CLIENT]);
        assert_eq!(refused.0, 2, "{verb}");
    }
}
