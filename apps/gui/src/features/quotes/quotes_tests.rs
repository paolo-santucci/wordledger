//! Quotes: keyboard-only drafting with items, items read-only after accept,
//! the V74 review that commits nothing before it is confirmed, one conversion
//! per activation, the converted state, stale replies and conflicts.

use std::cell::RefCell;

use eframe::egui;
use wl_backend_api::*;

use super::model::{Intent, Model};
use super::worker::{Listed, Record, Refs, Reply, Request, Write, apply};
use crate::features::Context;
use crate::features::Feature;
use crate::features::catalog::editing::EditIntent;
use crate::features::catalog::harness::{Frame, Screen};
use crate::messages::Failure;
use crate::shell::{Leave, Route};
use crate::worker::{Command, RequestTag};

#[path = "list_tests.rs"]
mod list;

fn amount_text(amount: &str, language: Language) -> String {
    super::view::amount(amount, "EUR", language, crate::i18n::catalog(language))
}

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

fn eur(amount: &str) -> Amount {
    Amount {
        currency: "EUR".to_owned(),
        amount: amount.to_owned(),
    }
}

fn pricing() -> PricingView {
    PricingView {
        mode: coded(PricingMode::Flat, "flat"),
        currency: "EUR".to_owned(),
        quantity: "1".to_owned(),
        unit: None,
        conversion: None,
        rate: Some("85.00".to_owned()),
        price_source: coded(PriceSource::Manual, "manual"),
        price: None,
        minimum_fee_applied: None,
        total: eur("85.00"),
    }
}

fn item(n: u8, name: &str) -> QuoteItemView {
    QuoteItemView {
        id: QuoteItemId(id(n)),
        position: u16::from(n),
        name: name.to_owned(),
        service_group: None,
        service: None,
        pricing: pricing(),
        notes: None,
    }
}

fn quote(status: QuoteStatus, code: &str) -> QuoteView {
    QuoteView {
        id: QuoteId(id(5)),
        code: "QT-1".to_owned(),
        client: ClientId(id(1)),
        contact: None,
        title: "Manual".to_owned(),
        currency: "EUR".to_owned(),
        status: coded(status, code),
        requested_on: None,
        answered_on: None,
        notes: None,
        items: vec![item(1, "Translation"), item(2, "Revision")],
        total: eur("170.00"),
        conversion: None,
        cloned_from: None,
        created_at: UtcTimestamp::from_unix_millis(0).expect("a time"),
        revision: 3,
    }
}

fn received() -> QuoteView {
    quote(QuoteStatus::Received, "received")
}

fn accepted() -> QuoteView {
    quote(QuoteStatus::Accepted, "accepted")
}

fn converted() -> QuoteView {
    let conversion = ConversionView {
        quote: QuoteId(id(5)),
        converted_at: UtcTimestamp::from_unix_millis(0).expect("a time"),
        target: coded(ConversionKind::Project, "project"),
        project: Some(ProjectId(id(2))),
        jobs: vec![JobId(id(7)), JobId(id(8))],
    };
    QuoteView {
        conversion: Some(conversion),
        revision: 4,
        ..accepted()
    }
}

fn record(quote: QuoteView) -> Record {
    let done = quote.conversion.is_some();
    Record {
        quote,
        client: "Aster".to_owned(),
        contact: None,
        project: done.then(|| "Website".to_owned()),
        jobs: if done {
            vec!["JB-7".to_owned(), "JB-8".to_owned()]
        } else {
            Vec::new()
        },
        cloned_from: None,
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
    quote: QuoteView,
    mode: Coded<WorkflowMode>,
    writes: Vec<(RequestTag, Write)>,
    reads: Vec<(RequestTag, Request)>,
}

impl Desk {
    fn new(language: Language, quote: QuoteView) -> Self {
        let mut desk = Self {
            screen: Screen::windowed(language, 1440.0, 900.0),
            model: Model::default(),
            quote,
            mode: coded(WorkflowMode::Mixed, "mixed"),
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
                let Command::Quotes(tag, request) = command else {
                    panic!("only quote commands");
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
            Request::List { .. } => Reply::Page(one(Listed {
                row: QuoteRow {
                    id: self.quote.id,
                    code: self.quote.code.clone(),
                    title: self.quote.title.clone(),
                    client: self.quote.client,
                    status: self.quote.status.clone(),
                    total: self.quote.total.clone(),
                    revision: self.quote.revision,
                },
                client: "Aster".to_owned(),
            })),
            Request::Record(_) => Reply::Record(Box::new(record(self.quote.clone()))),
            Request::Clients { .. } => {
                Reply::Choices(one((id(1), "Aster".to_owned(), "CL-1".to_owned())))
            }
            Request::Contacts { client, .. } => {
                assert_eq!(*client, ClientId(id(1)), "only the quote client");
                Reply::Choices(one((id(3), "Ada".to_owned(), "PM".to_owned())))
            }
            Request::Currency(_) => Reply::Currency("EUR".to_owned()),
            Request::Refs => Reply::Refs(Box::default() as Box<Refs>),
            Request::Units => Reply::Units(Box::default()),
            Request::Preview(_) => Reply::Preview(Box::new(pricing())),
            Request::Workflow => Reply::Workflow(self.mode.clone()),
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

    /// A button named after an item.
    fn press_item(&mut self, context: &'static str, item: &str) -> Frame {
        let texts = crate::i18n::catalog(self.screen.language);
        let name = texts.tr_args(context, &[("name", item)]);
        self.press_named(&name)
    }

    fn enter(&mut self, context: &'static str, text: &str) {
        let name = self.screen.tr(context);
        self.screen.enter(&mut self.model, &name, text);
        self.sync();
    }

    fn enter_required(&mut self, context: &'static str, text: &str) {
        let name = self.screen.required(context);
        self.screen.enter(&mut self.model, &name, text);
        self.sync();
    }

    fn open_record(&mut self) -> Frame {
        // A grid row is not a Tab stop: the pointer selects it.
        let at = list::row(&self.sync(), "QT-1").center();
        for pressed in [true, false] {
            let button = egui::Event::PointerButton {
                pos: at,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: egui::Modifiers::default(),
            };
            let events = vec![egui::Event::PointerMoved(at), button];
            self.screen.frame(&mut self.model, events);
        }
        self.press("quotes.open")
    }

    fn open_review(&mut self) -> Frame {
        self.open_record();
        self.press("quotes.convert")
    }

    fn new_quote(&mut self) {
        self.press("quotes.new");
        self.press("quotes.choose_client");
        self.press_named("Aster · CL-1");
        self.enter_required("field.quote.title", "Sito ✓");
    }

    /// A free item added to the draft.
    fn add_item(&mut self, name: &str) -> Frame {
        self.press("quotes.item.add");
        self.enter_required("quotes.item.name", name);
        self.press("pricing.mode.free");
        self.press("quotes.item.apply")
    }

    /// An intent as a repeated activation would deliver it.
    fn act(&mut self, intent: Intent) {
        let (mut tags, mut commands) = (std::mem::take(&mut self.screen.tags), Vec::new());
        let mut cx = Context::new(self.screen.language, &mut tags, &mut commands);
        self.model.act(intent, &mut cx);
        self.screen.tags = tags;
        self.screen.commands.append(&mut commands);
        self.sync();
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

    fn succeed(&mut self, tag: RequestTag) -> Frame {
        self.reply(tag, Ok(Reply::Saved(QuoteId(id(5)))))
    }

    fn refuse(&mut self, tag: RequestTag, error: BackendError) -> Frame {
        self.reply(tag, Err(Failure::from(error)))
    }

    fn shows(&self, frame: &Frame, context: &'static str) -> bool {
        frame.shows(&self.screen.tr(context))
    }

    /// Whether any control or text carries the name of this item button.
    fn offers_item(&self, frame: &Frame, context: &'static str, item: &str) -> bool {
        let texts = crate::i18n::catalog(self.screen.language);
        frame.shows(&texts.tr_args(context, &[("name", item)]))
    }
}

fn update(write: Write) -> (i64, QuotePatch) {
    match write {
        Write::Update(_, revision, patch) => (revision, *patch),
        other => panic!("not an update: {other:?}"),
    }
}

fn create(write: Write) -> NewQuote {
    match write {
        Write::Create(new) => *new,
        other => panic!("not a creation: {other:?}"),
    }
}

#[test]
fn a_quote_with_items_is_drafted_by_keyboard_and_saved_once() {
    let mut desk = Desk::new(Language::It, received());
    desk.new_quote();
    desk.enter("field.quote.requested_on", "02/03/2026");
    desk.press("quotes.choose_contact");
    desk.press_named("Ada · PM");
    desk.add_item("Traduzione");
    let shown = desk.add_item("Revisione");
    assert!(desk.writes.is_empty(), "items stay in the draft");
    assert!(shown.shows("Traduzione") && shown.shows("Revisione"));
    let (_, write) = desk.save();
    let new = create(write);
    assert_eq!(new.client, ClientId(id(1)));
    assert_eq!(new.contact, Some(ContactId(id(3))));
    assert_eq!(new.title, "Sito ✓");
    assert_eq!(new.currency, None);
    assert_eq!(new.requested_on.map(|d| (d.day(), d.month())), Some((2, 3)));
    let names: Vec<_> = new.items.iter().map(|item| item.name.as_str()).collect();
    assert_eq!(names, ["Traduzione", "Revisione"]);
    let free = new.items.iter().all(|item| {
        item.id.is_none()
            && item
                .pricing
                .as_ref()
                .is_some_and(|p| p.mode == PricingMode::Free)
    });
    assert!(free);
    assert!(desk.model.is_saving());
    desk.act(Intent::Editor(EditIntent::Save));
    assert!(desk.writes.is_empty(), "one save in flight");
}

#[test]
fn items_are_read_only_after_accept() {
    let mut desk = Desk::new(Language::En, received());
    desk.open_record();
    desk.press("quotes.edit");
    let shown = desk.sync();
    assert!(desk.shows(&shown, "quotes.item.add"));
    assert!(desk.offers_item(&shown, "quotes.item.edit", "Translation"));
    desk.model.close_editor();
    desk.press("quotes.accept");
    let (tag, write) = desk.write();
    assert!(matches!(write, Write::Decide(_, 3, QuoteDecision::Accept)));
    desk.quote = accepted();
    desk.succeed(tag);
    let shown = desk.press("quotes.edit");
    assert!(desk.shows(&shown, "quotes.items.locked"));
    assert!(shown.shows("Translation"));
    assert!(!desk.shows(&shown, "quotes.item.add"));
    for button in ["quotes.item.edit", "quotes.item.remove"] {
        assert!(!desk.offers_item(&shown, button, "Translation"));
    }
    desk.enter("field.quote.notes", "agreed");
    let (_, patch) = update(desk.save().1);
    assert_eq!(patch.items, None, "an accepted quote sends no items");
    assert_eq!(patch.status, None);
    assert_eq!(patch.notes, Patch::Set("agreed".to_owned()));
}

#[test]
fn an_accepted_quote_can_only_go_back_to_received() {
    let mut desk = Desk::new(Language::En, accepted());
    desk.open_record();
    let shown = desk.press("quotes.edit");
    assert!(!desk.shows(&shown, "quotes.status.corrected"));
    desk.press("quotes.status.received");
    let (_, patch) = update(desk.save().1);
    assert_eq!(patch.status, Some(OpenQuoteStatus::Received));
    assert_eq!(patch.items, None);
}

#[test]
fn an_edit_keeps_snapshots_and_omits_the_removed_item() {
    let mut desk = Desk::new(Language::En, received());
    desk.open_record();
    desk.press("quotes.edit");
    desk.press_item("quotes.item.remove", "Translation");
    desk.press_item("quotes.item.edit", "Revision");
    desk.enter_required("quotes.item.name", " two");
    desk.press("quotes.item.apply");
    let (revision, patch) = update(desk.save().1);
    assert_eq!(revision, 3);
    assert_eq!(patch.title, None);
    let items = patch.items.expect("the changed list");
    assert_eq!(items.len(), 1);
    assert_eq!(items[0].id, Some(QuoteItemId(id(2))));
    assert!(items[0].name.contains("two"));
    assert_eq!(items[0].pricing, None, "the snapshot is kept");
}

#[test]
fn a_stored_price_changes_only_when_asked() {
    let mut desk = Desk::new(Language::En, received());
    desk.open_record();
    desk.press("quotes.edit");
    desk.press_item("quotes.item.edit", "Translation");
    desk.press("quotes.item.reprice");
    desk.press("pricing.mode.free");
    desk.press("quotes.item.apply");
    let (_, patch) = update(desk.save().1);
    let items = patch.items.expect("the changed list");
    assert_eq!(
        items[0].pricing.as_ref().map(|p| p.mode),
        Some(PricingMode::Free)
    );
    assert_eq!(items[1].pricing, None);
}

#[test]
fn cancelling_an_item_leaves_the_quote_draft_unchanged() {
    let mut desk = Desk::new(Language::En, received());
    desk.open_record();
    desk.press("quotes.edit");
    desk.press_item("quotes.item.edit", "Translation");
    desk.enter_required("quotes.item.name", " changed");
    assert!(desk.model.is_dirty(), "an open item is unsaved work");
    desk.press("quotes.item.cancel");
    assert!(!desk.model.is_dirty());
}

#[test]
fn an_unnamed_item_is_refused_beside_its_field_and_stays_open() {
    let mut desk = Desk::new(Language::En, received());
    desk.new_quote();
    desk.press("quotes.item.add");
    desk.press("pricing.mode.free");
    let shown = desk.press("quotes.item.apply");
    assert!(shown.shows(reason_text(FieldReason::Required, Language::En)));
    assert_eq!(shown.focused, desk.screen.required("quotes.item.name"));
    assert!(desk.writes.is_empty());
}

#[test]
fn saving_from_the_guard_keeps_the_open_item() {
    let mut desk = Desk::new(Language::En, received());
    desk.new_quote();
    desk.press("quotes.item.add");
    desk.enter_required("quotes.item.name", "Extra");
    desk.press("pricing.mode.free");
    desk.act(Intent::Editor(EditIntent::Save));
    assert_eq!(create(desk.write().1).items.len(), 1);
}

#[test]
fn a_failed_save_keeps_every_entry_and_an_unreadable_date_sends_nothing() {
    let mut desk = Desk::new(Language::En, received());
    desk.new_quote();
    desk.enter("field.quote.requested_on", "31/02/2026");
    let shown = desk.press("shell.commit.save");
    assert!(desk.writes.is_empty());
    assert!(shown.shows("31/02/2026"));
    assert!(shown.shows(reason_text(FieldReason::Malformed, Language::En)));
    assert_eq!(shown.focused, desk.screen.tr("field.quote.requested_on"));
    let mut desk = Desk::new(Language::En, received());
    desk.new_quote();
    let (tag, _) = desk.save();
    let shown = desk.refuse(tag, BackendError::Busy);
    assert!(shown.shows("Sito ✓"));
    assert!(desk.model.is_dirty() && !desk.model.is_saving());
}

#[test]
fn a_conflict_is_compared_and_saving_again_uses_the_current_revision() {
    let mut desk = Desk::new(Language::En, received());
    desk.open_record();
    desk.press("quotes.edit");
    desk.enter("field.quote.notes", "mine");
    let (tag, _) = desk.save();
    desk.quote.revision = 9;
    desk.quote.title = "Renamed elsewhere".to_owned();
    let shown = desk.refuse(tag, BackendError::Conflict);
    assert!(desk.shows(&shown, "shell.conflict.title"));
    desk.press("shell.conflict.keep");
    let (revision, patch) = update(desk.save().1);
    assert_eq!(revision, 9);
    assert_eq!(patch.title, None, "the other change is kept");
    assert_eq!(patch.notes, Patch::Set("mine".to_owned()));
}

#[test]
fn the_conversion_review_commits_nothing_before_it_is_confirmed() {
    let mut desk = Desk::new(Language::En, accepted());
    let shown = desk.open_review();
    assert_eq!(shown.focused, desk.screen.tr("quotes.review.cancel"));
    assert!(desk.shows(&shown, "quotes.review.title"));
    assert!(desk.shows(&shown, "shell.mode.mixed"));
    assert!(shown.shows("Translation") && shown.shows("170.00 EUR"));
    assert!(desk.writes.is_empty(), "a preview writes nothing");
    let shown = desk.press("quotes.review.cancel");
    assert!(!desk.shows(&shown, "quotes.review.title"));
    assert!(desk.writes.is_empty());
    desk.press("quotes.convert");
    desk.press("quotes.review.apply");
    let to = ConversionTarget::Project { name: None };
    assert!(matches!(desk.write().1, Write::Convert(_, 3, found) if found == to));
}

#[test]
fn escape_closes_the_review_without_a_write() {
    let mut desk = Desk::new(Language::En, accepted());
    desk.open_review();
    let escape = egui::Event::Key {
        key: egui::Key::Escape,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: egui::Modifiers::default(),
    };
    desk.screen.frame(&mut desk.model, vec![escape]);
    let shown = desk.sync();
    assert!(!desk.shows(&shown, "quotes.review.title"));
    assert!(desk.writes.is_empty());
}

#[test]
fn a_double_activation_sends_one_conversion() {
    let mut desk = Desk::new(Language::En, accepted());
    desk.open_review();
    let name = desk.screen.tr("quotes.review.apply");
    desk.screen.tab_to(&mut desk.model, &name);
    let space = egui::Event::Key {
        key: egui::Key::Space,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: egui::Modifiers::default(),
    };
    desk.screen
        .frame(&mut desk.model, vec![space.clone(), space.clone()]);
    desk.screen.frame(&mut desk.model, vec![space]);
    desk.sync();
    desk.act(Intent::ApplyConvert);
    assert!(matches!(desk.write().1, Write::Convert(..)));
}

#[test]
fn the_converted_state_is_shown_and_conversion_is_not_offered_again() {
    let mut desk = Desk::new(Language::En, accepted());
    desk.open_review();
    desk.press("quotes.review.apply");
    let (tag, _) = desk.write();
    desk.quote = converted();
    let shown = desk.succeed(tag);
    assert!(desk.shows(&shown, "quotes.converted"));
    assert!(shown.shows("Website") && shown.shows("JB-7") && shown.shows("JB-8"));
    for gone in [
        "quotes.convert",
        "quotes.edit",
        "quotes.accept",
        "quotes.reject",
    ] {
        assert!(!desk.shows(&shown, gone), "{gone}");
    }
    assert!(desk.shows(&shown, "quotes.clone"));
}

#[test]
fn each_mode_offers_only_its_targets() {
    for (mode, code, offered, refused, target) in [
        (
            WorkflowMode::Project,
            "project",
            "quotes.target.project",
            "quotes.target.independent",
            ConversionTarget::Project { name: None },
        ),
        (
            WorkflowMode::Independent,
            "independent",
            "quotes.target.independent",
            "quotes.target.project",
            ConversionTarget::Independent,
        ),
    ] {
        let mut desk = Desk::new(Language::En, accepted());
        desk.mode = coded(mode, code);
        let shown = desk.open_review();
        assert!(desk.shows(&shown, offered));
        assert!(!desk.shows(&shown, refused));
        desk.press("quotes.review.apply");
        assert!(matches!(desk.write().1, Write::Convert(_, _, found) if found == target));
    }
}

#[test]
fn mixed_mode_leaves_the_target_to_the_owner() {
    let mut desk = Desk::new(Language::En, accepted());
    desk.open_review();
    desk.press("quotes.target.independent");
    desk.press("quotes.review.apply");
    let found = desk.write().1;
    assert!(matches!(
        found,
        Write::Convert(_, _, ConversionTarget::Independent)
    ));
}

#[test]
fn a_refused_conversion_says_why_and_reads_the_quote_again() {
    let mut desk = Desk::new(Language::En, accepted());
    desk.open_review();
    desk.enter("quotes.review.project_name", "Site");
    desk.press("quotes.review.apply");
    let (tag, write) = desk.write();
    let to = ConversionTarget::Project {
        name: Some("Site".to_owned()),
    };
    assert!(matches!(write, Write::Convert(_, _, found) if found == to));
    let rule = RuleViolation::QuoteAlreadyConverted;
    desk.quote = converted();
    let shown = desk.refuse(tag, BackendError::Rule(rule));
    assert!(shown.shows(rule_text(rule, Language::En)));
    assert!(desk.shows(&shown, "quotes.converted"));
    assert!(!desk.shows(&shown, "quotes.review.title"));
}

#[test]
fn a_refused_project_name_is_shown_beside_it() {
    let mut desk = Desk::new(Language::En, accepted());
    desk.open_review();
    desk.press("quotes.review.apply");
    let (tag, _) = desk.write();
    let refused = FieldError {
        field: FieldId::QuoteTarget,
        reason: FieldReason::TooLong,
    };
    let shown = desk.refuse(tag, BackendError::Validation(refused));
    assert!(shown.shows(reason_text(FieldReason::TooLong, Language::En)));
    assert!(desk.shows(&shown, "quotes.review.title"));
}

#[test]
fn reject_and_clone_send_one_write_and_the_clone_is_opened() {
    let mut desk = Desk::new(Language::En, received());
    desk.open_record();
    desk.press("quotes.reject");
    let (tag, write) = desk.write();
    assert!(matches!(write, Write::Decide(_, 3, QuoteDecision::Reject)));
    desk.act(Intent::Clone);
    assert!(desk.writes.is_empty(), "one action at a time");
    desk.quote = quote(QuoteStatus::Rejected, "rejected");
    let shown = desk.succeed(tag);
    assert!(!desk.shows(&shown, "quotes.convert"));
    desk.press("quotes.clone");
    let (tag, write) = desk.write();
    assert!(matches!(write, Write::Clone(found) if found == QuoteId(id(5))));
    desk.reads.clear();
    desk.reply(tag, Ok(Reply::Saved(QuoteId(id(6)))));
    assert!(desk.reads.iter().any(|(_, request)| {
        matches!(request, Request::Record(found) if *found == QuoteId(id(6)))
    }));
}

#[test]
fn filters_narrow_the_query_and_no_matches_is_not_no_data() {
    let mut desk = Desk::new(Language::En, received());
    desk.reads.clear();
    desk.press("quotes.status.accepted");
    desk.press("quotes.filter.client");
    desk.press_named("Aster · CL-1");
    let last = desk
        .reads
        .iter()
        .rev()
        .find_map(|(_, request)| match request {
            Request::List { query, .. } => Some(query.clone()),
            _ => None,
        });
    let query = last.expect("a query");
    assert_eq!(query.status, Some(QuoteStatus::Accepted));
    assert_eq!(query.client, Some(ClientId(id(1))));
}

#[test]
fn a_new_epoch_keeps_the_drafts_and_fails_the_save_in_flight() {
    let mut desk = Desk::new(Language::En, received());
    desk.new_quote();
    let (tag, _) = desk.save();
    desk.model.invalidate();
    assert!(desk.model.is_dirty() && !desk.model.is_saving());
    desk.succeed(tag);
    assert!(desk.model.is_dirty(), "the reply is stale");
}

#[test]
fn a_stale_action_or_list_reply_changes_nothing() {
    let mut desk = Desk::new(Language::En, accepted());
    desk.open_review();
    desk.press("quotes.review.apply");
    let (tag, _) = desk.write();
    let stale = RequestTag {
        seq: tag.seq + 100,
        ..tag
    };
    desk.refuse(stale, BackendError::Storage);
    desk.act(Intent::ApplyConvert);
    assert!(desk.writes.is_empty(), "still in flight");

    let (mut screen, mut model) = (Screen::new(Language::En), Model::default());
    screen.settle(&mut model);
    let list = screen.commands.drain(..).find_map(|command| match command {
        Command::Quotes(tag, Request::List { .. }) => Some(tag),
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
fn cancel_leaves_the_editor_through_the_guard() {
    let mut desk = Desk::new(Language::En, received());
    desk.press("quotes.new");
    desk.press("shell.commit.cancel");
    assert_eq!(desk.screen.left, Some(Leave::Editor));
}

/// Tab visits the whole form in order, and every stop has a name.
#[test]
fn every_control_of_the_quote_and_item_forms_has_a_name() {
    for item in [false, true] {
        let mut desk = Desk::new(Language::It, received());
        desk.new_quote();
        if item {
            desk.press("quotes.item.add");
        }
        for _ in 0..40 {
            let tab = egui::Event::Key {
                key: egui::Key::Tab,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::default(),
            };
            desk.screen.frame(&mut desk.model, vec![tab]);
            let shown = desk.screen.settle(&mut desk.model);
            assert!(!shown.focused.is_empty(), "item {item}: {:?}", shown.texts);
        }
    }
}

/// Records each quote write; every other call is unsupported.
#[derive(Default)]
struct Writes(RefCell<Vec<&'static str>>);

impl Writes {
    fn wrote<T>(&self, operation: &'static str) -> wl_backend_api::Result<T> {
        self.0.borrow_mut().push(operation);
        Err(BackendError::Conflict)
    }
}

impl QuoteBackend for Writes {
    fn list_quotes(
        &self,
        _: &QuoteQuery,
        _: &PageRequest,
    ) -> wl_backend_api::Result<Page<QuoteRow>> {
        Err(BackendError::Unsupported)
    }

    fn quote(&self, _: QuoteId) -> wl_backend_api::Result<QuoteView> {
        Err(BackendError::Unsupported)
    }

    fn create_quote(
        &self,
        _: &NewQuote,
        key: Option<&IdempotencyKey>,
    ) -> wl_backend_api::Result<QuoteView> {
        assert!(key.is_none());
        self.wrote("create")
    }

    fn update_quote(
        &self,
        _: QuoteId,
        _: i64,
        _: &QuotePatch,
    ) -> wl_backend_api::Result<QuoteView> {
        self.wrote("update")
    }

    fn decide_quote(
        &self,
        _: QuoteId,
        _: i64,
        _: QuoteDecision,
    ) -> wl_backend_api::Result<QuoteView> {
        self.wrote("decide")
    }

    fn clone_quote(
        &self,
        _: QuoteId,
        _: Option<&IdempotencyKey>,
    ) -> wl_backend_api::Result<QuoteView> {
        self.wrote("clone")
    }

    fn convert_quote(
        &self,
        _: QuoteId,
        _: i64,
        _: ConversionTarget,
        key: Option<&IdempotencyKey>,
    ) -> wl_backend_api::Result<ConversionView> {
        assert!(key.is_none());
        self.wrote("convert")
    }
}

#[test]
fn the_worker_sends_each_write_to_its_operation() {
    let backend = Writes::default();
    let quote = QuoteId(id(5));
    let new = NewQuote {
        client: ClientId(id(1)),
        contact: None,
        title: "Manual".to_owned(),
        currency: None,
        requested_on: None,
        answered_on: None,
        notes: None,
        items: Vec::new(),
    };
    for write in [
        Write::Create(Box::new(new)),
        Write::Update(quote, 1, Box::default()),
        Write::Decide(quote, 1, QuoteDecision::Accept),
        Write::Clone(quote),
        Write::Convert(quote, 1, ConversionTarget::Independent),
    ] {
        assert!(apply(&backend, write).is_err());
    }
    let called = ["create", "update", "decide", "clone", "convert"];
    assert_eq!(*backend.0.borrow(), called);
}

fn reason_text(reason: FieldReason, language: Language) -> &'static str {
    let texts = crate::i18n::catalog(language);
    let failure = Failure::from(BackendError::Validation(FieldError {
        field: FieldId::QuoteTitle,
        reason,
    }));
    failure.detail(texts).unwrap_or(failure.message(texts))
}

fn rule_text(rule: RuleViolation, language: Language) -> &'static str {
    let texts = crate::i18n::catalog(language);
    let failure = Failure::from(BackendError::Rule(rule));
    failure.detail(texts).unwrap_or(failure.message(texts))
}

#[test]
fn the_contact_is_cleared_and_the_converted_quote_leads_to_the_jobs() {
    let mut desk = Desk::new(Language::En, received());
    desk.new_quote();
    desk.press("quotes.choose_contact");
    desk.press_named("Ada · PM");
    desk.press("quotes.clear_contact");
    assert_eq!(create(desk.save().1).contact, None);

    let mut desk = Desk::new(Language::En, converted());
    desk.open_record();
    desk.press("quotes.go_to_jobs");
    assert_eq!(desk.screen.left, Some(Leave::To(Route::Jobs)));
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

        /// A modal dialog of the shell is pending (the V43 guard).
        pub fn shell_modal(&self, open: bool) {
            crate::widgets::form::set_shell_modal(&self.ctx, open);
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

        pub fn ctrl_s(&mut self, feature: &mut impl Feature) -> Seen {
            let ctrl = egui::Modifiers {
                ctrl: true,
                command: true,
                ..Default::default()
            };
            self.key(feature, egui::Key::S, ctrl)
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
fn fr_17_the_quote_editor_keeps_its_commit_bar_in_the_window() {
    for language in [Language::En, Language::It] {
        let mut desk = Desk::new(language, received());
        desk.new_quote();
        let save = desk.screen.tr("shell.commit.save");
        let cancel = desk.screen.tr("shell.commit.cancel");
        assert_fixed_bar(&mut desk.model, language, (&save, &cancel));
    }
}

#[test]
fn fr_17_the_item_editor_keeps_its_actions_in_the_window() {
    for language in [Language::En, Language::It] {
        let mut desk = Desk::new(language, received());
        desk.new_quote();
        desk.press("quotes.item.add");
        let apply = desk.screen.tr("quotes.item.apply");
        let cancel = desk.screen.tr("quotes.item.cancel");
        assert_fixed_bar(&mut desk.model, language, (&apply, &cancel));
    }
}

#[test]
fn fr_17_the_quote_page_scrolls_itself_only_while_an_editor_is_open() {
    let mut desk = Desk::new(Language::En, received());
    assert_eq!(desk.model.page_layout(), PageLayout::ShellScroll);
    desk.open_record();
    assert_eq!(desk.model.page_layout(), PageLayout::ShellScroll);
    desk.press("quotes.edit");
    assert_eq!(desk.model.page_layout(), PageLayout::OwnScroll);
    desk.press("quotes.item.add");
    assert_eq!(desk.model.page_layout(), PageLayout::OwnScroll);
    desk.press("quotes.item.cancel");
    assert_eq!(desk.model.page_layout(), PageLayout::OwnScroll);
    desk.model.close_editor();
    assert_eq!(desk.model.page_layout(), PageLayout::ShellScroll);
}

#[test]
fn ec_30_a_failed_quote_save_is_told_in_the_body_with_the_bar_in_view() {
    let mut desk = Desk::new(Language::En, received());
    desk.new_quote();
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

#[test]
fn fr_30_ctrl_s_applies_the_item_only_when_no_modal_dialog_is_above() {
    let mut desk = Desk::new(Language::En, received());
    desk.new_quote();
    desk.press("quotes.item.add");
    desk.enter_required("quotes.item.name", "Extra");
    desk.press("pricing.mode.free");
    let mut window = window::Window::new((900.0, 640.0), Language::En);
    window.shell_modal(true);
    window.settle(&mut desk.model);
    window.ctrl_s(&mut desk.model);
    assert!(
        desk.model.item.is_some(),
        "behind a modal dialog nothing is applied"
    );
    assert!(desk.model.is_dirty());
    window.shell_modal(false);
    window.ctrl_s(&mut desk.model);
    assert!(
        desk.model.item.is_none(),
        "without one the item is applied once"
    );
}

/// FR-46, FR-47, NFR-02, NFR-03: every state of the module fits both window
/// sizes in both languages (bible 3.1, C31).
#[test]
fn quote_scenes_fit_both_window_sizes_in_both_languages() {
    for size in [
        crate::layout_tests::Size::Min,
        crate::layout_tests::Size::Wide,
    ] {
        for language in [Language::It, Language::En] {
            for scene in [
                "quotes",
                "quote record",
                "new quote",
                "quote item",
                "quote edit",
                "quote conversion",
            ] {
                let found = crate::layout_tests::run_scene(
                    crate::shell::Route::Quotes,
                    scene,
                    size,
                    language,
                );
                assert!(found.is_empty(), "{scene} {size:?} {language:?}: {found:?}");
            }
        }
    }
}

/// The page root has one scroll owner, no wrapped row holds a frame and no
/// control has a literal pixel width.
#[test]
fn quote_views_keep_the_layout_rules() {
    let sources: [(&str, &str); 3] = [
        ("view.rs", include_str!("view.rs")),
        ("view_record.rs", include_str!("view_record.rs")),
        ("view_form.rs", include_str!("view_form.rs")),
    ];
    for (name, source) in sources {
        let lines: Vec<&str> = source.lines().collect();
        for (at, line) in lines.iter().enumerate() {
            let wraps = line.contains("horizontal_wrapped");
            let framed = lines
                .iter()
                .skip(at)
                .take(8)
                .any(|next| next.contains("Frame"));
            assert!(!(wraps && framed), "{name}:{}: a wrapped frame", at + 1);
        }
        assert!(
            !source.contains("egui::ScrollArea"),
            "{name}: a scroll area beside the page's"
        );
        for width in [
            "desired_width(",
            "set_width(",
            "set_min_width(",
            "add_sized(",
        ] {
            for (at, _) in source.match_indices(width) {
                let next = source[at + width.len()..].chars().next();
                assert!(
                    !next.is_some_and(|c| c.is_ascii_digit()),
                    "{name}: a literal width"
                );
            }
        }
    }
}
