//! One module per aggregate. Each declares its subcommands together with the
//! backend operation each one runs, and turns their arguments into requests.

/// A set of subcommands and the operation of each.
macro_rules! subcommands {
    ($name:ident { $($(#[$attribute:meta])* $variant:ident($options:ty) => $operation:ident,)+ }) => {
        #[derive(Debug, clap::Subcommand)]
        pub enum $name {
            $($(#[$attribute])* $variant($options),)+
        }

        impl $name {
            #[cfg(test)]
            pub const OPERATIONS: &[wl_backend_api::OperationId] =
                &[$(wl_backend_api::OperationId::$operation),+];
        }
    };
}

pub mod catalog;
pub mod clients;
pub mod contacts;
pub mod demo;
pub mod history;
pub mod prices;
pub mod quotes;
pub mod work;

use wl_backend_api::{BackendError, BusinessBackend};

use crate::args::Command;
use crate::exit::Failure;
use crate::output::Reply;

pub fn run<B: BusinessBackend>(backend: &B, command: Command) -> Result<Reply, Failure> {
    match command {
        Command::Clients { action } => clients::run(backend, action),
        Command::Contacts { action } => contacts::run(backend, action),
        Command::History { action } => history::run(backend, action),
        Command::ServiceGroups { action } => catalog::service_groups(backend, action),
        Command::Services { action } => catalog::services(backend, action),
        Command::Units { action } => catalog::units(backend, action),
        Command::Ratios { action } => catalog::ratios(backend, action),
        Command::Prices { action } => prices::run(backend, action),
        Command::Workflow { action } => work::workflow(backend, action),
        Command::SpecialStatuses { action } => work::special_statuses(backend, action),
        Command::Projects { action } => work::projects(backend, action),
        Command::Jobs { action } => work::jobs(backend, action),
        Command::Quotes { action } => quotes::run(backend, action),
        Command::Demo { action } => demo::run(backend, action),
    }
}

/// The answer of a command whose request is built but not yet sent.
fn unsupported<R>(_request: R) -> Result<Reply, Failure> {
    Err(BackendError::Unsupported.into())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::args::Args;
    use crate::output::Format;
    use clap::Parser;
    use std::collections::HashSet;
    use wl_backend_api::{Exposure, OperationId, mock::MockBackend};

    /// Run by `main` before any command.
    const PREFLIGHT: OperationId = OperationId::SessionCheck;

    #[test]
    fn the_declared_operations_are_those_the_registry_offers_the_cli() {
        let declared: HashSet<OperationId> = [
            &[PREFLIGHT][..],
            clients::Clients::OPERATIONS,
            contacts::Contacts::OPERATIONS,
            history::History::OPERATIONS,
            catalog::ServiceGroups::OPERATIONS,
            catalog::Services::OPERATIONS,
            catalog::Units::OPERATIONS,
            catalog::Ratios::OPERATIONS,
            prices::Prices::OPERATIONS,
            work::Workflow::OPERATIONS,
            work::SpecialStatuses::OPERATIONS,
            work::Projects::OPERATIONS,
            work::Jobs::OPERATIONS,
            quotes::Quotes::OPERATIONS,
            demo::Demo::OPERATIONS,
        ]
        .concat()
        .into_iter()
        .collect();
        let offered: HashSet<OperationId> = OperationId::ALL
            .iter()
            .copied()
            .filter(|operation| operation.spec().cli != Exposure::Hidden)
            .collect();
        assert_eq!(declared, offered);
    }

    fn run_on_mock(arguments: &[&str]) -> Result<Reply, Failure> {
        let args = Args::try_parse_from(["wordlegger-cli"].iter().chain(arguments)).unwrap();
        run(&MockBackend::new(), args.command)
    }

    #[test]
    fn a_command_the_backend_does_not_support_exits_10() {
        let failure = run_on_mock(&["workflow", "show"]).unwrap_err();
        assert_eq!(failure.status(), 10);
    }

    #[test]
    fn the_demo_runs_on_any_backend() {
        let reply = run_on_mock(&["demo", "show"]).unwrap();
        assert_eq!(
            reply.render(Format::Json).unwrap(),
            "{\"value\":0,\"revision\":0}\n"
        );
    }
}
