//! The command-line adapter: arguments become typed backend requests, and the
//! answers become text. It holds no business rule.

mod args;
mod commands;
mod exit;
mod output;

use std::io::{self, IsTerminal, Write};
use std::process::ExitCode;

use clap::Parser;
use wl_backend_local::LocalBackend;

use args::Args;
use exit::Failure;

fn main() -> ExitCode {
    let args = match Args::try_parse() {
        Ok(args) => args,
        // Help and version go to stdout and succeed.
        Err(error) if !error.use_stderr() => error.exit(),
        Err(_) => return report(Failure::Usage),
    };
    match execute(args) {
        Ok(()) => ExitCode::SUCCESS,
        Err(failure) => report(failure),
    }
}

fn execute(args: Args) -> Result<(), Failure> {
    let backend = LocalBackend::cli()?;
    // The session pre-flight: a disabled interface is refused before any input
    // is read.
    backend.check_read_access()?;
    let stdout = io::stdout();
    let printed =
        commands::run(&backend, args.command)?.render(args.format, stdout.is_terminal())?;
    let mut stdout = stdout.lock();
    stdout
        .write_all(&printed.stdout)
        .and_then(|()| stdout.flush())
        .map_err(|_| Failure::Output)?;
    if let Some(warning) = printed.warning {
        // The bytes are already out; if stderr is gone there is no other way
        // to say it.
        let _ = writeln!(io::stderr().lock(), "{warning}");
    }
    Ok(())
}

/// One line on stderr; if stderr is gone, the exit status still tells.
fn report(failure: Failure) -> ExitCode {
    let _ = writeln!(io::stderr().lock(), "{}", failure.line());
    ExitCode::from(failure.status())
}
