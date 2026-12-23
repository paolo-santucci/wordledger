//! Jobs: keyboard-only creation under each workflow mode, verbatim partial
//! updates, stored pricing, read-only legacy rows, lifecycle, reassignment,
//! conflicts and stale replies.

use wl_backend_api::mock::MockBackend;
use wl_backend_api::*;

use super::model::Model;
use super::worker::{Listed, Record, Refs, Reply, Request, Write, handle};
use crate::features::Feature;
use crate::features::catalog::harness::{Frame, Screen};
use crate::messages::Failure;
use crate::shell::Leave;
use crate::worker::{Command, RequestTag};

mod route_tests;
mod ux_tests;

fn id(n: u8) -> RecordId {
    RecordId::from_bytes([n; 16])
}

fn coded<T>(value: T, code: &str) -> Coded<T> {
    Coded {
        value: Some(value),
        code: code.to_owned(),
        needs_review: false,
    }
}

fn unknown<T>(code: &str) -> Coded<T> {
    Coded {
        value: None,
        code: code.to_owned(),
        needs_review: true,
    }
}

fn eur(amount: &str) -> Amount {
    Amount {
        currency: "EUR".to_owned(),
        amount: amount.to_owned(),
    }
}

fn pricing() -> PricingView {
    PricingView {
        mode: coded(PricingMode::PerUnit, "per_unit"),
        currency: "EUR".to_owned(),
        quantity: "1000".to_owned(),
        unit: Some(UnitSnapshot {
            id: UnitId(id(20)),
            kind: coded(UnitKind::Words, "words"),
            name: "word".to_owned(),
        }),
        conversion: None,
        rate: Some("0.085".to_owned()),
        price_source: coded(PriceSource::Client, "client"),
        price: None,
        minimum_fee_applied: None,
        total: eur("85.00"),
    }
}

fn job() -> JobView {
    JobView {
        id: JobId(id(5)),
        code: "JB-1".to_owned(),
        client: ClientId(id(1)),
        project: None,
        contact: None,
        name: "Manual".to_owned(),
        client_reference: None,
        po_number: Some("PO 7".to_owned()),
        service_group: None,
        service: None,
        pricing: pricing(),
        assigned_at: None,
        deadline_at: Some(CivilDateTime::parse("2026-12-31T18:00").expect("a time")),
        completed_at: None,
        cancelled_at: None,
        status: coded(WorkStatus::Open, "open"),
        work_notes: Some("first\nsecond".to_owned()),
        instructions: None,
        special_statuses: Vec::new(),
        origin: None,
        created_at: UtcTimestamp::from_unix_millis(0).expect("a time"),
        revision: 3,
        billing: JobBilling::Unbilled,
    }
}

fn record(job: JobView) -> Record {
    Record {
        job,
        client: "Aster".to_owned(),
        project: None,
        contact: None,
    }
}

fn one<T>(row: T) -> Page<T> {
    Page {
        rows: vec![row],
        next: None,
        total: None,
    }
}

/// The window over the module and a backend that answers every read.
struct Desk {
    screen: Screen,
    model: Model,
    job: JobView,
    /// The page the backend answers a list with, in its own order; the job when empty.
    listing: Vec<(JobRow, String)>,
    services: Vec<ServiceView>,
    statuses: Vec<SpecialStatusView>,
    writes: Vec<(RequestTag, Write)>,
    reads: Vec<(RequestTag, Request)>,
}

impl Desk {
    fn new(language: Language, job: JobView) -> Self {
        let mut desk = Self {
            screen: Screen::new(language),
            model: Model::default(),
            job,
            listing: Vec::new(),
            services: Vec::new(),
            statuses: Vec::new(),
            writes: Vec::new(),
            reads: Vec::new(),
        };
        desk.sync();
        desk
    }

    /// Answers what was asked for until nothing more is.
    fn sync(&mut self) -> Frame {
        loop {
            let frame = self.screen.settle(&mut self.model);
            let commands = std::mem::take(&mut self.screen.commands);
            if commands.is_empty() {
                return frame;
            }
            for command in commands {
                let Command::Jobs(tag, request) = command else {
                    panic!("only job commands");
                };
                match request {
                    Request::Write(write) => self.writes.push((tag, write)),
                    request => {
                        let reply = self.answer(&request);
                        self.reads.push((tag, request));
                        self.model.apply(tag, Ok(reply));
                    }
                }
            }
        }
    }

    fn answer(&self, request: &Request) -> Reply {
        match request {
            Request::List { .. } if !self.listing.is_empty() => Reply::Page(Page {
                rows: self
                    .listing
                    .iter()
                    .map(|(row, client)| Listed {
                        row: row.clone(),
                        client: client.clone(),
                    })
                    .collect(),
                next: None,
                total: Some(self.listing.len() as u64),
            }),
            Request::List { .. } => Reply::Page(one(Listed {
                row: JobRow {
                    id: self.job.id,
                    code: self.job.code.clone(),
                    name: self.job.name.clone(),
                    client: self.job.client,
                    project: self.job.project,
                    deadline_at: self.job.deadline_at,
                    status: self.job.status.clone(),
                    total: self.job.pricing.total.clone(),
                    revision: self.job.revision,
                    billing: JobBilling::Unbilled,
                },
                client: "Aster".to_owned(),
            })),
            Request::Record(_) => Reply::Record(Box::new(record(self.job.clone()))),
            Request::Clients { .. } => {
                Reply::Choices(one((id(1), "Aster".to_owned(), "CL-1".to_owned())))
            }
            Request::Projects { client, .. } => {
                assert_eq!(*client, ClientId(id(1)), "only the job client");
                Reply::Choices(one((id(2), "Website".to_owned(), "PJ-1".to_owned())))
            }
            Request::Contacts { client, .. } => {
                assert_eq!(*client, ClientId(id(1)), "only the job client");
                Reply::Choices(one((id(3), "Ada".to_owned(), "PM".to_owned())))
            }
            Request::Currency(_) => Reply::Currency("EUR".to_owned()),
            Request::Refs => Reply::Refs(Box::new(Refs {
                groups: Vec::new(),
                services: self.services.clone(),
                statuses: self.statuses.clone(),
            })),
            Request::Units => Reply::Units(Box::default()),
            Request::Preview(_) => Reply::Preview(Box::new(pricing())),
            Request::Write(_) => unreachable!("writes are kept"),
        }
    }

    fn press(&mut self, context: &'static str) -> Frame {
        let name = self.screen.tr(context);
        self.press_named(&name)
    }

    fn press_named(&mut self, name: &str) -> Frame {
        self.screen.press(&mut self.model, name);
        self.sync()
    }

    fn enter_required(&mut self, context: &'static str, text: &str) {
        let name = self.screen.required(context);
        self.screen.enter(&mut self.model, &name, text);
        self.sync();
    }

    fn enter(&mut self, context: &'static str, text: &str) {
        let name = self.screen.tr(context);
        self.screen.enter(&mut self.model, &name, text);
        self.sync();
    }

    fn open_record(&mut self) -> Frame {
        self.press_named("JB-1");
        self.press("jobs.open")
    }

    /// The new-job form with a client, a name and a free price.
    fn new_job(&mut self) {
        self.press("jobs.new");
        self.press("jobs.choose_client");
        self.press_named("Aster · CL-1");
        self.enter_required("field.job.name", "Manuale ✓");
        self.press("pricing.mode.free");
    }

    fn choose_project(&mut self) {
        self.press("jobs.choose_project");
        self.press_named("Website · PJ-1");
    }

    fn write(&mut self) -> (RequestTag, Write) {
        assert_eq!(self.writes.len(), 1, "one write");
        self.writes.remove(0)
    }

    fn save(&mut self) -> (RequestTag, Write) {
        self.press("shell.commit.save");
        self.write()
    }

    fn reply(&mut self, tag: RequestTag, result: std::result::Result<Reply, Failure>) -> Frame {
        self.model.apply(tag, result);
        self.sync()
    }

    fn refuse(&mut self, tag: RequestTag, error: BackendError) -> Frame {
        self.reply(tag, Err(Failure::from(error)))
    }
}

fn new_job(write: Write) -> NewJob {
    match write {
        Write::Create(new) => *new,
        other => panic!("not a creation: {other:?}"),
    }
}

fn patch(write: Write) -> JobPatch {
    match write {
        Write::Update(job, 3, patch) => {
            assert_eq!(job, JobId(id(5)));
            *patch
        }
        other => panic!("not an update: {other:?}"),
    }
}

fn special(n: u8, name: &str, applies_to: AppliesTo, archived: bool) -> SpecialStatusView {
    let code = match applies_to {
        AppliesTo::Jobs => "jobs",
        AppliesTo::Projects => "projects",
        AppliesTo::Both => "both",
    };
    SpecialStatusView {
        id: SpecialStatusId(id(n)),
        name: name.to_owned(),
        colour: coded(StatusColour::Amber, "amber"),
        applies_to: coded(applies_to, code),
        archived_at: archived.then(|| UtcTimestamp::from_unix_millis(0).expect("a time")),
        revision: 1,
    }
}

fn definitions() -> Vec<SpecialStatusView> {
    vec![
        special(40, "On hold", AppliesTo::Jobs, false),
        special(41, "Retired", AppliesTo::Both, true),
        special(42, "Funding", AppliesTo::Projects, false),
    ]
}

/// The accessible name of a definition: its name, colour and archived state.
fn status_name(desk: &Desk, context: &'static str, name: &str) -> String {
    let colour = desk.screen.tr("projects.colour.amber");
    let template = desk.screen.tr(context);
    template
        .replace("{name}", name)
        .replace("{colour}", &colour)
}

#[test]
fn a_new_job_offers_only_active_job_statuses_and_sends_the_chosen_one() {
    for language in [Language::It, Language::En] {
        let mut desk = Desk::new(language, job());
        desk.statuses = definitions();
        desk.new_job();
        let shown = desk.sync();
        assert!(shown.shows(&desk.screen.tr("field.job.special_statuses")));
        for (context, name) in [
            ("projects.special.archived", "Retired"),
            ("projects.special.named", "Funding"),
        ] {
            let refused = status_name(&desk, context, name);
            assert!(!shown.shows(&refused), "{:?}", shown.texts);
        }
        let on_hold = status_name(&desk, "projects.special.named", "On hold");
        desk.press_named(&on_hold);
        let (_, write) = desk.save();
        assert_eq!(new_job(write).special_statuses, [SpecialStatusId(id(40))]);
    }
}

#[test]
fn a_held_archived_status_stays_shown_and_assigning_changes_nothing_else() {
    for language in [Language::It, Language::En] {
        let mut completed = job();
        completed.status = coded(WorkStatus::Completed, "completed");
        completed.special_statuses = vec![SpecialStatusId(id(41))];
        let mut desk = Desk::new(language, completed);
        desk.statuses = definitions();
        let retired = status_name(&desk, "projects.special.archived", "Retired");
        let shown = desk.open_record();
        assert!(shown.shows(&retired), "{:?}", shown.texts);
        let shown = desk.press("jobs.edit");
        assert!(shown.shows(&retired), "{:?}", shown.texts);
        assert!(!desk.model.is_dirty());
        let on_hold = status_name(&desk, "projects.special.named", "On hold");
        desk.press_named(&on_hold);
        let (_, write) = desk.save();
        let expected = JobPatch {
            special_statuses: Some(vec![SpecialStatusId(id(40)), SpecialStatusId(id(41))]),
            ..JobPatch::default()
        };
        assert_eq!(patch(write), expected);
    }
}

#[test]
fn a_job_without_job_statuses_says_so() {
    for language in [Language::It, Language::En] {
        let mut desk = Desk::new(language, job());
        desk.new_job();
        let shown = desk.sync();
        assert!(shown.shows(&desk.screen.tr("jobs.special.none")));
    }
}

fn rule_text(violation: RuleViolation, language: Language) -> &'static str {
    Failure::from(BackendError::Rule(violation))
        .detail(crate::i18n::catalog(language))
        .expect("a rule has a text")
}

#[test]
fn mixed_mode_creates_an_independent_job_by_keyboard() {
    let mut desk = Desk::new(Language::It, job());
    desk.new_job();
    let (tag, write) = desk.save();
    let sent = new_job(write);
    assert_eq!(sent.client, ClientId(id(1)));
    assert_eq!((sent.project, sent.contact), (None, None));
    assert_eq!(sent.name, "Manuale ✓");
    assert_eq!(sent.currency, None, "the client's currency");
    assert_eq!(sent.pricing.mode, PricingMode::Free);
    desk.reply(tag, Ok(Reply::Saved(JobId(id(5)))));
    assert!(!desk.model.is_dirty());
    let opened = |(_, read): &(RequestTag, Request)| matches!(read, Request::Record(_));
    assert!(desk.reads.iter().any(opened), "the new record is shown");
}

#[test]
fn project_mode_shows_its_rule_beside_project_and_keeps_the_draft() {
    let mut desk = Desk::new(Language::En, job());
    desk.new_job();
    let (tag, write) = desk.save();
    assert_eq!(new_job(write).project, None);
    let rule = RuleViolation::ModeRequiresProject;
    let shown = desk.refuse(tag, BackendError::Rule(rule));
    assert!(desk.model.is_dirty() && !desk.model.is_saving());
    assert!(shown.shows(rule_text(rule, Language::En)));
    assert!(shown.shows("Manuale ✓"));
    assert_eq!(shown.focused, desk.screen.tr("jobs.choose_project"));
    desk.choose_project();
    let (_, write) = desk.save();
    let sent = new_job(write);
    assert_eq!(sent.project, Some(ProjectId(id(2))));
    assert_eq!(sent.name, "Manuale ✓");
}

#[test]
fn independent_mode_keeps_the_draft_until_the_project_is_cleared() {
    let mut desk = Desk::new(Language::It, job());
    desk.new_job();
    desk.choose_project();
    let (tag, write) = desk.save();
    assert_eq!(new_job(write).project, Some(ProjectId(id(2))));
    let rule = RuleViolation::ModeForbidsProjectJob;
    let shown = desk.refuse(tag, BackendError::Rule(rule));
    assert!(shown.shows(rule_text(rule, Language::It)));
    assert!(desk.model.is_dirty());
    desk.press("jobs.clear_project");
    let (_, write) = desk.save();
    let sent = new_job(write);
    assert_eq!((sent.project, sent.name.as_str()), (None, "Manuale ✓"));
}

#[test]
fn the_list_is_narrowed_by_status_and_client_by_keyboard() {
    let mut desk = Desk::new(Language::It, job());
    desk.press("jobs.status.completed");
    desk.press("jobs.filter.client");
    desk.press_named("Aster · CL-1");
    let narrowed = JobQuery {
        client: Some(ClientId(id(1))),
        membership: None,
        status: Some(WorkStatus::Completed),
        ..Default::default()
    };
    let asked = |(_, read): &(RequestTag, Request)| matches!(read, Request::List { query, .. } if *query == narrowed);
    assert!(desk.reads.iter().any(asked));
    desk.press("jobs.filter.all_clients");
    desk.press("jobs.filter.any");
    let last = desk.reads.iter().rev().find_map(|(_, read)| match read {
        Request::List { query, .. } => Some(query.clone()),
        _ => None,
    });
    assert_eq!(last, Some(JobQuery::default()));
}

#[test]
fn reviews_close_without_a_write_and_the_record_leads_back_to_the_list() {
    let mut desk = Desk::new(Language::En, job());
    desk.open_record();
    for review in ["jobs.complete", "jobs.reassign"] {
        desk.press(review);
        desk.press("policy.confirm.cancel");
    }
    assert!(desk.writes.is_empty());
    let shown = desk.press("jobs.back");
    assert!(shown.shows(&desk.screen.tr("jobs.new")));
}

#[test]
fn a_contact_of_the_client_is_chosen_and_removed_by_keyboard() {
    let mut desk = Desk::new(Language::En, job());
    desk.new_job();
    desk.press("jobs.choose_contact");
    desk.press_named("Ada · PM");
    let (tag, write) = desk.save();
    assert_eq!(new_job(write).contact, Some(ContactId(id(3))));
    desk.refuse(tag, BackendError::Busy);
    desk.press("jobs.clear_contact");
    let (_, write) = desk.save();
    assert_eq!(new_job(write).contact, None);
}

#[test]
fn what_is_missing_is_refused_beside_its_field_and_nothing_is_sent() {
    let mut desk = Desk::new(Language::En, job());
    desk.press("jobs.new");
    desk.press("shell.commit.save");
    assert!(desk.writes.is_empty());
    let shown = desk.sync();
    assert!(shown.shows(&desk.screen.tr("field_reason.required")));
}

#[test]
fn editing_notes_sends_no_pricing_and_nothing_else_that_was_not_changed() {
    let mut desk = Desk::new(Language::It, job());
    desk.open_record();
    desk.press("jobs.edit");
    desk.enter("field.job.instructions", "usare il glossario");
    let (_, write) = desk.save();
    let sent = patch(write);
    assert_eq!(sent.pricing, None);
    let expected = JobPatch {
        instructions: Patch::Set("usare il glossario".to_owned()),
        ..JobPatch::default()
    };
    assert_eq!(sent, expected);
    let previewed = |(_, read): &(RequestTag, Request)| matches!(read, Request::Preview(_));
    assert!(!desk.reads.iter().any(previewed), "the stored price stays");
}

#[test]
fn a_stored_service_outside_its_group_is_not_cleared_by_opening_the_form() {
    let mut stored = job();
    stored.service_group = Some(ServiceGroupId(id(30)));
    stored.service = Some(ServiceId(id(10)));
    let mut desk = Desk::new(Language::En, stored);
    desk.services = vec![ServiceView {
        id: ServiceId(id(10)),
        group: ServiceGroupId(id(31)),
        name: "Translation".to_owned(),
        service_type: "DTP".to_owned(),
        source_language: None,
        target_language: None,
        archived_at: None,
        revision: 0,
    }];
    desk.open_record();
    desk.press("jobs.edit");
    assert!(!desk.model.is_dirty());
    desk.enter("field.job.instructions", "x");
    let (_, write) = desk.save();
    assert_eq!(patch(write).service, Patch::Keep);
}

#[test]
fn repricing_is_explicit_and_keeps_the_agreed_rate() {
    let mut short = job();
    // Typing appends, so a short quantity stays readable.
    short.pricing.quantity = "1".to_owned();
    let mut desk = Desk::new(Language::It, short);
    desk.open_record();
    desk.press("jobs.edit");
    desk.press("jobs.change_pricing");
    desk.enter_required("pricing.quantity", "5");
    let (_, write) = desk.save();
    let sent = patch(write).pricing.expect("a new snapshot");
    assert_eq!(sent.rate, RateChoice::Manual("0.085".to_owned()));
    assert_eq!(sent.unit, Some(UnitId(id(20))));
    assert!(sent.quantity.is_some_and(|quantity| quantity.contains('5')));
}

#[test]
fn legacy_pricing_and_unknown_status_are_read_only_and_say_so() {
    let mut legacy = job();
    legacy.pricing.mode = unknown("");
    legacy.pricing.price_source = coded(PriceSource::Legacy, "legacy");
    legacy.status = unknown("in_review");
    let mut desk = Desk::new(Language::En, legacy);
    let shown = desk.open_record();
    assert!(
        shown.shows("⚠ Needs review (in_review)"),
        "{:?}",
        shown.texts
    );
    assert!(shown.shows(&desk.screen.tr("pricing.source.legacy")));
    for gone in ["jobs.complete", "jobs.reopen", "jobs.cancel_job"] {
        let gone = desk.screen.tr(gone);
        assert!(!shown.texts.contains(&gone), "{gone}");
    }
    let shown = desk.press("jobs.edit");
    assert!(shown.shows(&desk.screen.tr("jobs.pricing_needs_review")));
    let free = desk.screen.tr("pricing.mode.free");
    assert!(!shown.shows(&free), "no pricing input");
    desk.enter("field.job.instructions", "x");
    let (_, write) = desk.save();
    assert_eq!(patch(write).pricing, None);
}

#[test]
fn completion_takes_a_regional_time_and_sends_it_canonical() {
    let mut desk = Desk::new(Language::It, job());
    desk.open_record();
    desk.press("jobs.complete");
    let shown = desk.press("jobs.complete_apply");
    assert!(shown.shows(&desk.screen.tr("field_reason.required")));
    assert!(desk.writes.is_empty());
    desk.enter_required("field.job.completed_at", "31/12/2026 09:30");
    desk.press("jobs.complete_apply");
    match desk.write().1 {
        Write::Complete(_, 3, at) => {
            let expected = CivilDateTime::parse("2026-12-31T09:30").expect("a time");
            assert_eq!(at, expected);
        }
        other => panic!("not a completion: {other:?}"),
    }
}

#[test]
fn a_completed_job_is_reopened_once() {
    let mut completed = job();
    completed.status = coded(WorkStatus::Completed, "completed");
    let mut desk = Desk::new(Language::En, completed);
    desk.open_record();
    desk.press("jobs.reopen");
    let (tag, write) = desk.write();
    assert!(matches!(write, Write::Reopen(_, 3)));
    let stale = RequestTag {
        seq: tag.seq - 1,
        ..tag
    };
    desk.reply(stale, Ok(Reply::Saved(JobId(id(5)))));
    assert!(desk.writes.is_empty());
    let shown = desk.refuse(tag, BackendError::Busy);
    assert!(shown.shows(&desk.screen.tr("failure.busy")));
}

#[test]
fn cancelling_is_confirmed_in_c51_with_the_safe_action_first() {
    let mut desk = Desk::new(Language::It, job());
    desk.open_record();
    let dialog = desk.press("jobs.cancel_job");
    assert_eq!(dialog.focused, desk.screen.tr("policy.confirm.cancel"));
    desk.press("policy.confirm.cancel");
    assert!(desk.writes.is_empty());
    desk.press("jobs.cancel_job");
    desk.press("jobs.cancel_accept");
    assert!(matches!(desk.write().1, Write::Cancel(_, 3)));
}

#[test]
fn a_cancelled_job_offers_no_action_and_shows_its_status_as_text() {
    let mut cancelled = job();
    cancelled.status = coded(WorkStatus::Cancelled, "cancelled");
    let mut desk = Desk::new(Language::En, cancelled);
    let shown = desk.open_record();
    assert!(shown.shows(&desk.screen.tr("jobs.status.cancelled")));
    for gone in [
        "jobs.edit",
        "jobs.complete",
        "jobs.reopen",
        "jobs.reassign",
        "jobs.cancel_job",
    ] {
        let gone = desk.screen.tr(gone);
        assert!(!shown.texts.contains(&gone), "{gone}");
    }
}

#[test]
fn reassignment_is_reviewed_and_a_mode_rule_keeps_the_review() {
    let mut member = job();
    member.project = Some(ProjectId(id(2)));
    let mut desk = Desk::new(Language::It, member);
    desk.open_record();
    let review = desk.press("jobs.reassign");
    assert_eq!(review.focused, desk.screen.tr("policy.confirm.cancel"));
    desk.press("jobs.reassign_independent");
    desk.press("jobs.reassign_apply");
    let (tag, write) = desk.write();
    assert!(matches!(
        write,
        Write::Reassign(_, 3, Membership::Independent)
    ));
    let rule = RuleViolation::ModeForbidsDetach;
    let shown = desk.refuse(tag, BackendError::Rule(rule));
    assert!(shown.shows(rule_text(rule, Language::It)));
    assert!(shown.shows(&desk.screen.tr("jobs.reassign_apply")));
}

#[test]
fn an_independent_job_is_moved_to_a_project_of_its_client() {
    let mut desk = Desk::new(Language::En, job());
    desk.open_record();
    desk.press("jobs.reassign");
    desk.choose_project();
    desk.press("jobs.reassign_apply");
    let to = Membership::Project(ProjectId(id(2)));
    assert!(matches!(desk.write().1, Write::Reassign(_, 3, found) if found == to));
}

#[test]
fn a_conflict_is_compared_and_saving_again_uses_the_current_revision() {
    let mut desk = Desk::new(Language::En, job());
    desk.open_record();
    desk.press("jobs.edit");
    desk.enter("field.job.instructions", "mine");
    let (tag, _) = desk.save();
    desk.job.revision = 4;
    desk.job.name = "Renamed elsewhere".to_owned();
    let shown = desk.refuse(tag, BackendError::Conflict);
    let title = desk
        .screen
        .tr("shell.conflict.title_record")
        .replace("{record}", "JB-1");
    assert!(shown.shows(&title), "{:?}", shown.texts);
    assert!(shown.shows("mine"));
    desk.press("shell.conflict.keep");
    let (_, write) = desk.save();
    match write {
        Write::Update(_, 4, patch) => {
            assert_eq!(patch.name, None, "the other change is kept");
            assert_eq!(patch.instructions, Patch::Set("mine".to_owned()));
        }
        other => panic!("not an update at revision 4: {other:?}"),
    }
}

#[test]
fn a_new_epoch_keeps_the_draft_and_fails_the_save_in_flight() {
    let mut desk = Desk::new(Language::En, job());
    desk.new_job();
    let (tag, _) = desk.save();
    desk.model.invalidate();
    // The window does what Features::invalidate does: the editors fail their saves.
    desk.model.records().expect("records").dataset_changed();
    assert!(desk.model.is_dirty() && !desk.model.is_saving());
    desk.reply(tag, Ok(Reply::Saved(JobId(id(5)))));
    assert!(desk.model.is_dirty(), "the reply is stale");
}

#[test]
fn cancel_leaves_the_editor_through_the_guard() {
    let mut desk = Desk::new(Language::En, job());
    desk.press("jobs.new");
    desk.press("shell.commit.cancel");
    assert_eq!(desk.screen.left, Some(Leave::Editor));
}

#[test]
fn a_failed_list_is_an_error_and_a_stale_page_is_dropped() {
    let (mut screen, mut model) = (Screen::new(Language::En), Model::default());
    screen.settle(&mut model);
    let list = screen.commands.drain(..).find_map(|command| match command {
        Command::Jobs(tag, Request::List { .. }) => Some(tag),
        _ => None,
    });
    let list = list.expect("the module loads its list");
    let stale = RequestTag {
        seq: list.seq + 100,
        ..list
    };
    model.apply(stale, Err(Failure::from(BackendError::Busy)));
    let texts = crate::i18n::catalog(Language::En);
    let frame = screen.settle(&mut model);
    assert!(frame.shows(texts.tr("shell.state.loading")));
    model.apply(list, Err(Failure::from(BackendError::Storage)));
    let frame = screen.settle(&mut model);
    assert!(frame.shows(texts.tr("failure.storage")));
    assert!(!frame.shows(texts.tr("shell.state.no_data")));
}

#[test]
fn the_worker_writes_through_the_backend_and_names_the_client() {
    let backend = MockBackend::new();
    let client = NewClient {
        kind: PartyKind::Client,
        name: "Aster".to_owned(),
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
    let client = backend.create_client(&client, None).expect("a client");
    let new = NewJob {
        client: client.id,
        project: None,
        contact: None,
        name: "Manual".to_owned(),
        client_reference: None,
        po_number: None,
        service_group: None,
        service: None,
        currency: None,
        pricing: ItemPricing {
            mode: PricingMode::Free,
            unit: None,
            quantity: None,
            conversion: None,
            rate: RateChoice::Resolve,
        },
        assigned_at: None,
        deadline_at: None,
        work_notes: Some("a\r\nb 🎉".to_owned()),
        instructions: None,
        special_statuses: Vec::new(),
    };
    let write = Write::Create(Box::new(new));
    let Ok(Reply::Saved(saved)) = handle(&backend, Request::Write(write)) else {
        panic!("created");
    };
    let Ok(Reply::Record(found)) = handle(&backend, Request::Record(saved)) else {
        panic!("read");
    };
    assert_eq!(found.client, "Aster");
    assert_eq!(found.job.work_notes.as_deref(), Some("a\r\nb 🎉"));
    let list = Request::List {
        query: JobQuery::default(),
        cursor: None,
    };
    let Ok(Reply::Page(page)) = handle(&backend, list) else {
        panic!("listed");
    };
    assert_eq!(page.rows[0].client, "Aster");
}

use crate::features::PageLayout;

/// A headless window of a given size over one feature, laid out as the shell
/// lays out a page: in the shell's scroll area unless the feature scrolls itself.
mod window {
    use eframe::egui::{self, accesskit};
    use wl_backend_api::Language;

    use crate::features::{Context, Feature, PageLayout};
    use crate::widgets::scroll;
    use crate::worker::{Command, Tags};

    /// The two window sizes of NFR-08.
    pub const SIZES: [(f32, f32); 2] = [(900.0, 640.0), (1440.0, 900.0)];

    /// What one frame drew: the name and the bounds of every node.
    pub struct Seen {
        pub layout: PageLayout,
        pub focused: String,
        named: Vec<(String, accesskit::Rect)>,
    }

    impl Seen {
        pub fn rect(&self, name: &str) -> accesskit::Rect {
            let found = self.named.iter().find(|(own, _)| own == name);
            found
                .map(|(_, rect)| *rect)
                .unwrap_or_else(|| panic!("no {name:?}"))
        }

        /// The first node whose name contains `text`.
        pub fn rect_of_text(&self, text: &str) -> accesskit::Rect {
            let found = self.named.iter().find(|(own, _)| own.contains(text));
            found
                .map(|(_, rect)| *rect)
                .unwrap_or_else(|| panic!("no text {text:?}"))
        }
    }

    pub struct Window {
        ctx: egui::Context,
        size: egui::Vec2,
        language: Language,
        tags: Tags,
        commands: Vec<Command>,
    }

    fn name_of(update: &accesskit::TreeUpdate, node: &accesskit::Node) -> String {
        let own = node.label().or_else(|| node.value());
        let labelled = node.labelled_by().iter().find_map(|id| {
            let (_, label) = update.nodes.iter().find(|(found, _)| found == id)?;
            label.label().or_else(|| label.value())
        });
        labelled.or(own).unwrap_or_default().to_owned()
    }

    impl Window {
        pub fn new((width, height): (f32, f32), language: Language) -> Self {
            let ctx = egui::Context::default();
            ctx.enable_accesskit();
            Self {
                ctx,
                size: egui::vec2(width, height),
                language,
                tags: Tags::default(),
                commands: Vec::new(),
            }
        }

        pub fn frame(&mut self, feature: &mut impl Feature, events: Vec<egui::Event>) -> Seen {
            let layout = feature.page_layout();
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, self.size)),
                events,
                ..Default::default()
            };
            let (language, tags, commands) = (self.language, &mut self.tags, &mut self.commands);
            let output = self.ctx.run(input, |ctx| {
                scroll::pass_over(ctx);
                egui::CentralPanel::default().show(ctx, |ui| {
                    let mut cx = Context::new(language, tags, commands);
                    match layout {
                        PageLayout::ShellScroll => {
                            let area = egui::ScrollArea::vertical();
                            scroll::show(ui, area, |ui| feature.show(ui, &mut cx));
                        }
                        PageLayout::OwnScroll => feature.show(ui, &mut cx),
                    }
                });
            });
            self.commands.clear();
            let update = output.platform_output.accesskit_update.expect("a tree");
            let focus = update.nodes.iter().find(|(id, _)| *id == update.focus);
            let named = update.nodes.iter().filter_map(|(_, node)| {
                let name = name_of(&update, node);
                let bounds = node.bounds()?;
                (!name.is_empty()).then_some((name, bounds))
            });
            Seen {
                layout,
                focused: focus.map_or_else(String::new, |(_, node)| name_of(&update, node)),
                named: named.collect(),
            }
        }

        /// Quiet frames, so that layout, focus and scrolling have settled.
        pub fn settle(&mut self, feature: &mut impl Feature) -> Seen {
            for _ in 0..39 {
                self.frame(feature, Vec::new());
            }
            self.frame(feature, Vec::new())
        }

        pub fn key(
            &mut self,
            feature: &mut impl Feature,
            key: egui::Key,
            modifiers: egui::Modifiers,
        ) -> Seen {
            let event = egui::Event::Key {
                key,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers,
            };
            self.frame(feature, vec![event]);
            self.settle(feature)
        }

        /// Turns the mouse wheel over the page by `delta` points.
        pub fn scroll(&mut self, feature: &mut impl Feature, delta: f32) -> Seen {
            let over = egui::pos2(self.size.x / 2.0, 100.0);
            let wheel = egui::Event::MouseWheel {
                unit: egui::MouseWheelUnit::Point,
                delta: egui::vec2(0.0, -delta),
                modifiers: egui::Modifiers::default(),
            };
            self.frame(feature, vec![egui::Event::PointerMoved(over), wheel]);
            self.settle(feature)
        }

        pub fn tab(&mut self, feature: &mut impl Feature) -> Seen {
            self.key(feature, egui::Key::Tab, egui::Modifiers::default())
        }

        /// The names Tab visits from the start, until the first one comes back.
        pub fn tab_order(&mut self, feature: &mut impl Feature) -> Vec<String> {
            let mut order: Vec<String> = Vec::new();
            for _ in 0..120 {
                let name = self.tab(feature).focused;
                if order.contains(&name) {
                    return order;
                }
                order.push(name);
            }
            panic!("Tab never comes back: {order:?}");
        }

        /// Tabs to `name` and returns what that frame drew.
        pub fn tab_to(&mut self, feature: &mut impl Feature, name: &str) -> Seen {
            for _ in 0..120 {
                let seen = self.tab(feature);
                if seen.focused == name {
                    return seen;
                }
            }
            panic!("Tab never reaches {name:?}");
        }
    }
}

/// FR-17, FR-18, NFR-08 for one open editor: the commit actions lie inside the
/// viewport at the top, the middle and the bottom of the body, Save then Cancel
/// rightmost; Tab visits the fields, then Save, then Cancel; a focused low field
/// and its outline sit above the bar; the page scrolls itself while open.
fn assert_fixed_bar(open: &mut impl Feature, language: Language, (save, cancel): (&str, &str)) {
    for (width, height) in window::SIZES {
        let mut window = window::Window::new((width, height), language);
        let top = window.settle(open);
        assert_eq!(top.layout, PageLayout::OwnScroll, "{width}x{height}");
        let stops = [
            top,
            window.scroll(open, 300.0),
            window.scroll(open, 100_000.0),
        ];
        for seen in &stops {
            let (save, cancel) = (seen.rect(save), seen.rect(cancel));
            let at = format!("{width}x{height}");
            assert!(
                save.y0 >= 0.0 && save.y1 <= f64::from(height),
                "{at}: Save is in the window"
            );
            assert!(
                cancel.y0 >= 0.0 && cancel.y1 <= f64::from(height),
                "{at}: Cancel is in the window"
            );
            assert!(
                cancel.x1 <= f64::from(width),
                "{at}: Cancel is in the window"
            );
            assert!(save.x1 <= cancel.x0, "{at}: Cancel is rightmost");
        }
        let mut window = window::Window::new((width, height), language);
        let order = window.tab_order(open);
        let last = order.len() - 1;
        assert_eq!(
            (order[last - 1].as_str(), order[last].as_str()),
            (save, cancel),
            "{order:?}"
        );
        assert!(last >= 3, "fields come first: {order:?}");
        let low = order[last - 2].clone();
        let mut window = window::Window::new((width, height), language);
        let seen = window.tab_to(open, &low);
        let (field, bar) = (seen.rect(&low), seen.rect(save));
        let outline = 3.0;
        assert!(field.y0 >= 0.0, "{width}x{height}: {low:?} is in view");
        assert!(
            field.y1 + outline <= bar.y0,
            "{width}x{height}: {low:?} clears the bar"
        );
    }
}

#[test]
fn fr_17_the_job_editor_keeps_its_commit_bar_in_the_window() {
    for language in [Language::En, Language::It] {
        let mut desk = Desk::new(language, job());
        desk.new_job();
        let save = desk.screen.tr("shell.commit.save");
        let cancel = desk.screen.tr("shell.commit.cancel");
        assert_fixed_bar(&mut desk.model, language, (&save, &cancel));
    }
}

#[test]
fn fr_17_the_job_page_scrolls_itself_only_while_its_editor_is_open() {
    let mut desk = Desk::new(Language::En, job());
    assert_eq!(desk.model.page_layout(), PageLayout::ShellScroll);
    desk.open_record();
    assert_eq!(desk.model.page_layout(), PageLayout::ShellScroll);
    desk.press("jobs.edit");
    assert_eq!(desk.model.page_layout(), PageLayout::OwnScroll);
    desk.model.close_editor();
    assert_eq!(desk.model.page_layout(), PageLayout::ShellScroll);
}

#[test]
fn ec_30_a_failed_job_save_is_told_in_the_body_with_the_bar_in_view() {
    let mut desk = Desk::new(Language::En, job());
    desk.new_job();
    let (tag, _) = desk.save();
    desk.refuse(tag, BackendError::Busy);
    let texts = crate::i18n::catalog(Language::En);
    let message = Failure::from(BackendError::Busy).message(texts);
    let save = desk.screen.tr("shell.commit.save");
    for (width, height) in window::SIZES {
        let mut window = window::Window::new((width, height), Language::En);
        let seen = window.settle(&mut desk.model);
        let (said, bar) = (seen.rect_of_text(message), seen.rect(&save));
        assert!(
            said.y1 <= bar.y0,
            "{width}x{height}: the text is above the bar"
        );
        assert!(
            bar.y1 <= f64::from(height),
            "{width}x{height}: the bar is in the window"
        );
    }
}

// --- TASK-20: the destructive role of record rows (FR-27) and the role of each C51 write (FR-28) ---

/// C11 and C12 as a test sees them: which buttons a feature paints with the
/// primary or the destructive fill, found where their accessible nodes are.
/// A disabled button is drawn faded, so only enabled ones are recognised.
mod roles {
    use eframe::egui::{self, accesskit};
    use wl_backend_api::Language;

    use crate::features::{Context, Feature};
    use crate::widgets::button::ActionRole;
    use crate::widgets::palette::{ColorRole, Role};
    use crate::worker::{Command, Tags};

    /// Light, then dark.
    pub const THEMES: [bool; 2] = [false, true];

    pub struct Drawn {
        pub name: String,
        pub role: Option<ActionRole>,
    }

    fn filled(shape: &egui::Shape, wanted: egui::Color32, found: &mut Vec<egui::Rect>) {
        match shape {
            egui::Shape::Rect(rect) if rect.fill == wanted => found.push(rect.rect),
            egui::Shape::Vec(inner) => inner.iter().for_each(|shape| filled(shape, wanted, found)),
            _ => {}
        }
    }

    /// Every button of `feature` in the light or the dark theme, with the role
    /// it is drawn in.
    pub fn buttons(
        feature: &mut impl Feature,
        (tags, commands): (&mut Tags, &mut Vec<Command>),
        language: Language,
        dark: bool,
    ) -> Vec<Drawn> {
        let ctx = egui::Context::default();
        ctx.enable_accesskit();
        ctx.set_theme(if dark {
            egui::Theme::Dark
        } else {
            egui::Theme::Light
        });
        let mut output = None;
        // Dialogs are measured in their first frames.
        for _ in 0..40 {
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    crate::layout_tests::Size::Min.dims(),
                )),
                ..Default::default()
            };
            output = Some(ctx.run(input, |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    let mut cx = Context::new(language, &mut *tags, &mut *commands);
                    feature.show(ui, &mut cx);
                });
            }));
        }
        let output = output.expect("a frame");
        let fills = [
            (ActionRole::Primary, ColorRole::Accent),
            (ActionRole::Destructive, ColorRole::DangerBg),
        ]
        .map(|(role, colour)| {
            let wanted = Role::of_role(colour).of(dark);
            let mut found = Vec::new();
            for clipped in &output.shapes {
                filled(&clipped.shape, wanted, &mut found);
            }
            (role, found)
        });
        let update = output.platform_output.accesskit_update.expect("a tree");
        let point = |x: f64, y: f64| egui::pos2(x as f32, y as f32);
        update
            .nodes
            .iter()
            .filter(|(_, node)| node.role() == accesskit::Role::Button)
            .filter_map(|(_, node)| {
                let bounds = node.bounds()?;
                let rect = egui::Rect::from_min_max(
                    point(bounds.x0, bounds.y0),
                    point(bounds.x1, bounds.y1),
                );
                let role = fills
                    .iter()
                    .find(|(_, found)| found.iter().any(|fill| fill.contains(rect.center())))
                    .map(|(role, _)| *role);
                Some(Drawn {
                    name: node.label()?.to_owned(),
                    role,
                })
            })
            .collect()
    }

    /// The names of the buttons in the destructive role.
    pub fn destructive(drawn: &[Drawn]) -> Vec<&str> {
        let found = drawn
            .iter()
            .filter(|button| button.role == Some(ActionRole::Destructive));
        found.map(|button| button.name.as_str()).collect()
    }

    /// The role of the button named `name`, which must be drawn.
    pub fn role_of(drawn: &[Drawn], name: &str) -> Option<ActionRole> {
        let found = drawn.iter().find(|button| button.name == name);
        found.unwrap_or_else(|| panic!("no button {name:?}")).role
    }
}

/// FR-27: cancelling a job is destructive; edit, complete and reassign are not.
#[test]
fn cancel_job_is_destructive_and_its_neighbours_are_not_in_both_themes() {
    for dark in roles::THEMES {
        let mut desk = Desk::new(Language::En, job());
        desk.open_record();
        let language = desk.screen.language;
        let tags = (&mut desk.screen.tags, &mut desk.screen.commands);
        let buttons = roles::buttons(&mut desk.model, tags, language, dark);
        let texts = |context| desk.screen.tr(context);
        assert_eq!(
            roles::destructive(&buttons),
            [texts("jobs.cancel_job")],
            "dark: {dark}"
        );
        for neighbour in ["jobs.edit", "jobs.complete", "jobs.reassign"] {
            assert_eq!(
                roles::role_of(&buttons, &texts(neighbour)),
                None,
                "{neighbour}"
            );
        }
    }
}

/// TASK-33: every scene of the module draws without a layout violation at
/// both window sizes in both languages (FR-46, FR-47, NFR-02, NFR-03).
#[test]
fn every_job_scene_is_free_of_layout_violations() {
    use crate::layout_tests::{Size, Violation, run_scene};
    use crate::shell::Route;
    const SCENES: &[&str] = &[
        "jobs",
        "job record",
        "new job",
        "job edit",
        "job completion",
        "job reassignment",
        "job cancellation",
    ];
    let mut found: Vec<String> = Vec::new();
    for size in [Size::Min, Size::Wide] {
        for language in [Language::It, Language::En] {
            for scene in SCENES {
                let violations: Vec<Violation> = run_scene(Route::Jobs, scene, size, language);
                found.extend(
                    violations
                        .iter()
                        .map(|v| format!("{scene} {size:?} {language:?}: {v:?}")),
                );
            }
        }
    }
    assert!(found.is_empty(), "layout violations:\n{}", found.join("\n"));
}
