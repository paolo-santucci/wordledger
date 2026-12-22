//! Drafts, stale replies, confirmations and the keyboard of the clients module.

use eframe::egui::{self, accesskit};
use wl_backend_api::{
    BackendError, ChannelInput, CivilDate, ClientId, ClientPatch, ClientView, Coded, ContactId,
    ContactView, CrmBackend, FieldId, FieldReason, HistoryEntryId, HistoryEntryView, HistoryKind,
    Language, NewClient, Page, PartyKind, Patch, RecordId, UtcTimestamp, mock::MockBackend,
};

use super::Model;
use super::form::Channels;
use super::model::Intent;
use super::worker::{Reply, Request, handle};
use crate::features::{Context, Feature};
use crate::messages::Failure;
use crate::worker::{Command, RequestTag, Tags};

struct Rig {
    model: Model,
    tags: Tags,
    commands: Vec<Command>,
    backend: MockBackend,
    ctx: egui::Context,
    language: Language,
    left: bool,
    size: egui::Vec2,
}

impl Rig {
    fn new() -> Self {
        let ctx = egui::Context::default();
        ctx.enable_accesskit();
        Self {
            model: Model::default(),
            tags: Tags::default(),
            commands: Vec::new(),
            backend: MockBackend::new(),
            ctx,
            language: Language::En,
            left: false,
            size: egui::vec2(900.0, 4000.0),
        }
    }

    fn act(&mut self, intent: Intent) {
        let mut cx = Context::new(self.language, &mut self.tags, &mut self.commands);
        self.model.act(intent, &mut cx);
        self.left |= cx.requested().is_some();
    }

    fn load(&mut self) {
        let mut cx = Context::new(self.language, &mut self.tags, &mut self.commands);
        self.model.load(&mut cx);
    }

    fn save(&mut self) {
        let mut cx = Context::new(self.language, &mut self.tags, &mut self.commands);
        self.model.save(&mut cx);
    }

    fn requests(&mut self) -> Vec<(RequestTag, Request)> {
        let commands = std::mem::take(&mut self.commands);
        commands
            .into_iter()
            .filter_map(|command| match command {
                Command::Clients(tag, request) => Some((tag, request)),
                _ => None,
            })
            .collect()
    }

    fn one(&mut self) -> (RequestTag, Request) {
        let mut requests = self.requests();
        assert_eq!(requests.len(), 1);
        requests.remove(0)
    }

    /// Answers every queued request from the mock backend.
    fn pump(&mut self) {
        loop {
            let requests = self.requests();
            if requests.is_empty() {
                return;
            }
            for (tag, request) in requests {
                let reply = handle(&self.backend, request);
                let mut cx = Context::new(self.language, &mut self.tags, &mut self.commands);
                self.model.apply(tag, reply);
                self.model.load(&mut cx);
            }
        }
    }

    fn frame(&mut self, key: Option<egui::Key>) -> egui::FullOutput {
        self.frame_with(key, egui::Modifiers::default())
    }

    fn key(&mut self, key: egui::Key, modifiers: egui::Modifiers) {
        self.frame_with(Some(key), modifiers);
    }

    fn frame_with(
        &mut self,
        key: Option<egui::Key>,
        modifiers: egui::Modifiers,
    ) -> egui::FullOutput {
        let events = key
            .map(|key| egui::Event::Key {
                key,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers,
            })
            .into_iter()
            .collect();
        self.frame_events(events, modifiers)
    }

    fn frame_events(
        &mut self,
        events: Vec<egui::Event>,
        modifiers: egui::Modifiers,
    ) -> egui::FullOutput {
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, self.size)),
            modifiers,
            events,
            ..Default::default()
        };
        let mut left = false;
        let output = self.ctx.run(input, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                let mut cx = Context::new(self.language, &mut self.tags, &mut self.commands);
                self.model.show(ui, &mut cx);
                left |= cx.requested().is_some();
            });
        });
        self.left |= left;
        output
    }

    /// The names and values of everything on screen.
    fn shown(&mut self) -> Vec<String> {
        self.frame(None);
        nodes(&self.frame(None))
            .into_iter()
            .flat_map(|(_, node)| {
                let texts = [node.label(), node.value()];
                texts.map(|text| text.map(str::to_owned))
            })
            .flatten()
            .collect()
    }

    fn shows(&mut self, text: &str) -> bool {
        self.shown().iter().any(|shown| shown.contains(text))
    }

    /// Tabs to the control with this name and presses `key` on it.
    fn press(&mut self, name: &str, key: egui::Key) {
        self.frame(None);
        self.frame(None);
        for _ in 0..200 {
            let output = self.frame(None);
            let focus = output
                .platform_output
                .accesskit_update
                .as_ref()
                .map(|u| u.focus);
            let found = nodes(&output).into_iter().any(|(id, node)| {
                let row = format!("{name}, ");
                Some(id) == focus
                    && node
                        .label()
                        .or(node.value())
                        .is_some_and(|shown| shown == name || shown.starts_with(&row))
            });
            if found || self.cursor_to_row(name) {
                self.frame(Some(key));
                self.frame(None);
                return;
            }
            self.frame(Some(egui::Key::Tab));
        }
        panic!("no control named {name} is reached by Tab");
    }

    /// On a focused grid, moves the cursor to the row of this name.
    fn cursor_to_row(&mut self, name: &str) -> bool {
        let prefix = format!("{name}, ");
        let mut key = egui::Key::Home;
        let mut previous = None;
        loop {
            self.frame(Some(key));
            let Some((id, label)) = grid_cursor(&self.frame(None)) else {
                return false;
            };
            if label.starts_with(&prefix) {
                return true;
            }
            if previous == Some(id) {
                return false;
            }
            previous = Some(id);
            key = egui::Key::ArrowDown;
        }
    }

    fn activate(&mut self, name: &str) {
        self.press(name, egui::Key::Space);
    }

    /// Every text input has a label bound to it.
    fn assert_labelled(&mut self) {
        self.frame(None);
        let output = self.frame(None);
        for (_, node) in nodes(&output) {
            let input = matches!(
                node.role(),
                accesskit::Role::TextInput | accesskit::Role::MultilineTextInput
            );
            assert!(!input || !node.labelled_by().is_empty(), "{node:?}");
        }
    }

    fn client(&mut self, name: &str, kind: PartyKind) -> ClientView {
        let new = NewClient {
            kind,
            name: name.to_owned(),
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
            currency: Some("EUR".to_owned()),
            minimum_fee: None,
            invoice_threshold: None,
            invoice_period: None,
            payment_terms_days: None,
        };
        self.backend.create_client(&new, None).expect("a client")
    }

    /// Opens the record of `view` with these contacts and history entries.
    fn open(
        &mut self,
        view: &ClientView,
        contacts: Vec<ContactView>,
        history: Vec<HistoryEntryView>,
    ) {
        self.act(Intent::Open(view.id));
        self.answer(view, contacts, history);
    }

    /// Answers the reads the open record asks for again after an action.
    fn answer(
        &mut self,
        view: &ClientView,
        contacts: Vec<ContactView>,
        history: Vec<HistoryEntryView>,
    ) {
        {
            let mut cx = Context::new(self.language, &mut self.tags, &mut self.commands);
            self.model.load(&mut cx);
        }
        for (tag, request) in self.requests() {
            let reply = match request {
                Request::Client(_) => Reply::Client(Box::new(view.clone())),
                Request::Contacts(..) => Reply::Contacts(page(contacts.clone())),
                Request::History(..) => Reply::History(page(history.clone())),
                _ => panic!("unexpected request"),
            };
            self.model.apply(tag, Ok(reply));
        }
    }

    fn set(&mut self, field: FieldId, text: &str) {
        let editor = self.model.editor.as_mut().expect("an editor");
        *editor.draft.value_mut().text_mut(field) = text.to_owned();
    }

    fn text(&self, field: FieldId) -> &str {
        let editor = self.model.editor.as_ref().expect("an editor");
        editor.draft.value().text(field)
    }
}

// The marker keeps the path out of the catalogue scan of `i18n`.
#[cfg(test)]
#[path = "list_tests.rs"]
mod list;

fn nodes(output: &egui::FullOutput) -> Vec<(accesskit::NodeId, accesskit::Node)> {
    let update = output.platform_output.accesskit_update.as_ref();
    update
        .map(|update| update.nodes.clone())
        .unwrap_or_default()
}

/// The cursor row of the grid that has the focus.
fn grid_cursor(output: &egui::FullOutput) -> Option<(accesskit::NodeId, String)> {
    let update = output.platform_output.accesskit_update.as_ref()?;
    let nodes = nodes(output);
    let find = |wanted| nodes.iter().find(|(id, _)| *id == wanted).map(|(_, n)| n);
    let grid = find(update.focus).filter(|node| node.role() == accesskit::Role::Grid)?;
    let row = grid.active_descendant()?;
    Some((row, find(row)?.label()?.to_owned()))
}

fn page<T>(rows: Vec<T>) -> Page<T> {
    Page {
        rows,
        next: None,
        total: None,
    }
}

fn id(number: u8) -> RecordId {
    RecordId::from_bytes([number; 16])
}

fn channel(value: &str, primary: bool) -> ChannelInput {
    ChannelInput {
        value: value.to_owned(),
        label: None,
        primary,
    }
}

fn contact(client: ClientId, name: &str) -> ContactView {
    ContactView {
        id: ContactId(id(7)),
        client,
        salutation: None,
        name: name.to_owned(),
        role: None,
        notes: None,
        emails: vec![channel("ada@example.test", true)],
        phones: Vec::new(),
        archived_at: None,
        revision: 3,
    }
}

fn follow_up(client: ClientId) -> HistoryEntryView {
    HistoryEntryView {
        id: HistoryEntryId(id(9)),
        client,
        kind: Coded {
            value: Some(HistoryKind::FollowUp),
            code: "follow_up".to_owned(),
            needs_review: false,
        },
        occurred_on: CivilDate::new(2026, 3, 2).expect("a date"),
        text: "Call back".to_owned(),
        due_on: CivilDate::new(2026, 4, 1).ok(),
        done_at: None,
        revision: 1,
    }
}

fn archived_at() -> Option<UtcTimestamp> {
    UtcTimestamp::from_unix_millis(0)
}

#[test]
fn a_failed_save_keeps_the_draft_and_marks_the_refused_field() {
    let mut rig = Rig::new();
    rig.act(Intent::NewClient(PartyKind::Client));
    rig.set(FieldId::ClientName, "Aster");
    rig.set(FieldId::ClientNotes, "two\nlines");
    rig.save();
    let (tag, request) = rig.one();
    assert!(matches!(request, Request::Create(new) if new.name == "Aster"));
    rig.save();
    assert!(rig.requests().is_empty(), "one write at a time");
    let refused = wl_backend_api::FieldError {
        field: FieldId::ClientName,
        reason: FieldReason::Duplicate,
    };
    let failure = Failure::from(BackendError::Validation(refused));
    rig.model.apply(tag, Err(failure));
    assert!(rig.model.is_dirty() && !rig.model.is_saving());
    assert_eq!(rig.text(FieldId::ClientName), "Aster");
    assert_eq!(rig.text(FieldId::ClientNotes), "two\nlines");
    let editor = rig.model.editor.as_ref().expect("the editor");
    assert_eq!(editor.focus, Some(FieldId::ClientName));
    assert!(rig.shows(failure.detail(crate::i18n::catalog(Language::En)).unwrap()));
}

#[test]
fn unreadable_amounts_are_field_errors_and_nothing_is_sent() {
    let mut rig = Rig::new();
    rig.language = Language::It;
    rig.act(Intent::NewClient(PartyKind::Client));
    rig.set(FieldId::ClientName, "Aster");
    rig.set(FieldId::ClientMinimumFee, "1.5");
    rig.set(FieldId::ClientPaymentTerms, "soon");
    rig.save();
    assert!(rig.requests().is_empty());
    assert_eq!(rig.text(FieldId::ClientMinimumFee), "1.5");
    let editor = rig.model.editor.as_ref().expect("the editor");
    assert_eq!(editor.draft.errors().len(), 2);
    rig.set(FieldId::ClientMinimumFee, "1.234,5");
    rig.set(FieldId::ClientPaymentTerms, "30");
    rig.set(FieldId::ClientCurrency, "EUR");
    rig.save();
    let (_, Request::Create(new)) = rig.one() else {
        panic!("a create")
    };
    assert_eq!(new.minimum_fee.expect("a fee").amount.amount, "1234.5");
    assert_eq!(new.payment_terms_days, Some(30));
}

#[test]
fn a_saved_client_opens_its_record_and_a_patch_holds_only_changes() {
    let mut rig = Rig::new();
    rig.act(Intent::NewClient(PartyKind::Prospect));
    assert!(!rig.model.is_dirty());
    rig.set(FieldId::ClientName, "Borea");
    rig.save();
    rig.pump();
    assert!(rig.model.editor.is_none());
    let view = rig.model.client().expect("the record").clone();
    assert_eq!(view.kind.value, Some(PartyKind::Prospect));
    rig.act(Intent::EditClient);
    rig.set(FieldId::ClientCompany, "Borea Srl");
    rig.save();
    let (_, request) = rig.one();
    let expected = ClientPatch {
        company: Patch::Set("Borea Srl".to_owned()),
        ..ClientPatch::default()
    };
    assert!(
        matches!(request, Request::Update(of, 0, patch) if of == view.id && *patch == expected)
    );
}

#[test]
fn a_conflict_compares_the_changes_and_keeping_the_draft_never_overwrites_others() {
    let mut rig = Rig::new();
    let view = rig.client("Aster", PartyKind::Client);
    rig.act(Intent::Open(view.id));
    for (tag, request) in rig.requests() {
        if matches!(request, Request::Client(_)) {
            rig.model.apply(tag, handle(&rig.backend, request));
        }
    }
    rig.act(Intent::EditClient);
    rig.set(FieldId::ClientName, "Mine");
    let elsewhere = ClientPatch {
        name: Some("Theirs".to_owned()),
        company: Patch::Set("Their company".to_owned()),
        ..ClientPatch::default()
    };
    rig.backend
        .update_client(view.id, view.revision, &elsewhere)
        .expect("a concurrent change");
    rig.save();
    rig.pump();
    assert_eq!(rig.text(FieldId::ClientName), "Mine");
    assert!(rig.shows(crate::i18n::catalog(Language::En).tr("shell.conflict.title")));
    assert!(rig.shows("Theirs"));
    rig.save();
    assert!(rig.requests().is_empty(), "resolve first");
    rig.activate(crate::i18n::catalog(Language::En).tr("shell.conflict.keep"));
    assert_eq!(rig.text(FieldId::ClientName), "Mine");
    assert_eq!(rig.text(FieldId::ClientCompany), "Their company");
    rig.save();
    let (_, request) = rig.one();
    let mine = ClientPatch {
        name: Some("Mine".to_owned()),
        ..ClientPatch::default()
    };
    assert!(matches!(request, Request::Update(_, 1, patch) if *patch == mine));
}

#[test]
fn a_second_primary_selection_moves_the_primary() {
    let mut rig = Rig::new();
    rig.act(Intent::NewClient(PartyKind::Client));
    rig.act(Intent::AddChannel(Channels::Email));
    rig.act(Intent::AddChannel(Channels::Email));
    let primaries = |rig: &Rig| -> Vec<bool> {
        let editor = rig.model.editor.as_ref().expect("an editor");
        editor
            .draft
            .value()
            .emails
            .iter()
            .map(|c| c.primary)
            .collect()
    };
    assert_eq!(primaries(&rig), [true, false]);
    rig.act(Intent::SetPrimary(Channels::Email, 1));
    assert_eq!(primaries(&rig), [false, true]);
    // The backend, not the form, refuses a list left without a primary.
    rig.act(Intent::RemoveChannel(Channels::Email, 1));
    assert_eq!(primaries(&rig), [false]);
}

#[test]
fn convert_asks_first_and_enter_never_accepts() {
    let mut rig = Rig::new();
    let view = rig.client("Aster", PartyKind::Prospect);
    rig.open(&view, Vec::new(), Vec::new());
    let accept = "Convert to client";
    rig.act(Intent::AskConvert);
    assert!(rig.requests().is_empty());
    assert!(rig.model.confirm.is_some());
    rig.frame(None);
    rig.frame(None);
    rig.frame(Some(egui::Key::Enter));
    assert!(rig.model.confirm.is_none(), "Cancel had the focus");
    assert!(rig.requests().is_empty());
    rig.act(Intent::AskConvert);
    rig.press(accept, egui::Key::Enter);
    assert!(rig.requests().is_empty(), "Enter never accepts");
    rig.activate(accept);
    assert!(matches!(rig.one().1, Request::Convert(..)));
}

/// UI-CANON-0.8 AM-15: archiving runs at once and the toast offers Undo.
#[test]
fn archiving_runs_at_once_and_offers_undo_after_success() {
    let mut rig = Rig::new();
    let view = rig.client("Aster", PartyKind::Client);
    rig.open(&view, Vec::new(), Vec::new());
    rig.activate("Archive client");
    assert!(rig.model.confirm.is_none(), "no C51 for an archive");
    let (tag, request) = rig.one();
    assert!(matches!(request, Request::Archive(..)));
    assert!(
        rig.model.undo.is_none(),
        "no toast before the backend answers"
    );
    rig.model
        .apply(tag, Ok(Reply::Client(Box::new(view.clone()))));
    rig.answer(&view, Vec::new(), Vec::new());
    let toast = rig.model.undo.as_ref().expect("a toast");
    assert_eq!(toast.text, "Archived: Aster");
    rig.frame(None);
    rig.activate("Undo");
    assert!(matches!(rig.one().1, Request::Unarchive(..)));
    assert!(rig.model.undo.is_none());
}

#[test]
fn a_refused_archive_shows_no_toast_and_leaving_the_record_drops_it() {
    let mut rig = Rig::new();
    let view = rig.client("Aster", PartyKind::Client);
    rig.open(&view, Vec::new(), Vec::new());
    rig.act(Intent::ArchiveClient);
    let (tag, _) = rig.one();
    rig.model
        .apply(tag, Err(Failure::from(BackendError::Conflict)));
    assert!(rig.model.undo.is_none());
    rig.answer(&view, Vec::new(), Vec::new());
    rig.act(Intent::ArchiveClient);
    let (tag, _) = rig.one();
    rig.model
        .apply(tag, Ok(Reply::Client(Box::new(view.clone()))));
    assert!(rig.model.undo.is_some());
    rig.act(Intent::CloseRecord);
    assert!(
        rig.model.undo.is_none(),
        "Undo acts only on the open record"
    );
}

#[test]
fn a_contact_archive_is_undone_by_ctrl_z() {
    let mut rig = Rig::new();
    let view = rig.client("Aster", PartyKind::Client);
    rig.open(&view, vec![contact(view.id, "Ada")], Vec::new());
    rig.act(Intent::ArchiveContact(ContactId(id(7))));
    let (tag, request) = rig.one();
    assert!(matches!(request, Request::ArchiveContact(..)));
    let ada = contact(view.id, "Ada");
    rig.model.apply(tag, Ok(Reply::Contact(Box::new(ada))));
    assert_eq!(
        rig.model.undo.as_ref().map(|toast| toast.text.as_str()),
        Some("Archived: Ada")
    );
    rig.answer(&view, vec![contact(view.id, "Ada")], Vec::new());
    rig.frame(None);
    rig.key(egui::Key::Z, egui::Modifiers::COMMAND);
    assert!(matches!(rig.one().1, Request::UnarchiveContact(..)));
}

#[test]
fn archived_records_say_so_in_words() {
    let mut rig = Rig::new();
    let mut view = rig.client("Aster", PartyKind::Client);
    view.archived_at = archived_at();
    let mut ada = contact(view.id, "Ada");
    ada.archived_at = archived_at();
    rig.open(&view, vec![ada], Vec::new());
    let shown = rig.shown();
    let archived = shown
        .iter()
        .filter(|text| text.contains("● Archived") || text.contains("⚠ Archived"));
    assert!(archived.count() >= 2, "{shown:?}");
    assert!(shown.iter().any(|text| text == "Unarchive"));
}

#[test]
fn an_unknown_stored_code_makes_the_record_read_only() {
    let mut rig = Rig::new();
    let mut view = rig.client("Aster", PartyKind::Client);
    view.kind = Coded {
        value: None,
        code: "lead".to_owned(),
        needs_review: true,
    };
    rig.open(&view, Vec::new(), Vec::new());
    assert!(rig.shows("Needs review"));
    rig.act(Intent::EditClient);
    assert!(rig.model.editor.is_none());
}

#[test]
fn stale_replies_change_nothing() {
    let mut rig = Rig::new();
    let view = rig.client("Aster", PartyKind::Client);
    rig.act(Intent::NewClient(PartyKind::Client));
    rig.set(FieldId::ClientName, "Borea");
    rig.save();
    rig.requests();
    let stale = rig.tags.next("clients-save");
    rig.model
        .apply(stale, Ok(Reply::Client(Box::new(view.clone()))));
    assert!(rig.model.is_saving() && rig.model.client().is_none());
    for name in [
        "list", "record", "contacts", "history", "choices", "current", "action",
    ] {
        let view_name: &'static str = Box::leak(format!("clients-{name}").into_boxed_str());
        let tag = rig.tags.next(view_name);
        rig.model
            .apply(tag, Ok(Reply::Client(Box::new(view.clone()))));
    }
    assert!(rig.model.is_saving() && rig.model.client().is_none());
    assert!(rig.requests().is_empty());
}

#[test]
fn an_epoch_change_drops_what_was_read_and_keeps_the_draft() {
    let mut rig = Rig::new();
    let view = rig.client("Aster", PartyKind::Client);
    rig.open(&view, Vec::new(), Vec::new());
    rig.act(Intent::EditClient);
    rig.set(FieldId::ClientName, "Mine");
    rig.save();
    let (tag, _) = rig.one();
    rig.model.invalidate();
    assert!(rig.model.client().is_none());
    assert!(rig.model.is_dirty() && !rig.model.is_saving());
    rig.model.apply(tag, Ok(Reply::Client(Box::new(view))));
    assert_eq!(rig.text(FieldId::ClientName), "Mine");
}

#[test]
fn discard_drops_what_was_typed() {
    let mut rig = Rig::new();
    rig.act(Intent::NewClient(PartyKind::Client));
    rig.set(FieldId::ClientName, "Aster");
    rig.model.discard();
    assert!(!rig.model.is_dirty());
    rig.model.close_editor();
    assert!(rig.model.editor.is_none());
}

#[test]
fn the_list_is_searched_and_opened_from_the_keyboard() {
    let mut rig = Rig::new();
    rig.frame(None);
    let (tag, request) = rig.one();
    assert!(matches!(request, Request::List(..)));
    rig.model.apply(tag, Ok(Reply::Clients(page(Vec::new()))));
    rig.assert_labelled();
    rig.activate("New client");
    assert!(rig.model.editor.is_some());
    rig.assert_labelled();
    rig.activate("Cancel");
    assert!(rig.left, "cancel goes through the shell guard");
    rig.model.close_editor();
    rig.client("Aster", PartyKind::Client);
    rig.activate("Prospects");
    rig.pump();
    rig.activate("New prospect");
    assert_eq!(rig.text(FieldId::ClientKind), "prospect");
    rig.model.close_editor();
    rig.activate("All");
    rig.pump();
    let code = rig.model.list.rows()[0].code.clone();
    rig.press(&code, egui::Key::Enter);
    let requests = rig.requests();
    assert!(
        requests
            .iter()
            .any(|(_, request)| matches!(request, Request::Client(_)))
    );
}

#[test]
fn every_record_action_is_reachable_by_keyboard() {
    let mut rig = Rig::new();
    let view = rig.client("Aster", PartyKind::Prospect);
    let contacts = vec![contact(view.id, "Ada")];
    let history = vec![follow_up(view.id)];
    for button in ["Edit", "New contact", "New follow-up", "New note"] {
        rig.open(&view, contacts.clone(), history.clone());
        rig.activate(button);
        assert!(rig.model.editor.is_some(), "{button}");
        rig.assert_labelled();
        rig.model.close_editor();
    }
    rig.open(&view, contacts.clone(), history.clone());
    rig.activate("Ada");
    rig.activate("Edit contact");
    assert_eq!(rig.text(FieldId::ContactName), "Ada");
    rig.assert_labelled();
    rig.model.close_editor();
    rig.activate("Archive contact");
    assert!(rig.model.confirm.is_none(), "AM-15: no C51 for an archive");
    let (tag, request) = rig.one();
    assert!(matches!(request, Request::ArchiveContact(..)));
    rig.model.apply(tag, Err(Failure::from(BackendError::Busy)));
    rig.answer(&view, contacts, history);
    rig.activate("02/03/2026");
    rig.activate("Mark done");
    let (tag, request) = rig.one();
    assert!(matches!(request, Request::UpdateHistory(_, 1, patch) if patch.done == Some(true)));
    rig.model.apply(tag, Err(Failure::from(BackendError::Busy)));
    rig.requests();
    rig.activate("Back to the list");
    assert!(rig.model.client().is_none());
}

#[test]
fn contacts_and_history_send_their_own_writes() {
    let mut rig = Rig::new();
    let view = rig.client("Aster", PartyKind::Client);
    rig.open(
        &view,
        vec![contact(view.id, "Ada")],
        vec![follow_up(view.id)],
    );
    rig.act(Intent::NewContact);
    rig.set(FieldId::ContactName, "Bea");
    rig.save();
    let (tag, request) = rig.one();
    assert!(
        matches!(request, Request::CreateContact(new) if new.client == view.id && new.name == "Bea")
    );
    rig.model
        .apply(tag, Ok(Reply::Contact(Box::new(contact(view.id, "Bea")))));
    assert!(rig.model.editor.is_none());
    rig.open(
        &view,
        vec![contact(view.id, "Ada")],
        vec![follow_up(view.id)],
    );
    rig.act(Intent::EditContact(ContactId(id(7))));
    rig.set(FieldId::ContactRole, "Buyer");
    rig.save();
    let (tag, request) = rig.one();
    assert!(
        matches!(request, Request::UpdateContact(_, 3, patch) if patch.role == Patch::Set("Buyer".to_owned()) && patch.name.is_none())
    );
    rig.model
        .apply(tag, Err(Failure::from(BackendError::Conflict)));
    rig.load();
    assert!(matches!(rig.one().1, Request::Contact(_)));
    rig.model.close_editor();
    rig.act(Intent::NewHistory(HistoryKind::FollowUp));
    rig.set(FieldId::HistoryOccurredOn, "31/02/2026");
    rig.set(FieldId::HistoryDueOn, "soon");
    rig.save();
    assert!(rig.requests().is_empty());
    rig.set(FieldId::HistoryOccurredOn, "02/03/2026");
    rig.set(FieldId::HistoryDueOn, "");
    rig.set(FieldId::HistoryText, "Write");
    rig.save();
    let (_, request) = rig.one();
    assert!(
        matches!(request, Request::CreateHistory(new) if new.kind == HistoryKind::FollowUp && new.due_on.is_none())
    );
    rig.model.invalidate();
    rig.model.close_editor();
    rig.open(&view, Vec::new(), vec![follow_up(view.id)]);
    rig.act(Intent::EditHistory(HistoryEntryId(id(9))));
    assert_eq!(rig.text(FieldId::HistoryDueOn), "01/04/2026");
    rig.set(FieldId::HistoryDueOn, "");
    rig.save();
    let (tag, request) = rig.one();
    assert!(matches!(request, Request::UpdateHistory(_, 1, patch) if patch.due_on == Patch::Clear));
    rig.model
        .apply(tag, Err(Failure::from(BackendError::Conflict)));
    rig.load();
    assert!(matches!(rig.one().1, Request::HistoryEntry(..)));
}

#[test]
fn the_pm_contact_is_chosen_among_the_contacts_of_the_client() {
    let mut rig = Rig::new();
    let view = rig.client("Aster", PartyKind::Client);
    rig.open(&view, Vec::new(), Vec::new());
    rig.act(Intent::EditClient);
    rig.activate("Choose contact");
    let (tag, request) = rig.one();
    assert!(matches!(request, Request::Choices(query, _) if query.client == view.id));
    rig.model.apply(
        tag,
        Ok(Reply::Contacts(page(vec![contact(view.id, "Ada")]))),
    );
    rig.activate("Ada · ada@example.test");
    assert!(rig.shows("Ada"));
    rig.save();
    let (_, request) = rig.one();
    assert!(
        matches!(request, Request::Update(_, _, patch) if patch.pm_contact == Patch::Set(ContactId(id(7))))
    );
}

#[test]
fn the_contact_picker_narrows_by_name_and_retries_a_failed_comparison() {
    let mut rig = Rig::new();
    let view = rig.client("Aster", PartyKind::Client);
    rig.open(&view, Vec::new(), Vec::new());
    rig.act(Intent::EditClient);
    rig.act(Intent::ChoosePm);
    rig.requests();
    rig.model.picker.search = "be".to_owned();
    rig.act(Intent::Pick(crate::widgets::picker::PickerEvent::Search));
    let (tag, _) = rig.one();
    let contacts = vec![contact(view.id, "Ada"), contact(view.id, "Bea")];
    rig.model.apply(tag, Ok(Reply::Contacts(page(contacts))));
    let names: Vec<&str> = rig
        .model
        .picker
        .choices
        .rows()
        .iter()
        .map(|c| c.name.as_str())
        .collect();
    assert_eq!(names, ["Bea"]);
    rig.set(FieldId::ClientName, "Mine");
    rig.save();
    let (tag, _) = rig.one();
    rig.model
        .apply(tag, Err(Failure::from(BackendError::Conflict)));
    rig.load();
    let (tag, _) = rig.one();
    rig.model.apply(tag, Err(Failure::from(BackendError::Busy)));
    rig.load();
    assert!(rig.requests().is_empty());
    rig.save();
    rig.load();
    assert!(matches!(rig.one().1, Request::Client(_)));
}

#[test]
fn the_remaining_actions_are_reachable_by_keyboard() {
    let texts = crate::i18n::catalog(Language::En);
    let mut rig = Rig::new();
    rig.act(Intent::NewClient(PartyKind::Client));
    rig.activate("Add email address");
    rig.activate("Add email address");
    rig.activate("Primary: Email addresses 2");
    let primaries = |rig: &Rig| -> Vec<bool> {
        let editor = rig.model.editor.as_ref().expect("an editor");
        editor
            .draft
            .value()
            .emails
            .iter()
            .map(|c| c.primary)
            .collect()
    };
    assert_eq!(primaries(&rig), [false, true]);
    rig.activate("Remove Email addresses 1");
    assert_eq!(primaries(&rig), [true]);
    rig.activate("Add telephone number");
    rig.set(FieldId::ClientName, "Aster");
    rig.activate(texts.tr("shell.commit.save"));
    assert!(matches!(rig.one().1, Request::Create(_)));
    rig.model.close_editor();

    let mut view = rig.client("Borea", PartyKind::Client);
    view.archived_at = archived_at();
    view.pm_contact = Some(ContactId(id(7)));
    let mut ada = contact(view.id, "Ada");
    ada.archived_at = archived_at();
    let mut done = follow_up(view.id);
    done.done_at = archived_at();
    rig.open(&view, vec![ada.clone()], vec![done.clone()]);
    rig.activate("Unarchive");
    assert!(matches!(rig.one().1, Request::Unarchive(..)));
    rig.open(&view, vec![ada.clone()], vec![done.clone()]);
    rig.activate("Ada");
    rig.activate("Unarchive contact");
    assert!(matches!(rig.one().1, Request::UnarchiveContact(..)));
    rig.open(&view, vec![ada.clone()], vec![done.clone()]);
    rig.activate("02/03/2026");
    rig.activate("Mark to do");
    let (_, request) = rig.one();
    assert!(matches!(request, Request::UpdateHistory(_, _, patch) if patch.done == Some(false)));
    rig.open(&view, vec![ada.clone()], vec![done.clone()]);
    rig.activate("02/03/2026");
    rig.activate("Edit entry");
    assert_eq!(rig.text(FieldId::HistoryText), "Call back");
    rig.model.close_editor();
    rig.act(Intent::EditClient);
    rig.activate("Remove project manager contact");
    assert_eq!(rig.text(FieldId::ClientPmContact), "");
    for (choice, name) in [
        (texts.tr("shell.conflict.reload"), "Borea"),
        ("Take current: Name", "Borea"),
    ] {
        rig.model.close_editor();
        rig.act(Intent::EditClient);
        rig.set(FieldId::ClientName, "Mine");
        rig.save();
        let (tag, _) = rig.one();
        rig.model
            .apply(tag, Err(Failure::from(BackendError::Conflict)));
        rig.load();
        let (tag, _) = rig.one();
        rig.model
            .apply(tag, Ok(Reply::Client(Box::new(view.clone()))));
        let choice = if choice.starts_with("Take") {
            texts.tr_args("shell.conflict.take", &[("field", "Name")])
        } else {
            choice.to_owned()
        };
        rig.activate(&choice);
        assert_eq!(rig.text(FieldId::ClientName), name);
    }
}

#[test]
fn further_pages_and_retry_are_reachable_by_keyboard() {
    let texts = crate::i18n::catalog(Language::En);
    let mut rig = Rig::new();
    rig.frame(None);
    let (tag, _) = rig.one();
    rig.model.apply(tag, Err(Failure::from(BackendError::Busy)));
    rig.activate(texts.tr("shell.state.retry"));
    let (tag, request) = rig.one();
    assert!(matches!(request, Request::List(..)));
    let view = rig.client("Aster", PartyKind::Client);
    let row = rig
        .backend
        .list_clients(&Default::default(), &Default::default());
    let mut rows = row.expect("the list");
    rows.next = Some(wl_backend_api::Cursor("next".to_owned()));
    rig.model.apply(tag, Ok(Reply::Clients(rows)));
    rig.activate(texts.tr("shell.grid.more"));
    let (_, request) = rig.one();
    assert!(matches!(request, Request::List(_, page) if page.cursor.is_some()));
    assert_eq!(view.name, "Aster");
}

// --- TASK-13: the commit bar of the client forms stays in the window; radio names (FR-17, FR-18, FR-26) ---

use crate::features::PageLayout;
use crate::features::catalog::harness::{Screen, assert_fixed_bar};

const WINDOWS: [(f32, f32); 3] = [(900.0, 640.0), (1440.0, 900.0), (900.0, 300.0)];

fn opened(target: fn(&mut Rig, &ClientView)) -> Rig {
    let mut rig = Rig::new();
    let view = rig.client("Aster", PartyKind::Client);
    rig.open(
        &view,
        vec![contact(view.id, "Ada")],
        vec![follow_up(view.id)],
    );
    target(&mut rig, &view);
    rig
}

#[test]
fn every_client_form_keeps_its_commit_bar_in_the_window() {
    type Open = fn(&mut Rig, &ClientView);
    let forms: [(&str, Open); 5] = [
        ("new client", |rig, _| {
            rig.act(Intent::NewClient(PartyKind::Client))
        }),
        ("client", |rig, _| rig.act(Intent::EditClient)),
        ("contact", |rig, _| rig.act(Intent::NewContact)),
        ("entry", |rig, _| {
            rig.act(Intent::NewHistory(HistoryKind::Note))
        }),
        ("edit entry", |rig, _| {
            rig.act(Intent::EditHistory(HistoryEntryId(id(9))))
        }),
    ];
    for (name, open) in forms {
        for (width, height) in WINDOWS {
            let mut rig = opened(open);
            assert!(rig.model.editor.is_some(), "{name}");
            let mut screen = Screen::windowed(Language::En, width, height);
            let save = screen.tr("shell.commit.save");
            assert_fixed_bar(&mut screen, &mut rig.model, &save);
            rig.model.close_editor();
            assert_eq!(rig.model.page_layout(), PageLayout::ShellScroll, "{name}");
        }
    }
}

#[test]
fn client_radio_names_hold_option_and_group_in_both_languages() {
    use super::view_form::{KINDS, LOCALES, PERIODS, SCOPES};
    let groups: [(&str, &[(&str, &str)]); 4] = [
        ("field.client.kind", &KINDS),
        ("field.client.locale", &LOCALES),
        ("clients.fee_scope", &SCOPES),
        ("field.client.invoice_period", &PERIODS),
    ];
    for language in [Language::En, Language::It] {
        let texts = crate::i18n::catalog(language);
        let mut rig = Rig::new();
        rig.language = language;
        rig.act(Intent::NewClient(PartyKind::Client));
        let mut screen = Screen::windowed(language, 1440.0, 900.0);
        let seen = screen.settle(&mut rig.model);
        let cycle = screen.tab_cycle(&mut rig.model);
        let focused: Vec<_> = cycle.iter().map(|(name, _)| name.as_str()).collect();
        let mut names = Vec::new();
        for (group, options) in groups {
            for (_, option) in options {
                let (option, group) = (texts.tr(option), texts.tr(group));
                let args = [("option", option), ("group", group)];
                let name = texts.tr_args("shell.radio.name", &args);
                assert!(focused.contains(&name.as_str()), "{name}: {focused:?}");
                assert!(seen.painted.iter().any(|text| text == option), "{option}");
                names.push(name);
            }
        }
        let count = names.len();
        names.sort();
        names.dedup();
        assert_eq!(names.len(), count, "every radio name is its own");
    }
}

#[test]
fn a_blank_or_unknown_stored_code_keeps_its_radio_selection() {
    let mut rig = Rig::new();
    rig.act(Intent::NewClient(PartyKind::Client));
    let mut screen = Screen::windowed(Language::En, 1440.0, 900.0);
    let texts = crate::i18n::catalog(Language::En);
    let args = [
        ("option", texts.tr("clients.value.none")),
        ("group", texts.tr("field.client.locale")),
    ];
    let none = texts.tr_args("shell.radio.name", &args);
    let seen = screen.settle(&mut rig.model);
    assert!(
        seen.checked.contains(&none),
        "blank stands for the first: {:?}",
        seen.checked
    );
    rig.set(FieldId::ClientLocale, "xx");
    let seen = screen.settle(&mut rig.model);
    screen.tab_cycle(&mut rig.model);
    let group = texts.tr("field.client.locale");
    assert!(
        !seen.checked.iter().any(|name| name.ends_with(group)),
        "{:?}",
        seen.checked
    );
    assert_eq!(rig.text(FieldId::ClientLocale), "xx");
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
                    egui::vec2(900.0, 4000.0),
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

/// FR-27: archiving a client or a contact is destructive; unarchiving and
/// editing are not.
#[test]
fn archiving_a_client_and_a_contact_is_destructive_in_both_themes() {
    for dark in roles::THEMES {
        let mut rig = Rig::new();
        let view = rig.client("Aster", PartyKind::Client);
        let ada = contact(view.id, "Ada");
        rig.open(&view, vec![ada.clone()], Vec::new());
        rig.activate("Ada");
        let tags = (&mut rig.tags, &mut rig.commands);
        let buttons = roles::buttons(&mut rig.model, tags, rig.language, dark);
        let mut destructive = roles::destructive(&buttons);
        destructive.sort_unstable();
        assert_eq!(
            destructive,
            ["Archive client", "Archive contact"],
            "dark: {dark}"
        );
        for neighbour in ["Edit", "Edit contact"] {
            assert_eq!(roles::role_of(&buttons, neighbour), None, "{neighbour}");
        }

        let mut view = view;
        view.archived_at = archived_at();
        let mut ada = ada;
        ada.archived_at = archived_at();
        rig.open(&view, vec![ada], Vec::new());
        rig.activate("Ada");
        let tags = (&mut rig.tags, &mut rig.commands);
        let buttons = roles::buttons(&mut rig.model, tags, rig.language, dark);
        assert!(roles::destructive(&buttons).is_empty(), "dark: {dark}");
        for neighbour in ["Unarchive", "Unarchive contact"] {
            assert_eq!(roles::role_of(&buttons, neighbour), None, "{neighbour}");
        }
    }
}

/// TASK-33: every scene of the module draws without a layout violation at
/// both window sizes in both languages (FR-46, FR-47, NFR-02, NFR-03).
#[test]
fn every_client_scene_is_free_of_layout_violations() {
    use crate::layout_tests::{Size, Violation, run_scene};
    use crate::shell::Route;
    const SCENES: &[&str] = &[
        "clients",
        "client record",
        "new client",
        "client edit",
        "new contact",
        "new note",
    ];
    let mut found: Vec<String> = Vec::new();
    for size in [Size::Min, Size::Wide] {
        for language in [Language::It, Language::En] {
            for scene in SCENES {
                let violations: Vec<Violation> = run_scene(Route::Clients, scene, size, language);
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

/// Source scan of the page and record views of clients, projects and jobs
/// (TASK-33): one scroll owner, wrapped rows without frames, no literal width.
mod layout_source {
    const VIEWS: [&str; 9] = [
        "clients/view.rs",
        "clients/view_record.rs",
        "clients/view_form.rs",
        "projects/view.rs",
        "projects/view_record.rs",
        "projects/view_form.rs",
        "jobs/view.rs",
        "jobs/view_record.rs",
        "jobs/view_form.rs",
    ];

    fn source(name: &str) -> String {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("src/features")
            .join(name);
        std::fs::read_to_string(&path).unwrap_or_else(|error| panic!("{name}: {error}"))
    }

    /// The text of the block that opens at `open` (a `{`), braces balanced.
    fn block(text: &str, open: usize) -> &str {
        let mut depth = 0usize;
        for (at, ch) in text[open..].char_indices() {
            match ch {
                '{' => depth += 1,
                '}' => {
                    depth -= 1;
                    if depth == 0 {
                        return &text[open..=open + at];
                    }
                }
                _ => {}
            }
        }
        &text[open..]
    }

    #[test]
    fn a_view_has_no_scroll_area_of_its_own_beside_the_scroll_owner() {
        for name in VIEWS {
            let text = source(name);
            assert!(
                !text.contains("egui::ScrollArea") && !text.contains("scroll::show"),
                "{name}: the page root owns the one vertical scroll"
            );
        }
    }

    #[test]
    fn a_wrapped_row_holds_no_frame() {
        for name in VIEWS {
            let text = source(name);
            for (at, _) in text.match_indices("horizontal_wrapped(") {
                let open = at + text[at..].find('{').expect("a closure body");
                let body = block(&text, open);
                assert!(
                    !body.contains("Frame::") && !body.contains(".frame("),
                    "{name}: a wrapped row around a frame"
                );
            }
        }
    }

    #[test]
    fn a_control_has_no_literal_pixel_width() {
        for name in VIEWS {
            let text = source(name);
            for call in ["desired_width(", "set_width(", "set_min_width("] {
                for (at, _) in text.match_indices(call) {
                    let argument = text[at + call.len()..].trim_start();
                    assert!(
                        !argument.starts_with(|c: char| c.is_ascii_digit()),
                        "{name}: {call} with a literal"
                    );
                }
            }
        }
    }
}
