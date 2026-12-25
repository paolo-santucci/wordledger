//! The preferences of V31 (C55). One [Choice] per preference, so that the page
//! and the top of the startup pages show the same state: a choice is sent to
//! the preference store and applies only once it is stored. The Preferences
//! page offers the theme and the interface language; the regional number and
//! date format and the read-only time zone stay in Settings (FR-33, FR-38).
// <!-- CANON GAP: C20 and V31 show the OS time zone, but M6 has no local
// time-zone source without a new dependency (OQ-24); the zone is the TZ
// variable when set, and otherwise the statement that the OS zone is used. -->
// <!-- CANON GAP: V31 names "Done" as the primary action, but choices here
// apply on acknowledgment and the spec gives the page Back only. -->

use eframe::egui;
use wl_backend_api::{FormatRegion, Language, ThemeMode};

use super::model::{Intent, context_of};
use crate::features::Context;
use crate::i18n::Catalog;
use crate::messages::Failure;
use crate::widgets::{form, metrics};
use crate::worker::Command;

/// The closed set of regional formats, each with the message that names it.
pub const REGIONS: [(FormatRegion, &str); 3] = [
    (FormatRegion::It, "settings.region.it"),
    (FormatRegion::EnGb, "settings.region.en_gb"),
    (FormatRegion::EnUs, "settings.region.en_us"),
];

const THEMES: [(ThemeMode, &str); 3] = [
    (ThemeMode::System, "settings.preferences.theme.system"),
    (ThemeMode::Light, "settings.preferences.theme.light"),
    (ThemeMode::Dark, "settings.preferences.theme.dark"),
];

/// The one list of interface languages, each named in itself. Adding a
/// language to the interface is one more row here (plus its catalog).
pub(crate) const LANGUAGES: [(Language, &str); 2] = [
    (Language::It, "app.language.italian"),
    (Language::En, "app.language.english"),
];

/// C18: the minimum width of a finite choice.
const CHOICE_WIDTH: f32 = 144.0;
/// C55: the widest a settings group is, and the lowest a row is.
const GROUP_WIDTH: f32 = 900.0;
const ROW_HEIGHT: f32 = 56.0;

/// One stored preference: what is in force, what was asked of the store and not
/// yet answered, and why the last write failed.
#[derive(Debug, Default)]
pub struct Choice<T> {
    pub current: T,
    pub pending: Option<T>,
    pub failure: Option<Failure>,
}

impl<T: Copy + PartialEq> Choice<T> {
    /// What a control shows: the value asked for until the store answers.
    pub fn shown(&self) -> T {
        self.pending.unwrap_or(self.current)
    }

    pub fn is_pending(&self) -> bool {
        self.pending.is_some()
    }

    /// Whether `value` is now to be written: one write is in flight at a time.
    pub fn select(&mut self, value: T) -> bool {
        if self.is_pending() || value == self.current {
            return false;
        }
        self.pending = Some(value);
        self.failure = None;
        true
    }

    /// The answer of the store; whether `value` is now in force. An answer to
    /// a value that is no longer awaited changes nothing.
    pub fn answer(&mut self, value: T, stored: Result<(), Failure>) -> bool {
        if self.pending != Some(value) {
            return false;
        }
        self.pending = None;
        match stored {
            Ok(()) => self.current = value,
            Err(failure) => self.failure = Some(failure),
        }
        stored.is_ok()
    }

    /// The replaced worker will never answer.
    pub fn invalidate(&mut self) {
        self.pending = None;
    }
}

#[derive(Default)]
pub struct Preferences {
    pub language: Choice<Language>,
    pub theme: Choice<ThemeMode>,
    pub region: Choice<FormatRegion>,
}

impl Preferences {
    /// The stored region, as read at start.
    pub fn loaded(&mut self, region: FormatRegion) {
        self.region.current = region;
    }

    pub fn region(&self) -> FormatRegion {
        self.region.current
    }

    /// The answer of the preference store to a choice of region.
    pub fn apply(&mut self, region: FormatRegion, result: Result<(), Failure>) {
        self.region.answer(region, result);
    }

    pub fn invalidate(&mut self) {
        self.language.invalidate();
        self.theme.invalidate();
        self.region.invalidate();
    }

    /// The regional group of the Settings page.
    pub fn show_formats(&mut self, ui: &mut egui::Ui, cx: &mut Context) {
        let texts = cx.texts;
        ui.strong(texts.tr("settings.preferences.title"));
        ui.label(texts.tr("settings.preferences.explanation"));
        ui.weak(texts.tr("settings.preferences.language_place"));
        let current = self.region();
        let mut choice = current;
        let label = ui.label(texts.tr("settings.region.label"));
        let shown = texts.tr(context_of(&REGIONS, Some(current)));
        ui.add_enabled_ui(!self.region.is_pending(), |ui| {
            let combo = egui::ComboBox::from_id_salt("settings-format-region")
                .selected_text(shown)
                .width(CHOICE_WIDTH)
                .show_ui(ui, |ui| {
                    for (region, context) in REGIONS {
                        ui.selectable_value(&mut choice, region, texts.tr(context));
                    }
                });
            combo.response.labelled_by(label.id);
        });
        ui.add_space(metrics::FIELD_GAP);
        let zone = time_zone().unwrap_or_else(|| texts.tr("settings.timezone.system").to_owned());
        form::read_only(ui, texts.tr("settings.timezone.label"), &zone);
        ui.weak(texts.tr("settings.preferences.client_note"));
        show_failure(ui, "settings.region.failed", self.region.failure, texts);
        if self.region.select(choice) {
            cx.send(Command::SetFormatRegion(choice));
            ui.ctx().request_repaint();
        }
    }

    /// The Preferences page: Back, the theme and the interface language.
    pub fn show_page(
        &mut self,
        ui: &mut egui::Ui,
        focus_back: bool,
        cx: &mut Context,
    ) -> Option<Intent> {
        let texts = cx.texts;
        let back = ui.button(texts.tr("action.back"));
        if focus_back {
            back.request_focus();
        }
        ui.add_space(metrics::SECTION_GAP);
        ui.strong(texts.tr("settings.preferences.open"));
        // The page keeps the full width; only the group stops at its maximum.
        ui.set_min_width(ui.available_width());
        ui.scope(|ui| {
            ui.set_max_width(ui.available_width().min(GROUP_WIDTH));
            self.rows(ui, cx);
        });
        back.clicked().then_some(Intent::ClosePreferences)
    }

    fn rows(&mut self, ui: &mut egui::Ui, cx: &mut Context) {
        let texts = cx.texts;
        let theme = choice_row(ui, &THEME_ROW, &self.theme, &THEMES, texts);
        if self.theme.select(theme) {
            cx.send(Command::SetTheme(theme));
            ui.ctx().request_repaint();
        }
        let language = choice_row(ui, &LANGUAGE_ROW, &self.language, &LANGUAGES, texts);
        if self.language.select(language) {
            cx.send(Command::SetLanguage(language));
            ui.ctx().request_repaint();
        }
    }
}

/// The messages of one row of the page; `key` is also its id.
struct RowText {
    key: &'static str,
    label: &'static str,
    explanation: &'static str,
    failed: &'static str,
}

const THEME_ROW: RowText = RowText {
    key: "theme",
    label: "settings.preferences.theme",
    explanation: "settings.preferences.theme.explanation",
    failed: "settings.preferences.failed",
};

const LANGUAGE_ROW: RowText = RowText {
    key: "language",
    label: "settings.preferences.language",
    explanation: "settings.preferences.language.explanation",
    failed: "settings.language.failed",
};

/// C55: label and explanation on the left, the C18 choice on the right, the
/// failure of the last write under them and a divider. Returns the value asked
/// for, which is the shown one while nothing is chosen.
fn choice_row<T: Copy + PartialEq>(
    ui: &mut egui::Ui,
    text: &RowText,
    choice: &Choice<T>,
    options: &[(T, &'static str)],
    texts: &'static Catalog,
) -> T {
    let mut chosen = choice.shown();
    let id = ("settings", "preferences", text.key);
    ui.horizontal(|ui| {
        ui.set_min_height(ROW_HEIGHT);
        let spacing = ui.spacing().item_spacing.x;
        let text_width = (ui.available_width() - CHOICE_WIDTH - spacing).max(0.0);
        let label = ui.vertical(|ui| {
            ui.set_width(text_width);
            let label = ui.label(texts.tr(text.label));
            ui.weak(texts.tr(text.explanation));
            label.id
        });
        chosen = combo(ui, id, choice, options, label.inner, texts);
    });
    show_failure(ui, text.failed, choice.failure, texts);
    ui.separator();
    chosen
}

/// C18: the interface language as a combo box, shared by the Preferences row
/// and the top of the startup, recovery and overlay pages. Disabled while a
/// write is pending; returns the value asked for (the shown one when nothing
/// is chosen). The caller calls `choice.select(..)` and sends
/// `Command::SetLanguage`.
pub(crate) fn language_combo(
    ui: &mut egui::Ui,
    salt: impl std::hash::Hash,
    choice: &Choice<Language>,
    label: egui::Id,
    texts: &'static Catalog,
) -> Language {
    combo(ui, salt, choice, &LANGUAGES, label, texts)
}

/// C18: a finite choice with a stable salt and typed values, labelled by the
/// visible label `label`, disabled while a write is pending.
fn combo<T: Copy + PartialEq>(
    ui: &mut egui::Ui,
    salt: impl std::hash::Hash,
    choice: &Choice<T>,
    options: &[(T, &'static str)],
    label: egui::Id,
    texts: &'static Catalog,
) -> T {
    let mut chosen = choice.shown();
    ui.add_enabled_ui(!choice.is_pending(), |ui| {
        let shown = texts.tr(context_of(options, Some(chosen)));
        let combo = egui::ComboBox::from_id_salt(salt)
            .selected_text(shown)
            .width(CHOICE_WIDTH)
            .show_ui(ui, |ui| {
                for &(value, context) in options {
                    let option = ui.selectable_value(&mut chosen, value, texts.tr(context));
                    // A choice by keyboard closes the menu too.
                    if option.clicked() {
                        ui.close();
                    }
                }
            });
        combo.response.labelled_by(label);
    });
    chosen
}

/// Why the last write of a preference was refused, under its control.
pub(crate) fn show_failure(
    ui: &mut egui::Ui,
    context: &'static str,
    failure: Option<Failure>,
    texts: &'static Catalog,
) {
    let Some(failure) = failure else {
        return;
    };
    let color = ui.visuals().error_fg_color;
    let text = texts.tr(context);
    ui.colored_label(color, format!("⚠ {text} {}", failure.message(texts)));
}

/// The zone the OS announces to the process, when it does.
fn time_zone() -> Option<String> {
    std::env::var("TZ").ok().filter(|zone| !zone.is_empty())
}
