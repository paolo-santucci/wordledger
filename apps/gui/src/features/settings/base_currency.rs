//! The base currency (V32, FR-39). It changes only while no posted record uses
//! it, which the backend alone decides.

// <!-- CANON GAP: V32 lists the base currency as a finite choice; no read
// lists the known currencies, so it is typed and the backend checks it. -->

use eframe::egui;
use wl_backend_api::{BackendError, BaseCurrencyView, FinanceSettingsAdmin, RuleViolation};

use crate::features::Context;
use crate::forms::flow::failed;
use crate::i18n::Catalog;
use crate::messages::Failure;
use crate::widgets::dialog::{self, Confirmation};
use crate::widgets::form;
use crate::widgets::paged::Remote;
use crate::widgets::state;
use crate::worker::{Command, RequestTag};

/// What the view asks for.
#[derive(Debug)]
pub enum Request {
    Read,
    Set { currency: String, revision: i64 },
}

/// What the backend answered.
pub enum Reply {
    Read(BaseCurrencyView),
    Changed,
}

pub fn handle(owner: &impl FinanceSettingsAdmin, request: Request) -> Result<Reply, Failure> {
    Ok(match request {
        Request::Read => Reply::Read(owner.base_currency()?),
        Request::Set { currency, revision } => {
            owner.set_base_currency(&currency, revision)?;
            Reply::Changed
        }
    })
}

const READ: &str = "base_currency_read";
const WRITE: &str = "base_currency_write";

#[derive(Debug, Clone, Copy)]
pub enum Intent {
    Retry,
    Ask,
    Confirm(bool),
}

#[derive(Default)]
pub struct Model {
    pub current: Remote<BaseCurrencyView>,
    /// The code typed for the change.
    pub entry: String,
    /// The C51 confirmation is open; true until Cancel has taken the focus.
    confirming: Option<bool>,
    pending: Option<RequestTag>,
    pub failure: Option<Failure>,
}

impl Model {
    /// A stale tag must change nothing.
    pub fn apply(&mut self, tag: RequestTag, result: Result<Reply, Failure>) {
        let wrong = Failure::BackendUnavailable;
        match tag.view {
            READ => {
                let result = result.and_then(|reply| match reply {
                    Reply::Read(current) => Ok(current),
                    _ => Err(wrong),
                });
                if self.current.accept(tag, result) && self.is_locked() {
                    self.entry.clear();
                    self.confirming = None;
                }
            }
            WRITE if self.pending == Some(tag) => {
                self.pending = None;
                self.apply_write(result);
            }
            _ => {}
        }
    }

    fn apply_write(&mut self, result: Result<Reply, Failure>) {
        match result {
            Ok(Reply::Changed) => {
                self.entry.clear();
                self.current.invalidate();
            }
            Ok(Reply::Read(_)) => self.failure = Some(Failure::BackendUnavailable),
            // Posted elsewhere since the read: the lock is read again.
            Err(Failure::Backend(BackendError::Rule(RuleViolation::BaseCurrencyLocked))) => {
                self.current.invalidate();
            }
            Err(failure) => {
                self.failure = Some(failure);
                // The entry is kept and the revision read again.
                if failure == Failure::Backend(BackendError::Conflict) {
                    self.current.invalidate();
                }
            }
        }
    }

    fn is_locked(&self) -> bool {
        self.current.value().is_some_and(|current| current.locked)
    }

    /// The settings or the posted records changed: they are read again.
    pub fn reload(&mut self) {
        self.current.invalidate();
    }

    /// A new epoch: what was read is dropped, what was typed stays.
    pub fn invalidate(&mut self) {
        self.reload();
        self.confirming = None;
        if self.pending.take().is_some() {
            self.failure = Some(Failure::BackendUnavailable);
        }
    }

    /// Typing the current currency changes nothing.
    pub fn is_dirty(&self) -> bool {
        let code = self.entry.trim().to_uppercase();
        let current = self.current.value().map(|current| &current.currency);
        !code.is_empty() && current != Some(&code)
    }

    pub fn is_saving(&self) -> bool {
        self.pending.is_some()
    }

    pub fn close(&mut self) {
        self.entry.clear();
        self.confirming = None;
        self.failure = None;
    }

    /// The code to change to, if it is another one than the current.
    fn wanted(&self) -> Option<String> {
        let current = self.current.value()?;
        let code = self.entry.trim().to_uppercase();
        let other = !code.is_empty() && code != current.currency;
        (other && !current.locked && self.pending.is_none()).then_some(code)
    }

    /// A change is only ever sent by the confirmation this opens.
    pub fn ask(&mut self) {
        if self.wanted().is_some() {
            self.confirming = Some(true);
        }
    }

    pub fn act(&mut self, intent: Intent, cx: &mut Context) {
        match intent {
            Intent::Retry => self.reload(),
            Intent::Ask => self.ask(),
            Intent::Confirm(accepted) => {
                self.confirming = None;
                if accepted
                    && let Some(currency) = self.wanted()
                    && let Some(current) = self.current.value()
                {
                    let revision = current.revision;
                    let tag = cx.tags.next(WRITE);
                    self.pending = Some(tag);
                    self.failure = None;
                    let request = Request::Set { currency, revision };
                    cx.send(Command::BaseCurrency(tag, request));
                }
            }
        }
    }

    pub fn show(&mut self, ui: &mut egui::Ui, cx: &mut Context) {
        if self.current.needs_load() {
            let tag = self.current.begin(cx.tags, READ);
            cx.send(Command::BaseCurrency(tag, Request::Read));
        }
        let texts = cx.texts;
        ui.strong(texts.tr("settings.base.title"));
        let mut intent = self.body(ui, texts);
        if let Some(focus) = &mut self.confirming {
            let code = self.entry.trim().to_uppercase();
            let change = texts.tr_args("settings.base.confirm_body", &[("currency", &code)]);
            let dialog = Confirmation {
                id: "base-currency",
                title: texts.tr("settings.base.confirm_title"),
                consequences: &[&change, texts.tr("settings.base.rule")],
                accept: texts.tr("settings.base.confirm_accept"),
                role: crate::widgets::button::ActionRole::Primary,
            };
            if let Some(accepted) = dialog::show(ui.ctx(), &dialog, focus, texts) {
                intent = Some(Intent::Confirm(accepted));
            }
        }
        if let Some(intent) = intent {
            self.act(intent, cx);
            ui.ctx().request_repaint();
        }
    }

    fn body(&mut self, ui: &mut egui::Ui, texts: &'static Catalog) -> Option<Intent> {
        if let Some(failure) = self.current.failure() {
            return state::error(ui, failure, texts).map(|_| Intent::Retry);
        }
        let Some(current) = self.current.value() else {
            ui.spinner();
            ui.label(texts.tr("shell.state.loading"));
            return None;
        };
        let label = texts.tr("settings.base.current");
        form::read_only(ui, label, &current.currency);
        if current.locked {
            let color = ui.visuals().warn_fg_color;
            let reason = texts.tr("rule.base_currency_locked");
            ui.colored_label(color, format!("⚠ {reason}"));
            return None;
        }
        ui.label(texts.tr("settings.base.rule"));
        let caption = ui.label(texts.tr("settings.base.new"));
        ui.add(crate::widgets::form::line(&mut self.entry))
            .labelled_by(caption.id);
        if let Some(failure) = self.failure {
            if failure == Failure::Backend(BackendError::Conflict) {
                let color = ui.visuals().error_fg_color;
                let text = texts.tr("settings.base.changed_elsewhere");
                ui.colored_label(color, format!("⚠ {text}"));
            } else {
                failed(ui, failure, texts);
            }
        }
        if self.pending.is_some() {
            ui.spinner();
            ui.label(texts.tr("shell.commit.saving"));
        }
        let change = egui::Button::new(texts.tr("settings.base.change"));
        let clicked = ui.add_enabled(self.wanted().is_some(), change).clicked();
        clicked.then_some(Intent::Ask)
    }
}

#[cfg(test)]
mod tests {
    use eframe::egui;
    use wl_backend_api::mock::MockBackend;
    use wl_backend_api::*;

    use super::{Model, handle};
    use crate::features::catalog::harness::{Frame, Screen};
    use crate::features::{Context, Feature};
    use crate::worker::Command;

    /// The base currency group on its own.
    #[derive(Default)]
    struct Section(Model);

    impl Feature for Section {
        fn show(&mut self, ui: &mut egui::Ui, cx: &mut Context) {
            self.0.show(ui, cx);
        }

        fn invalidate(&mut self) {
            self.0.invalidate();
        }
    }

    struct Desk {
        screen: Screen,
        section: Section,
        backend: MockBackend,
    }

    fn ok<T>(value: T) -> std::result::Result<T, BackendError> {
        Ok(value)
    }

    fn view(currency: &str, locked: bool, revision: i64) -> BaseCurrencyView {
        BaseCurrencyView {
            currency: currency.to_owned(),
            locked,
            revision,
        }
    }

    impl Desk {
        fn new(language: Language) -> Self {
            Self::reading_first(language, view("EUR", false, 4))
        }

        fn reading_first(language: Language, read: BaseCurrencyView) -> Self {
            let desk = Self {
                screen: Screen::new(language),
                section: Section::default(),
                backend: MockBackend::new(),
            };
            desk.reading(read);
            desk
        }

        fn reading(&self, read: BaseCurrencyView) {
            self.backend.queue("base_currency", ok(read));
        }

        fn sync(&mut self) -> Frame {
            loop {
                let frame = self.screen.settle(&mut self.section);
                let commands = std::mem::take(&mut self.screen.commands);
                if commands.is_empty() {
                    return frame;
                }
                for command in commands {
                    let Command::BaseCurrency(tag, request) = command else {
                        panic!("only base currency commands");
                    };
                    let reply = handle(&self.backend, request);
                    self.section.0.apply(tag, reply);
                }
            }
        }

        fn press(&mut self, context: &'static str) -> Frame {
            let name = self.screen.tr(context);
            self.sync();
            self.screen.press(&mut self.section, &name);
            self.sync()
        }

        fn ask(&mut self, currency: &str) {
            let name = self.screen.tr("settings.base.new");
            self.sync();
            self.screen.enter(&mut self.section, &name, currency);
            self.press("settings.base.change");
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
    }

    #[test]
    fn the_settings_overview_reads_the_base_currency_and_the_numbering() {
        let mut screen = Screen::new(Language::En);
        let mut settings = crate::features::settings::Model::default();
        screen.settle(&mut settings);
        let asked = |wanted: fn(&Command) -> bool| screen.commands.iter().any(wanted);
        assert!(asked(|c| matches!(c, Command::BaseCurrency(..))));
        assert!(asked(|c| matches!(c, Command::Numbering(..))));
    }

    #[test]
    fn a_change_is_confirmed_and_sent_at_the_revision_read() {
        let mut desk = Desk::new(Language::En);
        let frame = desk.sync();
        assert!(frame.shows("EUR"), "{:?}", frame.texts);
        assert!(desk.shows(&frame, "settings.base.rule"));
        desk.ask("usd");
        assert!(desk.asked("set_base_currency").is_empty());
        desk.backend.queue(
            "set_base_currency",
            ok(BaseCurrencyView {
                currency: "USD".to_owned(),
                locked: false,
                revision: 5,
            }),
        );
        desk.reading(view("USD", false, 5));
        let frame = desk.press("settings.base.confirm_accept");
        let sent = desk.asked("set_base_currency");
        assert_eq!(sent.len(), 1, "{sent:?}");
        for part in ["\"USD\"", "4"] {
            assert!(sent[0].contains(part), "{sent:?}");
        }
        assert!(frame.shows("USD"), "{:?}", frame.texts);
        assert!(!desk.section.0.is_dirty());
    }

    #[test]
    fn a_locked_base_currency_is_read_only_with_its_reason() {
        for language in [Language::It, Language::En] {
            let mut desk = Desk::new(language);
            desk.ask("USD");
            let locked = BackendError::Rule(RuleViolation::BaseCurrencyLocked);
            desk.backend
                .queue("set_base_currency", Err::<BaseCurrencyView, _>(locked));
            desk.reading(view("EUR", true, 4));
            let frame = desk.press("settings.base.confirm_accept");
            assert!(desk.shows(&frame, "rule.base_currency_locked"));
            assert!(frame.shows("EUR"), "{:?}", frame.texts);
            for gone in ["settings.base.new", "settings.base.change"] {
                assert!(!desk.shows(&frame, gone), "{gone}: {:?}", frame.texts);
            }
            assert!(!desk.section.0.is_dirty());
        }
    }

    fn assert_read_only(desk: &Desk, frame: &Frame) {
        assert!(desk.shows(frame, "rule.base_currency_locked"));
        assert!(frame.shows("EUR"), "{:?}", frame.texts);
        for gone in ["settings.base.new", "settings.base.change"] {
            assert!(!desk.shows(frame, gone), "{gone}: {:?}", frame.texts);
        }
    }

    #[test]
    fn ec_40_a_base_currency_read_as_locked_is_read_only_from_the_start() {
        for language in [Language::It, Language::En] {
            let mut desk = Desk::reading_first(language, view("EUR", true, 4));

            let frame = desk.sync();

            assert_read_only(&desk, &frame);
            assert!(desk.asked("set_base_currency").is_empty());
        }
    }

    #[test]
    fn a_lock_found_by_a_new_read_drops_the_typed_code() {
        let mut desk = Desk::new(Language::En);
        let caption = desk.screen.tr("settings.base.new");
        desk.sync();
        desk.screen.enter(&mut desk.section, &caption, "USD");
        desk.reading(view("EUR", true, 4));

        desk.section.0.reload();
        let frame = desk.sync();

        assert_read_only(&desk, &frame);
        assert!(!desk.section.0.is_dirty());
    }
}
