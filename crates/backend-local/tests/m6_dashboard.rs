//! The dashboard through the composed backends over a real store (FR-81,
//! FR-59): every figure is the one the finance and list use cases give for the
//! same dataset and date, per currency, and the interfaces that may read it do.
//! Synthetic data only.

#[allow(dead_code)]
#[path = "support/profile.rs"]
mod profile;

use std::{env, sync::Arc};

use profile::{Profile, isolated};
use wl_backend_api::{
    AccessMode, AccountQuery, Amount, BackendError, CancelToken, CivilDate, CivilDateTime,
    ClientId, CrmBackend, DashboardBackend, DashboardView, Execution, ExternalInterface,
    FinanceBackend, InvoiceDetail, InvoiceQuery, IssueInvoice, ItemPricing, JobQuery, JobView,
    NewClient, NewInvoiceDraft, NewJob, Outcome, PageRequest, PartyKind, PricingMode, RateChoice,
    RateInput, Result, SummaryQuery, Widget, WorkBackend,
};
use wl_backend_local::{GuiBackend, LocalBackend};
use wl_domain::{Clock, FixedClock, UtcTimestamp, WorkStatus};

fn at(text: &str) -> UtcTimestamp {
    UtcTimestamp::parse_rfc3339(text).unwrap()
}

fn day(text: &str) -> CivilDate {
    CivilDate::parse(text).unwrap()
}

/// The owner's backend over the profile of this test, reading `clock`.
fn owner(_profile: &Profile, clock: &Arc<FixedClock>) -> GuiBackend {
    let name = env::var(wl_platform::DEVELOPMENT_PROFILE_ENV).expect("a test profile");
    let clock: Arc<dyn Clock> = Arc::clone(clock) as Arc<dyn Clock>;
    GuiBackend::open_profile(&name).unwrap().with_clock(clock)
}

fn client(gui: &GuiBackend) -> ClientId {
    let request = NewClient {
        kind: PartyKind::Client,
        name: "Synthetic".into(),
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
    };
    gui.create_client(&request, None).unwrap().id
}

fn job(gui: &GuiBackend, client: ClientId, deadline: Option<&str>) -> JobView {
    job_in(gui, client, "EUR", "100.00", deadline)
}

fn job_in(
    gui: &GuiBackend,
    client: ClientId,
    currency: &str,
    amount: &str,
    deadline: Option<&str>,
) -> JobView {
    let request = NewJob {
        client,
        project: None,
        contact: None,
        name: "Synthetic job".into(),
        client_reference: None,
        po_number: None,
        service_group: None,
        service: None,
        currency: Some(currency.into()),
        pricing: ItemPricing {
            mode: PricingMode::Flat,
            unit: None,
            quantity: None,
            conversion: None,
            rate: RateChoice::Manual(amount.into()),
        },
        assigned_at: None,
        deadline_at: deadline.map(|text| CivilDateTime::parse(text).unwrap()),
        work_notes: None,
        instructions: None,
        special_statuses: Vec::new(),
    };
    gui.create_job(&request, None).unwrap()
}

fn confirmed<T: std::fmt::Debug>(run: impl Fn(Execution) -> Result<Outcome<T>>) -> T {
    let plan = match run(Execution::DryRun) {
        Ok(Outcome::Planned(plan)) => plan,
        other => panic!("no plan: {other:?}"),
    };
    match run(Execution::Confirm(plan.token)) {
        Ok(Outcome::Applied(value)) => value,
        other => panic!("not applied: {other:?}"),
    }
}

/// An issued invoice of one completed flat job of `amount`. `rate` is given
/// for a currency other than the base one.
fn issued(
    gui: &GuiBackend,
    client: ClientId,
    currency: &str,
    amount: &str,
    dates: (&str, &str),
    rate: Option<&str>,
) -> InvoiceDetail {
    let created = job_in(gui, client, currency, amount, None);
    let completed = CivilDateTime::parse("2026-11-30T09:00").unwrap();
    gui.complete_job(created.id, created.revision, completed)
        .unwrap();
    let draft = NewInvoiceDraft {
        client,
        currency: currency.into(),
        jobs: vec![created.id],
        components: Vec::new(),
        notes: None,
        due_on: None,
    };
    let draft = gui.create_invoice_draft(&draft, None).unwrap();
    let request = IssueInvoice {
        issue_on: day(dates.0),
        due_on: Some(day(dates.1)),
        rate: rate.map(|rate| RateInput {
            rate: rate.into(),
            rate_on: day(dates.0),
            catalogue_rate: None,
        }),
        document: profile::issuing::options(),
    };
    confirmed(|execution| {
        gui.issue_invoice(
            draft.id,
            draft.revision,
            &request,
            None,
            execution,
            &CancelToken::default(),
        )
    })
}

/// The widget named by `pick`, out of a dashboard.
fn widget<T>(view: &DashboardView, pick: impl Fn(&Widget) -> Option<T>) -> T {
    view.widgets.iter().find_map(pick).expect("the card")
}

fn totals(entries: impl IntoIterator<Item = (String, Amount)>) -> Vec<(String, String)> {
    entries
        .into_iter()
        .map(|(currency, amount)| (currency, amount.amount))
        .collect()
}

/// FR-81: Outstanding per currency is what the finance summary holds as
/// receivable, revenue is its net turnover, the overdue count is the overdue
/// invoice list, and the job cards are the job list.
#[test]
fn fr_other_01_dashboard_equals_summaries() {
    isolated("fr_other_01_dashboard_equals_summaries", |profile| {
        let clock = Arc::new(FixedClock::new(at("2026-12-16T12:00:00.000Z")));
        let gui = owner(profile, &clock);
        let client = client(&gui);
        // One EUR invoice past its due date and one USD invoice not yet due.
        issued(
            &gui,
            client,
            "EUR",
            "100.00",
            ("2026-12-01", "2026-12-10"),
            None,
        );
        issued(
            &gui,
            client,
            "USD",
            "200.00",
            ("2026-12-02", "2027-01-31"),
            Some("0.92"),
        );
        // Two open jobs, one due this week, and a completed one.
        job(&gui, client, Some("2026-12-18T09:00"));
        job(&gui, client, Some("2027-02-01T09:00"));

        let view = gui.dashboard().unwrap();
        assert_eq!(view.as_of, day("2026-12-16"));

        let outstanding = widget(&view, |w| match w {
            Widget::Outstanding { totals } => Some(totals.clone()),
            _ => None,
        });
        // What the account of the one client shows, per currency.
        let account = gui
            .client_account(&AccountQuery {
                client,
                as_of: Some(view.as_of),
            })
            .unwrap();
        let expected = totals(
            account
                .balances
                .iter()
                .map(|balance| (balance.currency.clone(), balance.open_receivable.clone())),
        );
        assert_eq!(
            expected.iter().map(|(c, _)| c.as_str()).collect::<Vec<_>>(),
            ["EUR", "USD"]
        );
        assert_eq!(
            totals(outstanding.iter().map(|a| (a.currency.clone(), a.clone()))),
            expected
        );
        // The foreign currency is also what the finance summary holds.
        let summary = gui
            .financial_summary(&SummaryQuery {
                from: day("2026-01-01"),
                to: view.as_of,
                client: None,
            })
            .unwrap();
        let potential = &summary.potential.by_currency;
        assert_eq!(potential.len(), 1);
        assert_eq!(potential[0].currency, "USD");
        assert_eq!(
            outstanding.iter().find(|a| a.currency == "USD"),
            Some(&potential[0].receivable)
        );

        let revenue = widget(&view, |w| match w {
            Widget::RevenueThisYear { totals } => Some(totals.clone()),
            _ => None,
        });
        let year = gui
            .financial_summary(&SummaryQuery {
                from: day("2026-01-01"),
                to: day("2026-12-31"),
                client: None,
            })
            .unwrap();
        assert_eq!(revenue, year.net_turnover.by_currency);

        let overdue = widget(&view, |w| match w {
            Widget::OverdueInvoices { count } => Some(*count),
            _ => None,
        });
        let query = InvoiceQuery {
            overdue_only: true,
            ..InvoiceQuery::default()
        };
        let listed = gui.list_invoices(&query, &PageRequest::default()).unwrap();
        assert_eq!(overdue, listed.rows.len() as u64);
        assert_eq!(overdue, 1);

        let open_jobs = widget(&view, |w| match w {
            Widget::OpenJobs { count } => Some(*count),
            _ => None,
        });
        let open = JobQuery {
            status: Some(WorkStatus::Open),
            ..JobQuery::default()
        };
        let jobs = gui.list_jobs(&open, &PageRequest::default()).unwrap();
        assert_eq!(open_jobs, jobs.rows.len() as u64);
        assert_eq!(open_jobs, 2);
        let this_week = widget(&view, |w| match w {
            Widget::DueThisWeek { count } => Some(*count),
            _ => None,
        });
        assert_eq!(this_week, 1);
    });
}

/// FR-81: a dataset with nothing in it shows no total, never a zero, and the
/// dashboard follows the clock.
#[test]
fn fr_other_01_empty_and_clock() {
    isolated("fr_other_01_empty_and_clock", |profile| {
        let clock = Arc::new(FixedClock::new(at("2026-12-16T12:00:00.000Z")));
        let gui = owner(profile, &clock);
        let view = gui.dashboard().unwrap();
        assert_eq!(view.as_of, day("2026-12-16"));
        assert!(view.widgets.contains(&Widget::OpenJobs { count: 0 }));
        assert!(
            view.widgets
                .contains(&Widget::Outstanding { totals: Vec::new() })
        );

        clock.set(at("2027-03-02T12:00:00.000Z"));
        assert_eq!(gui.dashboard().unwrap().as_of, day("2027-03-02"));
    });
}

/// FR-82, FR-59: Read-only may read the dashboard; an interface that is off may
/// not.
#[test]
fn fr_other_01_access() {
    isolated("fr_other_01_access", |profile| {
        profile.set_mode(ExternalInterface::Mcp, AccessMode::ReadOnly);
        let mcp = LocalBackend::mcp().unwrap();
        let view = mcp.dashboard().unwrap();
        assert_eq!(view.widgets.len(), 6);
        let owner: Result<DashboardView> = profile.gui.dashboard();
        assert_eq!(owner.unwrap().widgets, view.widgets);

        profile.set_mode(ExternalInterface::Mcp, AccessMode::Disabled);
        assert_eq!(mcp.dashboard(), Err(BackendError::AccessDenied));
    });
}
