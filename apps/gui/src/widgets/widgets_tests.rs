//! Stale replies, list states and the accessible names of the widgets.

use eframe::egui::{self, accesskit};
use wl_backend_api::{BackendError, Cursor, FieldReason, Language, Page, WorkflowMode};

use super::button::{self, ActionRole};
use super::conflict::{self, Difference};
use super::dialog::{self, Confirmation};
use super::form::{self, Field};
use super::mode;
use super::paged::{PagedList, Remote, Tags};
use super::picker::{Choice, Picker};
use super::state::{self, Panel};
use crate::i18n::catalog;
use crate::messages::Failure;

const VIEW: &str = "client_list";

fn page(rows: &[u8], next: Option<&str>) -> Result<Page<u8>, Failure> {
    Ok(Page {
        rows: rows.to_vec(),
        next: next.map(|cursor| Cursor(cursor.to_owned())),
        total: None,
    })
}

#[test]
fn a_stale_reply_is_dropped() {
    let mut tags = Tags::default();
    let mut record = Remote::default();
    let old = record.begin(&mut tags, VIEW);
    let new = record.begin(&mut tags, VIEW);
    assert!(!record.accept(old, Ok(1)));
    assert!(record.value().is_none());
    assert!(record.accept(new, Ok(2)));
    assert_eq!(record.value(), Some(&2));
    assert!(!record.accept(new, Ok(3)), "answered once");
}

#[test]
fn an_error_never_becomes_an_empty_state() {
    let mut tags = Tags::default();
    let mut list = PagedList::<u8>::default();
    let tag = list.refresh(&mut tags, VIEW, false);
    assert_eq!(list.panel(), Some(Panel::Loading));
    let failure = Failure::from(BackendError::Storage);
    assert!(list.accept(tag, Err(failure)));
    assert_eq!(list.panel(), Some(Panel::Error(failure)));
    assert!(!list.needs_load(), "only Retry asks again");
}

#[test]
fn no_data_and_no_matches_are_distinct() {
    let mut tags = Tags::default();
    let mut list = PagedList::<u8>::default();
    for (filtered, expected) in [(false, Panel::NoData), (true, Panel::NoMatches)] {
        let tag = list.refresh(&mut tags, VIEW, filtered);
        list.accept(tag, page(&[], None));
        assert_eq!(list.panel(), Some(expected));
    }
}

#[test]
fn pages_append_and_a_failed_page_keeps_the_rows() {
    let mut tags = Tags::default();
    let mut list = PagedList::default();
    let tag = list.refresh(&mut tags, VIEW, false);
    list.accept(tag, page(&[1], Some("a")));
    let (tag, cursor) = list.more(&mut tags, VIEW).expect("a next page");
    assert_eq!(cursor, Cursor("a".to_owned()));
    assert!(
        list.more(&mut tags, VIEW).is_none(),
        "one request at a time"
    );
    list.accept(tag, Err(Failure::BackendUnavailable));
    assert_eq!((list.rows(), list.panel()), (&[1][..], None));
    assert_eq!(list.failure(), Some(Failure::BackendUnavailable));
    let (tag, _) = list.more(&mut tags, VIEW).expect("the same page");
    list.accept(tag, page(&[2], None));
    assert_eq!(list.rows(), [1, 2]);
    assert!(!list.has_more());
}

#[test]
fn invalidation_drops_cached_pages_and_their_replies() {
    let mut tags = Tags::default();
    let mut list = PagedList::default();
    let tag = list.refresh(&mut tags, VIEW, false);
    list.accept(tag, page(&[1], None));
    let late = list.refresh(&mut tags, VIEW, false);
    list.invalidate();
    assert!(list.rows().is_empty());
    assert!(list.needs_load());
    assert!(!list.accept(late, page(&[9], None)));
}

#[test]
fn fr_ux_02_view_cursor_mismatch_restarts_at_page_one_with_no_mixed_rows() {
    let mut tags = Tags::default();
    let mut list = PagedList::default();
    let tag = list.refresh(&mut tags, VIEW, true);
    list.accept(tag, page(&[1, 2], Some("a")));
    let (tag, _) = list.more(&mut tags, VIEW).expect("a next page");
    let mismatch = Failure::from(BackendError::CursorMismatch);
    assert!(list.accept(tag, Err(mismatch)));
    assert!(list.rows().is_empty(), "no rows of the old query stay");
    assert!(list.failure().is_none(), "a restart is not an error panel");
    assert!(!list.has_more());
    let tag = list.restart(&mut tags, VIEW).expect("a restart is due");
    assert!(list.restart(&mut tags, VIEW).is_none(), "once");
    assert_eq!(list.panel(), Some(Panel::Loading));
    list.accept(tag, page(&[7], None));
    assert_eq!(list.rows(), [7]);
}

#[test]
fn fr_ux_02_view_the_list_keeps_the_total_the_backend_counted() {
    let mut tags = Tags::default();
    let mut list = PagedList::default();
    let tag = list.refresh(&mut tags, VIEW, false);
    let counted = Page {
        rows: vec![1u8],
        next: None,
        total: Some(100_000),
    };
    list.accept(tag, Ok(counted));
    assert_eq!(list.total(), Some(100_000));
}

fn render(ui: &mut egui::Ui) {
    let texts = catalog(Language::En);
    let mut text = String::new();
    let field = |label| Field {
        label,
        required: true,
        error: Some(FieldReason::Required),
        focus: false,
    };
    form::text(ui, field("Name"), &mut text, texts);
    form::multiline(ui, field("Notes"), &mut text, texts);
    form::date(ui, field("Due"), &mut text, texts);
    form::date_time(ui, field("Deadline"), &mut text, texts);
    form::number(ui, field("Volume"), &mut text, "EUR", texts);
    form::read_only(ui, "Code", "CL-1");
    form::derived_amount(ui, "Total", None, "EUR", texts);
    form::commit_bar(ui, true, false, texts);
    state::show(ui, Panel::NoData, Some("Add client"), texts);
    let mut chosen = WorkflowMode::Mixed;
    mode::show(ui, &mut chosen, texts);
    let differences = [Difference::new("Name", "Mine", "Theirs")];
    conflict::show(ui, &differences, texts);
    picker().show(ui.ctx(), "Client", None, texts);
    let confirmation = Confirmation {
        id: "archive",
        title: "Archive",
        consequences: &["It stays in history."],
        accept: "Archive",
        role: ActionRole::Primary,
    };
    dialog::show(ui.ctx(), &confirmation, &mut true, texts);
}

fn picker() -> Picker<u8> {
    let mut picker = Picker::default();
    picker.open();
    let tag = picker.choices.refresh(&mut Tags::default(), VIEW, false);
    let choice = Choice {
        id: 1,
        name: "Aster".to_owned(),
        detail: "CL-1".to_owned(),
    };
    let page = Page {
        rows: vec![choice],
        next: None,
        total: None,
    };
    picker.choices.accept(tag, Ok(page));
    picker
}

#[test]
fn the_legacy_grid_module_is_gone() {
    let grid = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/widgets/grid");
    assert!(!grid.join("legacy.rs").exists(), "legacy.rs still exists");
    let module = std::fs::read_to_string(grid.join("mod.rs")).expect("grid/mod.rs");
    assert!(
        !module.contains("mod legacy"),
        "mod.rs still declares legacy"
    );
}

#[test]
fn every_focusable_widget_control_has_a_name_and_a_role() {
    let ctx = egui::Context::default();
    ctx.enable_accesskit();
    let input = egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(
            egui::Pos2::ZERO,
            egui::vec2(900.0, 2000.0),
        )),
        ..Default::default()
    };
    let output = ctx.run(input, |ctx| {
        egui::CentralPanel::default().show(ctx, render);
    });
    let update = output.platform_output.accesskit_update.expect("a tree");
    let mut focusable = 0;
    for (_, node) in &update.nodes {
        if !node.supports_action(accesskit::Action::Focus) || node.role() == accesskit::Role::Window
        {
            continue;
        }
        focusable += 1;
        let named =
            node.label().is_some_and(|label| !label.is_empty()) || !node.labelled_by().is_empty();
        assert!(named, "{:?} has no name: {node:?}", node.role());
        assert_ne!(node.role(), accesskit::Role::Unknown);
    }
    assert!(focusable >= 14, "only {focusable} controls");
}

/// One frame of a wrapped row of long-labelled buttons on a 900x640 window,
/// drawn by `button`.
fn wrapped_row(
    ctx: &egui::Context,
    mut button: impl FnMut(&mut egui::Ui, &str) -> egui::Response,
) -> Vec<(egui::Id, egui::Rect)> {
    let input = egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(
            egui::Pos2::ZERO,
            egui::vec2(900.0, 640.0),
        )),
        ..Default::default()
    };
    let mut drawn = Vec::new();
    let _ = ctx.run(input, |ctx| {
        egui::CentralPanel::default().show(ctx, |ui| {
            drawn.clear();
            ui.horizontal_wrapped(|ui| {
                for index in 0..12 {
                    let response = button(ui, &format!("Archive the record {index}"));
                    drawn.push((response.id, response.rect));
                }
            });
        });
    });
    drawn
}

#[test]
fn a_role_changes_neither_the_id_nor_the_wrapping_of_a_button() {
    let neutral = wrapped_row(&egui::Context::default(), |ui, text| ui.button(text));
    assert!(
        neutral.last().unwrap().1.top() > neutral[0].1.top(),
        "wraps"
    );
    for role in [ActionRole::Primary, ActionRole::Destructive] {
        let ctx = egui::Context::default();
        let drawn = wrapped_row(&ctx, |ui, text| button::add(ui, role, true, text));
        assert_eq!(drawn, neutral, "{role:?}");
    }
}

#[test]
fn the_focus_survives_a_change_of_role() {
    let ctx = egui::Context::default();
    let drawn = wrapped_row(&ctx, |ui, text| ui.button(text));
    let focused = drawn[3].0;
    ctx.memory_mut(|memory| memory.request_focus(focused));
    for _ in 0..3 {
        wrapped_row(&ctx, |ui, text| {
            button::add(ui, ActionRole::Destructive, true, text)
        });
        assert_eq!(ctx.memory(|memory| memory.focused()), Some(focused));
    }
}

#[test]
fn a_focused_role_button_keeps_the_focus_outline() {
    let ctx = egui::Context::default();
    let outline = egui::Stroke::new(2.0_f32, egui::Color32::from_rgb(1, 2, 3));
    ctx.all_styles_mut(|style| style.visuals.widgets.active.bg_stroke = outline);
    for role in [ActionRole::Primary, ActionRole::Destructive] {
        let frame = || {
            let mut id = None;
            let output = ctx.run(egui::RawInput::default(), |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    id = Some(button::add(ui, role, true, "Discard").id);
                });
            });
            (id.expect("a button"), output.shapes)
        };
        let id = frame().0;
        ctx.memory_mut(|memory| memory.request_focus(id));
        let shapes = frame().1;
        let ringed = shapes.iter().any(
            |clipped| matches!(&clipped.shape, egui::Shape::Rect(rect) if rect.stroke == outline),
        );
        assert!(ringed, "{role:?}");
    }
}

// --- TASK-11: fixed commit bar frame (C-7), Ctrl+S modal guard (FR-30), radio names (C-8) ---

const BAR: f32 = 56.0;
/// egui clips a scroll area this far outside its viewport.
const CLIP_MARGIN: f32 = 3.0;

fn screen(width: f32, height: f32) -> egui::RawInput {
    egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(
            egui::Pos2::ZERO,
            egui::vec2(width, height),
        )),
        ..Default::default()
    }
}

struct Framed {
    page: egui::Rect,
    bar: egui::Rect,
    viewport: egui::Rect,
    order: Vec<&'static str>,
}

/// Three passes of an editor with a body much taller than the window, the
/// body scrolled by `scroll` points (negative: towards the end).
fn editor_frames(width: f32, height: f32, scroll: f32) -> Framed {
    let ctx = egui::Context::default();
    let mut seen = Framed {
        page: egui::Rect::NOTHING,
        bar: egui::Rect::NOTHING,
        viewport: egui::Rect::NOTHING,
        order: Vec::new(),
    };
    for _ in 0..3 {
        seen.order.clear();
        let _ = ctx.run(screen(width, height), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                seen.page = ui.available_rect_before_wrap();
                let order = std::cell::RefCell::new(Vec::new());
                let body = |ui: &mut egui::Ui| {
                    order.borrow_mut().push("body");
                    seen.viewport = ui.clip_rect();
                    for row in 0..80 {
                        ui.label(format!("row {row}"));
                    }
                    ui.scroll_with_delta(egui::vec2(0.0, scroll));
                };
                let mut bar_rect = egui::Rect::NOTHING;
                let bar = |ui: &mut egui::Ui| {
                    order.borrow_mut().push("bar");
                    bar_rect = ui.max_rect();
                };
                form::editor(ui, egui::Id::new("editor"), body, bar);
                seen.bar = bar_rect;
                seen.order = order.into_inner();
            });
        });
    }
    seen
}

#[test]
fn the_editor_bar_is_56_points_inside_the_page_at_any_scroll() {
    for (width, height) in [(900.0, 640.0), (1440.0, 900.0)] {
        for scroll in [0.0, -300.0, -100_000.0] {
            let seen = editor_frames(width, height, scroll);
            assert_eq!(seen.bar.height(), BAR, "{width}x{height} at {scroll}");
            assert!(seen.page.contains_rect(seen.bar), "{width}x{height}");
            assert_eq!(seen.bar.bottom(), seen.page.bottom());
            assert!(seen.viewport.bottom() <= seen.bar.top() + CLIP_MARGIN + 0.5);
            assert_eq!(seen.order, ["body", "bar"], "the body is drawn first");
        }
    }
}

#[test]
fn a_short_window_keeps_a_36_point_body_and_the_bar_inside() {
    let seen = editor_frames(900.0, 100.0, 0.0);
    assert!(seen.page.height() < BAR + 36.0, "{:?}", seen.page);
    assert!(seen.page.contains_rect(seen.bar));
    assert!(seen.bar.top() >= seen.page.top() + 36.0 - 0.5);
    let height = seen.viewport.height();
    assert!(
        (36.0..=36.0 + 2.0 * CLIP_MARGIN + 0.5).contains(&height),
        "{height}"
    );
}

fn ctrl_s() -> egui::Event {
    egui::Event::Key {
        key: egui::Key::S,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: egui::Modifiers::COMMAND,
    }
}

/// One frame with the commit bar. Returns what it asked for and whether the
/// S key was still unconsumed after it.
fn bar_frame(
    ctx: &egui::Context,
    pressed: bool,
    saving: bool,
    dialog_after: bool,
) -> (Option<form::Commit>, bool) {
    let mut input = screen(900.0, 640.0);
    if pressed {
        input.events.push(ctrl_s());
    }
    let (mut asked, mut left) = (None, false);
    let texts = catalog(Language::En);
    let _ = ctx.run(input, |ctx| {
        egui::CentralPanel::default().show(ctx, |ui| {
            asked = form::commit_bar(ui, true, saving, texts);
            left = ui.input(|input| input.key_pressed(egui::Key::S));
        });
        if dialog_after {
            let archive = Confirmation {
                id: "archive",
                title: "Archive",
                consequences: &["It stays in history."],
                accept: "Archive",
                role: ActionRole::Primary,
            };
            dialog::show(ctx, &archive, &mut false, texts);
        }
    });
    (asked, left)
}

#[test]
fn ctrl_s_with_no_modal_saves_once() {
    let ctx = egui::Context::default();
    bar_frame(&ctx, false, false, false);
    let (asked, left) = bar_frame(&ctx, true, false, false);
    assert_eq!(asked, Some(form::Commit::Save));
    assert!(!left, "the key is consumed");
    assert_eq!(bar_frame(&ctx, false, false, false).0, None);
}

#[test]
fn ctrl_s_while_a_save_is_pending_sends_nothing() {
    let ctx = egui::Context::default();
    bar_frame(&ctx, false, true, false);
    assert_eq!(bar_frame(&ctx, true, true, false).0, None);
}

#[test]
fn ctrl_s_behind_a_shell_modal_sends_nothing_even_when_it_opened_this_frame() {
    let ctx = egui::Context::default();
    bar_frame(&ctx, false, false, false);
    form::set_shell_modal(&ctx, true);
    let (asked, left) = bar_frame(&ctx, true, false, false);
    assert_eq!(asked, None);
    assert!(left, "the key stays unconsumed for the modal");
    form::set_shell_modal(&ctx, false);
    assert_eq!(
        bar_frame(&ctx, true, false, false).0,
        Some(form::Commit::Save)
    );
}

#[test]
fn ctrl_s_behind_a_c51_modal_sends_nothing_and_saves_again_after_it_closes() {
    let ctx = egui::Context::default();
    bar_frame(&ctx, false, false, true);
    bar_frame(&ctx, false, false, true);
    let (asked, left) = bar_frame(&ctx, true, false, true);
    assert_eq!(asked, None);
    assert!(left);
    // Closed: it is no longer drawn.
    bar_frame(&ctx, false, false, false);
    bar_frame(&ctx, false, false, false);
    assert_eq!(
        bar_frame(&ctx, true, false, false).0,
        Some(form::Commit::Save)
    );
}

#[test]
fn radio_names_join_the_option_and_the_group_and_are_distinct() {
    for language in [Language::En, Language::It] {
        let texts = catalog(language);
        let ctx = egui::Context::default();
        ctx.enable_accesskit();
        let mut update = None;
        for _ in 0..2 {
            let output = ctx.run(screen(900.0, 640.0), |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    for group in ["Kind", "Period"] {
                        for option in ["One", "Two"] {
                            form::radio(ui, option == "One", option, group, texts);
                        }
                    }
                });
            });
            update = output.platform_output.accesskit_update;
        }
        let tree = update.expect("a tree");
        let mut names: Vec<String> = tree
            .nodes
            .iter()
            .filter(|(_, node)| node.role() == egui::accesskit::Role::RadioButton)
            .filter_map(|(_, node)| node.label().map(str::to_owned))
            .collect();
        names.sort();
        assert_eq!(
            names,
            ["One, Kind", "One, Period", "Two, Kind", "Two, Period"]
        );
    }
}

/// The x of the first control of each column that `form::columns` draws in a
/// ui this wide, and the right edge of the last one.
fn column_starts(width: f32) -> (Vec<f32>, f32) {
    let ctx = egui::Context::default();
    let seen = std::cell::RefCell::new((Vec::new(), 0.0_f32));
    let note = |ui: &mut egui::Ui| {
        let mut seen = seen.borrow_mut();
        seen.0.push(ui.cursor().left());
        seen.1 = seen.1.max(ui.max_rect().right());
    };
    let _ = ctx.run(screen(width, 640.0), |ctx| {
        egui::CentralPanel::default()
            .frame(egui::Frame::NONE)
            .show(ctx, |ui| form::columns(ui, note, note));
    });
    seen.into_inner()
}

#[test]
fn a_form_has_one_column_below_960_of_content_width_and_two_from_960() {
    let (below, _) = column_starts(959.0);
    assert_eq!(below.len(), 2);
    assert_eq!(below[0], below[1], "one column: {below:?}");
    let (from, _) = column_starts(960.0);
    assert!(from[1] > from[0], "two columns: {from:?}");
    // A window narrower than the minimum draws without a panic.
    let (narrow, _) = column_starts(600.0);
    assert_eq!(narrow[0], narrow[1]);
}

#[test]
fn the_two_columns_of_a_form_keep_the_1200_point_maximum() {
    let (_, right) = column_starts(1500.0);
    assert!(right <= 1200.5, "{right}");
}
