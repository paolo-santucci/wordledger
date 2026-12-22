//! Draws the restore screen (canon V70): the action bar first in Tab order with
//! Cancel focused, then the fields or the review. Enter never activates.

use eframe::egui;
use wl_backend_api::{
    ActivationReport, BackendError, PreOperationBackup, RecordCounts, StagedRestore,
};

use crate::i18n::Catalog;
use crate::messages::Failure;
use crate::restore::{Action, Phase, RestoreState};
use crate::view_model::stage_text;
use crate::widgets::scroll;

const ACTION_HEIGHT: f32 = 36.0;
const SECTION_GAP: f32 = 16.0;
const TITLE_SIZE: f32 = 24.0;
const STAGES: [&str; 5] = [
    "restore.step.choose",
    "restore.step.secret",
    "restore.step.verify",
    "restore.step.review",
    "restore.step.activate",
];

/// Label and value of one read-only row (C29, C43).
type Row = (&'static str, String);

pub fn show(
    ui: &mut egui::Ui,
    state: &mut RestoreState,
    texts: &'static Catalog,
) -> Option<Action> {
    ui.heading(egui::RichText::new(texts.tr("restore.heading")).size(TITLE_SIZE));
    stages(ui, state.phase(), texts);
    ui.add_space(SECTION_GAP);
    let chosen = actions(ui, state, texts);
    ui.add_space(SECTION_GAP);
    let area = egui::ScrollArea::vertical().auto_shrink(false);
    scroll::show(ui, area, |ui| content(ui, state, texts));
    chosen
}

/// The numbered stages, the current one marked.
fn stages(ui: &mut egui::Ui, phase: &Phase, texts: &'static Catalog) {
    let current = match phase {
        Phase::Choose => 0,
        Phase::Verifying { .. } => 2,
        Phase::Review(_) | Phase::Discarding(_) => 3,
        Phase::Activating { .. } | Phase::Activated(_) => 4,
    };
    ui.horizontal_wrapped(|ui| {
        for (index, stage) in STAGES.into_iter().enumerate() {
            let text = format!("{}. {}", index + 1, texts.tr(stage));
            if index == current {
                ui.strong(text);
            } else {
                ui.weak(text);
            }
        }
    });
}

/// The safe default first, then what commits; only a click or Space commits.
fn actions(ui: &mut egui::Ui, state: &mut RestoreState, texts: &'static Catalog) -> Option<Action> {
    let focus = state.take_default_focus();
    let refused_backup =
        state.problem() == Some(Failure::from(BackendError::PreOperationBackupFailed));
    let (safe, commit) = match state.phase() {
        Phase::Choose => (
            Some(("policy.confirm.cancel", Action::Cancel)),
            Some((
                "restore.action.verify",
                Action::Verify,
                !state.archive.is_empty(),
            )),
        ),
        Phase::Verifying { .. } => (
            Some(("policy.confirm.cancel", Action::CancelVerification)),
            None,
        ),
        Phase::Review(_) => {
            let label = if refused_backup {
                "action.retry_backup"
            } else {
                "restore.action.activate"
            };
            (
                Some(("policy.confirm.cancel", Action::Cancel)),
                Some((label, Action::Activate, true)),
            )
        }
        Phase::Activated(_) => (Some(("restore.action.continue", Action::Continue)), None),
        // Past the commit boundary there is nothing to choose.
        Phase::Activating { .. } | Phase::Discarding(_) => (None, None),
    };
    let button = |context: &'static str| {
        egui::Button::new(texts.tr(context)).min_size(egui::vec2(0.0, ACTION_HEIGHT))
    };
    let mut chosen = None;
    ui.horizontal_wrapped(|ui| {
        if let Some((context, action)) = safe {
            let response = ui.add(button(context));
            if focus {
                response.request_focus();
            }
            if response.clicked() {
                chosen = Some(action);
            }
        }
        if let Some((context, action, enabled)) = commit {
            let clicked = ui.add_enabled(enabled, button(context)).clicked();
            // egui reports Enter on a focused button as a click.
            let by_enter = ui.input(|input| input.key_pressed(egui::Key::Enter));
            if clicked && (action != Action::Activate || !by_enter) {
                chosen = Some(action);
            }
        }
    });
    if focus {
        ui.ctx().request_repaint();
    }
    chosen
}

fn content(ui: &mut egui::Ui, state: &mut RestoreState, texts: &'static Catalog) {
    match state.phase() {
        Phase::Choose => choose(ui, state, texts),
        Phase::Verifying { stage, .. } | Phase::Activating { stage, .. } => {
            // The stage name is restore's own for the last step.
            let text = if *stage == wl_backend_api::OperationStage::Activating {
                texts.tr("restore.stage.activating")
            } else {
                stage_text(stage, texts)
            };
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label(text);
            });
        }
        Phase::Discarding(_) => {
            ui.spinner();
        }
        Phase::Review(staged) => {
            review(ui, staged, &state.archive, texts);
            if let Some(failure) = state.problem() {
                review_problem(ui, failure, staged.active_dataset_present, texts);
            }
        }
        Phase::Activated(report) => rows(ui, &activated_rows(report, texts)),
    }
}

fn choose(ui: &mut egui::Ui, state: &mut RestoreState, texts: &'static Catalog) {
    let focus_identity = state.take_identity_focus();
    // CANON GAP: V70 and C92 assume choosers and a passphrase; M2 takes typed
    // paths and an identity file (OQ-06).
    field(ui, texts.tr("restore.archive"), &mut state.archive, false);
    field(
        ui,
        texts.tr("restore.identity"),
        &mut state.identity,
        focus_identity,
    );
    ui.small(texts.tr("restore.identity.hint"));
    if let Some(failure) = state.problem() {
        ui.add_space(SECTION_GAP);
        rows(
            ui,
            &[(
                texts.tr("restore.row.verification"),
                texts.tr("restore.status.failed").to_owned(),
            )],
        );
        refusal(ui, failure, texts);
    }
}

fn field(ui: &mut egui::Ui, label: &str, value: &mut String, focus: bool) {
    let label = ui.label(label);
    let edit = egui::TextEdit::singleline(value).desired_width(f32::INFINITY);
    let response = ui.add(edit).labelled_by(label.id);
    if focus {
        response.request_focus();
    }
}

fn refusal(ui: &mut egui::Ui, failure: Failure, texts: &'static Catalog) {
    let color = ui.visuals().error_fg_color;
    ui.colored_label(color, failure.message(texts));
    if let Some(reason) = failure.detail(texts) {
        ui.colored_label(color, reason);
    }
}

/// A failure that left the review in place; a refused backup is shown as V126.
fn review_problem(
    ui: &mut egui::Ui,
    failure: Failure,
    active_present: bool,
    texts: &'static Catalog,
) {
    ui.add_space(SECTION_GAP);
    if failure != Failure::from(BackendError::PreOperationBackupFailed) {
        return refusal(ui, failure, texts);
    }
    ui.strong(texts.tr("startup.blocked_backup.heading"));
    let present = if active_present {
        "startup.blocked_backup.present"
    } else {
        "startup.blocked_backup.not_confirmed"
    };
    let reason = failure.message(texts);
    let row = |label, value: &str| (texts.tr(label), texts.tr(value).to_owned());
    rows(
        ui,
        &[
            row("startup.blocked_backup.operation", "restore.operation"),
            row("startup.blocked_backup.dataset", present),
            (
                texts.tr("startup.blocked_backup.backup"),
                texts.tr_args("startup.blocked_backup.failed", &[("reason", reason)]),
            ),
            row(
                "startup.blocked_backup.activation",
                "startup.blocked_backup.blocked",
            ),
            row(
                "startup.blocked_backup.source",
                "startup.blocked_backup.unchanged",
            ),
        ],
    );
}

fn review(ui: &mut egui::Ui, staged: &StagedRestore, archive: &str, texts: &'static Catalog) {
    // The warning comes before the details (OQ-08).
    if staged.active_dataset_present && staged.writes_since_last_backup {
        let color = ui.visuals().warn_fg_color;
        ui.colored_label(color, texts.tr("restore.warning.writes_lost"));
        ui.add_space(SECTION_GAP);
    }
    rows(ui, &review_rows(staged, archive, texts));
}

fn review_rows(staged: &StagedRestore, archive: &str, texts: &'static Catalog) -> Vec<Row> {
    let fixed = |context: &'static str| texts.tr(context).to_owned();
    let passed = fixed("restore.status.passed");
    let (protection, decryption) = if staged.encrypted {
        ("restore.protection.recipient", passed.clone())
    } else {
        (
            "restore.protection.none",
            fixed("restore.status.not_required"),
        )
    };
    let previous = if staged.active_dataset_present {
        "restore.previous.kept"
    } else {
        "restore.previous.none"
    };
    let schema = staged.schema_version.to_string();
    let mut found = vec![
        ("restore.row.archive", archive.to_owned()),
        ("restore.row.protection", fixed(protection)),
        ("restore.row.target", fixed("restore.target")),
        ("restore.row.manifest", passed.clone()),
        ("restore.row.integrity", passed.clone()),
        ("restore.row.decryption", decryption),
        (
            "restore.row.schema",
            texts.tr_args("restore.schema.passed", &[("version", &schema)]),
        ),
        ("restore.row.reconciliation", passed),
        ("restore.row.records", counts(&staged.summary.counts, texts)),
    ];
    let unknown = staged.summary.unknown_values;
    if unknown > 0 {
        let n = unknown.to_string();
        let text = texts.tr_plural("restore.unknown_values", unknown, &[("n", &n)]);
        found.push(("restore.row.unknown", text));
    }
    found.push(("restore.row.previous", fixed(previous)));
    found.push(("restore.row.activation", fixed("restore.status.not_run")));
    found
        .into_iter()
        .map(|(label, value)| (texts.tr(label), value))
        .collect()
}

fn counts(counts: &RecordCounts, texts: &'static Catalog) -> String {
    let values = [
        counts.client,
        counts.job,
        counts.invoice,
        counts.invoice_line,
        counts.payment,
        counts.allocation,
        counts.file,
        counts.audit_event,
    ]
    .map(|value| value.to_string());
    let names = [
        "client",
        "job",
        "invoice",
        "line",
        "payment",
        "allocation",
        "file",
        "audit",
    ];
    let args: Vec<(&str, &str)> = names
        .into_iter()
        .zip(values.iter().map(String::as_str))
        .collect();
    texts.tr_args("restore.counts", &args)
}

fn activated_rows(report: &ActivationReport, texts: &'static Catalog) -> Vec<Row> {
    let previous = report.retained_previous.clone();
    let backup = match &report.pre_operation {
        Some(PreOperationBackup::Archive(_)) => "restore.backup.archive",
        Some(PreOperationBackup::ProtectionSnapshot(_)) => "restore.backup.snapshot",
        None => "restore.backup.none",
    };
    vec![
        (
            texts.tr("restore.row.activation"),
            texts.tr("restore.status.activated").to_owned(),
        ),
        (
            texts.tr("restore.row.previous"),
            previous.unwrap_or_else(|| texts.tr("restore.previous.none").to_owned()),
        ),
        (texts.tr("restore.row.backup"), texts.tr(backup).to_owned()),
    ]
}

fn rows(ui: &mut egui::Ui, rows: &[Row]) {
    for (label, value) in rows {
        ui.add_space(SECTION_GAP / 2.0);
        let label = ui.label(egui::RichText::new(*label).small());
        ui.add(egui::Label::new(value).wrap()).labelled_by(label.id);
    }
}

/// The restore screen in the whole window (FR-46, NFR-02).
#[cfg(test)]
mod layout {
    use eframe::egui::accesskit::Role;
    use wl_backend_api::{ArchiveRejection, BackendError, Language};

    use crate::acceptance_tests::Window;
    use crate::layout_tests::Size;
    use crate::restore::RestoreEvent;
    use crate::restore::tests::staged;
    use crate::shell::{Leave, Route};
    use crate::startup_view::layout::{assert_inside, assert_scene_is_clean, windows};
    use crate::worker::Event;

    fn long_path() -> String {
        format!(
            "/synthetic/{}archive.zip.age",
            "cartella-molto-lunga/".repeat(8)
        )
    }

    fn choosing(language: Language, scale: f32, size: Size) -> Window {
        let mut window = Window::open(language, scale, size);
        window.app.leave(Leave::Restore);
        window.settle();
        window
    }

    fn answer(window: &mut Window, event: RestoreEvent) {
        window
            .events
            .send(Event::Restore(event))
            .expect("the window listens");
        window.settle();
    }

    fn verifying(language: Language, scale: f32, size: Size) -> Window {
        let mut window = choosing(language, scale, size);
        let archive = window.tr("restore.archive");
        window.enter(&archive, &long_path());
        window.press("restore.action.verify");
        window
    }

    fn rejected(window: &mut Window) {
        let failure = BackendError::ArchiveRejected(ArchiveRejection::DecryptionFailed);
        answer(window, RestoreEvent::Staged(Err(failure.into())));
    }

    #[test]
    fn the_restore_scene_has_no_layout_violation() {
        assert_scene_is_clean(Route::Protection, "restore");
    }

    #[test]
    fn every_restore_action_is_inside_the_window() {
        for (language, scale, size) in windows() {
            let mut window = choosing(language, scale, size);
            let cancel = "policy.confirm.cancel";
            assert_inside(
                &mut window,
                &[cancel, "restore.action.verify"],
                false,
                "choose",
            );

            let mut window = verifying(language, scale, size);
            answer(&mut window, RestoreEvent::Staged(Ok(staged())));
            let actions = [cancel, "restore.action.activate"];
            assert_inside(&mut window, &actions, false, "review");

            window.press("restore.action.activate");
            let failure = BackendError::PreOperationBackupFailed.into();
            answer(&mut window, RestoreEvent::Activated(Err(failure)));
            let actions = [cancel, "action.retry_backup"];
            assert_inside(&mut window, &actions, false, "refused backup");

            let mut window = verifying(language, scale, size);
            rejected(&mut window);
            assert_inside(
                &mut window,
                &[cancel, "restore.action.verify"],
                false,
                "rejected",
            );
        }
    }

    #[test]
    fn long_italian_texts_of_a_restore_wrap_inside_the_panel() {
        let mut window = verifying(Language::It, 1.0, Size::Min);
        answer(&mut window, RestoreEvent::Staged(Ok(staged())));
        let path = long_path();
        let shown = window
            .tree()
            .nodes
            .iter()
            .filter(|(_, node)| node.role() == Role::Label)
            .filter(|(_, node)| node.value().or_else(|| node.label()) == Some(path.as_str()))
            .find_map(|(_, node)| node.bounds())
            .expect("the path is shown");
        assert!(shown.x0 >= 0.0 && shown.x1 <= 900.0, "{shown:?}");
        assert!(shown.height() > 24.0, "not wrapped: {shown:?}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::i18n::catalog;
    use crate::restore::tests::{reviewing, staged};
    use wl_backend_api::Language;

    fn frame(
        ctx: &egui::Context,
        state: &mut RestoreState,
        key: Option<egui::Key>,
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
                egui::vec2(900.0, 2000.0),
            )),
            events,
            ..Default::default()
        };
        let mut chosen = None;
        let _ = ctx.run(input, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                chosen = show(ui, state, catalog(Language::En));
            });
        });
        chosen
    }

    fn reachable(state: impl Fn() -> RestoreState, activate: egui::Key) -> Vec<Action> {
        let mut found = Vec::new();
        for tabs in 0..10 {
            let ctx = egui::Context::default();
            let mut state = state();
            frame(&ctx, &mut state, None);
            frame(&ctx, &mut state, None);
            for _ in 0..tabs {
                frame(&ctx, &mut state, Some(egui::Key::Tab));
                frame(&ctx, &mut state, None);
            }
            if let Some(action) = frame(&ctx, &mut state, Some(activate))
                && !found.contains(&action)
            {
                found.push(action);
            }
        }
        found
    }

    #[test]
    fn the_review_defaults_to_cancel_and_enter_never_activates() {
        assert_eq!(
            reachable(reviewing, egui::Key::Space),
            [Action::Cancel, Action::Activate]
        );
        assert_eq!(reachable(reviewing, egui::Key::Enter), [Action::Cancel]);
    }

    #[test]
    fn choosing_an_archive_is_reachable_by_keyboard_with_cancel_first() {
        let state = || {
            let mut state = RestoreState::open();
            state.archive = "/synthetic/archive.zip".to_owned();
            state
        };
        assert_eq!(
            reachable(state, egui::Key::Space),
            [Action::Cancel, Action::Verify]
        );
    }

    #[test]
    fn the_review_reports_protection_and_unknown_values() {
        let texts = catalog(Language::En);
        let mut plain = staged();
        plain.encrypted = false;
        plain.summary.unknown_values = 2;
        let rows = review_rows(&plain, "/synthetic/archive.zip", texts);
        let value = |label| {
            rows.iter()
                .find(|row| row.0 == texts.tr(label))
                .map(|row| row.1.as_str())
        };
        assert_eq!(value("restore.row.decryption"), Some("Not required"));
        assert!(value("restore.row.unknown").is_some_and(|text| text.contains('2')));
        assert!(rows.iter().all(|row| !row.1.contains('{')), "{rows:?}");
    }
}
