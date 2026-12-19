//! FR-18: every operation of the CRM, catalogue, pricing, settings, work and
//! quote families has a success sample and a refusal sample, and none is
//! exempt or pending. Each sample runs through the CLI and MCP gates.

#[path = "support/profile.rs"]
mod profile;
#[allow(dead_code)]
#[path = "support/samples/mod.rs"]
mod samples;

use profile::{Profile, isolated};
use samples::{Call, Coverage, Refusal, Sample, World, sample};
use wl_backend_api::{AccessMode, BackendError, Exposure, ExternalInterface, OperationId, Result};
use wl_backend_local::LocalBackend;

const INTERFACES: [ExternalInterface; 2] = [ExternalInterface::Cli, ExternalInterface::Mcp];

/// The registry codes of a family start with one of these prefixes.
const CRM: &[&str] = &["client.", "contact.", "history."];
const CATALOGUE: &[&str] = &["service_group.", "service.", "unit.", "ratio."];
const PRICING: &[&str] = &["price."];
const SETTINGS: &[&str] = &["workflow.", "special_status."];
const WORK: &[&str] = &["project.", "job."];
const QUOTES: &[&str] = &["quote."];

fn family(prefixes: &[&str]) -> Vec<OperationId> {
    OperationId::ALL
        .iter()
        .copied()
        .filter(|op| prefixes.iter().any(|prefix| op.code().starts_with(prefix)))
        .collect()
}

fn caller(interface: ExternalInterface) -> LocalBackend {
    match interface {
        ExternalInterface::Cli => LocalBackend::cli(),
        ExternalInterface::Mcp => LocalBackend::mcp(),
    }
    .expect("an external backend")
}

/// A family with no operation would pass every check below by saying nothing.
fn operations(name: &str, prefixes: &[&str], at_least: usize) -> Vec<OperationId> {
    let ops = family(prefixes);
    assert!(
        ops.len() >= at_least,
        "family {name} has {} operations, expected at least {at_least}",
        ops.len()
    );
    ops
}

/// Runs the success sample as an external caller in Read-write: it succeeds
/// where the registry offers the operation and is denied where it hides it.
/// A sample prepares records when it is built, so each is built once per run.
fn assert_family_complete(profile: &Profile, name: &str, ops: &[OperationId]) {
    profile.set_mode(ExternalInterface::Cli, AccessMode::ReadWrite);
    profile.set_mode(ExternalInterface::Mcp, AccessMode::ReadWrite);
    let world = World::new(&profile.gui);
    for &op in ops {
        assert_eq!(
            samples::coverage(op),
            Coverage::Sampled,
            "{name}: {}",
            op.code()
        );
        for interface in INTERFACES {
            let exposure = match interface {
                ExternalInterface::Cli => op.spec().cli,
                ExternalInterface::Mcp => op.spec().mcp,
            };
            let case = format!("{} as {interface:?}", op.code());
            let Sample { success, refusal } = sample(op, &world);
            if let Refusal::AccessOnly = refusal {
                assert!(samples::takes_no_request(op), "{case}");
            }
            let outcome: Result<()> = match success {
                Call::External(run) => run(&caller(interface)),
                Call::Owner(_) => {
                    assert_eq!(exposure, Exposure::Hidden, "{case}");
                    continue;
                }
                Call::Session => unreachable!("{case}"),
            };
            if exposure.permits(AccessMode::ReadWrite) {
                assert_eq!(outcome, Ok(()), "{case}");
            } else {
                assert_eq!(outcome, Err(BackendError::AccessDenied), "{case}");
            }
        }
    }
}

macro_rules! family_tests {
    ($($name:ident, $prefixes:expr, $at_least:expr;)+) => {
        $(
            #[test]
            fn $name() {
                isolated(stringify!($name), |profile| {
                    let ops = operations(stringify!($name), $prefixes, $at_least);
                    assert_family_complete(profile, stringify!($name), &ops);
                });
            }
        )+
    };
}

family_tests! {
    fr_arch_06_family_complete_crm, CRM, 16;
    fr_arch_06_family_complete_catalogue, CATALOGUE, 20;
    fr_arch_06_family_complete_pricing, PRICING, 9;
    fr_arch_06_family_complete_settings, SETTINGS, 6;
    fr_arch_06_family_complete_work, WORK, 15;
    fr_arch_06_family_complete_quotes, QUOTES, 7;
}

/// Each refusal sample returns the code its request earns (REVISION_CONFLICT,
/// NOT_FOUND, validation or paging), run as the owner so access cannot be the
/// reason.
#[test]
fn fr_arch_06_family_refusal_samples_return_their_expected_code() {
    isolated(
        "fr_arch_06_family_refusal_samples_return_their_expected_code",
        |profile| {
            let world = World::new(&profile.gui);
            let all = [CRM, CATALOGUE, PRICING, SETTINGS, WORK, QUOTES].concat();
            for op in family(&all) {
                let code = op.code();
                match sample(op, &world).refusal {
                    Refusal::AccessOnly => {}
                    Refusal::Request(Call::External(run), expected) => {
                        assert_eq!(run(&profile.gui), Err(expected), "{code}");
                    }
                    Refusal::Request(Call::Owner(run), expected) => {
                        assert_eq!(run(&profile.gui), Err(expected), "{code}");
                    }
                    Refusal::Request(Call::Session, _) => panic!("{code}"),
                }
            }
        },
    );
}
