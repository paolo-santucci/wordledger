//! Stale replies, list states and the accessible names of the widgets.

use eframe::egui::{self, accesskit};
use wl_backend_api::{BackendError, Cursor, FieldReason, Language, Page, WorkflowMode};

use super::conflict::{self, Difference};
use super::dialog::{self, Confirmation};
use super::form::{self, Field};
use super::grid::{self, Column, GridEvent, Row};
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
    let columns = [Column::text("Name", 160.0), Column::number("Total", 100.0)];
    let rows = |_| Row::new(["Aster", "85.00"]);
    grid::show(ui, "list", &columns, 2, Some(0), true, rows, texts);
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
        role: crate::widgets::button::ActionRole::Primary,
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

/// What the focused row reports after `key`.
fn row_key(key: egui::Key) -> Option<GridEvent> {
    let ctx = egui::Context::default();
    let frame = |key: Option<egui::Key>| {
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
            events,
            ..Default::default()
        };
        let mut event = None;
        let _ = ctx.run(input, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                let columns = [Column::text("Name", 160.0)];
                let rows = |_| Row::new(["Aster"]);
                let texts = catalog(Language::En);
                event = grid::show(ui, "list", &columns, 1, None, false, rows, texts);
            });
        });
        event
    };
    frame(None);
    frame(Some(egui::Key::Tab));
    frame(Some(key))
}

#[test]
fn space_selects_a_row_and_enter_opens_it() {
    assert_eq!(row_key(egui::Key::Space), Some(GridEvent::Select(0)));
    assert_eq!(row_key(egui::Key::Enter), Some(GridEvent::Open(0)));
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
