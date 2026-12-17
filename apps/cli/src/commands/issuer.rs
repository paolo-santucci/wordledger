//! The issuer settings, read only. Every change is made in the graphical
//! interface (AD-18).

use wl_backend_api::DocumentBackend;

use crate::exit::Failure;
use crate::output::Reply;

subcommands!(Issuer {
    Get(Show) => IssuerGet,
});

/// The issuer is one record, so there is nothing to name.
#[derive(Debug, clap::Args)]
pub struct Show;

pub fn run<B: DocumentBackend>(backend: &B, action: Issuer) -> Result<Reply, Failure> {
    match action {
        Issuer::Get(Show) => Reply::of(&backend.issuer_get()?),
    }
}
