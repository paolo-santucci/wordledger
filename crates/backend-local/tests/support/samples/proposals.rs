//! Action proposals. An external caller prepares and reads them; only the
//! owner decides and executes, so those three are samples of the graphical
//! interface alone.

use wl_backend_api::{
    AccessMode, CancelToken, CreateProposal, ExternalInterface, MAX_NOTE_CHARS, OperationStage,
    PolicyAdmin, ProgressSink, ProposalAdmin, ProposalBackend, ProposalId, ProposalQuery,
    ProposalView, ProposedAction, RecordTarget,
};
use wl_backend_local::LocalBackend;

use super::*;

struct Silent;

impl ProgressSink for Silent {
    fn stage(&self, _: OperationStage) {}
}

fn request(client: &ClientView, name: &str) -> CreateProposal {
    CreateProposal {
        action: ProposedAction::ClientArchive(RecordTarget {
            id: client.id,
            expected_revision: client.revision,
        }),
        note: None,
        idempotency_key: key(name).expect("a key"),
    }
}

/// A request that no caller may make: its note is too long.
fn too_long(world: &World) -> CreateProposal {
    CreateProposal {
        note: Some("x".repeat(MAX_NOTE_CHARS + 1)),
        ..request(&world.client(), "proposal-long")
    }
}

fn note_too_long() -> BackendError {
    BackendError::Validation(FieldError {
        field: FieldId::ProposalNote,
        reason: FieldReason::TooLong,
    })
}

/// A proposal prepared for the CLI, which is put in Read & write for the moment
/// it takes and returned to the mode it had. The proposal then reads as stale,
/// which is all a read of it needs.
fn prepared(world: &World) -> ProposalView {
    let gui = world.gui;
    let before = gui.policy(ExternalInterface::Cli).unwrap();
    let view = prepare_as_cli(gui, &world.client(), "proposal-world");
    gui.set_policy(
        ExternalInterface::Cli,
        before.mode,
        gui.policy(ExternalInterface::Cli).unwrap().revision,
        true,
    )
    .unwrap();
    view
}

/// A proposal the owner can still decide: the CLI is left in Read & write,
/// because the proposal is valid only while its source's policy is as it was.
/// Only a sample that runs as the owner does this, and only where no later check
/// depends on the mode of the CLI.
fn prepare_as_cli(gui: &GuiBackend, client: &ClientView, name: &str) -> ProposalView {
    let before = gui.policy(ExternalInterface::Cli).unwrap();
    if before.mode != AccessMode::ReadWrite {
        gui.set_policy(
            ExternalInterface::Cli,
            AccessMode::ReadWrite,
            before.revision,
            true,
        )
        .unwrap();
    }
    let cli = LocalBackend::cli().expect("an external backend");
    cli.create_proposal(&request(client, name)).unwrap()
}

fn unknown_proposal() -> ProposalId {
    ProposalId(RecordId::from_bytes([0xee; 16]))
}

pub(super) fn proposals(op: OperationId, world: &World) -> Sample {
    use OperationId as Op;
    match op {
        Op::ProposalSimulate => {
            let valid = request(&world.client(), "proposal-simulate");
            let invalid = too_long(world);
            both(
                external(move |b| b.simulate_proposal(&valid).map(drop)),
                external(move |b| b.simulate_proposal(&invalid).map(drop)),
                note_too_long(),
            )
        }
        Op::ProposalCreate => {
            let valid = request(&world.client(), "proposal-create");
            let invalid = too_long(world);
            both(
                external(move |b| b.create_proposal(&valid).map(drop)),
                external(move |b| b.create_proposal(&invalid).map(drop)),
                note_too_long(),
            )
        }
        Op::ProposalList => {
            let (page, error) = page_of_none();
            let bad = ProposalQuery {
                page,
                ..ProposalQuery::default()
            };
            both(
                external(|b| b.list_proposals(&ProposalQuery::default()).map(drop)),
                external(move |b| b.list_proposals(&bad).map(drop)),
                error,
            )
        }
        Op::ProposalGet => {
            let id = prepared(world).id;
            both(
                external(move |b| b.get_proposal(id).map(drop)),
                external(|b| b.get_proposal(unknown_proposal()).map(drop)),
                BackendError::NotFound,
            )
        }
        Op::ProposalApprove => {
            let client = world.client();
            both(
                owner(move |b| {
                    let view = prepare_as_cli(b, &client, "proposal-approve");
                    b.approve_proposal(view.id, view.revision).map(drop)
                }),
                owner(|b| b.approve_proposal(unknown_proposal(), 1).map(drop)),
                BackendError::NotFound,
            )
        }
        Op::ProposalReject => {
            let client = world.client();
            both(
                owner(move |b| {
                    let view = prepare_as_cli(b, &client, "proposal-reject");
                    b.reject_proposal(view.id, view.revision).map(drop)
                }),
                owner(|b| b.reject_proposal(unknown_proposal(), 1).map(drop)),
                BackendError::NotFound,
            )
        }
        Op::ProposalExecute => {
            let client = world.client();
            both(
                owner(move |b| {
                    let view = prepare_as_cli(b, &client, "proposal-execute");
                    let approved = b.approve_proposal(view.id, view.revision)?;
                    let cancel = CancelToken::default();
                    b.execute_proposal(approved.id, approved.revision, &cancel, &Silent)
                        .map(drop)
                }),
                owner(|b| {
                    let cancel = CancelToken::default();
                    b.execute_proposal(unknown_proposal(), 1, &cancel, &Silent)
                        .map(drop)
                }),
                BackendError::NotFound,
            )
        }
        _ => panic!("{} is not a proposal operation", op.code()),
    }
}
