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
fn main() {
    if let Err(e) = run(Args::parse()) {
        eprintln!("{e}");
        let code = match e.downcast_ref::<BackendError>() {
            Some(BackendError::AccessDenied) => 3,
            Some(BackendError::Conflict) => 6,
            Some(BackendError::InvalidValue) => 5,
            Some(BackendError::Storage) => 8,
            None => 1,
        };
        std::process::exit(code);
    }
}
