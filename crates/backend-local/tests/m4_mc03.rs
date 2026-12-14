//! MC-03: after the MC-01 run, the catalogue changes. A rate is added, the one
//! the run added is superseded and the price a job was quoted at is raised. No
//! posted row, amount or realized difference moves; only the potential
//! valuation does.

// The MC-01 script is included, not declared as a module, so that its tests keep
// the names their child processes are started with. They run in this target too.
include!("m4_mc01.rs");

use wl_backend_api::{PricePatch, RealizedFxRow};

/// Before and after the date of the rate that is added.
const VALUED_ON: &str = "2026-03-31";
const LATER: &str = "2026-04-30";

fn rate(value: &str, on: &str) -> NewExchangeRate {
    NewExchangeRate {
        currency: "USD".into(),
        rate: value.into(),
        rate_on: day(on),
        note: None,
    }
}

/// The catalogue changes of MC-03. Returns the added and the superseding rate.
fn change_catalogue(gui: &GuiBackend, run: &Run) -> (ExchangeRateView, ExchangeRateView) {
    let new = rate("1.05", "2026-04-01");
    let added = confirmed(|ex| gui.add_rate(&new, None, ex));
    let old = run.valuation_rate.as_ref().expect("the rate of the run");
    let new = rate("1.00", VALUED_ON);
    let superseding = confirmed(|ex| gui.supersede_rate(old.id, old.revision, &new, ex));
    let price = run.price.as_ref().expect("the catalogue price");
    let patch = PricePatch {
        unit_price: Some("0.200".into()),
    };
    applied(gui.update_price(price.id, price.revision, &patch, owner()));
    (added, superseding)
}

/// Every finance table but the rate catalogue, as stored.
fn posted_tables(root: &Path) -> BTreeMap<String, String> {
    let stored = Stored::read(root);
    let files = fs::read_dir(stored.0.path().join("export/csv")).unwrap();
    files
        .filter_map(|file| {
            let name = file.unwrap().file_name().into_string().unwrap();
            let table = name.strip_suffix(".csv")?;
            (table.starts_with("fin_") && table != "fin_exchange_rate")
                .then(|| (table.to_owned(), stored.text(table)))
        })
        .collect()
}

/// What the operations answer about everything that was posted.
fn posted_views(gui: &GuiBackend, run: &Run) -> Vec<String> {
    let invoices = run.invoices.values();
    let invoices = invoices.map(|id| format!("{:?}", gui.invoice(*id).unwrap()));
    let payments = run.payments.values();
    let payments = payments.map(|id| format!("{:?}", gui.payment(*id).unwrap()));
    let note = gui
        .credit_note(run.credit.expect("the credit note"))
        .unwrap();
    let refund = gui.refund(run.refund.expect("the refund")).unwrap();
    let account = AccountQuery {
        client: gui.invoice(run.invoices["A"]).unwrap().client,
        as_of: Some(day(VALUED_ON)),
    };
    let account = gui.client_account(&account).unwrap();
    let jobs = ["J1", "J2", "J3", "J4"].map(|name| {
        let found = gui
            .billable_jobs(&all_jobs(), &PageRequest::default())
            .unwrap()
            .rows
            .into_iter()
            .find(|row| row.job.0.to_string() == run.id(name));
        format!("{:?}", found.expect("the job"))
    });
    invoices
        .chain(payments)
        .chain([format!("{note:?}"), format!("{refund:?}")])
        .chain([format!("{account:?}")])
        .chain(jobs)
        .collect()
}

fn all_jobs() -> BillableQuery {
    BillableQuery {
        include_excluded: true,
        ..BillableQuery::default()
    }
}

fn year() -> SummaryQuery {
    SummaryQuery {
        from: day("2026-01-01"),
        to: day("2026-12-31"),
        client: None,
    }
}

fn realized(gui: &GuiBackend) -> Vec<RealizedFxRow> {
    let page = gui.realized_fx(&year(), &PageRequest::default()).unwrap();
    assert!(page.next.is_none(), "one page");
    page.rows
}

/// The potential FX of the receivable, of the refundable credit and in total.
fn potential(gui: &GuiBackend, as_of: &str) -> [String; 3] {
    let view = gui.valuation(&valuation_query(as_of)).unwrap();
    let of = |kind: PositionKind| {
        let found = view.positions.iter().find(|p| p.kind == kind);
        known(&found.expect("a position").potential)
    };
    [
        of(PositionKind::Receivable),
        of(PositionKind::RefundableCredit),
        known(&view.totals.potential),
    ]
}

#[test]
fn fr_36_mc03_catalogue_changes_leave_the_posted_tables_byte_identical() {
    isolated(
        "fr_36_mc03_catalogue_changes_leave_the_posted_tables_byte_identical",
        |profile| {
            let gui = &profile.gui;
            let run = mc01(gui, &oracle());
            let before = posted_tables(&profile.root);
            for table in ["fin_invoice", "fin_settlement_leg", "fin_share_adjustment"] {
                assert!(before.contains_key(table), "{table} is compared");
            }
            assert!(before["fin_settlement_leg"].lines().count() > 1, "postings");

            change_catalogue(gui, &run);

            assert_eq!(posted_tables(&profile.root), before);
        },
    );
}

#[test]
fn fr_36_mc03_catalogue_changes_leave_every_posted_view_and_realized_fx() {
    isolated(
        "fr_36_mc03_catalogue_changes_leave_every_posted_view_and_realized_fx",
        |profile| {
            let gui = &profile.gui;
            let run = mc01(gui, &oracle());
            let views = posted_views(gui, &run);
            let rows = realized(gui);
            assert_eq!(rows.len(), 6, "the realized rows of MC-01");
            let mut summary = gui.financial_summary(&year()).unwrap();

            change_catalogue(gui, &run);

            assert_eq!(posted_views(gui, &run), views);
            assert_eq!(realized(gui), rows);
            let after = gui.financial_summary(&year()).unwrap();
            assert_ne!(after.potential, summary.potential);
            summary.potential = after.potential.clone();
            assert_eq!(after, summary, "only the potential figures differ");
        },
    );
}

// Open at both dates: USD 300.00 of invoice C (historical EUR 276.00) and USD
// 21.60 of refundable credit (historical EUR 19.87).
#[test]
fn fr_36_mc03_catalogue_changes_move_only_the_potential_valuation() {
    isolated(
        "fr_36_mc03_catalogue_changes_move_only_the_potential_valuation",
        |profile| {
            let gui = &profile.gui;
            let run = mc01(gui, &oracle());
            let before = [potential(gui, VALUED_ON), potential(gui, LATER)];

            change_catalogue(gui, &run);

            let after = [potential(gui, VALUED_ON), potential(gui, LATER)];
            let at_0_98 = ["18.00", "-1.30", "16.70"];
            assert_eq!(before, [at_0_98, at_0_98]);
            // 300.00 and 21.60 at 1.00, then at 1.05.
            let expected = [["24.00", "-1.73", "22.27"], ["39.00", "-2.81", "36.19"]];
            assert_eq!(after, expected);
        },
    );
}

#[test]
fn fr_48_mc03_audit_names_each_changed_record_and_no_amount() {
    isolated(
        "fr_48_mc03_audit_names_each_changed_record_and_no_amount",
        |profile| {
            let gui = &profile.gui;
            let run = mc01(gui, &oracle());
            let audit = || Stored::read(&profile.root).table("audit_event");
            let before = audit();

            let (added, superseding) = change_catalogue(gui, &run);

            let rows = audit();
            assert_eq!(rows[..before.len()], before, "earlier rows are kept");
            let new = &rows[before.len()..];
            let price = run.price.as_ref().expect("the catalogue price").id;
            for (operation, id) in [
                (OperationId::FxRateAdd, added.id.0.to_string()),
                (OperationId::FxRateSupersede, superseding.id.0.to_string()),
                (OperationId::PriceUpdate, price.0.to_string()),
            ] {
                assert!(audited(new, operation, &id), "{} {id}", operation.code());
            }
            new.iter().for_each(assert_identifiers_only);
        },
    );
}

#[test]
fn fr_48_mc03_superseding_a_rate_audits_the_rate_it_replaces() {
    isolated(
        "fr_48_mc03_superseding_a_rate_audits_the_rate_it_replaces",
        |profile| {
            let gui = &profile.gui;
            let run = mc01(gui, &oracle());

            change_catalogue(gui, &run);

            let rows = Stored::read(&profile.root).table("audit_event");
            let replaced = run.id("rate");
            assert!(
                audited(&rows, OperationId::FxRateSupersede, &replaced),
                "fx_rate.supersede changed rate {replaced} without an audit row"
            );
        },
    );
}
