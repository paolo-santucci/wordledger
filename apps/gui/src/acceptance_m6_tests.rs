//! M6 acceptance of the primary workflows by keyboard alone and of the
//! AccessKit tree (FR-46, FR-47, NFR-M6-07; test rows `fr_ux_01_*`). The
//! window is the real one over scripted answers, in Italian and English, at the
//! minimum window. Native screen-reader and 200 % scaling runs are CI inputs and
//! stay PARTIAL (OQ-40); nothing here claims them.

use eframe::egui::{self, accesskit};
use wl_backend_api::Language;

use crate::acceptance_tests::{
    Kind, LANGUAGES, Report, Shown, Window, invoice_and_payment, m4_views, views,
};
use crate::layout_tests::Size;
use crate::shell::Route;
use crate::widgets::{palette, status};

const SAVE: egui::Modifiers = egui::Modifiers::COMMAND;

fn window(language: Language) -> Window {
    let mut window = Window::open(language, 1.0, Size::Min);
    window.ring_required = true;
    window
}

fn other(language: Language) -> Language {
    match language {
        Language::It => Language::En,
        Language::En => Language::It,
    }
}

fn create_a_job(window: &mut Window) {
    window.go(Route::Jobs);
    window.press("jobs.new");
    window.press("jobs.choose_client");
    window.press_named("Aster · CL-1");
    let name = window.required("field.job.name");
    window.enter(&name, "Manuale");
    window.press("pricing.mode.free");
    window.key(egui::Key::S, SAVE);
}

fn edit_a_job(window: &mut Window) {
    window.go(Route::Jobs);
    window.open_row("JB-1");
    window.press("jobs.edit");
    let name = window.required("field.job.name");
    window.enter(&name, " 2");
    window.key(egui::Key::S, SAVE);
}

fn change_the_language(window: &mut Window) {
    let target = other(window.language);
    let option = match target {
        Language::It => window.tr("app.language.italian"),
        Language::En => window.tr("app.language.english"),
    };
    window.go(Route::Settings);
    window.press("settings.preferences.open");
    window.press("settings.preferences.language");
    window.press_named(&option);
}

#[test]
fn fr_ux_01_keyboard_workflows() {
    for language in LANGUAGES {
        let mut jobs = window(language);
        create_a_job(&mut jobs);
        assert_eq!(jobs.world.log, ["create_job"], "{language:?}");

        let mut edit = window(language);
        edit_a_job(&mut edit);
        assert_eq!(edit.world.log, ["update_job"], "{language:?}");

        let mut finance = window(language);
        let (mut report, mut shown) = (Report::new(), Shown::new());
        invoice_and_payment(&mut finance, &mut report, &mut shown);
        assert!(report.is_empty(), "{language:?}: {report:#?}");
        let calls = finance.world.finance.mock.calls();
        let writes: Vec<_> = calls
            .iter()
            .filter(|call| {
                ["create_invoice_draft", "issue_invoice", "record_payment"].contains(&call.method)
            })
            .map(|call| call.method)
            .collect();
        assert_eq!(
            writes,
            [
                "create_invoice_draft",
                "issue_invoice",
                "issue_invoice",
                "record_payment",
                "record_payment"
            ],
            "{language:?}: {calls:?}"
        );

        let mut switch = window(language);
        change_the_language(&mut switch);
        assert_eq!(switch.world.log, ["set_language"], "{language:?}");
        assert_eq!(switch.app.language, other(language));
    }
}

/// Role, name and, where the control holds one, value of every node that can
/// be acted on; the name is the bound label or the own one.
fn gaps(tree: &accesskit::TreeUpdate) -> Vec<String> {
    use accesskit::{Action, Role};
    let text_of = |id: accesskit::NodeId| {
        let (_, node) = tree.nodes.iter().find(|(node, _)| *node == id)?;
        node.label().or_else(|| node.value())
    };
    // Text runs and selectable labels answer Click for text selection; they
    // are read, not operated, so they are not controls.
    let operated = |role: Role| {
        matches!(
            role,
            Role::Button
                | Role::CheckBox
                | Role::RadioButton
                | Role::ComboBox
                | Role::TextInput
                | Role::MultilineTextInput
                | Role::Link
                | Role::Slider
                | Role::SpinButton
                | Role::Tab
                | Role::MenuItem
                | Role::Switch
        )
    };
    let mut problems = Vec::new();
    for (_, node) in &tree.nodes {
        let reachable = node.supports_action(Action::Focus);
        let clickable = node.supports_action(Action::Click) && operated(node.role());
        if !reachable && !clickable {
            continue;
        }
        let bound = node.labelled_by().iter().find_map(|&id| text_of(id));
        let name = bound.or_else(|| node.label()).unwrap_or_default();
        let lacks = match node.role() {
            Role::Unknown | Role::GenericContainer => Some("role"),
            _ if name.trim().is_empty() => Some("name"),
            Role::TextInput | Role::MultilineTextInput => node.value().is_none().then_some("value"),
            Role::CheckBox | Role::RadioButton => node.toggled().is_none().then_some("state"),
            _ => None,
        };
        if let Some(lacks) = lacks {
            problems.push(format!(
                "no {lacks}: {:?} {name:?} {:?}",
                node.role(),
                node.bounds()
            ));
        }
    }
    problems
}

fn tree_of(add: impl FnOnce(&mut egui::Ui)) -> accesskit::TreeUpdate {
    let ctx = egui::Context::default();
    ctx.enable_accesskit();
    let input = egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(
            egui::Pos2::ZERO,
            egui::vec2(400.0, 300.0),
        )),
        ..Default::default()
    };
    let mut add = Some(add);
    let mut output = ctx.run(input, |ctx| {
        egui::CentralPanel::default().show(ctx, |ui| (add.take().expect("one pass"))(ui));
    });
    output
        .platform_output
        .accesskit_update
        .take()
        .expect("a tree")
}

#[test]
fn fr_ux_01_accesskit_names() {
    let mut problems = Report::new();
    for language in LANGUAGES {
        let every_view = views().into_iter().chain(m4_views());
        for (view, route, _kind, steps) in every_view {
            let mut window = Window::open(language, 1.0, Size::Min);
            window.go(route);
            steps(&mut window);
            for problem in gaps(window.tree()) {
                problems
                    .entry(problem)
                    .or_insert(format!("{language:?} {view}"));
            }
        }
    }
    assert!(problems.is_empty(), "{problems:#?}");
}

#[test]
fn fr_ux_01_a_status_by_colour_alone_is_found() {
    let tree = tree_of(|ui| {
        let (rect, response) = ui.allocate_exact_size(egui::vec2(12.0, 12.0), egui::Sense::click());
        ui.painter()
            .circle_filled(rect.center(), 5.0, egui::Color32::GREEN);
        let _ = response;
    });
    assert!(
        !gaps(&tree).is_empty(),
        "a control without role and name passed"
    );
}

#[test]
fn fr_ux_01_every_status_chip_says_its_state_in_words() {
    for (tone, mark) in [
        (status::Tone::Neutral, "●"),
        (status::Tone::Success, "✓"),
        (status::Tone::Warning, "⚠"),
        (status::Tone::Danger, "✖"),
    ] {
        let tree = tree_of(|ui| {
            status::label(ui, tone, "Waiting");
        });
        let labels: Vec<_> = tree
            .nodes
            .iter()
            .filter_map(|(_, node)| node.label().or_else(|| node.value()))
            .collect();
        let found = labels
            .iter()
            .any(|label| *label == format!("{mark} Waiting"));
        assert!(found, "{tone:?}: {labels:?}");
    }
}

/// WCAG 2.x relative luminance of an sRGB colour.
fn luminance(hex: u32) -> f64 {
    let channel = |shift: u32| {
        let value = f64::from((hex >> shift) as u8 as u32) / 255.0;
        if value <= 0.03928 {
            value / 12.92
        } else {
            ((value + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * channel(16) + 0.7152 * channel(8) + 0.0722 * channel(0)
}

fn ratio(a: u32, b: u32) -> f64 {
    let (a, b) = (luminance(a), luminance(b));
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

/// The values of canon 2.2, light then dark, copied from the ratified table.
const CANON: [(&str, u32, u32); 21] = [
    ("canvas", 0xF6F7F9, 0x151B23),
    ("surface", 0xFFFFFF, 0x212B37),
    ("subtle", 0xF1F4F6, 0x293542),
    ("text", 0x172434, 0xEDF1F5),
    ("muted", 0x526477, 0xB5C2D0),
    ("accent", 0x176B73, 0x83D5D4),
    ("on_accent", 0xFFFFFF, 0x12272A),
    ("selection", 0xDCEFF0, 0x244B50),
    ("focus", 0x176B73, 0x83D5D4),
    ("success", 0x236647, 0x8DDBAF),
    ("success_bg", 0xE5F3EA, 0x244235),
    ("warning", 0x87530D, 0xF1C477),
    ("warning_bg", 0xFFF1D8, 0x493921),
    ("danger", 0xA82A3C, 0xFFA2AE),
    ("danger_bg", 0xFCE9EC, 0x502D37),
    ("info", 0x315B91, 0xA9C9FF),
    ("info_bg", 0xE6EEF9, 0x2B405D),
    ("disabled", 0xE6E9ED, 0x303C48),
    ("disabled_text", 0x687584, 0x9AA7B5),
    ("control_border", 0x82909E, 0x77899A),
    ("faint", 0x657487, 0x9FADBC),
];

fn role(name: &str, dark: bool) -> u32 {
    let (_, light, night) = CANON
        .iter()
        .find(|(role, ..)| *role == name)
        .expect("a role");
    if dark { *night } else { *light }
}

/// Text pairs of the chips, labels and banners: 4.5:1 (WCAG 1.4.3).
const TEXT_PAIRS: [(&str, &str); 14] = [
    ("text", "surface"),
    ("text", "canvas"),
    ("text", "selection"),
    ("muted", "surface"),
    ("muted", "subtle"),
    ("success", "success_bg"),
    ("success", "surface"),
    ("warning", "warning_bg"),
    ("warning", "surface"),
    ("danger", "danger_bg"),
    ("danger", "surface"),
    ("info", "info_bg"),
    ("on_accent", "accent"),
    ("faint", "surface"),
];

/// Strokes and control boundaries: 3:1 (WCAG 1.4.11).
const CONTROL_PAIRS: [(&str, &str); 5] = [
    ("control_border", "surface"),
    ("control_border", "canvas"),
    ("focus", "surface"),
    ("focus", "canvas"),
    ("focus", "selection"),
];

#[test]
fn fr_ux_01_chip_and_control_tokens_meet_the_contrast_floor() {
    for dark in [false, true] {
        for (front, back) in TEXT_PAIRS {
            let found = ratio(role(front, dark), role(back, dark));
            assert!(found >= 4.5, "dark={dark} {front}/{back} {found:.2}");
        }
        for (front, back) in CONTROL_PAIRS {
            let found = ratio(role(front, dark), role(back, dark));
            assert!(found >= 3.0, "dark={dark} {front}/{back} {found:.2}");
        }
    }
    // CANON GAP: disabled_text on disabled is 3.86:1 in the light theme, below
    // 4.5:1; WCAG exempts inactive controls, so only 3:1 is required. Recorded
    // for TASK-111.
    for dark in [false, true] {
        let found = ratio(role("disabled_text", dark), role("disabled", dark));
        assert!(found >= 3.0, "dark={dark} {found:.2}");
    }
}

#[test]
fn fr_ux_01_the_colours_the_code_paints_are_the_canon_ones() {
    for (name, role_in_code) in [
        ("focus", palette::FOCUS),
        ("warning", palette::WARNING),
        ("danger", palette::DANGER),
    ] {
        for dark in [false, true] {
            let hex = role(name, dark);
            let [r, g, b, _] = role_in_code.of(dark).to_array();
            assert_eq!(u32::from_be_bytes([0, r, g, b]), hex, "{name} dark={dark}");
        }
    }
}

#[test]
fn fr_ux_01_status_text_of_both_themes_is_the_canon_warning_and_danger() {
    let ctx = egui::Context::default();
    palette::install(&ctx);
    for (theme, dark) in [(egui::Theme::Light, false), (egui::Theme::Dark, true)] {
        let visuals = ctx.style_of(theme).visuals.clone();
        assert_eq!(
            visuals.warn_fg_color,
            palette::WARNING.of(dark),
            "{theme:?}"
        );
        assert_eq!(
            visuals.error_fg_color,
            palette::DANGER.of(dark),
            "{theme:?}"
        );
    }
}

#[test]
fn fr_ux_01_ctrl_w_closes_a_clean_draft_and_asks_before_a_dirty_one() {
    for language in LANGUAGES {
        let mut clean = window(language);
        clean.go(Route::Jobs);
        clean.press("jobs.new");
        clean.key(egui::Key::W, SAVE);
        let list = clean.tr("jobs.new");
        assert!(
            clean.texts().contains(&list),
            "{language:?}: {:?}",
            clean.texts()
        );

        let mut dirty = crate::acceptance_tests::dirty(language);
        dirty.ring_required = true;
        dirty.key(egui::Key::W, SAVE);
        let keep = dirty.tr("shell.unsaved.keep");
        assert_eq!(dirty.focused(), keep, "{language:?}");
        assert_eq!(dirty.focus_outline(), Ok(()), "{language:?}");
        dirty.key(egui::Key::Enter, egui::Modifiers::NONE);
        assert!(
            dirty.texts().iter().any(|shown| shown == "Bozza"),
            "{language:?}"
        );
        assert!(dirty.world.created.is_empty(), "{language:?}");
    }
}

#[test]
fn fr_ux_01_a_modal_keeps_tab_inside_and_escape_closes_it() {
    for language in LANGUAGES {
        let mut window = window(language);
        window.go(Route::Jobs);
        window.open_row("JB-1");
        window.press("jobs.cancel_job");
        let dialog = window.focused();
        let mut inside = std::collections::BTreeSet::new();
        for _ in 0..20 {
            window.tab();
            inside.insert(window.focused());
        }
        let list = window.tr("jobs.new");
        assert!(
            !inside.contains(&list),
            "{language:?}: Tab left the dialog: {inside:?}"
        );
        assert!(
            !inside.contains(&dialog) || inside.len() > 1,
            "{language:?}: {inside:?}"
        );
        window.key(egui::Key::Escape, egui::Modifiers::NONE);
        let confirm = window.tr("jobs.cancel_job");
        let shown = window
            .texts()
            .iter()
            .filter(|text| **text == confirm)
            .count();
        assert!(
            shown <= 1,
            "{language:?}: the dialog is still open: {:?}",
            window.texts()
        );
    }
}

#[test]
fn fr_ux_01_the_focus_outline_is_drawn_at_each_stop_of_a_scrolled_form() {
    let mut window = window(Language::En);
    window.go(Route::Jobs);
    window.press("jobs.new");
    for _ in 0..25 {
        window.tab();
        window.frame(Vec::new(), false);
        assert_eq!(window.focus_outline(), Ok(()), "{}", window.focused());
    }
    let _ = Kind::Page;
}

// --- TASK-22: Ctrl+S behind a modal in the whole window (FR-30, EC-33) and the
// viewport coverage of the listed editors (FR-17) ---

fn ctrl_s_does_nothing_behind_the_unsaved_changes_dialog(language: Language) {
    let mut window = window(language);
    window.go(Route::Jobs);
    window.press("jobs.new");
    window.press("jobs.choose_client");
    window.press_named("Aster · CL-1");
    let name = window.required("field.job.name");
    window.enter(&name, "Manuale");
    window.press("pricing.mode.free");
    window.press("shell.navigation.menu");
    window.press("clients.title");
    let keep = window.tr("shell.unsaved.keep");
    assert_eq!(window.focused(), keep, "{language:?}");

    window.key(egui::Key::S, SAVE);

    let title = window.tr("shell.unsaved.title");
    assert!(
        window.world.log.is_empty(),
        "{language:?}: {:?}",
        window.world.log
    );
    assert!(
        window.texts().contains(&title),
        "{language:?}: the dialog stays"
    );
    assert_eq!(window.focused(), keep, "{language:?}");

    window.press("shell.unsaved.keep");

    assert_eq!(
        window.app.shell.routes.current(),
        Route::Jobs,
        "{language:?}"
    );
    assert!(
        window.texts().iter().any(|shown| shown == "Manuale"),
        "{language:?}"
    );
    window.key(egui::Key::S, SAVE);
    assert_eq!(
        window.world.log,
        ["create_job"],
        "{language:?}: saved once after the dialog"
    );
}

#[test]
fn fr_30_ctrl_s_behind_the_unsaved_changes_dialog_sends_no_save_and_keep_editing_returns_to_the_dirty_form()
 {
    for language in LANGUAGES {
        ctrl_s_does_nothing_behind_the_unsaved_changes_dialog(language);
    }
}

/// The C51 dialog over a dirty record editor: a unit is saved only after the
/// owner confirms it, so the confirmation is the modal that Ctrl+S must not
/// reach through. The archive confirmation is drawn by the list, with no
/// editor beside it (see the report).
#[test]
fn fr_30_ctrl_s_behind_a_c51_confirmation_sends_no_write_and_saves_once_after_cancel() {
    for language in LANGUAGES {
        let mut window = window(language);
        window.go(Route::Catalog);
        window.press("catalog.tab.units");
        window.open_row("word");
        let name = window.required("field.unit.name");
        window.enter(&name, " 2");

        window.key(egui::Key::S, SAVE);
        let title = window.tr("catalog.confirm.save_title");
        assert!(
            window.texts().contains(&title),
            "{language:?}: the review is open"
        );
        window.key(egui::Key::S, SAVE);

        assert!(
            window.world.log.is_empty(),
            "{language:?}: {:?}",
            window.world.log
        );
        assert!(
            window.texts().contains(&title),
            "{language:?}: the review stays"
        );

        window.press("policy.confirm.cancel");
        assert!(
            !window.texts().contains(&title),
            "{language:?}: Cancel closes it"
        );
        window.key(egui::Key::S, SAVE);
        assert!(
            window.texts().contains(&title),
            "{language:?}: Ctrl+S asks again"
        );
        assert!(
            window.world.log.is_empty(),
            "{language:?}: asking is not writing"
        );

        window.press("catalog.confirm.save_accept");
        assert_eq!(window.world.log, ["catalog_write"], "{language:?}");
    }
}

#[test]
fn fr_30_ctrl_s_behind_the_archive_confirmation_writes_nothing() {
    for language in LANGUAGES {
        let mut window = window(language);
        window.go(Route::Catalog);
        window.press("catalog.tab.units");
        // Space selects the row; Enter would open its editor.
        window.select_row("word");
        window.press("catalog.archive");
        let title = window.tr("catalog.confirm.archive_title");
        assert!(
            window.texts().contains(&title),
            "{language:?}: archive is asked"
        );

        window.key(egui::Key::S, SAVE);

        assert!(
            window.world.log.is_empty(),
            "{language:?}: {:?}",
            window.world.log
        );
        assert!(
            window.texts().contains(&title),
            "{language:?}: the dialog stays"
        );
    }
}

/// One listed editor of spec 7.3 and the test that keeps its commit actions in
/// the window: the source it lives in, its name and a text that proves the
/// test opens this editor.
struct Viewport {
    editor: &'static str,
    source: &'static str,
    test: &'static str,
    proof: &'static str,
}

const fn viewport(
    editor: &'static str,
    source: &'static str,
    test: &'static str,
    proof: &'static str,
) -> Viewport {
    Viewport {
        editor,
        source,
        test,
        proof,
    }
}

const JOBS: &str = include_str!("features/jobs/tests.rs");
const CLIENTS: &str = include_str!("features/clients/tests.rs");
const PROJECTS: &str = include_str!("features/projects/projects_tests.rs");
const QUOTES: &str = include_str!("features/quotes/quotes_tests.rs");
const INVOICES: &str = include_str!("features/invoices/invoices_tests.rs");
const CREDIT_NOTES: &str = include_str!("features/credit_notes/credit_notes_tests.rs");
const PAYMENTS: &str = include_str!("features/payments/payments_tests.rs");
const REFUNDS: &str = include_str!("features/refunds/refunds_tests.rs");
const CATALOG: &str = include_str!("features/catalog/catalog_tests.rs");
const PRICES: &str = include_str!("features/prices/prices_tests.rs");
const RATES: &str = include_str!("features/rates/rates_tests.rs");
const TEMPLATES: &str = include_str!("features/templates/templates_tests.rs");
const SETTINGS: &str = include_str!("features/settings/groups_tests.rs");
const FILES: &str = include_str!("features/files/files_tests.rs");

const SETTINGS_TEST: &str = "the_commit_actions_stay_inside_the_window_at_every_scroll";
const CLIENT_TEST: &str = "every_client_form_keeps_its_commit_bar_in_the_window";
const PAYMENT_TEST: &str = "the_payment_commit_bar_is_fixed_in_every_editor";
const REFUND_TEST: &str = "the_refund_commit_bar_is_fixed_in_every_editor";

/// The editors of spec 7.3 (FR-17, FR-18).
const LISTED_EDITORS: [Viewport; 30] = [
    viewport(
        "job",
        JOBS,
        "fr_17_the_job_editor_keeps_its_commit_bar_in_the_window",
        "",
    ),
    viewport("client", CLIENTS, CLIENT_TEST, "(\"client\","),
    viewport("contact", CLIENTS, CLIENT_TEST, "(\"contact\","),
    viewport("client history", CLIENTS, CLIENT_TEST, "(\"entry\","),
    viewport(
        "project",
        PROJECTS,
        "fr_17_the_project_editor_keeps_its_commit_bar_in_the_window",
        "",
    ),
    viewport(
        "quote header",
        QUOTES,
        "fr_17_the_quote_editor_keeps_its_commit_bar_in_the_window",
        "",
    ),
    viewport(
        "quote item",
        QUOTES,
        "fr_17_the_item_editor_keeps_its_actions_in_the_window",
        "",
    ),
    viewport(
        "invoice draft",
        INVOICES,
        "the_invoice_draft_keeps_its_commit_bar_in_the_window_and_after_its_fields",
        "",
    ),
    viewport(
        "invoice issue review",
        INVOICES,
        "the_invoice_issue_review_keeps_its_actions_in_the_window_and_enter_never_accepts",
        "",
    ),
    viewport(
        "credit note draft",
        CREDIT_NOTES,
        "the_credit_note_draft_keeps_its_commit_bar_in_the_window_and_after_its_fields",
        "",
    ),
    viewport(
        "credit note issue review",
        CREDIT_NOTES,
        "the_credit_note_issue_review_keeps_its_actions_in_the_window_and_enter_never_accepts",
        "",
    ),
    viewport("payment record", PAYMENTS, PAYMENT_TEST, "(\"record\","),
    viewport("payment allocate", PAYMENTS, PAYMENT_TEST, "(\"allocate\","),
    viewport("payment reversal", PAYMENTS, PAYMENT_TEST, "(\"reversal\","),
    viewport("refund record", REFUNDS, REFUND_TEST, "(\"record\","),
    viewport("refund allocate", REFUNDS, REFUND_TEST, "(\"allocate\","),
    viewport("refund reversal", REFUNDS, REFUND_TEST, "(\"reversal\","),
    viewport(
        "catalog entry",
        CATALOG,
        "every_catalog_editor_keeps_its_commit_bar_in_the_window",
        "",
    ),
    viewport(
        "price",
        PRICES,
        "the_price_editor_keeps_its_commit_bar_in_the_window",
        "",
    ),
    viewport(
        "rate",
        RATES,
        "the_rate_editor_keeps_its_commit_bar_in_the_window",
        "",
    ),
    viewport(
        "template defaults",
        TEMPLATES,
        "nfr_08_the_defaults_actions_stay_inside_the_window_at_every_scroll_position",
        "",
    ),
    viewport("issuer", SETTINGS, SETTINGS_TEST, "name: \"issuer\""),
    viewport(
        "document settings",
        SETTINGS,
        SETTINGS_TEST,
        "name: \"documents\"",
    ),
    viewport("numbering", SETTINGS, SETTINGS_TEST, "name: \"numbering\""),
    viewport("settings mode", SETTINGS, SETTINGS_TEST, "name: \"mode\""),
    viewport("folders", SETTINGS, SETTINGS_TEST, "name: \"folders\""),
    viewport(
        "file association",
        FILES,
        "nfr_08_the_association_actions_stay_inside_the_window_at_every_scroll_position",
        "",
    ),
    viewport(
        "payment allocation reversal",
        PAYMENTS,
        PAYMENT_TEST,
        "\"allocation reversal\"",
    ),
    viewport(
        "refund allocation reversal",
        REFUNDS,
        REFUND_TEST,
        "\"allocation reversal\"",
    ),
    viewport(
        "settings status",
        SETTINGS,
        SETTINGS_TEST,
        "name: \"status\"",
    ),
];

/// Whether `source` holds `test` as an active test, not skipped.
fn is_active_test(source: &str, test: &str) -> bool {
    let Some(at) = source.find(&format!("fn {test}(")) else {
        return false;
    };
    let before = source[..at].trim_end();
    let attribute = before.lines().last().unwrap_or_default().trim();
    attribute == "#[test]"
}

#[test]
fn fr_17_every_listed_editor_has_a_viewport_test() {
    let missing: Vec<String> = LISTED_EDITORS
        .iter()
        .filter(|row| !is_active_test(row.source, row.test) || !row.source.contains(row.proof))
        .map(|row| format!("{}: {}", row.editor, row.test))
        .collect();
    assert!(
        missing.is_empty(),
        "editors without a viewport test: {missing:#?}"
    );
}

#[test]
fn fr_17_a_viewport_test_that_is_missing_is_found() {
    assert!(!is_active_test(JOBS, "no_such_test_exists"));
    assert!(!is_active_test("fn a_test() {}", "a_test"));
    assert!(is_active_test("#[test]\nfn a_test() {}", "a_test"));
}
