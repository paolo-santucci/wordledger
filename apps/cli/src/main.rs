use clap::{Parser, Subcommand};
use std::io::{self, Write};
use wl_backend_api::{Backend, BackendError};
use wl_backend_local::LocalBackend;

#[derive(Parser)]
#[command(version, about = "WordLegger technical bootstrap CLI")]
struct Args {
    #[command(subcommand)]
    command: Command,
}
#[derive(Subcommand)]
enum Command {
    Demo {
        #[command(subcommand)]
        action: Demo,
    },
}
#[derive(Subcommand)]
enum Demo {
    Show,
    Increment {
        #[arg(long)]
        expected_revision: i64,
    },
}

fn run(args: Args) -> anyhow::Result<()> {
    let backend = LocalBackend::cli()?;
    let result = match args.command {
        Command::Demo { action: Demo::Show } => backend.read_demo()?,
        Command::Demo {
            action: Demo::Increment { expected_revision },
        } => backend.increment_demo(expected_revision)?,
    };
    let mut stdout = io::stdout().lock();
    serde_json::to_writer(&mut stdout, &result)?;
    writeln!(stdout)?;
    Ok(())
}
/// Process exit status of each backend failure.
fn exit_code(error: BackendError) -> i32 {
    use BackendError as E;
    match error {
        E::PermissionDenied | E::DiskFull | E::Cancelled => 1,
        E::InvalidRequest(_) => 2,
        E::AccessDenied => 3,
        E::DatasetNotInitialized | E::NotFound => 4,
        E::InvalidValue
        | E::NeedsReview
        | E::ArithmeticOverflow
        | E::UnknownCurrency
        | E::CurrencyMismatch
        | E::SyntheticRequired
        | E::DatasetNotEmpty
        | E::DestinationRejected(_)
        | E::IdentityLocationRejected(_)
        | E::RecipientInvalid
        | E::Validation(_)
        | E::Rule(_)
        | E::IdempotencyMismatch => 5,
        E::Conflict | E::PlanStale => 6,
        E::Busy => 7,
        E::Storage
        | E::SchemaUpgradeRequired
        | E::SchemaTooNew
        | E::SchemaChecksumMismatch
        | E::DatasetForeign
        | E::DatasetDamaged
        | E::PreOperationBackupFailed
        | E::ArchiveRejected(_) => 8,
        E::ConfirmationRequired => 9,
        E::Unsupported => 10,
    }
}

fn main() {
    if let Err(e) = run(Args::parse()) {
        eprintln!("{e}");
        let code = e
            .downcast_ref::<BackendError>()
            .copied()
            .map_or(1, exit_code);
        std::process::exit(code);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use wl_backend_api::{
        ArchiveRejection, FieldError, FieldId, FieldReason, PathRejection, RequestProblem,
        RuleViolation,
    };

    #[test]
    fn every_error_has_its_contract_exit_code() {
        use BackendError as E;
        for (error, expected) in [
            (E::AccessDenied, 3),
            (E::Conflict, 6),
            (E::InvalidValue, 5),
            (E::Storage, 8),
            (E::Busy, 7),
            (E::DatasetNotInitialized, 4),
            (E::SchemaUpgradeRequired, 8),
            (E::SchemaTooNew, 8),
            (E::SchemaChecksumMismatch, 8),
            (E::DatasetForeign, 8),
            (E::DatasetDamaged, 8),
            (E::PermissionDenied, 1),
            (E::DiskFull, 1),
            (E::NeedsReview, 5),
            (E::ArithmeticOverflow, 5),
            (E::UnknownCurrency, 5),
            (E::CurrencyMismatch, 5),
            (E::ConfirmationRequired, 9),
            (E::PreOperationBackupFailed, 8),
            (E::SyntheticRequired, 5),
            (E::DatasetNotEmpty, 5),
            (E::ArchiveRejected(ArchiveRejection::HashMismatch), 8),
            (E::DestinationRejected(PathRejection::Missing), 5),
            (E::IdentityLocationRejected(PathRejection::Missing), 5),
            (E::RecipientInvalid, 5),
            (E::Cancelled, 1),
            (E::InvalidRequest(RequestProblem::Cursor), 2),
            (E::NotFound, 4),
            (
                E::Validation(FieldError {
                    field: FieldId::ClientName,
                    reason: FieldReason::Required,
                }),
                5,
            ),
            (E::Rule(RuleViolation::NoPrice), 5),
            (E::IdempotencyMismatch, 5),
            (E::PlanStale, 6),
            (E::Unsupported, 10),
        ] {
            assert_eq!(exit_code(error), expected, "{error}");
        }
    }
}
