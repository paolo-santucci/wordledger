//! Catalog: which saves ask for confirmation, field errors, stale replies and
//! keyboard operation.

use wl_backend_api::*;

use super::harness::{Recorder, Screen};
use super::model::{Model, Names, Record};
use super::worker::{Reply, Request, handle};
use crate::features::{Feature, PageLayout};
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
    on_tab_in(Screen::new(Language::En), tab, rows)
}

fn on_tab_in(mut screen: Screen, tab: &'static str, rows: &[Record]) -> (Screen, Model) {
    let mut model = Model::default();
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
fn a_row_of_another_kind_than_the_tab_leaves_the_missing_cells_empty() {
    // A unit has two texts; the services tab has a column at index 3.
    let rows = [Record::Unit(unit(20, "word", false))];
    let (mut screen, mut model) = on_tab("catalog.tab.services", &rows);
    let frame = screen.settle(&mut model);
    assert!(frame.shows("word"), "the name column still reads the row");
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

// --- TASK-13: the commit bar of the catalog editors stays in the window (FR-17, FR-18) ---

/// The sizes of the window; the last one is shorter than any editor.
const WINDOWS: [(f32, f32); 3] = [(900.0, 640.0), (1440.0, 900.0), (900.0, 300.0)];

#[test]
fn every_catalog_editor_keeps_its_commit_bar_in_the_window() {
    for tab in [
        "catalog.tab.groups",
        "catalog.tab.services",
        "catalog.tab.units",
        "catalog.tab.ratios",
    ] {
        for (width, height) in WINDOWS {
            let screen = Screen::windowed(Language::En, width, height);
            let (mut screen, mut model) = on_tab_in(screen, tab, &[]);
            screen.press(&mut model, &screen.tr("catalog.new"));
            let save = screen.tr("shell.commit.save");
            super::harness::assert_fixed_bar(&mut screen, &mut model, &save);
            model.close_editor();
            assert_eq!(model.page_layout(), PageLayout::ShellScroll, "{tab}");
        }
    }
}

// --- TASK-20: the destructive role of record rows (FR-27) and the role of each C51 write (FR-28) ---

/// C11 and C12 as a test sees them: which buttons a feature paints with the
/// primary or the destructive fill, found where their accessible nodes are.
/// A disabled button is drawn faded, so only enabled ones are recognised.
mod roles {
    use eframe::egui::{self, accesskit};
    use wl_backend_api::Language;

    use crate::features::{Context, Feature};
    use crate::widgets::button::ActionRole;
    use crate::widgets::palette::{ColorRole, Role};
    use crate::worker::{Command, Tags};

    /// Light, then dark.
    pub const THEMES: [bool; 2] = [false, true];

    pub struct Drawn {
        pub name: String,
        pub rect: egui::Rect,
        pub role: Option<ActionRole>,
    }

    fn filled(shape: &egui::Shape, wanted: egui::Color32, found: &mut Vec<egui::Rect>) {
        match shape {
            egui::Shape::Rect(rect) if rect.fill == wanted => found.push(rect.rect),
            egui::Shape::Vec(inner) => inner.iter().for_each(|shape| filled(shape, wanted, found)),
            _ => {}
        }
    }

    /// Every button of `feature` in the light or the dark theme, with the role
    /// it is drawn in.
    pub fn buttons(
        feature: &mut impl Feature,
        (tags, commands): (&mut Tags, &mut Vec<Command>),
        language: Language,
        dark: bool,
    ) -> Vec<Drawn> {
        let ctx = egui::Context::default();
        ctx.enable_accesskit();
        ctx.set_theme(if dark {
            egui::Theme::Dark
        } else {
            egui::Theme::Light
        });
        let mut output = None;
        // Dialogs are measured in their first frames.
        for _ in 0..40 {
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(900.0, 4000.0),
                )),
                ..Default::default()
            };
            output = Some(ctx.run(input, |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    let mut cx = Context::new(language, &mut *tags, &mut *commands);
                    feature.show(ui, &mut cx);
                });
            }));
        }
        let output = output.expect("a frame");
        let fills = [
            (ActionRole::Primary, ColorRole::Accent),
            (ActionRole::Destructive, ColorRole::DangerBg),
        ]
        .map(|(role, colour)| {
            let wanted = Role::of_role(colour).of(dark);
            let mut found = Vec::new();
            for clipped in &output.shapes {
                filled(&clipped.shape, wanted, &mut found);
            }
            (role, found)
        });
        let update = output.platform_output.accesskit_update.expect("a tree");
        let point = |x: f64, y: f64| egui::pos2(x as f32, y as f32);
        update
            .nodes
            .iter()
            .filter(|(_, node)| node.role() == accesskit::Role::Button)
            .filter_map(|(_, node)| {
                let bounds = node.bounds()?;
                let rect = egui::Rect::from_min_max(
                    point(bounds.x0, bounds.y0),
                    point(bounds.x1, bounds.y1),
                );
                let role = fills
                    .iter()
                    .find(|(_, found)| found.iter().any(|fill| fill.contains(rect.center())))
                    .map(|(role, _)| *role);
                Some(Drawn {
                    name: node.label()?.to_owned(),
                    rect,
                    role,
                })
            })
            .collect()
    }

    /// The names of the buttons in the destructive role.
    pub fn destructive(drawn: &[Drawn]) -> Vec<&str> {
        let found = drawn
            .iter()
            .filter(|button| button.role == Some(ActionRole::Destructive));
        found.map(|button| button.name.as_str()).collect()
    }

    /// The role of the button named `name`, which must be drawn.
    pub fn role_of(drawn: &[Drawn], name: &str) -> Option<ActionRole> {
        let found = drawn.iter().find(|button| button.name == name);
        found.unwrap_or_else(|| panic!("no button {name:?}")).role
    }

    /// The role of the accept button of the dialog that is open: the button on
    /// the row of Cancel, not a button of the page that has the same name.
    pub fn accept_role(drawn: &[Drawn], accept: &str, cancel: &str) -> Option<ActionRole> {
        let cancel = drawn.iter().find(|button| button.name == cancel);
        let cancel = cancel.expect("the dialog is open");
        let beside = |button: &&Drawn| {
            button.name == accept && (button.rect.center().y - cancel.rect.center().y).abs() < 1.0
        };
        drawn.iter().find(beside).expect("an accept").role
    }
}

use crate::widgets::button::ActionRole;

/// The buttons of the page in this theme, with the role each is drawn in.
fn drawn(screen: &mut Screen, model: &mut Model, dark: bool) -> Vec<roles::Drawn> {
    let language = screen.language;
    roles::buttons(
        model,
        (&mut screen.tags, &mut screen.commands),
        language,
        dark,
    )
}

/// The role of the accept button of the C51 dialog that is open.
fn accept_role(
    screen: &mut Screen,
    model: &mut Model,
    dark: bool,
    accept: &'static str,
) -> Option<ActionRole> {
    let buttons = drawn(screen, model, dark);
    roles::accept_role(
        &buttons,
        &screen.tr(accept),
        &screen.tr("policy.confirm.cancel"),
    )
}

/// FR-28, EC-46: save, unarchive and archive in one session are confirmed
/// with the role of each write.
#[test]
fn the_accept_of_each_write_in_one_session_takes_the_role_of_that_write() {
    let rows = [
        Record::Unit(unit(20, "word", false)),
        Record::Unit(unit(21, "page", true)),
    ];
    for dark in roles::THEMES {
        let (mut screen, mut model) = on_tab("catalog.tab.units", &rows);
        screen.press(&mut model, "word");
        screen.press(&mut model, &screen.tr("catalog.edit"));
        let name = screen.required("field.unit.name");
        screen.enter(&mut model, &name, "s");
        screen.press(&mut model, &screen.tr("shell.commit.save"));
        let save = accept_role(&mut screen, &mut model, dark, "catalog.confirm.save_accept");
        screen.press(&mut model, &screen.tr("policy.confirm.cancel"));
        model.close_editor();
        screen.settle(&mut model);

        screen.press(&mut model, "page");
        screen.press(&mut model, &screen.tr("catalog.unarchive"));
        let unarchive = accept_role(&mut screen, &mut model, dark, "catalog.unarchive");
        screen.press(&mut model, &screen.tr("policy.confirm.cancel"));

        screen.press(&mut model, "word");
        screen.press(&mut model, &screen.tr("catalog.archive"));
        let archive = accept_role(&mut screen, &mut model, dark, "catalog.archive");
        assert_eq!(
            (save, unarchive, archive),
            (
                Some(ActionRole::Primary),
                Some(ActionRole::Primary),
                Some(ActionRole::Destructive)
            ),
            "dark: {dark}"
        );
    }
}

/// FR-27: archiving is drawn in the destructive role; its neighbours are not.
#[test]
fn archive_is_destructive_and_edit_and_unarchive_are_not_in_both_themes() {
    for dark in roles::THEMES {
        let rows = [Record::Unit(unit(20, "word", false))];
        let (mut screen, mut model) = on_tab("catalog.tab.units", &rows);
        screen.press(&mut model, "word");
        let buttons = drawn(&mut screen, &mut model, dark);
        assert_eq!(
            roles::destructive(&buttons),
            [screen.tr("catalog.archive")],
            "dark: {dark}"
        );
        assert_eq!(roles::role_of(&buttons, &screen.tr("catalog.edit")), None);

        let rows = [Record::Unit(unit(21, "page", true))];
        let (mut screen, mut model) = on_tab("catalog.tab.units", &rows);
        screen.press(&mut model, "page");
        let buttons = drawn(&mut screen, &mut model, dark);
        assert!(roles::destructive(&buttons).is_empty(), "dark: {dark}");
        assert_eq!(
            roles::role_of(&buttons, &screen.tr("catalog.unarchive")),
            None
        );
    }
}

/// FR-46, FR-47, NFR-02, NFR-03: every state of the module fits both window
/// sizes in both languages (bible 3.1, C31).
#[test]
fn catalog_scenes_fit_both_window_sizes_in_both_languages() {
    for size in [
        crate::layout_tests::Size::Min,
        crate::layout_tests::Size::Wide,
    ] {
        for language in [Language::It, Language::En] {
            for scene in [
                "catalog groups",
                "new group",
                "new service",
                "new unit",
                "new ratio",
                "unit edit",
            ] {
                let found = crate::layout_tests::run_scene(
                    crate::shell::Route::Catalog,
                    scene,
                    size,
                    language,
                );
                assert!(found.is_empty(), "{scene} {size:?} {language:?}: {found:?}");
            }
        }
    }
}

/// The page root has one scroll owner, no wrapped row holds a frame and no
/// control has a literal pixel width.
#[test]
fn catalog_views_keep_the_layout_rules() {
    let sources: [(&str, &str); 1] = [("view.rs", include_str!("view.rs"))];
    for (name, source) in sources {
        let lines: Vec<&str> = source.lines().collect();
        for (at, line) in lines.iter().enumerate() {
            let wraps = line.contains("horizontal_wrapped");
            let framed = lines
                .iter()
                .skip(at)
                .take(8)
                .any(|next| next.contains("Frame"));
            assert!(!(wraps && framed), "{name}:{}: a wrapped frame", at + 1);
        }
        assert!(
            !source.contains("egui::ScrollArea"),
            "{name}: a scroll area beside the page's"
        );
        for width in [
            "desired_width(",
            "set_width(",
            "set_min_width(",
            "add_sized(",
        ] {
            for (at, _) in source.match_indices(width) {
                let next = source[at + width.len()..].chars().next();
                assert!(
                    !next.is_some_and(|c| c.is_ascii_digit()),
                    "{name}: a literal width"
                );
            }
        }
    }
}
