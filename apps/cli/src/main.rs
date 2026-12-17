//! The command-line adapter: arguments become typed backend requests, and the
//! answers become text. It holds no business rule.

mod args;
mod commands;
mod exit;
mod output;
mod sha256;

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
        Ok(status) => ExitCode::from(status),
        Err(failure) => report(failure),
    }
}

/// Runs one command and returns its exit status: 0, or the status of an
/// answer that was written but is not complete.
fn execute(args: Args) -> Result<u8, Failure> {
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
    if let Some(line) = &printed.incomplete {
        // The bytes are already out; if stderr is gone, the exit status still
        // tells.
        let _ = writeln!(io::stderr().lock(), "{line}");
    }
    Ok(printed.status())
}

/// One line on stderr; if stderr is gone, the exit status still tells.
fn report(failure: Failure) -> ExitCode {
    let _ = writeln!(io::stderr().lock(), "{}", failure.line());
    ExitCode::from(failure.status())
}
