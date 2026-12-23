//! Exchange rates (V95, V96): a zero rate is refused beside its field, a rate
//! is added or superseded by dry run then confirm, never as the owner, and a
//! replaced rate stays listed as superseded.

use wl_backend_api::mock::MockBackend;
use wl_backend_api::*;

use super::model::Model;
use super::worker::handle;
use crate::features::catalog::harness::{Frame, Screen};
use crate::features::{Feature, PageLayout};
use crate::worker::Command;

fn id(n: u8) -> ExchangeRateId {
    ExchangeRateId(RecordId::from_bytes([n; 16]))
}

fn day(text: &str) -> CivilDate {
    CivilDate::parse(text).expect("a date")
}

fn ok<T>(value: T) -> std::result::Result<T, BackendError> {
    Ok(value)
}

fn rate(n: u8, value: &str, superseded: Option<u8>) -> ExchangeRateView {
    ExchangeRateView {
        id: id(n),
        currency: "USD".to_owned(),
        base_currency: "EUR".to_owned(),
        rate: value.to_owned(),
        rate_on: day("2026-12-06"),
        note: None,
        superseded: superseded.map(id),
        revision: 4,
    }
}

fn planned(superseded: Option<ExchangeRateView>) -> Outcome<ExchangeRateView> {
    Outcome::Planned(Plan {
        operation: OperationId::FxRateAdd,
        affected: Vec::new(),
        consequences: Vec::new(),
        financial: Some(Box::new(FinancialPreview::Rate(RatePreview {
            rate: rate(0, "0.92", None),
            superseded,
        }))),
        provisional: Vec::new(),
        token: PlanToken("plan-1".to_owned()),
    })
}

struct Desk {
    screen: Screen,
    model: Model,
    backend: MockBackend,
}

impl Desk {
    fn new(language: Language, rows: Vec<ExchangeRateView>) -> Self {
        Self::in_screen(Screen::new(language), rows)
    }

    fn in_screen(screen: Screen, rows: Vec<ExchangeRateView>) -> Self {
        let desk = Self {
            screen,
            model: Model::default(),
            backend: MockBackend::new(),
        };
        desk.listing(rows);
        desk
    }

    fn listing(&self, rows: Vec<ExchangeRateView>) {
        let page: std::result::Result<_, BackendError> = Ok(Page {
            rows,
            next: None,
            total: None,
        });
        self.backend.queue("list_rates", page);
    }

    fn sync(&mut self) -> Frame {
        loop {
            let frame = self.screen.settle(&mut self.model);
            let commands = std::mem::take(&mut self.screen.commands);
            if commands.is_empty() {
                return frame;
            }
            for command in commands {
                let Command::Rates(tag, request) = command else {
                    panic!("only rate commands");
                };
                let reply = handle(&self.backend, request);
                self.model.apply(tag, reply);
            }
        }
    }

    fn press_named(&mut self, name: &str) -> Frame {
        self.sync();
        self.screen.press(&mut self.model, name);
        self.sync()
    }

    fn press(&mut self, context: &'static str) -> Frame {
        let name = self.screen.tr(context);
        self.press_named(&name)
    }

    fn enter(&mut self, context: &'static str, text: &str) {
        let name = self.screen.required(context);
        self.sync();
        self.screen.enter(&mut self.model, &name, text);
        self.sync();
    }

    fn shows(&self, frame: &Frame, context: &'static str) -> bool {
        frame.shows(&self.screen.tr(context))
    }

    fn asked(&self, method: &str) -> Vec<String> {
        let calls = self.backend.calls().into_iter();
        calls
            .filter(|call| call.method == method)
            .map(|call| call.arguments)
            .collect()
    }

    /// The form of a new rate, filled in.
    fn typed(language: Language, value: &str) -> Self {
        let mut desk = Self::new(language, Vec::new());
        desk.backend.queue("finance_today", ok(day("2026-12-06")));
        desk.press("rates.new");
        desk.enter("field.rate.currency", "usd");
        desk.enter("field.rate.rate", value);
        desk
    }
}

#[test]
fn a_zero_rate_is_refused_beside_its_field() {
    for language in [Language::It, Language::En] {
        let mut desk = Desk::typed(language, "0");
        let refused = BackendError::Validation(FieldError {
            field: FieldId::RateValue,
            reason: FieldReason::NotPositive,
        });
        desk.backend
            .queue("add_rate", Err::<Outcome<ExchangeRateView>, _>(refused));
        let frame = desk.press("rates.plan");
        assert!(
            desk.shows(&frame, "field_reason.not_positive"),
            "{:?}",
            frame.texts
        );
        assert_eq!(frame.focused, desk.screen.required("field.rate.rate"));
        let sent = desk.asked("add_rate");
        assert_eq!(sent.len(), 1, "{sent:?}");
        for part in ["currency: \"USD\"", "rate: \"0\"", "DryRun"] {
            assert!(sent[0].contains(part), "{sent:?}");
        }
    }
}

#[test]
fn a_rate_is_added_by_dry_run_then_confirm_and_never_as_the_owner() {
    let mut desk = Desk::typed(Language::It, "0,92");
    desk.backend.queue("add_rate", ok(planned(None)));
    let frame = desk.press("rates.plan");
    assert!(frame.shows("1 USD = 0,92 EUR"), "{:?}", frame.texts);
    desk.backend
        .queue("add_rate", ok(Outcome::Applied(rate(1, "0.92", None))));
    desk.listing(vec![rate(1, "0.92", None)]);
    let frame = desk.press("rates.save");
    let sent = desk.asked("add_rate");
    assert_eq!(sent.len(), 2, "{sent:?}");
    assert!(
        sent[1].contains("Confirm(PlanToken(\"plan-1\"))"),
        "{sent:?}"
    );
    assert!(!sent.iter().any(|call| call.contains("Owner")));
    assert!(!desk.model.is_dirty());
    assert_eq!(desk.asked("list_rates").len(), 2);
    assert!(frame.shows("0,92"), "{:?}", frame.texts);
}

#[test]
fn a_replaced_rate_stays_listed_as_superseded() {
    let mut desk = Desk::new(
        Language::En,
        vec![rate(1, "0.90", None), rate(2, "0.92", Some(1))],
    );
    let frame = desk.sync();
    let count = |context: &'static str| {
        let word = desk.screen.tr(context);
        // The word follows the mark of its tone.
        let marked = |text: &&String| text.ends_with(&word) && !text.contains(", ");
        frame.texts.iter().filter(marked).count()
    };
    assert!(count("rates.status.superseded") >= 1, "{:?}", frame.texts);
    assert!(count("rates.status.active") >= 1, "{:?}", frame.texts);
}

#[test]
fn superseding_sends_the_old_row_and_its_revision() {
    let mut desk = Desk::new(Language::En, vec![rate(1, "0.90", None)]);
    desk.press_named("USD");
    desk.press("rates.supersede");
    desk.backend
        .queue("supersede_rate", ok(planned(Some(rate(1, "0.90", None)))));
    let frame = desk.press("rates.plan");
    assert!(frame.shows("1 USD = 0.90 EUR"), "{:?}", frame.texts);
    let sent = desk.asked("supersede_rate");
    assert_eq!(sent.len(), 1, "{sent:?}");
    for part in ["rate: \"0.9\"", ", 4,", "DryRun"] {
        assert!(sent[0].contains(part), "{sent:?}");
    }
}

#[test]
fn a_stale_plan_asks_to_keep_the_draft_or_reload() {
    let mut desk = Desk::typed(Language::En, "0.92");
    desk.backend.queue("add_rate", ok(planned(None)));
    desk.press("rates.plan");
    desk.backend.queue(
        "add_rate",
        Err::<Outcome<ExchangeRateView>, _>(BackendError::PlanStale),
    );
    desk.listing(Vec::new());
    let frame = desk.press("rates.save");
    assert!(
        desk.shows(&frame, "shell.conflict.title"),
        "{:?}",
        frame.texts
    );
    let frame = desk.press("shell.conflict.keep");
    assert!(!desk.shows(&frame, "shell.conflict.title"));
    assert!(desk.model.is_dirty());
}

// --- TASK-13: the commit bar of the rate editor stays in the window (FR-17, FR-18) ---

#[test]
fn the_rate_editor_keeps_its_commit_bar_in_the_window() {
    for (width, height) in [(900.0, 640.0), (1440.0, 900.0), (900.0, 300.0)] {
        let screen = Screen::windowed(Language::En, width, height);
        let mut desk = Desk::in_screen(screen, Vec::new());
        desk.backend.queue("finance_today", ok(day("2026-12-06")));
        desk.press("rates.new");
        let plan = desk.screen.tr("rates.plan");
        crate::features::catalog::harness::assert_fixed_bar(
            &mut desk.screen,
            &mut desk.model,
            &plan,
        );
        desk.model.close_editor();
        assert_eq!(desk.model.page_layout(), PageLayout::ShellScroll);
    }
}
