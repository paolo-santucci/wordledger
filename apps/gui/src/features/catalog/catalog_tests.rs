//! Catalog: which saves ask for confirmation, field errors, stale replies and
//! keyboard operation.

use wl_backend_api::*;

use super::harness::{Recorder, Screen};
use super::model::{Model, Names, Record};
use super::worker::{Reply, Request, handle};
use crate::features::Feature;
use crate::messages::Failure;
use crate::worker::{Command, RequestTag};

fn id(n: u8) -> RecordId {
    RecordId::from_bytes([n; 16])
}

fn unit(n: u8, name: &str, archived: bool) -> UnitView {
    UnitView {
        id: UnitId(id(n)),
        kind: Coded {
            value: Some(UnitKind::Words),
            code: "words".to_owned(),
            needs_review: false,
        },
        name: name.to_owned(),
        archived_at: archived.then(|| UtcTimestamp::from_unix_millis(0).expect("a time")),
        revision: 1,
    }
}

fn group() -> ServiceGroupView {
    ServiceGroupView {
        id: ServiceGroupId(id(30)),
        parent: None,
        name: "Editorial".to_owned(),
        archived_at: None,
        revision: 1,
    }
}

fn sent(screen: &mut Screen) -> Vec<(RequestTag, Request)> {
    screen
        .commands
        .drain(..)
        .filter_map(|command| match command {
            Command::Catalog(tag, request) => Some((tag, request)),
            _ => None,
        })
        .collect()
}

/// Answers every load with `rows`.
fn answer(screen: &mut Screen, model: &mut Model, rows: &[Record]) {
    screen.settle(model);
    for (tag, request) in sent(screen) {
        let reply = match request {
            Request::List { .. } => Reply::Page(Page {
                rows: rows.to_vec(),
                next: None,
                total: None,
            }),
            Request::Names => Reply::Names(Names {
                groups: vec![group()],
                units: vec![unit(20, "word", false), unit(21, "page", false)],
            }),
            _ => panic!("nothing else is loaded"),
        };
        model.apply(tag, Ok(reply));
    }
    screen.settle(model);
}

fn on_tab(tab: &'static str, rows: &[Record]) -> (Screen, Model) {
    let (mut screen, mut model) = (Screen::new(Language::En), Model::default());
    answer(&mut screen, &mut model, &[]);
    screen.press(&mut model, &screen.tr(tab));
    answer(&mut screen, &mut model, rows);
    (screen, model)
}

fn writes(screen: &mut Screen) -> Vec<(RequestTag, Request)> {
    let all = sent(screen);
    all.into_iter()
        .filter(|(_, request)| matches!(request, Request::Write(_)))
        .collect()
}

fn run(screen: &mut Screen, model: &mut Model) -> (String, String) {
    let mut queued = writes(screen);
    assert_eq!(queued.len(), 1, "one write at most");
    let (tag, request) = queued.remove(0);
    let backend = Recorder::default();
    model.apply(tag, handle(&backend, request));
    let mut recorded = backend.writes.take();
    let (write, execution) = recorded.remove(0);
    (write, format!("{execution:?}"))
}

fn owner() -> String {
    let execution = Some(Execution::Owner(UserConfirmed::by_owner()));
    format!("{execution:?}")
}

#[test]
fn a_group_and_a_service_are_saved_without_a_confirmation() {
    let (mut screen, mut model) = on_tab("catalog.tab.groups", &[]);
    screen.press(&mut model, &screen.tr("catalog.new"));
    let name = screen.required("field.service_group.name");
    screen.enter(&mut model, &name, "Legal");
    screen.press(&mut model, &screen.tr("shell.commit.save"));
    assert_eq!(
        run(&mut screen, &mut model),
        ("group Legal".to_owned(), "None".to_owned())
    );

    let (mut screen, mut model) = on_tab("catalog.tab.services", &[]);
    screen.press(&mut model, &screen.tr("catalog.new"));
    let choose = screen.required("field.service.group");
    screen.press(&mut model, &choose);
    screen.press(&mut model, "Editorial");
    let name = screen.required("field.service.name");
    screen.enter(&mut model, &name, "Review");
    let kind = screen.required("field.service.service_type");
    screen.enter(&mut model, &kind, "DTP");
    screen.press(&mut model, &screen.tr("shell.commit.save"));
    assert_eq!(
        run(&mut screen, &mut model),
        ("service Review".to_owned(), "None".to_owned())
    );
}

#[test]
fn a_unit_is_confirmed_in_c51_and_written_by_the_owner() {
    let (mut screen, mut model) = on_tab("catalog.tab.units", &[]);
    screen.press(&mut model, &screen.tr("catalog.new"));
    let name = screen.required("field.unit.name");
    screen.enter(&mut model, &name, "cartella");
    screen.press(&mut model, &screen.tr("shell.commit.save"));
    assert!(writes(&mut screen).is_empty());
    assert_eq!(
        screen.settle(&mut model).focused,
        screen.tr("policy.confirm.cancel")
    );
    screen.press(&mut model, &screen.tr("catalog.confirm.save_accept"));
    assert_eq!(
        run(&mut screen, &mut model),
        ("unit cartella".to_owned(), owner())
    );
}

#[test]
fn a_ratio_is_read_in_the_regional_format() {
    let (mut screen, mut model) = (Screen::new(Language::It), Model::default());
    answer(&mut screen, &mut model, &[]);
    screen.press(&mut model, &screen.tr("catalog.tab.ratios"));
    answer(&mut screen, &mut model, &[]);
    screen.press(&mut model, &screen.tr("catalog.new"));
    let from = screen.required("field.ratio.from");
    screen.press(&mut model, &from);
    screen.press(&mut model, "page");
    let to = screen.required("field.ratio.to");
    screen.press(&mut model, &to);
    screen.press(&mut model, "word");
    let ratio = screen.required("field.ratio.ratio");
    screen.enter(&mut model, &ratio, "1.250,5");
    screen.press(&mut model, &screen.tr("shell.commit.save"));
    screen.press(&mut model, &screen.tr("catalog.confirm.save_accept"));
    assert_eq!(
        run(&mut screen, &mut model),
        ("ratio 1250.5".to_owned(), owner())
    );
}

#[test]
fn editing_and_archiving_a_unit_ask_first() {
    let rows = [Record::Unit(unit(20, "word", false))];
    let (mut screen, mut model) = on_tab("catalog.tab.units", &rows);
    screen.press(&mut model, "word");
    screen.press(&mut model, &screen.tr("catalog.edit"));
    let name = screen.required("field.unit.name");
    screen.enter(&mut model, &name, "s");
    screen.press(&mut model, &screen.tr("shell.commit.save"));
    screen.press(&mut model, &screen.tr("catalog.confirm.save_accept"));
    assert_eq!(
        run(&mut screen, &mut model),
        ("update unit".to_owned(), owner())
    );

    let (mut screen, mut model) = on_tab("catalog.tab.units", &rows);
    screen.press(&mut model, "word");
    screen.press(&mut model, &screen.tr("catalog.archive"));
    assert!(writes(&mut screen).is_empty());
    screen.press(&mut model, &screen.tr("policy.confirm.cancel"));
    assert!(writes(&mut screen).is_empty());
    screen.press(&mut model, &screen.tr("catalog.archive"));
    screen.press(&mut model, &screen.tr("catalog.archive"));
    assert_eq!(
        run(&mut screen, &mut model),
        ("archive unit".to_owned(), owner())
    );
}

#[test]
fn an_archived_unit_is_named_and_unarchived_after_c51() {
    let rows = [Record::Unit(unit(20, "word", true))];
    let (mut screen, mut model) = on_tab("catalog.tab.units", &rows);
    assert!(
        screen
            .settle(&mut model)
            .shows(&screen.tr("catalog.status.archived"))
    );
    screen.press(&mut model, "word");
    screen.press(&mut model, &screen.tr("catalog.unarchive"));
    screen.press(&mut model, &screen.tr("catalog.unarchive"));
    assert_eq!(
        run(&mut screen, &mut model),
        ("unarchive unit".to_owned(), owner())
    );
}

#[test]
fn a_refused_name_is_shown_beside_it_and_the_draft_is_kept() {
    let (mut screen, mut model) = on_tab("catalog.tab.groups", &[]);
    screen.press(&mut model, &screen.tr("catalog.new"));
    screen.press(&mut model, &screen.tr("shell.commit.save"));
    assert!(writes(&mut screen).is_empty(), "an empty name is not sent");
    assert!(
        screen
            .settle(&mut model)
            .shows(&screen.tr("field_reason.required"))
    );
    let name = screen.required("field.service_group.name");
    screen.enter(&mut model, &name, "Legal");
    screen.press(&mut model, &screen.tr("shell.commit.save"));
    let (tag, _) = writes(&mut screen).remove(0);
    model.apply(
        RequestTag {
            seq: tag.seq - 1,
            ..tag
        },
        Ok(Reply::Written),
    );
    assert!(model.is_saving());
    let cycle = BackendError::Rule(RuleViolation::HierarchyCycle);
    model.apply(tag, Err(Failure::from(cycle)));
    assert!(model.is_dirty() && !model.is_saving());
    assert!(screen.settle(&mut model).shows("Legal"));
}

#[test]
fn cancel_asks_the_shell_to_leave_the_editor() {
    let (mut screen, mut model) = on_tab("catalog.tab.groups", &[]);
    screen.press(&mut model, &screen.tr("catalog.new"));
    screen.press(&mut model, &screen.tr("shell.commit.cancel"));
    assert_eq!(screen.left, Some(crate::shell::Leave::Editor));
    model.close_editor();
    assert!(screen.settle(&mut model).shows(&screen.tr("catalog.new")));
}

#[test]
fn the_list_of_a_previous_tab_is_dropped() {
    let (mut screen, mut model) = (Screen::new(Language::En), Model::default());
    screen.settle(&mut model);
    let (late, _) = sent(&mut screen).remove(0);
    screen.press(&mut model, &screen.tr("catalog.tab.units"));
    model.apply(
        late,
        Ok(Reply::Page(Page {
            rows: vec![Record::Group(group())],
            next: None,
            total: None,
        })),
    );
    assert!(model.rows().is_empty());
}

#[test]
fn a_conflict_names_the_records_and_never_shows_identifiers() {
    let rows = [Record::Unit(unit(20, "word", false))];
    let (mut screen, mut model) = on_tab("catalog.tab.units", &rows);
    screen.press(&mut model, "word");
    screen.press(&mut model, &screen.tr("catalog.edit"));
    let name = screen.required("field.unit.name");
    screen.enter(&mut model, &name, "s");
    screen.press(&mut model, &screen.tr("shell.commit.save"));
    screen.press(&mut model, &screen.tr("catalog.confirm.save_accept"));
    let (tag, _) = writes(&mut screen).remove(0);
    model.apply(tag, Err(Failure::from(BackendError::Conflict)));
    screen.settle(&mut model);
    let (tag, _) = sent(&mut screen).pop().expect("the current record");
    let mut current = unit(20, "cartella", false);
    current.kind.value = Some(UnitKind::Pages);
    model.apply(tag, Ok(Reply::Current(Record::Unit(current))));
    let shown = screen.settle(&mut model);
    assert!(shown.shows(&screen.tr("catalog.kind.pages")));
    assert!(shown.shows("cartella"));
    screen.press(&mut model, &screen.tr("shell.conflict.reload"));
    assert!(!model.is_dirty());
}

#[test]
fn filters_and_further_pages_are_asked_from_the_keyboard() {
    let (mut screen, mut model) = (Screen::new(Language::En), Model::default());
    screen.settle(&mut model);
    let (tag, _) = sent(&mut screen).remove(0);
    let page = Page {
        rows: vec![Record::Group(group())],
        next: Some(Cursor("next".to_owned())),
        total: None,
    };
    model.apply(tag, Ok(Reply::Page(page)));
    screen.press(&mut model, &screen.tr("shell.grid.more"));
    let (tag, request) = sent(&mut screen).pop().expect("the next page");
    assert!(matches!(
        request,
        Request::List {
            cursor: Some(_),
            ..
        }
    ));
    model.apply(tag, Err(Failure::from(BackendError::Busy)));
    screen.press(&mut model, &screen.tr("shell.state.retry"));
    assert!(sent(&mut screen).iter().any(|(_, request)| matches!(
        request,
        Request::List {
            cursor: Some(_),
            ..
        }
    )));
    screen.press(&mut model, &screen.tr("catalog.filter.archived"));
    let asked = sent(&mut screen);
    assert!(asked.iter().any(|(_, request)| matches!(
        request,
        Request::List {
            archived: ArchivedFilter::Archived,
            ..
        }
    )));
}
