//! The proposal views (V100, V101, V102, V135): what the owner can reach and
//! read, in both languages, with every figure the backend's.

use eframe::egui::{self, accesskit};
use wl_backend_api::*;

use super::Model;
use super::intent::Intent;
use super::worker::{Reply, Request};
use crate::features::{Context, Feature};
use crate::i18n::po;
use crate::worker::{Command, RequestTag, Tags};

const ITALIAN: &str = include_str!("../../../../../locales/it/LC_MESSAGES/fragments/proposals.po");
const ENGLISH: &str = include_str!("../../../../../locales/en/LC_MESSAGES/fragments/proposals.po");

fn id(n: u8) -> RecordId {
    RecordId::from_bytes([n; 16])
}

fn at() -> UtcTimestamp {
    UtcTimestamp::from_unix_millis(1_800_000_000_000).expect("a time")
}

fn amount(text: &str) -> Amount {
    Amount {
        currency: "EUR".to_owned(),
        amount: text.to_owned(),
    }
}

fn record(code: &str, n: u8) -> PlannedRecord {
    PlannedRecord {
        kind: RecordKind::Payment,
        id: id(n),
        code: Some(code.to_owned()),
        revision: 4,
    }
}

/// A payment worth these figures, as the backend would plan it.
fn payment_plan(gross: &str, net: &str) -> Plan {
    let movement = CashRow {
        id: RecordRef {
            kind: RecordKind::Payment,
            id: id(7),
            code: Some("PAG-7".to_owned()),
            number: None,
        },
        kind: CashKind::Payment,
        client: ClientId(id(5)),
        currency: "EUR".to_owned(),
        date: CivilDate::new(2026, 12, 1).expect("a date"),
        gross: Availability::Available(amount(gross)),
        fee: None,
        net: Availability::Available(amount(net)),
        unallocated: amount("0.00"),
        reversed: false,
        flags: Vec::new(),
        revision: 1,
    };
    let preview = CashPreview {
        movement,
        base_gross: Availability::Available(amount(gross)),
        fee: None,
        settlements: SettlementPreview {
            settlements: Vec::new(),
            adjustments: Vec::new(),
            balances: Vec::new(),
            unallocated_before: None,
            unallocated_after: None,
        },
    };
    Plan {
        operation: OperationId::PaymentRecord,
        affected: vec![record("PAG-7", 7), record("FAT-2", 8)],
        consequences: vec![Consequence {
            code: ConsequenceCode::MovementRecorded,
            count: 1,
        }],
        financial: Some(Box::new(FinancialPreview::Cash(Box::new(preview)))),
        provisional: Vec::new(),
        token: PlanToken("plan".to_owned()),
    }
}

fn proposal(state: ProposalState, preview: Plan) -> ProposalView {
    ProposalView {
        id: ProposalId(id(1)),
        revision: 3,
        kind: OperationId::PaymentRecord,
        state,
        reason: None,
        source: ExternalInterface::Mcp,
        created_at: at(),
        expires_at: at(),
        reviewed_at: None,
        executed_at: None,
        targets: vec![
            RecordRevision {
                kind: RecordKind::Payment,
                id: id(7),
                revision: 4,
            },
            RecordRevision {
                kind: RecordKind::Payment,
                id: id(8),
                revision: 4,
            },
        ],
        preview,
        last_failure: None,
        result: None,
    }
}

fn review(state: ProposalState, executable: bool) -> ProposalReview {
    let stored = payment_plan("1234.50", "1200.00");
    ProposalReview {
        current: Ok(payment_plan("1234.50", "1200.00")),
        proposal: proposal(state, stored),
        executable,
    }
}

struct Rig {
    model: Model,
    tags: Tags,
    commands: Vec<Command>,
    ctx: egui::Context,
    language: Language,
}

impl Rig {
    fn new(language: Language) -> Self {
        let ctx = egui::Context::default();
        ctx.enable_accesskit();
        Self {
            model: Model::default(),
            tags: Tags::default(),
            commands: Vec::new(),
            ctx,
            language,
        }
    }

    /// The inbox read and the first row opened on this review.
    fn opened(language: Language, review: ProposalReview) -> Self {
        let mut rig = Self::new(language);
        let row = review.proposal.clone();
        rig.load();
        rig.reply(Reply::Proposals(Page {
            rows: vec![row],
            next: None,
            total: None,
        }));
        rig.act(Intent::Open(ProposalId(id(1))));
        rig.reply(Reply::Review(Box::new(review)));
        rig
    }

    fn requests(&mut self) -> Vec<(RequestTag, Request)> {
        let commands = std::mem::take(&mut self.commands);
        commands
            .into_iter()
            .filter_map(|command| match command {
                Command::Proposals(tag, request) => Some((tag, request)),
                _ => None,
            })
            .collect()
    }

    fn load(&mut self) {
        let mut cx = Context::new(self.language, &mut self.tags, &mut self.commands);
        self.model.load(&mut cx);
    }

    fn act(&mut self, intent: Intent) {
        let mut cx = Context::new(self.language, &mut self.tags, &mut self.commands);
        self.model.act(intent, &mut cx);
    }

    /// Answers the one request waiting.
    fn reply(&mut self, reply: Reply) {
        let mut requests = self.requests();
        assert_eq!(requests.len(), 1);
        let (tag, _) = requests.remove(0);
        self.model.apply(tag, Ok(reply));
    }

    fn frame(&mut self, key: Option<egui::Key>) -> egui::FullOutput {
        let events = key
            .map(|key| egui::Event::Key {
                key,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::default(),
            })
            .into_iter()
            .collect();
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(900.0, 4000.0),
            )),
            events,
            ..Default::default()
        };
        self.ctx.run(input, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                let mut cx = Context::new(self.language, &mut self.tags, &mut self.commands);
                self.model.show(ui, &mut cx);
            });
        })
    }

    fn tree(&mut self) -> Vec<(accesskit::NodeId, accesskit::Node)> {
        self.frame(None);
        nodes(&self.frame(None))
    }

    fn shown(&mut self) -> Vec<String> {
        let texts = |(_, node): (_, accesskit::Node)| {
            [node.label(), node.value()].map(|text| text.map(str::to_owned))
        };
        self.tree().into_iter().flat_map(texts).flatten().collect()
    }

    fn shows(&mut self, text: &str) -> bool {
        self.shown().iter().any(|shown| shown.contains(text))
    }

    fn node(&mut self, name: &str) -> accesskit::Node {
        let found = self
            .tree()
            .into_iter()
            .find(|(_, node)| node.label() == Some(name));
        found.unwrap_or_else(|| panic!("no node named {name}")).1
    }

    /// Whether Tab lands on the control with this name.
    fn reaches(&mut self, name: &str) -> bool {
        self.frame(None);
        self.frame(None);
        for _ in 0..80 {
            let output = self.frame(None);
            let focus = output
                .platform_output
                .accesskit_update
                .as_ref()
                .map(|u| u.focus);
            let found = nodes(&output)
                .into_iter()
                .any(|(id, node)| Some(id) == focus && node.label() == Some(name));
            if found {
                return true;
            }
            self.frame(Some(egui::Key::Tab));
        }
        false
    }

    /// Tabs to the grid, moves to its first row and opens it.
    fn open_first_row(&mut self) {
        self.frame(None);
        for _ in 0..80 {
            let output = self.frame(None);
            let update = output.platform_output.accesskit_update.as_ref();
            let focus = update.map(|update| update.focus);
            let on_grid = nodes(&output)
                .into_iter()
                .any(|(id, node)| Some(id) == focus && node.role() == accesskit::Role::Grid);
            if on_grid {
                self.frame(Some(egui::Key::ArrowDown));
                self.frame(Some(egui::Key::Enter));
                self.frame(None);
                return;
            }
            self.frame(Some(egui::Key::Tab));
        }
        panic!("Tab never reaches the grid");
    }

    /// Tabs to the control and presses Space on it.
    fn activate(&mut self, name: &str) {
        assert!(self.reaches(name), "{name} is not reached by Tab");
        self.frame(Some(egui::Key::Space));
        self.frame(None);
    }
}

fn nodes(output: &egui::FullOutput) -> Vec<(accesskit::NodeId, accesskit::Node)> {
    let update = output.platform_output.accesskit_update.as_ref();
    update
        .map(|update| update.nodes.clone())
        .unwrap_or_default()
}

fn placeholders(text: &str) -> Vec<String> {
    let mut found: Vec<String> = text
        .split('{')
        .skip(1)
        .filter_map(|rest| rest.split_once('}'))
        .map(|(name, _)| name.to_owned())
        .collect();
    found.sort();
    found
}

fn catalog(source: &str) -> Vec<po::Entry> {
    po::parse(source).expect("a catalog")
}

#[test]
fn fr_prop_01_gui_view() {
    review_names_its_actions_and_each_target();
    execute_is_off_when_the_backend_says_so();
    stale_outcome_shows_the_catalog_reason_in_both_languages();
    tab_reaches_approve_then_execute();
    amounts_are_the_plan_fields();
}

fn review_names_its_actions_and_each_target() {
    let mut rig = Rig::opened(Language::En, review(ProposalState::Prepared, true));
    for name in ["Approve", "Reject", "Execute"] {
        rig.node(name);
    }
    assert!(rig.shows("PAG-7"));
    assert!(rig.shows("FAT-2"));
}

fn execute_is_off_when_the_backend_says_so() {
    let mut blocked = Rig::opened(Language::En, review(ProposalState::Approved, false));
    assert!(blocked.node("Execute").is_disabled());
    assert!(!blocked.reaches("Execute"));
    let mut open = Rig::opened(Language::En, review(ProposalState::Approved, true));
    assert!(!open.node("Execute").is_disabled());
}

fn stale_outcome_shows_the_catalog_reason_in_both_languages() {
    let context = "proposals.stale.policy_changed";
    for (language, source) in [(Language::It, ITALIAN), (Language::En, ENGLISH)] {
        let mut rig = Rig::opened(language, review(ProposalState::Approved, true));
        rig.act(Intent::Execute);
        rig.reply(Reply::Outcome(Box::new(ProposalOutcome::Stale(
            StaleReason::PolicyChanged,
        ))));
        let words = crate::i18n::catalog(language).tr(context).to_owned();
        assert_ne!(words, context, "the reason has catalog text");
        assert!(rig.shows(&words), "{language:?}: {words}");
        // The unknown context is shown as it is, so it must never reach the screen.
        assert!(!rig.shows(context));
        let entry = catalog(source)
            .into_iter()
            .find(|e| e.context.as_deref() == Some(context));
        assert!(entry.is_some());
    }
    let sets = |source: &str| -> Vec<(String, Vec<String>)> {
        let mut sets: Vec<_> = catalog(source)
            .into_iter()
            .filter_map(|entry| Some((entry.context?, placeholders(&entry.translations.concat()))))
            .collect();
        sets.sort();
        sets
    };
    assert_eq!(
        sets(ITALIAN),
        sets(ENGLISH),
        "the same placeholders in both languages"
    );
}

fn tab_reaches_approve_then_execute() {
    let mut prepared = Rig::opened(Language::En, review(ProposalState::Prepared, true));
    assert!(prepared.reaches("Approve"));
    assert!(prepared.reaches("Reject"));
    let approve = prepared.node("Approve").bounds().expect("a place");
    let mut approved = Rig::opened(Language::En, review(ProposalState::Approved, true));
    assert!(approved.reaches("Execute"));
    let execute = approved.node("Execute").bounds().expect("a place");
    assert!(approve.x0 <= execute.x0 && approve.y0 <= execute.y0 + 1.0);
    // Pressing Execute on the keyboard sends the one request.
    approved.activate("Execute");
    let sent = approved.requests();
    assert!(matches!(
        sent.as_slice(),
        [(_, Request::Execute { revision: 3, .. })]
    ));
}

fn amounts_are_the_plan_fields() {
    let mut rig = Rig::opened(Language::En, review(ProposalState::Prepared, true));
    assert!(rig.shows("1,234.50 EUR"));
    assert!(rig.shows("1,200.00 EUR"));
    let mut italian = Rig::opened(Language::It, review(ProposalState::Prepared, true));
    assert!(italian.shows("1.234,50 EUR"));
}

#[test]
fn the_buttons_are_on_exactly_when_the_model_would_send_the_decision() {
    use super::review::allowed;
    use ProposalState::*;
    for state in [Prepared, Approved, Rejected, Executed, Stale, Expired] {
        for executable in [false, true] {
            let found = review(state, executable);
            let on = allowed(&found);
            for (intent, expected) in [
                (Intent::Approve, on.approve),
                (Intent::Execute, on.execute),
                (Intent::Reject, on.reject),
            ] {
                let mut rig = Rig::opened(Language::En, found.clone());
                rig.act(intent);
                let sent = !rig.requests().is_empty();
                assert_eq!(
                    sent, expected,
                    "{state:?} executable={executable} {intent:?}"
                );
            }
        }
    }
}

#[test]
fn an_inbox_row_opens_the_review_and_sends_nothing_else() {
    let mut rig = Rig::new(Language::En);
    rig.load();
    let row = review(ProposalState::Prepared, true).proposal;
    rig.reply(Reply::Proposals(Page {
        rows: vec![row],
        next: None,
        total: None,
    }));
    assert!(rig.shows("2 records"));
    let name =
        "Record payment, 2 records, MCP assistant, 2027-01-15T08:00:00.000Z, Waiting for review";
    assert!(rig.shows(name), "the row is read with all its cells");
    rig.open_first_row();
    let sent = rig.requests();
    assert!(
        matches!(sent.as_slice(), [(_, Request::Review(_))]),
        "{sent:?}"
    );
}
