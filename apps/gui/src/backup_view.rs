//! Draws the backup screens: the action bar first in Tab order with the safe
//! default focused, then status, destinations, encryption and schedule.

use eframe::egui;
use wl_backend_api::DestinationKind;

use crate::backup::{Action, BackupState, Method, Step};
use crate::backup_model::{BackupModel, DestinationRow, EncryptionChoice, kind_context, refusal};
use crate::i18n::Catalog;
use crate::widgets::button::{self, ActionRole};
use crate::widgets::scroll;

const ACTION_HEIGHT: f32 = 36.0;
const SECTION_GAP: f32 = 16.0;
const SECTION_SIZE: f32 = 17.0;
const INTERVAL_CHOICES: [u16; 6] = [1, 6, 12, 24, 48, 168];

/// What every part of the screen draws with.
struct Screen<'a> {
    model: &'a BackupModel,
    texts: &'static Catalog,
    chosen: Option<Action>,
}

impl Screen<'_> {
    /// A button of at least the canon height; records `action` when used.
    fn button(
        &mut self,
        ui: &mut egui::Ui,
        context: &'static str,
        enabled: bool,
        action: Action,
    ) -> egui::Response {
        let button =
            egui::Button::new(self.texts.tr(context)).min_size(egui::vec2(0.0, ACTION_HEIGHT));
        let response = ui.add_enabled(enabled, button);
        if response.clicked() {
            self.chosen = Some(action);
        }
        response
    }

    /// Like `button`, in the C12 destructive role: for what removes something.
    fn destructive(
        &mut self,
        ui: &mut egui::Ui,
        context: &'static str,
        enabled: bool,
        action: Action,
    ) -> egui::Response {
        // The role button takes its height from the spacing, which is put back.
        let height = ui.spacing().interact_size.y;
        ui.spacing_mut().interact_size.y = height.max(ACTION_HEIGHT);
        let label = self.texts.tr(context);
        let response = button::add(ui, ActionRole::Destructive, enabled, label);
        ui.spacing_mut().interact_size.y = height;
        if response.clicked() {
            self.chosen = Some(action);
        }
        response
    }

    fn section(&self, ui: &mut egui::Ui, context: &'static str) {
        ui.add_space(SECTION_GAP);
        let title = egui::RichText::new(self.texts.tr(context)).size(SECTION_SIZE);
        ui.heading(title);
    }

    /// A labelled text field; `focus` moves to it after a refusal.
    fn field(&self, ui: &mut egui::Ui, context: &'static str, value: &mut String, focus: bool) {
        let label = ui.label(self.texts.tr(context));
        let field = egui::TextEdit::singleline(value).desired_width(f32::INFINITY);
        let response = ui.add(field).labelled_by(label.id);
        if focus {
            response.request_focus();
        }
    }

    fn refusal(&self, ui: &mut egui::Ui, state: &BackupState, step: Step) {
        if let Some((message, reason)) = refusal(state, step, self.texts) {
            let color = ui.visuals().error_fg_color;
            ui.colored_label(color, message);
            if let Some(reason) = reason {
                ui.colored_label(color, reason);
            }
        }
    }
}

/// The persistent warning, with a way to the backup screens when `link`.
pub fn show_banner(ui: &mut egui::Ui, message: &str, texts: &'static Catalog, link: bool) -> bool {
    // CANON GAP: the app has no colour roles yet; egui's warning colour stands
    // in for `warning` and `warning_bg`.
    let color = ui.visuals().warn_fg_color;
    let mut open = false;
    egui::Frame::group(ui.style())
        .stroke(egui::Stroke::new(1.0_f32, color))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.colored_label(color, format!("⚠ {message}"));
            if link {
                open = ui.button(texts.tr("backup.banner.open")).clicked();
            }
        });
    open
}

/// `entered` focuses the safe default of the action bar.
pub fn show(
    ui: &mut egui::Ui,
    model: &BackupModel,
    state: &mut BackupState,
    texts: &'static Catalog,
    entered: bool,
) -> Option<Action> {
    let mut screen = Screen {
        model,
        texts,
        chosen: None,
    };
    egui::TopBottomPanel::bottom("backup-actions").show_inside(ui, |ui| {
        screen.action_bar(ui, state, entered && !state.confirming_plaintext());
    });
    let area = egui::ScrollArea::vertical().auto_shrink(false);
    scroll::show(ui, area, |ui| screen.content(ui, state));
    screen.chosen
}

impl Screen<'_> {
    /// The first button added is the safe default: first in Tab order and
    /// rightmost on screen.
    fn action_bar(&mut self, ui: &mut egui::Ui, state: &BackupState, focus: bool) {
        let layout = egui::Layout::right_to_left(egui::Align::Min).with_main_wrap(true);
        let size = egui::vec2(ui.available_width(), ACTION_HEIGHT);
        ui.allocate_ui_with_layout(size, layout, |ui| {
            let first = if self.model.stage.is_some() {
                self.button(ui, "backup.action.cancel", true, Action::CancelRun)
            } else if self.model.setup {
                let later =
                    self.button(ui, "backup.action.later", !state.busy(), Action::SetUpLater);
                let ready = state.can_add_destination();
                self.button(ui, "backup.action.configure", ready, Action::AddDestination);
                later
            } else {
                let ready =
                    state.current().is_some() && self.model.run_blocked.is_none() && !state.busy();
                self.button(ui, "backup.action.run", ready, Action::RunNow)
            };
            if focus {
                first.request_focus();
                // One extra frame so the focus ring is visible without idling.
                ui.ctx().request_repaint();
            }
        });
    }

    fn content(&mut self, ui: &mut egui::Ui, state: &mut BackupState) {
        let title = if self.model.setup {
            "backup.setup.heading"
        } else {
            "backup.heading"
        };
        ui.heading(self.texts.tr(title));
        // FR-20: true whatever the backend answers, so it precedes every state.
        ui.label(egui::RichText::new(self.texts.tr("policy.limitation")).small());
        if self.model.loading {
            ui.label(self.texts.tr("backup.loading"));
            return;
        }
        if let Some(reason) = self.model.unavailable {
            ui.colored_label(ui.visuals().error_fg_color, reason);
            self.button(ui, "action.retry", true, Action::Reload);
            return;
        }
        self.progress(ui);
        self.status(ui);
        self.destinations(ui, state);
        self.destination_form(ui, state);
        self.encryption(ui, state);
        self.schedule(ui, state);
    }

    fn progress(&self, ui: &mut egui::Ui) {
        if let Some(stage) = &self.model.stage {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label(stage);
            });
        }
        if let Some(outcome) = self.model.outcome {
            ui.label(outcome);
        }
        if let Some(reason) = self.model.run_blocked {
            ui.label(reason);
        }
    }

    fn status(&self, ui: &mut egui::Ui) {
        for (label, value) in &self.model.readouts {
            let label = ui.label(egui::RichText::new(*label).small());
            ui.label(value).labelled_by(label.id);
        }
    }

    fn destinations(&mut self, ui: &mut egui::Ui, state: &BackupState) {
        self.section(ui, "backup.destinations.heading");
        let model = self.model;
        if model.destinations.is_empty() {
            ui.label(self.texts.tr("backup.destinations.none"));
        }
        for row in &model.destinations {
            self.destination(ui, row, !state.busy());
        }
        self.refusal(ui, state, Step::Removal);
    }

    /// The canon C59 row.
    fn destination(&mut self, ui: &mut egui::Ui, row: &DestinationRow, idle: bool) {
        ui.group(|ui| {
            ui.set_width(ui.available_width());
            ui.strong(&row.name);
            ui.add(egui::Label::new(&row.path).wrap());
            for line in &row.lines {
                ui.label(line);
            }
            ui.horizontal_wrapped(|ui| {
                if row.retry {
                    self.button(ui, "action.retry", true, Action::Retry);
                }
                let remove = Action::Remove(row.id, row.revision);
                self.destructive(ui, "backup.action.remove", idle, remove);
            });
        });
    }

    fn destination_form(&mut self, ui: &mut egui::Ui, state: &mut BackupState) {
        self.section(ui, "backup.destination.heading");
        let focus = state.take_problem_focus(Step::Destination);
        let form = &mut state.form;
        self.field(ui, "backup.destination.name", &mut form.label, false);
        // CANON GAP: V124/V85 assume a folder chooser; M2 takes a typed path.
        self.field(ui, "backup.destination.folder", &mut form.path, focus);
        ui.horizontal_wrapped(|ui| {
            for kind in [
                DestinationKind::Local,
                DestinationKind::External,
                DestinationKind::Synced,
            ] {
                ui.radio_value(&mut form.kind, kind, self.texts.tr(kind_context(kind)));
            }
        });
        let separate = self.texts.tr("backup.destination.separate");
        ui.checkbox(&mut form.separate_storage, separate);
        self.refusal(ui, state, Step::Destination);
        // During onboarding this button is in the action bar.
        if !self.model.setup {
            let ready = state.can_add_destination();
            self.button(ui, "backup.action.configure", ready, Action::AddDestination);
        }
    }

    fn encryption(&mut self, ui: &mut egui::Ui, state: &mut BackupState) {
        self.section(ui, "backup.encryption.heading");
        ui.label(self.texts.tr("backup.encryption.custody"));
        ui.horizontal_wrapped(|ui| {
            let method = &mut state.form.method;
            let new = self.texts.tr("backup.method.new_identity");
            ui.radio_value(method, Method::NewIdentity, new);
            let existing = self.texts.tr("backup.method.public_key");
            ui.radio_value(method, Method::PublicKey, existing);
        });
        match state.form.method {
            Method::NewIdentity => self.new_identity(ui, state),
            Method::PublicKey => self.public_key(ui, state),
        }
        if state.identity_created && self.model.encryption == EncryptionChoice::Recipient {
            let stored = self.texts.tr("backup.identity.stored");
            ui.checkbox(&mut state.form.stored_separately, stored);
        }
        if self.model.encryption != EncryptionChoice::Plaintext {
            let idle = !state.busy();
            self.button(
                ui,
                "backup.action.encryption_off",
                idle,
                Action::TurnEncryptionOff,
            );
        }
        self.refusal(ui, state, Step::Encryption);
    }

    fn new_identity(&mut self, ui: &mut egui::Ui, state: &mut BackupState) {
        let focus = state.take_problem_focus(Step::Identity);
        let path = &mut state.form.identity_path;
        self.field(ui, "backup.identity.location", path, focus);
        let ready = !state.busy() && !state.form.identity_path.is_empty();
        self.button(
            ui,
            "backup.action.create_identity",
            ready,
            Action::CreateIdentity,
        );
        self.refusal(ui, state, Step::Identity);
    }

    fn public_key(&mut self, ui: &mut egui::Ui, state: &mut BackupState) {
        let focus = state.take_problem_focus(Step::PublicKey);
        let key = &mut state.form.public_key;
        self.field(ui, "backup.public_key.label", key, focus);
        let ready = !state.busy() && !state.form.public_key.trim().is_empty();
        self.button(
            ui,
            "backup.action.use_public_key",
            ready,
            Action::UsePublicKey,
        );
        self.refusal(ui, state, Step::PublicKey);
    }

    fn schedule(&mut self, ui: &mut egui::Ui, state: &BackupState) {
        self.section(ui, "backup.row.schedule");
        let current = self.model.interval_hours;
        let every = |hours: u16| {
            let n = hours.to_string();
            self.texts
                .tr_plural("backup.schedule.every", u64::from(hours), &[("n", &n)])
        };
        let mut wanted = current;
        ui.add_enabled_ui(!state.busy(), |ui| {
            egui::ComboBox::from_id_salt("backup-interval")
                .selected_text(every(current))
                .show_ui(ui, |ui| {
                    for hours in INTERVAL_CHOICES {
                        ui.selectable_value(&mut wanted, hours, every(hours));
                    }
                });
        });
        if wanted != current {
            self.chosen = Some(Action::Schedule(wanted));
        }
        self.refusal(ui, state, Step::Schedule);
    }
}

/// The destination and encryption parts alone, reached from a blocked upgrade
/// (canon V126 to V124). Nothing here runs a backup. `true` goes back.
pub fn show_destination_choice(
    ui: &mut egui::Ui,
    mut model: BackupModel,
    state: &mut BackupState,
    texts: &'static Catalog,
    entered: bool,
) -> (bool, Option<Action>) {
    let back = egui::Button::new(texts.tr("action.back"));
    let back = ui.add(back.min_size(egui::vec2(0.0, ACTION_HEIGHT)));
    if entered {
        back.request_focus();
    }
    // The form carries its own button here: there is no setup action bar.
    model.setup = false;
    for row in &mut model.destinations {
        row.retry = false;
    }
    let mut screen = Screen {
        model: &model,
        texts,
        chosen: None,
    };
    let area = egui::ScrollArea::vertical().auto_shrink(false);
    scroll::show(ui, area, |ui| {
        if let Some(failure) = model.unavailable {
            ui.label(failure);
            screen.button(ui, "action.retry", true, Action::Reload);
            return;
        }
        screen.destinations(ui, state);
        screen.destination_form(ui, state);
        screen.encryption(ui, state);
    });
    (back.clicked(), screen.chosen)
}

/// The warning before backups are written unencrypted (C51): the safe button is
/// focused first and Enter never accepts.
pub fn confirm_plaintext(
    ctx: &egui::Context,
    state: &mut BackupState,
    texts: &'static Catalog,
) -> Option<Action> {
    if !state.confirming_plaintext() {
        return None;
    }
    let focus = state.take_warning_focus();
    let modal = egui::Modal::new(egui::Id::new("plaintext-confirmation")).show(ctx, |ui| {
        ui.strong(texts.tr("backup.plaintext.title"));
        ui.label(texts.tr("backup.plaintext.warning"));
        let mut chosen = None;
        ui.horizontal(|ui| {
            let keep = ui.button(texts.tr("backup.plaintext.keep"));
            if focus {
                keep.request_focus();
            }
            let accept = ui.button(texts.tr("backup.plaintext.accept"));
            let by_enter = ui.input(|input| input.key_pressed(egui::Key::Enter));
            if keep.clicked() {
                chosen = Some(Action::KeepEncryption);
            } else if accept.clicked() && !by_enter {
                chosen = Some(Action::AcceptPlaintext);
            }
        });
        chosen
    });
    if focus {
        ctx.request_repaint();
    }
    modal
        .inner
        .or_else(|| modal.should_close().then_some(Action::KeepEncryption))
}

/// The backup screens in the whole window (FR-46, NFR-02).
#[cfg(test)]
mod layout {
    use wl_backend_api::{CopyFailure, CopyStatus, Language};

    use crate::acceptance_tests::Window;
    use crate::backup::BackupEvent;
    use crate::backup::tests::configured;
    use crate::layout_tests::Size;
    use crate::shell::Route;
    use crate::startup::tests::{LEGACY, loaded};
    use crate::startup::{Action, Completion};
    use crate::startup_view::layout::{assert_inside, assert_scene_is_clean, windows};
    use crate::worker::Event;

    fn overview(window: &mut Window) {
        let mut overview = configured(CopyStatus::Failed(CopyFailure::Io));
        overview.destinations[0].path_display =
            format!("/synthetic/{}", "cartella-molto-lunga/".repeat(8));
        let event = Event::Backup(BackupEvent::Overview(Ok(Box::new(overview))));
        window.events.send(event).expect("the window listens");
        window.settle();
    }

    /// The destination choice of a blocked upgrade, over a failed copy.
    fn choosing(language: Language, scale: f32, size: Size) -> Window {
        let mut window = Window::open(language, scale, size);
        let mut startup = loaded(LEGACY);
        assert!(startup.begin(Action::Upgrade).is_some());
        let completion = Completion {
            status: Ok(crate::startup::tests::status(LEGACY)),
            error: Some(wl_backend_api::BackendError::PreOperationBackupFailed.into()),
        };
        startup.completed(startup.generation(), completion);
        window.app.startup = startup;
        window.settle();
        window.press("action.choose_destination");
        overview(&mut window);
        window
    }

    #[test]
    fn the_backup_scene_has_no_layout_violation() {
        assert_scene_is_clean(Route::Protection, "backup");
        assert_scene_is_clean(Route::Protection, "protection");
    }

    #[test]
    fn every_backup_action_is_inside_the_window() {
        for (language, scale, size) in windows() {
            let mut window = choosing(language, scale, size);
            assert_inside(&mut window, &["action.back"], false, "destination choice");

            let mut window = Window::open(language, scale, size);
            window.show(Route::Protection);
            overview(&mut window);
            let actions = ["backup.action.run", "action.restore_backup"];
            assert_inside(&mut window, &actions, false, "protection");

            window.press("backup.action.encryption_off");
            let actions = ["backup.plaintext.keep", "backup.plaintext.accept"];
            assert_inside(&mut window, &actions, true, "plaintext confirmation");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::backup::tests::{configured, loaded, overview};
    use crate::i18n::catalog;
    use wl_backend_api::{
        BackupHealth, CopyFailure, CopyStatus, DestinationId, Language, RecordId,
    };

    fn frame(
        ctx: &egui::Context,
        state: &mut BackupState,
        key: Option<egui::Key>,
        entered: bool,
    ) -> Option<Action> {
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
                egui::vec2(1040.0, 2400.0),
            )),
            events,
            ..Default::default()
        };
        let texts = catalog(Language::En);
        let model = crate::backup_model::model(state, texts);
        let mut chosen = None;
        let _ = ctx.run(input, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                chosen = show(ui, &model, state, texts, entered);
            });
            chosen = chosen.or(confirm_plaintext(ctx, state, texts));
        });
        chosen
    }

    /// What `activate` triggers after each number of Tab presses from the
    /// initial focus, without duplicates and in Tab order.
    fn reachable(state: impl Fn() -> BackupState, activate: egui::Key) -> Vec<Action> {
        let mut found = Vec::new();
        for tabs in 0..40 {
            let ctx = egui::Context::default();
            let mut state = state();
            frame(&ctx, &mut state, None, true);
            frame(&ctx, &mut state, None, false);
            for _ in 0..tabs {
                frame(&ctx, &mut state, Some(egui::Key::Tab), false);
                frame(&ctx, &mut state, None, false);
            }
            if let Some(action) = frame(&ctx, &mut state, Some(activate), false)
                && !found.contains(&action)
            {
                found.push(action);
            }
        }
        found
    }

    fn setup(method: Method) -> impl Fn() -> BackupState {
        move || {
            let mut state = loaded(overview(BackupHealth::NotConfigured));
            state.form.label = "Drive".to_owned();
            state.form.path = "/synthetic/drive".to_owned();
            state.form.separate_storage = true;
            state.form.method = method;
            state.form.identity_path = "/synthetic/identity.txt".to_owned();
            state.form.public_key = "age1synthetic".to_owned();
            state
        }
    }

    #[test]
    fn removing_a_destination_is_destructive_and_adding_one_is_not() {
        use crate::widgets::grid::view_bar::role_probe::{
            THEMES, assert_destructive, assert_not_destructive, drawn,
        };
        let texts = catalog(Language::En);
        for dark in THEMES {
            let mut state = loaded(configured(CopyStatus::Failed(CopyFailure::Io)));
            let model = crate::backup_model::model(&state, texts);
            let shapes = drawn(dark, |ui| {
                show(ui, &model, &mut state, texts, false);
            });
            assert_destructive(&shapes, dark, texts.tr("backup.action.remove"));
            assert_not_destructive(&shapes, dark, texts.tr("backup.action.configure"));
        }
    }

    #[test]
    fn every_setup_action_is_reachable_by_keyboard_with_set_up_later_first() {
        let found = reachable(setup(Method::NewIdentity), egui::Key::Space);
        assert_eq!(found.first(), Some(&Action::SetUpLater));
        for action in [
            Action::AddDestination,
            Action::CreateIdentity,
            Action::TurnEncryptionOff,
        ] {
            assert!(found.contains(&action), "{action:?} not in {found:?}");
        }
        let found = reachable(setup(Method::PublicKey), egui::Key::Space);
        assert!(found.contains(&Action::UsePublicKey), "{found:?}");
    }

    #[test]
    fn choosing_a_destination_from_a_blocked_upgrade_never_runs_a_backup() {
        let mut found = Vec::new();
        for tabs in 0..40 {
            let ctx = egui::Context::default();
            let mut state = loaded(configured(CopyStatus::Failed(CopyFailure::Io)));
            state.form.label = "Drive".to_owned();
            state.form.path = "/synthetic/drive".to_owned();
            state.form.separate_storage = true;
            let mut press = |key: Option<egui::Key>, entered: bool| {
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
                        egui::vec2(1040.0, 2400.0),
                    )),
                    events,
                    ..Default::default()
                };
                let texts = catalog(Language::En);
                let mut chosen = (false, None);
                let _ = ctx.run(input, |ctx| {
                    egui::CentralPanel::default().show(ctx, |ui| {
                        let model = crate::backup_model::model(&state, texts);
                        chosen = show_destination_choice(ui, model, &mut state, texts, entered);
                    });
                });
                chosen
            };
            press(None, true);
            press(None, false);
            for _ in 0..tabs {
                press(Some(egui::Key::Tab), false);
                press(None, false);
            }
            let chosen = press(Some(egui::Key::Space), false);
            if chosen != (false, None) && !found.contains(&chosen) {
                found.push(chosen);
            }
        }
        assert_eq!(found.first(), Some(&(true, None)), "back is the default");
        assert!(found.contains(&(false, Some(Action::AddDestination))));
        for (_, action) in found {
            assert!(!matches!(action, Some(Action::RunNow | Action::Retry)));
        }
    }

    fn painted_text(shape: &egui::Shape, found: &mut Vec<String>) {
        match shape {
            egui::Shape::Text(text) => found.push(text.galley.text().to_owned()),
            egui::Shape::Vec(shapes) => shapes.iter().for_each(|s| painted_text(s, found)),
            _ => {}
        }
    }

    /// Every text the data protection view paints for `state`.
    fn painted(state: &mut BackupState, language: Language) -> Vec<String> {
        let ctx = egui::Context::default();
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(1040.0, 2400.0),
            )),
            ..Default::default()
        };
        let texts = catalog(language);
        let model = crate::backup_model::model(state, texts);
        let output = ctx.run(input, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                show(ui, &model, state, texts, false);
            });
        });
        let mut found = Vec::new();
        for clipped in &output.shapes {
            painted_text(&clipped.shape, &mut found);
        }
        found
    }

    #[test]
    fn the_same_user_limitation_is_stated_in_every_state_and_language() {
        let unavailable = || {
            let mut state = BackupState::default();
            let failure = crate::messages::Failure::BackendUnavailable;
            state.apply(crate::backup::BackupEvent::Overview(Err(failure)));
            state
        };
        for language in [Language::It, Language::En] {
            let limitation = catalog(language).tr("policy.limitation");
            for mut state in [
                loaded(configured(CopyStatus::LocallyVerified)),
                loaded(overview(BackupHealth::NotConfigured)),
                BackupState::default(),
                unavailable(),
            ] {
                let texts = painted(&mut state, language);
                assert!(
                    texts.iter().any(|text| text == limitation),
                    "{language:?}: no limitation in {texts:?}"
                );
            }
        }
    }

    #[test]
    fn every_protection_action_is_reachable_by_keyboard() {
        let id = DestinationId(RecordId::from_bytes([1; 16]));
        let state = || loaded(configured(CopyStatus::Failed(CopyFailure::Io)));
        let found = reachable(state, egui::Key::Space);
        assert_eq!(found.first(), Some(&Action::RunNow));
        for action in [
            Action::Retry,
            Action::Remove(id, 4),
            Action::TurnEncryptionOff,
        ] {
            assert!(found.contains(&action), "{action:?} not in {found:?}");
        }
    }

    #[test]
    fn an_unreadable_status_offers_only_a_retry() {
        let state = || {
            let mut state = BackupState::default();
            let failure = crate::messages::Failure::BackendUnavailable;
            state.apply(crate::backup::BackupEvent::Overview(Err(failure)));
            state
        };
        assert_eq!(reachable(state, egui::Key::Space), [Action::Reload]);
    }

    #[test]
    fn a_running_backup_offers_cancel() {
        let state = || {
            let mut state = loaded(configured(CopyStatus::Pending));
            state.act(Action::RunNow);
            state
        };
        let found = reachable(state, egui::Key::Space);
        assert_eq!(found.first(), Some(&Action::CancelRun));
    }

    #[test]
    fn the_plaintext_warning_defaults_to_cancel_and_enter_never_accepts() {
        let state = || {
            let mut state = loaded(overview(BackupHealth::NotConfigured));
            state.act(Action::TurnEncryptionOff);
            state
        };
        assert_eq!(
            reachable(state, egui::Key::Space),
            [Action::KeepEncryption, Action::AcceptPlaintext]
        );
        assert_eq!(reachable(state, egui::Key::Enter), [Action::KeepEncryption]);
    }
}
