//! Action proposals: prepare and read only. The owner alone approves, rejects
//! and executes them in the graphical interface (AD-26), so no subcommand here
//! decides one.

use serde_json::Value;
use wl_backend_api::{
    CreateProposal, ExternalInterface, ProposalBackend, ProposalId, ProposalQuery, ProposalState,
};

use crate::args::{InputFile, Paging, Target};
use crate::exit::Failure;
use crate::output::Reply;
use crate::sha256::sha256_hex;

subcommands!(Proposals {
    /// The plan the proposed change would have; nothing is stored.
    Simulate(Prepare) => ProposalSimulate,
    /// Leave the change for the owner to review; nothing is changed.
    Create(Prepare) => ProposalCreate,
    List(List) => ProposalList,
    Get(Target) => ProposalGet,
});

#[derive(Debug, clap::Args)]
pub struct Prepare {
    #[command(flatten)]
    input: InputFile,
    /// Makes a repeated create return the first proposal; without it, one
    /// derived from the content of the input file.
    #[arg(long, value_name = "KEY")]
    idempotency_key: Option<String>,
}

#[derive(Debug, clap::Args)]
pub struct List {
    /// prepared, approved, rejected, executed, stale or expired.
    #[arg(long, value_parser = proposal_state)]
    state: Option<ProposalState>,
    /// cli or mcp.
    #[arg(long, value_parser = source)]
    source: Option<ExternalInterface>,
    #[command(flatten)]
    page: Paging,
}

const KEY_FIELD: &str = "idempotency_key";

fn proposal_state(text: &str) -> Result<ProposalState, serde_json::Error> {
    serde_json::from_value(text.into())
}

fn source(text: &str) -> Result<ExternalInterface, serde_json::Error> {
    serde_json::from_value(text.into())
}

/// The request in the input file. Its key is the option, else the one in the
/// file, else one derived from the bytes, so that repeating a create without
/// a key still finds the first proposal. The note and the action are typed
/// by `CreateProposal`, which refuses any other field.
fn parse(bytes: &[u8], option: Option<&str>) -> serde_json::Result<CreateProposal> {
    let mut request: Value = serde_json::from_slice(bytes)?;
    if let Some(fields) = request.as_object_mut() {
        match option {
            Some(key) => fields.insert(KEY_FIELD.to_owned(), key.into()),
            None => fields.insert(KEY_FIELD.to_owned(), derived_key(bytes).into()),
        };
    }
    serde_json::from_value(request)
}

impl Prepare {
    fn request(&self) -> Result<CreateProposal, Failure> {
        let option = self.idempotency_key.as_deref();
        self.input.load(|bytes| parse(bytes, option))
    }
}

pub fn run<B: ProposalBackend>(backend: &B, action: Proposals) -> Result<Reply, Failure> {
    match action {
        Proposals::Simulate(prepare) => Reply::of(&backend.simulate_proposal(&prepare.request()?)?),
        Proposals::Create(prepare) => Reply::of(&backend.create_proposal(&prepare.request()?)?),
        Proposals::List(list) => {
            let query = ProposalQuery {
                state: list.state,
                source: list.source,
                page: list.page.request(),
            };
            Reply::of(&backend.list_proposals(&query)?)
        }
        Proposals::Get(target) => Reply::of(&backend.get_proposal(ProposalId(target.id))?),
    }
}

/// Same bytes, same key.
fn derived_key(file_bytes: &[u8]) -> String {
    format!("cli-{}", &sha256_hex(file_bytes)[..32])
}
