//! Action proposals through the composed backends (FR-08 to FR-13, NFR-M6-05,
//! NFR-M6-09): an external caller prepares, only the graphical interface decides
//! and executes, and a proposal that no longer matches the dataset or the
//! caller's authorization never runs. Time-dependent cases (expiry) and the
//! injected-failure cases are in the unit tests of the composition, where the
//! clock and the stores can be replaced.

#[allow(dead_code)]
#[path = "support/profile.rs"]
mod profile;

use std::{env, fs};

use profile::{Profile, isolated};
use wl_application::{BusinessStore, BusinessTx};
use wl_backend_api::{
    AccessMode, AddDestination, ArchiveChoice, BackendError, BackupAdmin, BackupTrigger,
    CancelToken, CivilDate, CivilDateTime, ClientId, CreateProposal, CrmBackend, DestinationKind,
    Exposure, ExternalInterface, FinanceBackend, IdempotencyKey, InvoiceDetail, IssueInvoice,
    ItemPricing, JobPatch, JobView, NewClient, NewInvoiceDraft, NewJob, OperationId,
    OperationStage, PageRequest, PartyKind, PricingMode, ProgressSink, ProposalAdmin,
    ProposalBackend, ProposalOutcome, ProposalQuery, ProposalState, ProposalView, ProposedAction,
    RateChoice, RecordTarget, RestoreAdmin, Revised, RuleViolation, StageRestore, StaleReason,
    UserConfirmed, WorkBackend,
};
use wl_backend_local::{GuiBackend, LocalBackend};
use wl_domain::DatasetSummary;
use wl_persistence::{SqliteBusinessStore, SqliteProfileCatalog};

struct Quiet;

impl ProgressSink for Quiet {
    fn stage(&self, _: OperationStage) {}
}

fn summary(profile: &Profile) -> DatasetSummary {
    SqliteBusinessStore::registered(SqliteProfileCatalog::new(&profile.root))
        .read(|tx| tx.summary())
        .unwrap()
}

fn caller(interface: ExternalInterface) -> LocalBackend {
    match interface {
        ExternalInterface::Cli => LocalBackend::cli(),
        ExternalInterface::Mcp => LocalBackend::mcp(),
    }
    .expect("an external backend")
}

fn client(gui: &GuiBackend, name: &str) -> ClientId {
    let request = NewClient {
        kind: PartyKind::Client,
        name: name.into(),
        company: None,
        salutation: None,
        address: None,
        country: None,
        website: None,
        application_info: None,
        vat_id: None,
        tax_code: None,
        categories: Vec::new(),
        notes: None,
        locale: Some(wl_backend_api::Locale::En),
        emails: Vec::new(),
        phones: Vec::new(),
        currency: None,
        minimum_fee: None,
        invoice_threshold: None,
        invoice_period: None,
        payment_terms_days: None,
    };
    gui.create_client(&request, None).unwrap().id
}

fn job(gui: &GuiBackend, client: ClientId) -> JobView {
    let request = NewJob {
        client,
        project: None,
        contact: None,
        name: "Synthetic job".into(),
        client_reference: None,
        po_number: None,
        service_group: None,
        service: None,
        currency: Some("EUR".into()),
        pricing: ItemPricing {
            mode: PricingMode::Flat,
            unit: None,
            quantity: None,
            conversion: None,
            rate: RateChoice::Manual("12.50".into()),
        },
        assigned_at: None,
        deadline_at: None,
        work_notes: None,
        instructions: None,
        special_statuses: Vec::new(),
    };
    gui.create_job(&request, None).unwrap()
}

/// A draft invoice of one completed job.
fn draft(gui: &GuiBackend, name: &str) -> InvoiceDetail {
    let client = client(gui, name);
    let job = job(gui, client);
    let completed = CivilDateTime::parse("2025-12-15T09:00").unwrap();
    gui.complete_job(job.id, job.revision, completed).unwrap();
    let request = NewInvoiceDraft {
        client,
        currency: "EUR".into(),
        jobs: vec![job.id],
        components: Vec::new(),
        notes: None,
        due_on: None,
    };
    gui.create_invoice_draft(&request, None).unwrap()
}

fn issue_request() -> IssueInvoice {
    let mut request = IssueInvoice {
        document: Default::default(),
        issue_on: CivilDate::parse("2026-01-10").unwrap(),
        due_on: None,
        rate: None,
    };
    request.document.format = ArchiveChoice::OrdinaryConfirmed;
    request
}

fn create(
    backend: &dyn ProposalBackend,
    action: ProposedAction,
    key: &str,
) -> Result<ProposalView, BackendError> {
    backend.create_proposal(&CreateProposal {
        action,
        note: None,
        idempotency_key: IdempotencyKey(key.into()),
    })
}

fn archive(client: ClientId, revision: i64) -> ProposedAction {
    ProposedAction::ClientArchive(RecordTarget {
        id: client,
        expected_revision: revision,
    })
}

fn cancel_job(job: &JobView) -> ProposedAction {
    ProposedAction::JobCancel(RecordTarget {
        id: job.id,
        expected_revision: job.revision,
    })
}

/// The owner approves and executes, reading the revision each step.
fn approve(gui: &GuiBackend, view: &ProposalView) -> ProposalView {
    gui.approve_proposal(view.id, view.revision).unwrap()
}

fn execute(gui: &GuiBackend, view: &ProposalView) -> Result<ProposalOutcome, BackendError> {
    gui.execute_proposal(view.id, view.revision, &CancelToken::default(), &Quiet)
}

#[test]
fn fr_prop_01_lifecycle() {
    isolated("fr_prop_01_lifecycle", |profile| {
        let gui = &profile.gui;
        let draft = draft(gui, "Lifecycle");
        profile.set_mode(ExternalInterface::Mcp, AccessMode::ReadWrite);
        let mcp = caller(ExternalInterface::Mcp);
        let before = summary(profile);
        let action = ProposedAction::InvoiceIssue(Revised {
            id: draft.id,
            expected_revision: draft.revision,
            request: issue_request(),
        });

        let prepared = create(&mcp, action, "lifecycle-1").unwrap();

        // Only the proposal rows and one audit row were written.
        let after = summary(profile);
        let mut expected = before.clone();
        expected.counts.audit_event += 1;
        expected.counts.act_proposal += 1;
        expected.counts.act_proposal_target = after.counts.act_proposal_target;
        assert!(after.counts.act_proposal_target >= 1);
        assert_eq!(after, expected);
        assert_eq!(prepared.state, ProposalState::Prepared);
        assert_eq!(prepared.source, ExternalInterface::Mcp);
        assert_eq!(prepared.kind, OperationId::InvoiceIssue);
        assert_eq!(gui.invoice(draft.id).unwrap().number, None);

        let approved = approve(gui, &prepared);
        assert_eq!(approved.state, ProposalState::Approved);
        let outcome = execute(gui, &approved).unwrap();
        let ProposalOutcome::Executed(result) = outcome else {
            panic!("not executed: {outcome:?}");
        };
        assert_eq!(result.operation, OperationId::InvoiceIssue);
        let issued = gui.invoice(draft.id).unwrap();
        assert!(issued.number.is_some(), "the invoice has its number");
        let executed = gui.get_proposal(prepared.id).unwrap();
        assert_eq!(executed.state, ProposalState::Executed);
        assert_eq!(executed.result, Some(result));

        // A second execution is refused and changes nothing.
        let settled = summary(profile);
        assert_eq!(
            execute(gui, &executed),
            Err(BackendError::Rule(RuleViolation::InvalidTransition))
        );
        assert_eq!(summary(profile), settled);
        assert_eq!(gui.invoice(draft.id).unwrap().number, issued.number);
    });
}

#[test]
fn fr_prop_01_a_read_only_caller_stores_nothing() {
    isolated("fr_prop_01_a_read_only_caller_stores_nothing", |profile| {
        let gui = &profile.gui;
        let client = client(gui, "Read only");
        let revision = gui.client(client).unwrap().revision;
        for mode in [AccessMode::Disabled, AccessMode::ReadOnly] {
            profile.set_mode(ExternalInterface::Cli, mode);
            let cli = caller(ExternalInterface::Cli);
            let before = summary(profile);
            assert_eq!(
                create(&cli, archive(client, revision), "read-only-1"),
                Err(BackendError::AccessDenied),
                "{mode:?}"
            );
            assert_eq!(summary(profile), before, "{mode:?}");
        }
    });
}

#[test]
fn fr_prop_01_no_external_decision() {
    for op in [
        OperationId::ProposalApprove,
        OperationId::ProposalReject,
        OperationId::ProposalExecute,
    ] {
        assert_eq!(op.spec().cli, Exposure::Hidden, "{}", op.code());
        assert_eq!(op.spec().mcp, Exposure::Hidden, "{}", op.code());
    }
    isolated("fr_prop_01_no_external_decision", |profile| {
        for interface in [ExternalInterface::Cli, ExternalInterface::Mcp] {
            profile.set_mode(interface, AccessMode::ReadWrite);
            let offered = caller(interface).offered(interface).unwrap();
            for op in [
                OperationId::ProposalApprove,
                OperationId::ProposalReject,
                OperationId::ProposalExecute,
            ] {
                assert!(
                    !offered.contains(&op),
                    "{} offered to {interface:?}",
                    op.code()
                );
            }
            for op in [
                OperationId::ProposalSimulate,
                OperationId::ProposalCreate,
                OperationId::ProposalList,
                OperationId::ProposalGet,
            ] {
                assert!(offered.contains(&op), "{} is not offered", op.code());
            }
        }
    });
}

#[test]
fn fr_prop_01_a_proposal_of_a_stale_request_stores_nothing() {
    isolated(
        "fr_prop_01_a_proposal_of_a_stale_request_stores_nothing",
        |profile| {
            let gui = &profile.gui;
            let client = client(gui, "Stale request");
            let revision = gui.client(client).unwrap().revision;
            profile.set_mode(ExternalInterface::Cli, AccessMode::ReadWrite);
            let cli = caller(ExternalInterface::Cli);
            let before = summary(profile);
            assert_eq!(
                create(&cli, archive(client, revision + 7), "stale-request-1"),
                Err(BackendError::Conflict)
            );
            assert_eq!(summary(profile), before);
            let listed = cli.list_proposals(&ProposalQuery::default()).unwrap();
            assert!(listed.rows.is_empty());
        },
    );
}

#[test]
fn fr_prop_02_stale_revision_changed() {
    isolated("fr_prop_02_stale_revision_changed", |profile| {
        let gui = &profile.gui;
        let job = job(gui, client(gui, "Revision"));
        profile.set_mode(ExternalInterface::Mcp, AccessMode::ReadWrite);
        let mcp = caller(ExternalInterface::Mcp);
        let prepared = create(&mcp, cancel_job(&job), "revision-1").unwrap();
        let approved = approve(gui, &prepared);

        let patch = JobPatch {
            name: Some("Renamed".into()),
            ..JobPatch::default()
        };
        gui.update_job(job.id, job.revision, &patch).unwrap();

        let seen = gui.get_proposal(prepared.id).unwrap();
        assert_eq!(seen.state, ProposalState::Stale);
        assert_eq!(seen.reason, Some(StaleReason::RevisionChanged));
        assert_eq!(
            execute(gui, &approved),
            Ok(ProposalOutcome::Stale(StaleReason::RevisionChanged))
        );
        assert_eq!(gui.job(job.id).unwrap().cancelled_at, None);
    });
}

#[test]
fn fr_prop_02_stale_policy_changed_and_source_revoked() {
    isolated(
        "fr_prop_02_stale_policy_changed_and_source_revoked",
        |profile| {
            let gui = &profile.gui;
            let job = job(gui, client(gui, "Policy"));
            profile.set_mode(ExternalInterface::Mcp, AccessMode::ReadWrite);
            let mcp = caller(ExternalInterface::Mcp);
            let prepared = create(&mcp, cancel_job(&job), "policy-1").unwrap();
            let approved = approve(gui, &prepared);

            // Off, then on again: the same mode, another policy revision.
            profile.set_mode(ExternalInterface::Mcp, AccessMode::Disabled);
            let revoked = gui.get_proposal(prepared.id).unwrap();
            assert_eq!(revoked.reason, Some(StaleReason::SourceRevoked));
            profile.set_mode(ExternalInterface::Mcp, AccessMode::ReadWrite);
            let changed = gui.get_proposal(prepared.id).unwrap();
            assert_eq!(changed.state, ProposalState::Stale);
            assert_eq!(changed.reason, Some(StaleReason::PolicyChanged));
            assert_eq!(
                execute(gui, &approved),
                Ok(ProposalOutcome::Stale(StaleReason::PolicyChanged))
            );
            assert_eq!(gui.job(job.id).unwrap().cancelled_at, None);

            // Disabled alone revokes the source.
            let second = create(&mcp, cancel_job(&job), "policy-2").unwrap();
            let approved = approve(gui, &second);
            profile.set_mode(ExternalInterface::Mcp, AccessMode::Disabled);
            assert_eq!(
                execute(gui, &approved),
                Ok(ProposalOutcome::Stale(StaleReason::SourceRevoked))
            );
            assert_eq!(gui.job(job.id).unwrap().cancelled_at, None);
        },
    );
}

#[test]
fn fr_prop_02_execute_twice_has_one_effect() {
    isolated("fr_prop_02_execute_twice_has_one_effect", |profile| {
        let gui = &profile.gui;
        let client = client(gui, "Twice");
        let revision = gui.client(client).unwrap().revision;
        profile.set_mode(ExternalInterface::Cli, AccessMode::ReadWrite);
        let cli = caller(ExternalInterface::Cli);
        let prepared = create(&cli, archive(client, revision), "twice-1").unwrap();
        // The same key and request is the same proposal.
        assert_eq!(
            create(&cli, archive(client, revision), "twice-1")
                .unwrap()
                .id,
            prepared.id
        );
        let approved = approve(gui, &prepared);

        let ProposalOutcome::Executed(_) = execute(gui, &approved).unwrap() else {
            panic!("not executed");
        };
        let archived = gui.client(client).unwrap();
        assert!(archived.archived_at.is_some());
        let settled = summary(profile);

        let executed = gui.get_proposal(prepared.id).unwrap();
        assert_eq!(
            execute(gui, &executed),
            Err(BackendError::Rule(RuleViolation::InvalidTransition))
        );
        assert_eq!(
            execute(gui, &approved),
            Err(BackendError::Conflict),
            "the revision read before the first execution is out of date"
        );
        assert_eq!(summary(profile), settled);
        assert_eq!(gui.client(client).unwrap(), archived);
    });
}

#[test]
fn fr_prop_02_reject_closes_the_proposal() {
    isolated("fr_prop_02_reject_closes_the_proposal", |profile| {
        let gui = &profile.gui;
        let client = client(gui, "Reject");
        let revision = gui.client(client).unwrap().revision;
        profile.set_mode(ExternalInterface::Mcp, AccessMode::ReadWrite);
        let mcp = caller(ExternalInterface::Mcp);
        let prepared = create(&mcp, archive(client, revision), "reject-1").unwrap();

        let rejected = gui.reject_proposal(prepared.id, prepared.revision).unwrap();
        assert_eq!(rejected.state, ProposalState::Rejected);
        assert_eq!(
            execute(gui, &rejected),
            Err(BackendError::Rule(RuleViolation::InvalidTransition))
        );
        assert_eq!(gui.client(client).unwrap().archived_at, None);
        // An external caller reads it back, never decides it.
        assert_eq!(
            mcp.get_proposal(prepared.id).unwrap().state,
            ProposalState::Rejected
        );
    });
}

/// EC-12: the policy commit succeeded and nothing else was written, as after a
/// crash. A new process still finds the proposal stale and runs nothing.
#[test]
fn ec_12_a_policy_commit_alone_makes_the_proposal_stale() {
    isolated(
        "ec_12_a_policy_commit_alone_makes_the_proposal_stale",
        |profile| {
            let job = job(&profile.gui, client(&profile.gui, "Crash"));
            profile.set_mode(ExternalInterface::Mcp, AccessMode::ReadWrite);
            let prepared =
                create(&caller(ExternalInterface::Mcp), cancel_job(&job), "crash-1").unwrap();
            let approved = approve(&profile.gui, &prepared);
            profile.set_mode(ExternalInterface::Mcp, AccessMode::Disabled);

            let name = env::var(wl_platform::DEVELOPMENT_PROFILE_ENV).unwrap();
            let restarted = GuiBackend::open_profile(&name).unwrap();
            let seen = restarted.get_proposal(prepared.id).unwrap();
            assert_eq!(seen.state, ProposalState::Stale);
            assert_eq!(seen.reason, Some(StaleReason::SourceRevoked));
            assert_eq!(
                execute(&restarted, &approved),
                Ok(ProposalOutcome::Stale(StaleReason::SourceRevoked))
            );
            assert_eq!(restarted.job(job.id).unwrap().cancelled_at, None);
        },
    );
}

/// NFR-M6-09 and FR-12: the proposals travel in a backup, and a restored
/// dataset is another instance, so they never run there.
#[test]
fn fr_prop_02_a_restored_proposal_is_inert() {
    isolated("fr_prop_02_a_restored_proposal_is_inert", |profile| {
        let gui = &profile.gui;
        let client = client(gui, "Restore");
        let revision = gui.client(client).unwrap().revision;
        profile.set_mode(ExternalInterface::Mcp, AccessMode::ReadWrite);
        let mcp = caller(ExternalInterface::Mcp);
        let prepared = create(&mcp, archive(client, revision), "restore-1").unwrap();
        let approved = approve(gui, &prepared);
        let source = summary(profile);
        assert_eq!(source.counts.act_proposal, 1);

        let work = tempfile::tempdir().unwrap();
        let copies = work.path().join("copies");
        fs::create_dir(&copies).unwrap();
        gui.add_destination(AddDestination {
            label: "copies".into(),
            path: copies.clone(),
            kind: DestinationKind::Local,
            separate_storage: UserConfirmed::by_owner(),
        })
        .unwrap();
        let settings = gui.backup_overview().unwrap().settings.revision;
        gui.set_plaintext(UserConfirmed::by_owner(), settings)
            .unwrap();
        gui.run_backup(BackupTrigger::Manual, &Quiet, &CancelToken::default())
            .unwrap();
        let archive_path = fs::read_dir(&copies)
            .unwrap()
            .next()
            .unwrap()
            .unwrap()
            .path();

        let base = env::var(wl_platform::DEVELOPMENT_PROFILE_ENV).unwrap();
        let target_name = format!("{base}-target");
        let target = GuiBackend::open_profile(&target_name).unwrap();
        let staged = target
            .stage_restore(
                StageRestore {
                    archive: archive_path,
                    identity: None,
                },
                &Quiet,
                &CancelToken::default(),
            )
            .unwrap();
        target
            .activate_restore(staged.id, UserConfirmed::by_owner(), &Quiet)
            .unwrap();

        let root = wl_platform::development_profile_dir(&target_name).unwrap();
        let restored = SqliteBusinessStore::registered(SqliteProfileCatalog::new(&root))
            .read(|tx| tx.summary())
            .unwrap();
        assert_eq!(restored.counts.act_proposal, source.counts.act_proposal);
        assert_eq!(
            restored.counts.act_proposal_target,
            source.counts.act_proposal_target
        );
        let seen = target.get_proposal(prepared.id).unwrap();
        assert_eq!(seen.state, ProposalState::Stale);
        assert_eq!(seen.reason, Some(StaleReason::DatasetReplaced));
        assert_eq!(
            target.execute_proposal(
                prepared.id,
                approved.revision,
                &CancelToken::default(),
                &Quiet
            ),
            Ok(ProposalOutcome::Stale(StaleReason::DatasetReplaced))
        );
        assert_eq!(target.client(client).unwrap().archived_at, None);
        let listed = target.list_proposals(&ProposalQuery::default()).unwrap();
        assert_eq!(listed.rows.len(), 1);
        let _ = PageRequest::default();
    });
}
