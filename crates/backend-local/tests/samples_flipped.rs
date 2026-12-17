//! FR-CLI-01 and FR-ARCH-06 (M6): the four reads that the CLI now offers
//! (document.preview, issuer.get, template.get, template.resolve) have a
//! conformance sample, and the finance, document, template and file families
//! have no operation left without one.

#[path = "support/profile.rs"]
mod profile;
#[path = "support/samples/mod.rs"]
#[allow(dead_code)] // this binary uses a few samples; mode_matrix uses all
mod samples;

use profile::isolated;
use samples::{Call, Coverage, Refusal, World, sample};
use wl_backend_api::{AccessMode, BackendError, Exposure, ExternalInterface, OperationId, Result};
use wl_backend_local::LocalBackend;

const FLIPPED: [OperationId; 4] = [
    OperationId::DocumentPreview,
    OperationId::IssuerGet,
    OperationId::TemplateGet,
    OperationId::TemplateResolve,
];

fn run_as(interface: ExternalInterface, call: Call) -> Result<()> {
    let backend = match interface {
        ExternalInterface::Cli => LocalBackend::cli(),
        ExternalInterface::Mcp => LocalBackend::mcp(),
    }
    .expect("an external backend");
    match call {
        Call::External(run) => run(&backend),
        Call::Owner(_) | Call::Session => panic!("a flipped read is an external call"),
    }
}

#[test]
fn fr_cli_01_flipped_samples() {
    isolated("fr_cli_01_flipped_samples", |profile| {
        let world = World::new(&profile.gui);
        profile.set_mode(ExternalInterface::Cli, AccessMode::ReadOnly);
        profile.set_mode(ExternalInterface::Mcp, AccessMode::ReadWrite);
        for op in FLIPPED {
            let code = op.code();
            assert_eq!(op.spec().cli, Exposure::Read, "{code} for the CLI");
            assert_eq!(op.spec().mcp, Exposure::Hidden, "{code} for MCP");
            assert_eq!(samples::coverage(op), Coverage::Sampled, "{code}");

            let offered = |i| LocalBackend::cli().unwrap().offered(i).unwrap();
            assert!(offered(ExternalInterface::Cli).contains(&op), "{code}");
            assert!(!offered(ExternalInterface::Mcp).contains(&op), "{code}");

            let cli = sample(op, &world).success;
            assert_eq!(run_as(ExternalInterface::Cli, cli), Ok(()), "{code} as CLI");
            let mcp = sample(op, &world).success;
            assert_eq!(
                run_as(ExternalInterface::Mcp, mcp),
                Err(BackendError::AccessDenied),
                "{code} as MCP"
            );
        }
    });
}

#[test]
fn fr_cli_01_unknown_template_is_not_found() {
    isolated("fr_cli_01_unknown_template_is_not_found", |profile| {
        let world = World::new(&profile.gui);
        profile.set_mode(ExternalInterface::Cli, AccessMode::ReadOnly);
        let Refusal::Request(call, expected) = sample(OperationId::TemplateGet, &world).refusal
        else {
            panic!("template.get has an unknown-id refusal");
        };
        assert_eq!(expected, BackendError::NotFound);
        assert_eq!(
            run_as(ExternalInterface::Cli, call),
            Err(BackendError::NotFound)
        );
    });
}

/// Operations of the finance, document, template, file and backup families
/// (everything but the proposal and generic families) may not be pending.
#[test]
fn fr_arch_06_family_complete_fin() {
    let pending: Vec<_> = samples::PENDING_W1
        .iter()
        .filter(|op| !op.code().starts_with("proposal."))
        .map(|op| op.code())
        .collect();
    assert!(pending.is_empty(), "operations still pending: {pending:?}");
    for op in FLIPPED {
        assert!(!samples::PENDING_W1.contains(&op), "{}", op.code());
    }
}
