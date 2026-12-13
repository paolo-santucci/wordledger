use wl_backend_api::BusinessBackend;

use crate::exit::Failure;
use crate::output::Reply;

subcommands!(Demo {
    Show(Show) => DemoRead,
    Increment(Increment) => DemoIncrement,
});

#[derive(Debug, clap::Args)]
pub struct Show {}

#[derive(Debug, clap::Args)]
pub struct Increment {
    #[arg(long)]
    expected_revision: i64,
}

pub fn run<B: BusinessBackend>(backend: &B, action: Demo) -> Result<Reply, Failure> {
    let record = match action {
        Demo::Show(Show {}) => backend.read_demo()?,
        Demo::Increment(Increment { expected_revision }) => {
            backend.increment_demo(expected_revision)?
        }
    };
    Reply::of(&record)
}
