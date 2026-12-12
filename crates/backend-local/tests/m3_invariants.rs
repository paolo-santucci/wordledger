//! What M3 must never break, end to end: posted snapshots survive price and
//! catalogue changes (MC-03), a mode switch changes no record (WF-T01 to
//! WF-T03), the audit trail holds identifiers only, and a restore invalidates
//! what was read before it. Synthetic data only.

#[path = "support/profile.rs"]
mod profile;

use std::{collections::BTreeMap, fmt::Debug, fs, path::Path};

use profile::{Profile, isolated};
use wl_application::{DatasetFiles, DatasetLocation, ProfileCatalog};
use wl_backend_api::{
    AccessMode, AddDestination, Amount, BackendError, BackupAdmin, BackupTrigger,
    BusinessSettingsAdmin, CancelToken, CivilDateTime, ClientId, ClientPatch, ClientQuery,
    ClientView, ContactId, ConversionTarget, CrmBackend, DestinationKind, Execution,
    ExternalInterface, IdempotencyKey, ItemPricing, JobId, JobPatch, JobQuery, JobView, Membership,
    MinimumFee, MinimumFeeScope, NewClient, NewContact, NewJob, NewPrice, NewProject, NewQuote,
    NewService, NewServiceGroup, NewUnit, NewUnitRatio, OperationId, OperationStage, Outcome,
    PageRequest, PartyKind, Patch, PlanToken, PriceId, PricePatch, PriceView, PricingBackend,
    PricingMode, ProgressSink, ProjectId, QuoteBackend, QuoteDecision, QuoteItemInput, RateChoice,
    RestoreAdmin, Result, RuleViolation, ServiceId, StageRestore, StagedRestore, UnitConversion,
    UnitId, UnitKind, UnitPatch, UnitRatioId, UnitRatioPatch, UserConfirmed, WorkBackend,
    WorkflowMode,
};
use wl_backend_local::LocalBackend;
use wl_persistence::{SUPPORTED_SCHEMA, SqliteDatasetFiles, SqliteProfileCatalog};

/// Marks every text a user enters, so that none can hide in the audit trail.
const ENTERED: &str = "Entered";

/// One stored row by column name; an absent value reads as empty.
type Row = BTreeMap<String, String>;

/// The records of an RFC 4180 text.
fn parse_csv(text: &str) -> Vec<Vec<String>> {
    let (mut records, mut record, mut field) = (Vec::new(), Vec::new(), String::new());
    let mut quoted = false;
    let mut letters = text.chars().peekable();
    while let Some(letter) = letters.next() {
        match letter {
            '"' if quoted && letters.peek() == Some(&'"') => field.extend(letters.next()),
            '"' => quoted = !quoted,
            ',' if !quoted => record.push(std::mem::take(&mut field)),
            '\r' if !quoted => {}
            '\n' if !quoted => {
                record.push(std::mem::take(&mut field));
                records.push(std::mem::take(&mut record));
            }
            other => field.push(other),
        }
    }
    records
}

/// Every table of the active dataset, read through an export of a snapshot.
struct Stored(tempfile::TempDir);

impl Stored {
    fn read(root: &Path) -> Self {
        let active = SqliteProfileCatalog::new(root).active().unwrap().unwrap();
        let out = tempfile::tempdir().unwrap();
        let snapshot = out.path().join("snapshot.sqlite");
        let location = DatasetLocation::new(active.location.directory());
        SqliteDatasetFiles.snapshot(&location, &snapshot).unwrap();
        SqliteDatasetFiles
            .export(&snapshot, out.path(), SUPPORTED_SCHEMA)
            .unwrap();
        Self(out)
    }

    fn table(&self, name: &str) -> Vec<Row> {
        let path = self.0.path().join(format!("export/csv/{name}.csv"));
        let mut records = parse_csv(&fs::read_to_string(path).unwrap()).into_iter();
        let header = records.next().expect("a header");
        records
            .map(|record| header.iter().cloned().zip(record).collect())
            .collect()
    }
}

/// The named columns of every row, in the stored order.
fn columns(rows: &[Row], names: &[&str]) -> Vec<Vec<String>> {
    rows.iter()
        .map(|row| names.iter().map(|name| row[*name].clone()).collect())
        .collect()
}

fn applied<T: Debug>(outcome: Result<Outcome<T>>) -> T {
    match outcome.unwrap() {
        Outcome::Applied(value) => value,
        Outcome::Planned(plan) => panic!("not applied: {plan:?}"),
    }
}

fn token<T: Debug>(outcome: Result<Outcome<T>>) -> PlanToken {
    match outcome.unwrap() {
        Outcome::Planned(plan) => plan.token,
        Outcome::Applied(value) => panic!("applied: {value:?}"),
    }
}

fn owner() -> Execution {
    Execution::Owner(UserConfirmed::by_owner())
}

fn key(name: &str) -> IdempotencyKey {
    IdempotencyKey(name.into())
}

fn entered(what: &str) -> String {
    format!("{ENTERED} {what}")
}

fn euro(amount: &str) -> Amount {
    Amount {
        currency: "EUR".into(),
        amount: amount.into(),
    }
}

fn minimum_fee(amount: Amount) -> MinimumFee {
    MinimumFee {
        amount,
        scope: MinimumFeeScope::Job,
    }
}

fn new_client(name: &str) -> NewClient {
    NewClient {
        kind: PartyKind::Client,
        name: entered(name),
        company: None,
        salutation: None,
        address: None,
        country: None,
        website: None,
        application_info: None,
        vat_id: None,
        tax_code: None,
        categories: Vec::new(),
        notes: Some(entered("client note")),
        locale: None,
        emails: Vec::new(),
        phones: Vec::new(),
        currency: Some("EUR".into()),
        minimum_fee: None,
        invoice_threshold: None,
        invoice_period: None,
        payment_terms_days: None,
    }
}

fn new_project(client: ClientId) -> NewProject {
    NewProject {
        client,
        name: entered("project"),
        description: Some(entered("description")),
        start_at: None,
        deadline_at: None,
        special_statuses: Vec::new(),
    }
}

fn free() -> ItemPricing {
    ItemPricing {
        mode: PricingMode::Free,
        unit: None,
        quantity: None,
        conversion: None,
        rate: RateChoice::Resolve,
    }
}

fn flat(total: &str) -> ItemPricing {
    ItemPricing {
        mode: PricingMode::Flat,
        rate: RateChoice::Manual(total.into()),
        ..free()
    }
}

fn per_unit(unit: UnitId, quantity: &str) -> ItemPricing {
    ItemPricing {
        mode: PricingMode::PerUnit,
        unit: Some(unit),
        quantity: Some(quantity.into()),
        ..free()
    }
}

fn new_job(client: ClientId, project: Option<ProjectId>, pricing: ItemPricing) -> NewJob {
    NewJob {
        client,
        project,
        contact: None,
        name: entered("job"),
        client_reference: Some(entered("reference")),
        po_number: Some(entered("order")),
        service_group: None,
        service: None,
        currency: None,
        pricing,
        assigned_at: None,
        deadline_at: None,
        work_notes: Some(entered("work note")),
        instructions: Some(entered("instructions")),
        special_statuses: Vec::new(),
    }
}

/// A priced catalogue: one service, a unit, a ratio into it and a general price.
struct Catalogue {
    service: ServiceId,
    words: UnitId,
    pages: UnitId,
    ratio: UnitRatioId,
    price: PriceId,
}

fn catalogue(profile: &Profile) -> Catalogue {
    let gui = &profile.gui;
    let group = NewServiceGroup {
        parent: None,
        name: entered("group"),
    };
    let group = gui.create_service_group(&group, None).unwrap().id;
    let service = NewService {
        group,
        name: entered("service"),
        service_type: "translation".into(),
        source_language: None,
        target_language: None,
    };
    let service = gui.create_service(&service, None).unwrap().id;
    let unit = |kind, name| {
        let request = NewUnit {
            kind,
            name: entered(name),
        };
        applied(gui.create_unit(&request, None, owner())).id
    };
    let words = unit(UnitKind::Words, "words");
    let pages = unit(UnitKind::Pages, "pages");
    let ratio = NewUnitRatio {
        from: pages,
        to: words,
        ratio: "250".into(),
    };
    let ratio = applied(gui.create_ratio(&ratio, None, owner())).id;
    let price = NewPrice {
        client: None,
        service,
        unit: words,
        currency: "EUR".into(),
        unit_price: "0.085".into(),
    };
    let price = applied(gui.create_price(&price, None, owner())).id;
    Catalogue {
        service,
        words,
        pages,
        ratio,
        price,
    }
}

// --- MC-03 -----------------------------------------------------------------

const JOB_PRICING: [&str; 18] = [
    "id",
    "currency",
    "quantity",
    "unit_price_minor",
    "amount_minor",
    "pricing_mode",
    "rate",
    "unit_id",
    "unit_kind",
    "unit_name",
    "source_quantity",
    "source_unit_id",
    "source_unit_kind",
    "source_unit_name",
    "conversion_ratio",
    "price_source",
    "price_id",
    "minimum_fee_minor",
];

const ITEM_PRICING: [&str; 16] = [
    "id",
    "quantity",
    "amount_minor",
    "pricing_mode",
    "rate",
    "unit_id",
    "unit_kind",
    "unit_name",
    "source_quantity",
    "source_unit_id",
    "source_unit_kind",
    "source_unit_name",
    "conversion_ratio",
    "price_source",
    "price_id",
    "minimum_fee_minor",
];

/// The pricing of every job and quote item, and the totals made of them.
fn posted(profile: &Profile) -> [Vec<Vec<String>>; 3] {
    let stored = Stored::read(&profile.root);
    [
        columns(&stored.table("job"), &JOB_PRICING),
        columns(&stored.table("quote_item"), &ITEM_PRICING),
        columns(&stored.table("quote"), &["id", "currency", "total_minor"]),
    ]
}

/// A client whose small jobs are raised to a minimum fee.
fn client_with_minimum_fee(profile: &Profile) -> ClientId {
    let request = NewClient {
        minimum_fee: Some(minimum_fee(euro("5.00"))),
        ..new_client("client")
    };
    profile.gui.create_client(&request, None).unwrap().id
}

/// Per unit, converted, raised to the minimum fee and flat, as jobs and as the
/// items of a quote that is then converted into jobs.
fn post(profile: &Profile, catalogue: &Catalogue, client: ClientId) -> JobId {
    let gui = &profile.gui;
    let priced = |quantity| per_unit(catalogue.words, quantity);
    let converted = ItemPricing {
        quantity: None,
        conversion: Some(UnitConversion {
            ratio: catalogue.ratio,
            source_quantity: "4".into(),
        }),
        ..priced("0")
    };
    let pricings = [priced("1235"), converted, priced("10"), flat("12.50")];
    let jobs: Vec<JobView> = pricings
        .iter()
        .map(|pricing| {
            let request = NewJob {
                service: Some(catalogue.service),
                ..new_job(client, None, pricing.clone())
            };
            gui.create_job(&request, None).unwrap()
        })
        .collect();
    let totals: Vec<&str> = jobs
        .iter()
        .map(|j| j.pricing.total.amount.as_str())
        .collect();
    assert_eq!(totals, ["104.98", "85.00", "5.00", "12.50"]);
    assert!(jobs[2].pricing.minimum_fee_applied.is_some());

    let items = pricings
        .into_iter()
        .map(|pricing| QuoteItemInput {
            id: None,
            name: entered("item"),
            service_group: None,
            service: Some(catalogue.service),
            pricing: Some(pricing),
            notes: Some(entered("item note")),
        })
        .collect();
    let quote = NewQuote {
        client,
        contact: None,
        title: entered("quote"),
        currency: None,
        requested_on: None,
        answered_on: None,
        notes: Some(entered("quote note")),
        items,
    };
    let quote = gui.create_quote(&quote, None).unwrap();
    let quote = gui
        .decide_quote(quote.id, quote.revision, QuoteDecision::Accept)
        .unwrap();
    gui.convert_quote(
        quote.id,
        quote.revision,
        ConversionTarget::Independent,
        None,
    )
    .unwrap();
    jobs[0].id
}

/// Changes, then archives, everything the posted snapshots were priced from.
fn change_every_source(profile: &Profile, catalogue: &Catalogue, client: ClientId) {
    let gui = &profile.gui;
    let price = gui.price(catalogue.price).unwrap();
    let patch = PricePatch {
        unit_price: Some("9.99".into()),
    };
    let price: PriceView = applied(gui.update_price(price.id, price.revision, &patch, owner()));
    assert_eq!(price.unit_price, "9.99");
    applied(gui.archive_price(price.id, price.revision, owner()));

    let units = gui
        .list_units(&Default::default(), &PageRequest::default())
        .unwrap()
        .rows;
    for unit in units {
        let patch = UnitPatch {
            name: Some(format!("{} renamed", unit.name)),
            ..UnitPatch::default()
        };
        applied(gui.update_unit(unit.id, unit.revision, &patch, owner()));
    }
    let ratios = gui
        .list_ratios(&Default::default(), &PageRequest::default())
        .unwrap()
        .rows;
    let patch = UnitRatioPatch {
        ratio: Some("999".into()),
        ..UnitRatioPatch::default()
    };
    let ratio = applied(gui.update_ratio(catalogue.ratio, ratios[0].revision, &patch, owner()));
    applied(gui.archive_ratio(ratio.id, ratio.revision, owner()));
    for unit in [catalogue.words, catalogue.pages] {
        let units = gui
            .list_units(&Default::default(), &PageRequest::default())
            .unwrap()
            .rows;
        let revision = units.iter().find(|u| u.id == unit).unwrap().revision;
        applied(gui.archive_unit(unit, revision, owner()));
    }

    // The minimum fee first, then the currency with the fee restated.
    for (currency, fee) in [(None, "500.00"), (Some("CHF"), "900.00")] {
        let view = gui.client(client).unwrap();
        let currency = currency.map(str::to_owned);
        let amount = Amount {
            currency: currency.clone().unwrap_or_else(|| view.currency.clone()),
            amount: fee.into(),
        };
        let patch = ClientPatch {
            currency,
            minimum_fee: Patch::Set(minimum_fee(amount)),
            ..ClientPatch::default()
        };
        let changed = gui.update_client(client, view.revision, &patch).unwrap();
        assert_eq!(changed.minimum_fee.unwrap().amount.amount, fee);
    }
}

#[test]
fn price_and_catalogue_changes_leave_every_posted_snapshot_byte_identical() {
    isolated(
        "price_and_catalogue_changes_leave_every_posted_snapshot_byte_identical",
        |profile| {
            let gui = &profile.gui;
            let catalogue = catalogue(profile);
            let client = client_with_minimum_fee(profile);
            let noted = post(profile, &catalogue, client);
            let before = posted(profile);
            let [jobs, items, quotes] = &before;
            assert_eq!((jobs.len(), items.len(), quotes.len()), (8, 4, 1));

            change_every_source(profile, &catalogue, client);
            assert_eq!(posted(profile), before);

            let job = gui.job(noted).unwrap();
            let patch = JobPatch {
                work_notes: Patch::Set(entered("note written after the changes")),
                ..JobPatch::default()
            };
            let edited = gui.update_job(noted, job.revision, &patch).unwrap();
            assert_eq!(edited.work_notes, patch_text(&patch));
            assert_eq!(edited.pricing, job.pricing);
            assert_eq!(posted(profile), before);
        },
    );
}

fn patch_text(patch: &JobPatch) -> Option<String> {
    match &patch.work_notes {
        Patch::Set(text) => Some(text.clone()),
        Patch::Keep | Patch::Clear => None,
    }
}

// --- WF-T01 to WF-T03 ------------------------------------------------------

struct Work {
    bound: JobId,
    independent: JobId,
    home: ProjectId,
    other: ProjectId,
    foreign: ProjectId,
}

fn work(profile: &Profile) -> Work {
    let gui = &profile.gui;
    let client = gui.create_client(&new_client("client"), None).unwrap().id;
    let stranger = gui.create_client(&new_client("stranger"), None).unwrap().id;
    let project = |client| gui.create_project(&new_project(client), None).unwrap().id;
    let (home, other, foreign) = (project(client), project(client), project(stranger));
    let job = |project| {
        let request = new_job(client, project, free());
        gui.create_job(&request, None).unwrap().id
    };
    Work {
        bound: job(Some(home)),
        independent: job(None),
        home,
        other,
        foreign,
    }
}

fn set_mode(profile: &Profile, mode: WorkflowMode) {
    let revision = profile.gui.workflow().unwrap().revision;
    profile.gui.set_workflow_mode(mode, revision).unwrap();
}

/// Every stored project, job and membership change.
fn membership(profile: &Profile) -> [Vec<Row>; 3] {
    let stored = Stored::read(&profile.root);
    ["project", "job", "job_membership_change"].map(|name| stored.table(name))
}

/// Notes, completion and reopening work on an existing job in any mode.
fn assert_editable(profile: &Profile, id: JobId) {
    let gui = &profile.gui;
    let job = gui.job(id).unwrap();
    let patch = JobPatch {
        work_notes: Patch::Set(entered("edited")),
        ..JobPatch::default()
    };
    let job = gui.update_job(id, job.revision, &patch).unwrap();
    let at = CivilDateTime::parse("2026-11-19T12:30").unwrap();
    let job = gui.complete_job(id, job.revision, at).unwrap();
    gui.reopen_job(id, job.revision).unwrap();
}

/// Reassigns, expecting one membership change audited as `detail`.
fn assert_reassigned(profile: &Profile, id: JobId, to: Membership, detail: &str) {
    let gui = &profile.gui;
    let changes = membership(profile)[2].len();
    let job = gui.job(id).unwrap();
    let moved = gui.reassign_job(id, job.revision, to).unwrap();
    let project = match to {
        Membership::Project(project) => Some(project),
        Membership::Independent => None,
    };
    assert_eq!(moved.project, project);
    assert_eq!(moved.pricing, job.pricing);

    let stored = Stored::read(&profile.root);
    let recorded = stored.table("job_membership_change");
    assert_eq!(recorded.len(), changes + 1, "{detail}");
    let audit = stored.table("audit_event");
    let row = audit.last().unwrap();
    assert_eq!(row["action"], OperationId::JobReassign.code());
    assert_eq!(row["detail_code"], detail);
    assert!(
        recorded
            .iter()
            .any(|change| change["audit_seq"] == row["seq"])
    );
}

fn assert_not_reassigned(profile: &Profile, id: JobId, to: Membership, rule: RuleViolation) {
    let before = (membership(profile), audit_rows(profile));
    let revision = profile.gui.job(id).unwrap().revision;
    let refused = profile.gui.reassign_job(id, revision, to);
    assert_eq!(refused.map(drop), Err(BackendError::Rule(rule)), "{to:?}");
    assert_eq!((membership(profile), audit_rows(profile)), before, "{to:?}");
}

#[test]
fn switching_the_mode_changes_no_record_and_reassignment_follows_the_mode() {
    isolated(
        "switching_the_mode_changes_no_record_and_reassignment_follows_the_mode",
        |profile| {
            use Membership::{Independent, Project};
            let gui = &profile.gui;
            let mixed = gui.workflow().unwrap().mode.value;
            assert_eq!(mixed, Some(WorkflowMode::Mixed));
            let work = work(profile);

            for mode in [
                WorkflowMode::Project,
                WorkflowMode::Independent,
                WorkflowMode::Mixed,
            ] {
                let before = membership(profile);
                set_mode(profile, mode);
                assert_eq!(membership(profile), before, "{mode:?}");
                let jobs = gui
                    .list_jobs(&JobQuery::default(), &PageRequest::default())
                    .unwrap();
                assert_eq!(jobs.rows.len(), 2, "{mode:?}");
                assert_editable(profile, work.bound);
                assert_editable(profile, work.independent);
            }

            set_mode(profile, WorkflowMode::Project);
            assert_not_reassigned(
                profile,
                work.bound,
                Independent,
                RuleViolation::ModeForbidsDetach,
            );
            assert_reassigned(profile, work.independent, Project(work.home), "attach");
            assert_reassigned(profile, work.independent, Project(work.other), "move");

            set_mode(profile, WorkflowMode::Independent);
            for to in [Project(work.home), Project(work.other)] {
                let job = if to == Project(work.home) {
                    work.independent
                } else {
                    work.bound
                };
                assert_not_reassigned(profile, job, to, RuleViolation::ModeForbidsProjectJob);
            }
            assert_reassigned(profile, work.independent, Independent, "detach");

            set_mode(profile, WorkflowMode::Mixed);
            assert_not_reassigned(
                profile,
                work.bound,
                Project(work.foreign),
                RuleViolation::ClientMismatch,
            );
            assert_reassigned(profile, work.independent, Project(work.other), "attach");
            assert_reassigned(profile, work.independent, Independent, "detach");
        },
    );
}

// --- Audit -----------------------------------------------------------------

fn audit_rows(profile: &Profile) -> Vec<Row> {
    Stored::read(&profile.root).table("audit_event")
}

/// An audit row names the operation and the record, and nothing that was typed.
fn assert_identifiers_only(row: &Row) {
    assert!(["gui", "cli"].contains(&row["actor"].as_str()), "{row:?}");
    assert_eq!(row["category"], "business", "{row:?}");
    assert_eq!(row["outcome"], "succeeded", "{row:?}");
    assert!(
        !row.values().any(|value| value.contains(ENTERED)),
        "{row:?}"
    );
    let detail = row["detail_code"].as_str();
    if row["action"] == "code.allocate" {
        // The series a code was taken from; the record has its own row.
        assert!(
            ["client", "job", "project", "quote"].contains(&detail),
            "{row:?}"
        );
        return;
    }
    let operation = OperationId::ALL.iter().any(|op| op.code() == row["action"]);
    assert!(operation, "{row:?}");
    let id = &row["subject_id"];
    let hex = id.len() == 32 && id.bytes().all(|b| b.is_ascii_hexdigit());
    assert!(hex, "{row:?}");
    assert!(["", "confirmed", "attach"].contains(&detail), "{row:?}");
}

#[test]
fn audit_rows_of_business_writes_carry_identifiers_only() {
    isolated(
        "audit_rows_of_business_writes_carry_identifiers_only",
        |profile| {
            let gui = &profile.gui;
            let created = audit_rows(profile).len();
            let catalogue = catalogue(profile);
            let client = client_with_minimum_fee(profile);
            let contact = NewContact {
                client,
                salutation: None,
                name: entered("contact"),
                role: Some(entered("role")),
                notes: Some(entered("contact note")),
                emails: Vec::new(),
                phones: Vec::new(),
            };
            let _: ContactId = gui.create_contact(&contact, None).unwrap().id;
            post(profile, &catalogue, client);
            let project = gui.create_project(&new_project(client), None).unwrap().id;
            let request = new_job(client, None, free());
            let job = gui.create_job(&request, Some(&key("audit"))).unwrap();
            gui.reassign_job(job.id, job.revision, Membership::Project(project))
                .unwrap();

            profile.set_mode(ExternalInterface::Cli, AccessMode::ReadWrite);
            let cli = LocalBackend::cli().unwrap();
            cli.create_client(&new_client("outside client"), None)
                .unwrap();

            let rows = audit_rows(profile);
            let written = &rows[created..];
            written.iter().for_each(assert_identifiers_only);
            assert!(written.iter().any(|row| row["actor"] == "cli"));
            for operation in [
                OperationId::ClientCreate,
                OperationId::ContactCreate,
                OperationId::PriceCreate,
                OperationId::ProjectCreate,
                OperationId::JobCreate,
                OperationId::JobReassign,
                OperationId::QuoteCreate,
                OperationId::QuoteDecide,
                OperationId::QuoteConvert,
            ] {
                let found = written.iter().any(|row| row["action"] == operation.code());
                assert!(found, "{}", operation.code());
            }
            let confirmed = |row: &&Row| row["action"] == OperationId::PriceCreate.code();
            assert_eq!(
                written.iter().find(confirmed).unwrap()["detail_code"],
                "confirmed"
            );

            // A replay, a plan, a read and a refused request add nothing.
            gui.create_job(&request, Some(&key("audit"))).unwrap();
            let view = gui.client(client).unwrap();
            token(gui.archive_client(client, view.revision, Execution::DryRun));
            let refused = gui.update_client(client, view.revision + 100, &ClientPatch::default());
            assert_eq!(refused.map(drop), Err(BackendError::Conflict));
            assert_eq!(audit_rows(profile), rows);
        },
    );
}

// --- Restore ---------------------------------------------------------------

struct Quiet;

impl ProgressSink for Quiet {
    fn stage(&self, _stage: OperationStage) {}
}

/// Backs the profile up in clear into `folder` and returns the archive.
fn back_up(profile: &Profile, folder: &Path) -> std::path::PathBuf {
    let gui = &profile.gui;
    gui.add_destination(AddDestination {
        label: "copies".to_owned(),
        path: folder.to_path_buf(),
        kind: DestinationKind::Local,
        separate_storage: UserConfirmed::by_owner(),
    })
    .unwrap();
    let revision = gui.backup_overview().unwrap().settings.revision;
    gui.set_plaintext(UserConfirmed::by_owner(), revision)
        .unwrap();
    gui.run_backup(BackupTrigger::Manual, &Quiet, &CancelToken::default())
        .unwrap();
    let mut published = fs::read_dir(folder).unwrap();
    published.next().unwrap().unwrap().path()
}

fn stage(profile: &Profile, archive: &Path) -> StagedRestore {
    let request = StageRestore {
        archive: archive.to_path_buf(),
        identity: None,
    };
    profile
        .gui
        .stage_restore(request, &Quiet, &CancelToken::default())
        .unwrap()
}

/// The records an owner had open when the restore happened.
struct Open {
    client: ClientView,
    job: JobView,
    price: PriceView,
    workflow_revision: i64,
    archive_client: PlanToken,
    update_price: PlanToken,
    cancel_job: PlanToken,
}

fn price_patch() -> PricePatch {
    PricePatch {
        unit_price: Some("0.1".into()),
    }
}

fn open(profile: &Profile, client: ClientId, job: JobId, price: PriceId) -> Open {
    let gui = &profile.gui;
    let client = gui.client(client).unwrap();
    let job = gui.job(job).unwrap();
    let price = gui.price(price).unwrap();
    let dry = || Execution::DryRun;
    Open {
        workflow_revision: gui.workflow().unwrap().revision,
        archive_client: token(gui.archive_client(client.id, client.revision, dry())),
        update_price: token(gui.update_price(price.id, price.revision, &price_patch(), dry())),
        cancel_job: token(gui.cancel_job(job.id, job.revision, dry())),
        client,
        job,
        price,
    }
}

fn assert_old_revisions_conflict(profile: &Profile, old: &Open) {
    let gui = &profile.gui;
    let conflict = Err(BackendError::Conflict);
    let renamed = ClientPatch {
        name: Some(entered("renamed")),
        ..ClientPatch::default()
    };
    let update = gui.update_client(old.client.id, old.client.revision, &renamed);
    assert_eq!(update.map(drop), conflict);
    let noted = JobPatch {
        work_notes: Patch::Set(entered("late")),
        ..JobPatch::default()
    };
    let update = gui.update_job(old.job.id, old.job.revision, &noted);
    assert_eq!(update.map(drop), conflict);
    let update = gui.update_price(old.price.id, old.price.revision, &price_patch(), owner());
    assert_eq!(update.map(drop), conflict);
    let switch = gui.set_workflow_mode(WorkflowMode::Project, old.workflow_revision);
    assert_eq!(switch.map(drop), conflict);
}

/// The record is read again, so only the token is old.
fn assert_old_tokens_are_stale(profile: &Profile, old: Open) {
    let gui = &profile.gui;
    let stale = Err(BackendError::PlanStale);
    let confirm = Execution::Confirm;
    let client = gui.client(old.client.id).unwrap();
    let archive = gui.archive_client(client.id, client.revision, confirm(old.archive_client));
    assert_eq!(archive.map(drop), stale);
    let price = gui.price(old.price.id).unwrap();
    let patch = price_patch();
    let update = gui.update_price(price.id, price.revision, &patch, confirm(old.update_price));
    assert_eq!(update.map(drop), stale);
    let job = gui.job(old.job.id).unwrap();
    let cancel = gui.cancel_job(job.id, job.revision, confirm(old.cancel_job));
    assert_eq!(cancel.map(drop), stale);
}

#[test]
fn a_restore_warns_of_unbacked_writes_and_refuses_what_was_read_before_it() {
    isolated(
        "a_restore_warns_of_unbacked_writes_and_refuses_what_was_read_before_it",
        |profile| {
            let gui = &profile.gui;
            let catalogue = catalogue(profile);
            let backed_up = new_client("client");
            let client = gui
                .create_client(&backed_up, Some(&key("before")))
                .unwrap()
                .id;
            let job = gui
                .create_job(&new_job(client, None, flat("12.50")), None)
                .unwrap()
                .id;
            let folder = tempfile::tempdir().unwrap();
            let archive = back_up(profile, folder.path());

            let clean = stage(profile, &archive);
            assert!(
                !clean.writes_since_last_backup,
                "maintenance is not a write"
            );
            gui.discard_staged(clean.id).unwrap();

            let later = new_client("later client");
            let unbacked = gui.create_client(&later, Some(&key("after"))).unwrap().id;
            let old = open(profile, client, job, catalogue.price);
            let staged = stage(profile, &archive);
            assert!(staged.writes_since_last_backup);

            gui.activate_restore(staged.id, UserConfirmed::by_owner(), &Quiet)
                .unwrap();

            assert_eq!(gui.client(unbacked).map(drop), Err(BackendError::NotFound));
            let restored = posted(profile);
            let audit = audit_rows(profile);
            assert_old_revisions_conflict(profile, &old);
            assert_old_tokens_are_stale(profile, old);
            assert_eq!(posted(profile), restored);
            assert_eq!(audit_rows(profile), audit);

            // Keys answer as the restored records say.
            let replayed = gui.create_client(&backed_up, Some(&key("before"))).unwrap();
            assert_eq!(replayed.id, client);
            let again = gui.create_client(&later, Some(&key("after"))).unwrap();
            assert_ne!(again.id, unbacked);
            let clients = gui
                .list_clients(&ClientQuery::default(), &PageRequest::default())
                .unwrap();
            assert_eq!(clients.rows.len(), 2);

            // A plan made now is good.
            let view = gui.client(client).unwrap();
            let plan = token(gui.archive_client(client, view.revision, Execution::DryRun));
            applied(gui.archive_client(client, view.revision, Execution::Confirm(plan)));
        },
    );
}
