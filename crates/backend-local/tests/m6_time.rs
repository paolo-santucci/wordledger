//! Time tracking through the external backends of a real profile (FR-65 to
//! FR-68): the timer is a write for the command line and MCP, only in
//! Read & write; recovering and applying time are the graphical interface's.
//! The clock-controlled cases (a kill and a reopen, recovery, corrections) are
//! the unit tests of the composition, where the clock can be replaced.

#[allow(dead_code)]
#[path = "support/profile.rs"]
mod profile;

use profile::{Profile, isolated};
use wl_backend_api::{
    AccessMode, BackendError, CrmBackend, ExternalInterface, ItemPricing, JobId, NewClient, NewJob,
    OperationId, PageRequest, PartyKind, PricingMode, RateChoice, SessionState, TimeBackend,
    TimeEntryQuery, WorkBackend,
};
use wl_backend_local::LocalBackend;

fn caller(interface: ExternalInterface) -> LocalBackend {
    match interface {
        ExternalInterface::Cli => LocalBackend::cli(),
        ExternalInterface::Mcp => LocalBackend::mcp(),
    }
    .expect("an external backend")
}

fn job(profile: &Profile) -> JobId {
    let client = profile
        .gui
        .create_client(
            &NewClient {
                kind: PartyKind::Client,
                name: "Synthetic client".into(),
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
                locale: None,
                emails: Vec::new(),
                phones: Vec::new(),
                currency: None,
                minimum_fee: None,
                invoice_threshold: None,
                invoice_period: None,
                payment_terms_days: None,
            },
            None,
        )
        .unwrap()
        .id;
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
    profile.gui.create_job(&request, None).unwrap().id
}

#[test]
fn fr_other_02_mcp_modes() {
    isolated("fr_other_02_mcp_modes", |profile| {
        let job = job(profile);
        let mcp = caller(ExternalInterface::Mcp);

        // Disabled and Read only turn the write away; nothing is started.
        assert_eq!(mcp.start_timer(job), Err(BackendError::AccessDenied));
        profile.set_mode(ExternalInterface::Mcp, AccessMode::ReadOnly);
        assert_eq!(mcp.start_timer(job), Err(BackendError::AccessDenied));
        assert_eq!(mcp.active_timer(), Ok(None));

        profile.set_mode(ExternalInterface::Mcp, AccessMode::ReadWrite);
        let started = mcp.start_timer(job).unwrap();
        assert_eq!(started.state, SessionState::Running);
        assert_eq!(mcp.start_timer(job), Err(BackendError::TimerActive));
        let paused = mcp.pause_timer(started.session, started.revision).unwrap();
        assert_eq!(paused.state, SessionState::Paused);
        let resumed = mcp.resume_timer(paused.session, paused.revision).unwrap();
        let entry = mcp.stop_timer(resumed.session, resumed.revision).unwrap();
        assert_eq!(entry.job, job);
        let listed = mcp
            .list_time_entries(&TimeEntryQuery::default(), &PageRequest::default())
            .unwrap();
        assert_eq!(listed.rows.len(), 1);
        assert_eq!(mcp.active_timer(), Ok(None));
    });
}

#[test]
fn fr_other_02_the_owner_only_operations_are_not_offered() {
    isolated(
        "fr_other_02_the_owner_only_operations_are_not_offered",
        |profile| {
            for interface in [ExternalInterface::Cli, ExternalInterface::Mcp] {
                profile.set_mode(interface, AccessMode::ReadWrite);
                let offered = caller(interface).offered(interface).unwrap();
                assert!(offered.contains(&OperationId::TimerStart), "{interface:?}");
                assert!(offered.contains(&OperationId::TimerGet), "{interface:?}");
                assert!(
                    !offered.contains(&OperationId::TimerRecover),
                    "{interface:?}"
                );
                assert!(
                    !offered.contains(&OperationId::TimeEntryApply),
                    "{interface:?}"
                );
            }
        },
    );
}
