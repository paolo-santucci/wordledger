//! Internal, headless render worker: one request per process (protocol v2).
//!
//! Reads one framed request from standard input and writes one framed response
//! to standard output. Exit status 0 means a response was written, including a
//! failed one; 2 means the request could not be framed. The compiler sees only
//! the files of the request and the bundled fonts, never the host.

// The expansion of `#[func]` names `typst_library`, which `typst` re-exports.
extern crate typst as typst_library;

mod limits;
mod operation;
mod report;
mod world;

use std::io::Write;
use std::process::ExitCode;

use wl_documents::framing::{read_request, write_response};

const EXIT_UNFRAMEABLE: u8 = 2;

fn main() -> ExitCode {
    // Before any input, so that reading the request is bounded too.
    if limits::install_backstop().is_err() {
        return fail(1, "could not limit the memory of the worker");
    }
    let (request, blobs) = match read_request(&mut std::io::stdin().lock()) {
        Ok(framed) => framed,
        Err(error) => return fail(EXIT_UNFRAMEABLE, &error.to_string()),
    };
    limits::set_memory_limit(request.limits.memory_bytes);
    let (response, blobs) = operation::answer(request, blobs);
    let mut stdout = std::io::stdout().lock();
    match write_response(&mut stdout, &response, &blobs).map(|()| stdout.flush()) {
        Ok(Ok(())) => ExitCode::SUCCESS,
        _ => fail(1, "could not write the response"),
    }
}

/// The reasons are fixed texts, so no path or payload reaches standard error.
fn fail(code: u8, reason: &str) -> ExitCode {
    let _ = writeln!(std::io::stderr(), "{reason}");
    ExitCode::from(code)
}
