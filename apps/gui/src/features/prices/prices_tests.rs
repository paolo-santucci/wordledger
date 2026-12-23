//! Prices: confirmation, canonical decimals, the "no price" result, stale
//! replies, kept drafts and keyboard operation.

use wl_backend_api::*;

use super::model::{Model, Names, PriceRow};
use super::worker::{Reply, Request, handle};
use crate::features::catalog::harness::{Recorder, Screen};
use crate::features::{Feature, PageLayout};
use crate::messages::Failure;
use crate::worker::{Command, RequestTag};

fn id(n: u8) -> RecordId {
    RecordId::from_bytes([n; 16])
}

fn price(n: u8, client: Option<u8>, archived: bool) -> PriceRow {
    PriceRow {
        price: PriceView {
            id: PriceId(id(n)),
            client: client.map(|n| ClientId(id(n))),
            service: ServiceId(id(10)),
            unit: UnitId(id(20)),
            currency: "EUR".to_owned(),
            unit_price: "0.085".to_owned(),
            archived_at: archived.then(|| UtcTimestamp::from_unix_millis(0).expect("a time")),
            revision: 3,
        },
        client_name: client.map(|_| "Aster".to_owned()),
    }
}

fn names() -> Names {
    Names {
        groups: Vec::new(),
        services: vec![ServiceView {
            id: ServiceId(id(10)),
            group: ServiceGroupId(id(30)),
            name: "Translation".to_owned(),
            service_type: "DTP".to_owned(),
            source_language: None,
            target_language: None,
            archived_at: None,
            revision: 0,
        }],
        units: vec![UnitView {
            id: UnitId(id(20)),
            kind: Coded {
                value: Some(UnitKind::Words),
                code: "words".to_owned(),
                needs_review: false,
            },
            name: "word".to_owned(),
            archived_at: None,
            revision: 0,
        }],
    }
}

/// The prices requests queued since the last call.
fn sent(screen: &mut Screen) -> Vec<(RequestTag, Request)> {
    screen
        .commands
        .drain(..)
        .filter_map(|command| match command {
            Command::Prices(tag, request) => Some((tag, request)),
            _ => None,
        })
        .collect()
}

/// A screen whose list and names have been answered.
fn loaded(language: Language, rows: Vec<PriceRow>) -> (Screen, Model) {
    loaded_in(Screen::new(language), rows)
}

fn loaded_in(mut screen: Screen, rows: Vec<PriceRow>) -> (Screen, Model) {
    let mut model = Model::default();
    screen.settle(&mut model);
    for (tag, request) in sent(&mut screen) {
        let reply = match request {
            Request::List { .. } => Reply::Page(Page {
                rows: rows.clone(),
                next: None,
                total: None,
            }),
            Request::Names => Reply::Names(names()),
            _ => panic!("nothing else is loaded"),
        };
        model.apply(tag, Ok(reply));
    }
    screen.settle(&mut model);
    (screen, model)
}

fn writes(screen: &mut Screen) -> Vec<(RequestTag, Request)> {
    let all = sent(screen);
    all.into_iter()
        .filter(|(_, request)| matches!(request, Request::Write(_)))
        .collect()
}

/// Runs the queued write on the worker and says how it was authorised.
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

fn fill_new_price(screen: &mut Screen, model: &mut Model, price: &str) {
    screen.press(model, &screen.tr("prices.new"));
    let choose = screen.required("field.price.service");
    screen.press(model, &choose);
    screen.press(model, "Translation");
    let choose = screen.required("field.price.unit");
    screen.press(model, &choose);
    screen.press(model, "word");
    let field = screen.required("field.price.unit_price");
    screen.enter(model, &field, price);
}

#[test]
fn an_italian_rate_is_confirmed_in_c51_and_sent_canonical_by_the_owner() {
    let (mut screen, mut model) = loaded(Language::It, Vec::new());
    fill_new_price(&mut screen, &mut model, "0,0855");
    screen.press(&mut model, &screen.tr("shell.commit.save"));
    assert!(writes(&mut screen).is_empty(), "nothing before C51");
    let dialog = screen.settle(&mut model);
    assert_eq!(dialog.focused, screen.tr("policy.confirm.cancel"));
    screen.press(&mut model, &screen.tr("prices.confirm.create_accept"));
    let (write, execution) = run(&mut screen, &mut model);
    assert_eq!(write, "price 0.0855 EUR");
    assert_eq!(execution, owner());
}

#[test]
fn cancelling_c51_writes_nothing_and_keeps_the_draft() {
    let (mut screen, mut model) = loaded(Language::En, Vec::new());
    fill_new_price(&mut screen, &mut model, "0.09");
    screen.press(&mut model, &screen.tr("shell.commit.save"));
    screen.press(&mut model, &screen.tr("policy.confirm.cancel"));
    assert!(writes(&mut screen).is_empty());
    assert!(model.is_dirty());
}

#[test]
fn a_failed_save_keeps_the_draft_and_a_stale_reply_changes_nothing() {
    let (mut screen, mut model) = loaded(Language::En, Vec::new());
    fill_new_price(&mut screen, &mut model, "0.09");
    screen.press(&mut model, &screen.tr("shell.commit.save"));
    screen.press(&mut model, &screen.tr("prices.confirm.create_accept"));
    let (tag, _) = writes(&mut screen).remove(0);
    let stale = RequestTag {
        seq: tag.seq - 1,
        ..tag
    };
    model.apply(stale, Ok(Reply::Written));
    assert!(model.is_saving() && model.is_dirty());
    model.apply(tag, Err(Failure::from(BackendError::Storage)));
    assert!(!model.is_saving() && model.is_dirty());
    let shown = screen.settle(&mut model);
    assert!(shown.shows("0.09"));
    assert!(
        shown.shows(
            Failure::from(BackendError::Storage).message(crate::i18n::catalog(Language::En))
        )
    );
}

#[test]
fn an_unreadable_rate_is_shown_beside_the_field_and_sends_nothing() {
    let (mut screen, mut model) = loaded(Language::It, Vec::new());
    fill_new_price(&mut screen, &mut model, "0.0855");
    screen.press(&mut model, &screen.tr("shell.commit.save"));
    let shown = screen.settle(&mut model);
    assert!(shown.shows(&screen.tr("field_reason.malformed")));
    assert!(writes(&mut screen).is_empty());
}

#[test]
fn editing_a_rate_changes_only_the_rate_after_confirmation() {
    let (mut screen, mut model) = loaded(Language::It, vec![price(1, None, false)]);
    screen.press(&mut model, "Translation");
    screen.press(&mut model, &screen.tr("prices.edit"));
    assert!(screen.settle(&mut model).shows("0,085"), "regional display");
    let field = screen.required("field.price.unit_price");
    screen.enter(&mut model, &field, "5");
    screen.press(&mut model, &screen.tr("shell.commit.save"));
    screen.press(&mut model, &screen.tr("prices.confirm.update_accept"));
    let (write, execution) = run(&mut screen, &mut model);
    assert!(
        write.starts_with("update price ") && write.contains('5'),
        "{write}"
    );
    assert_eq!(execution, owner());
}

#[test]
fn archive_and_unarchive_ask_first() {
    for (archived, button, accept, expected) in [
        (false, "prices.archive", "prices.archive", "archive price"),
        (
            true,
            "prices.unarchive",
            "prices.unarchive",
            "unarchive price",
        ),
    ] {
        let (mut screen, mut model) = loaded(Language::En, vec![price(1, None, archived)]);
        screen.press(&mut model, "Translation");
        screen.press(&mut model, &screen.tr(button));
        assert!(writes(&mut screen).is_empty());
        assert_eq!(
            screen.settle(&mut model).focused,
            screen.tr("policy.confirm.cancel")
        );
        // The dialog's own button is the next one after Cancel.
        screen.press(&mut model, &screen.tr(accept));
        assert_eq!(run(&mut screen, &mut model), (expected.to_owned(), owner()));
    }
}

#[test]
fn general_prices_are_copied_to_a_client_after_a_preview() {
    let (mut screen, mut model) = loaded(Language::En, vec![price(1, None, false)]);
    screen.press(&mut model, &screen.tr("prices.copy_all"));
    let (tag, request) = sent(&mut screen).pop().expect("a client search");
    assert!(matches!(request, Request::Clients { .. }));
    let choice = (ClientId(id(9)), "Aster".to_owned(), "CL-1".to_owned());
    let page = Page {
        rows: vec![choice],
        next: None,
        total: None,
    };
    model.apply(tag, Ok(Reply::Clients(page)));
    screen.press(&mut model, "Aster · CL-1");
    assert!(writes(&mut screen).is_empty(), "C51 first");
    screen.press(&mut model, &screen.tr("prices.confirm.copy_accept"));
    assert_eq!(run(&mut screen, &mut model), ("copy 1".to_owned(), owner()));
}

#[test]
fn a_rate_lookup_without_a_price_says_so_instead_of_showing_zero() {
    let (mut screen, mut model) = loaded(Language::En, Vec::new());
    screen.press(&mut model, &screen.tr("prices.lookup"));
    let choose = screen.required("field.price.service");
    screen.press(&mut model, &choose);
    screen.press(&mut model, "Translation");
    let choose = screen.required("field.price.unit");
    screen.press(&mut model, &choose);
    screen.press(&mut model, "word");
    screen.press(&mut model, &screen.tr("prices.lookup_run"));
    let (tag, request) = sent(&mut screen).pop().expect("a lookup");
    assert!(matches!(request, Request::Resolve(_)));
    let none = PriceResolution {
        source: ResolutionSource::None,
        price: None,
    };
    let stale = RequestTag {
        seq: tag.seq - 1,
        ..tag
    };
    model.apply(stale, Ok(Reply::Resolved(none.clone())));
    assert!(
        !screen
            .settle(&mut model)
            .shows(&screen.tr("pricing.no_price"))
    );
    model.apply(tag, Ok(Reply::Resolved(none)));
    let shown = screen.settle(&mut model);
    assert!(shown.shows(&screen.tr("pricing.no_price")));
    assert!(shown.shows(&screen.tr("shell.value.unavailable")));
    assert!(!shown.shows("0.00"));
    screen.press(&mut model, &screen.tr("shell.commit.cancel"));
    assert!(screen.settle(&mut model).shows(&screen.tr("prices.new")));
}

#[test]
fn a_conflict_compares_and_never_overwrites_silently() {
    let (mut screen, mut model) = loaded(Language::En, vec![price(1, None, false)]);
    screen.press(&mut model, "Translation");
    screen.press(&mut model, &screen.tr("prices.edit"));
    let field = screen.required("field.price.unit_price");
    screen.enter(&mut model, &field, "5");
    screen.press(&mut model, &screen.tr("shell.commit.save"));
    screen.press(&mut model, &screen.tr("prices.confirm.update_accept"));
    let (tag, _) = writes(&mut screen).remove(0);
    model.apply(tag, Err(Failure::from(BackendError::Conflict)));
    screen.settle(&mut model);
    let (tag, request) = sent(&mut screen).pop().expect("the current record");
    assert!(matches!(request, Request::Current(_)));
    let mut current = price(1, None, false);
    current.price.unit_price = "0.099".to_owned();
    current.price.revision = 4;
    model.apply(tag, Ok(Reply::Current(current)));
    assert!(screen.settle(&mut model).shows("0.099"));
    screen.press(&mut model, &screen.tr("shell.conflict.keep"));
    assert!(model.is_dirty());
    screen.press(&mut model, &screen.tr("shell.commit.save"));
    screen.press(&mut model, &screen.tr("prices.confirm.update_accept"));
    let (_, request) = writes(&mut screen).remove(0);
    assert!(format!("{request:?}").contains("Update"), "{request:?}");
    assert!(format!("{request:?}").contains(", 4,"), "{request:?}");
}

#[test]
fn a_stale_list_is_dropped_and_invalidation_keeps_the_draft() {
    let (mut screen, mut model) = loaded(Language::En, Vec::new());
    fill_new_price(&mut screen, &mut model, "1");
    model.invalidate();
    assert!(model.is_dirty());
    let late = RequestTag {
        view: "prices_list",
        seq: 1,
        draft: None,
    };
    let page = Page {
        rows: vec![price(1, None, false)],
        next: None,
        total: None,
    };
    model.apply(late, Ok(Reply::Page(page)));
    assert!(model.rows().is_empty());
}

#[test]
fn a_late_comparison_never_lands_on_another_record() {
    let rows = vec![price(1, None, false), price(2, Some(9), false)];
    let (mut screen, mut model) = loaded(Language::En, rows);
    screen.press(&mut model, "Translation");
    screen.press(&mut model, &screen.tr("prices.edit"));
    let field = screen.required("field.price.unit_price");
    screen.enter(&mut model, &field, "5");
    screen.press(&mut model, &screen.tr("shell.commit.save"));
    screen.press(&mut model, &screen.tr("prices.confirm.update_accept"));
    let (tag, _) = writes(&mut screen).remove(0);
    model.apply(tag, Err(Failure::from(BackendError::Conflict)));
    screen.settle(&mut model);
    let (tag, _) = sent(&mut screen).pop().expect("the current record");
    model.close_editor();
    screen.settle(&mut model);
    screen.press(&mut model, "Aster");
    screen.press(&mut model, &screen.tr("prices.edit"));
    model.apply(tag, Ok(Reply::Current(price(1, None, false))));
    let shown = screen.settle(&mut model);
    assert!(!shown.shows(&screen.tr("shell.conflict.title")));
}

#[test]
fn the_filters_single_copy_and_form_client_work_from_the_keyboard() {
    let (mut screen, mut model) = loaded(Language::En, vec![price(1, None, false)]);
    for (button, scope, archived) in [
        (
            "prices.scope.general",
            PriceScope::General,
            ArchivedFilter::Active,
        ),
        (
            "catalog.filter.all",
            PriceScope::General,
            ArchivedFilter::All,
        ),
        ("prices.scope.all", PriceScope::All, ArchivedFilter::All),
    ] {
        screen.press(&mut model, &screen.tr(button));
        for (tag, request) in sent(&mut screen) {
            let reply = match request {
                Request::List {
                    scope: asked,
                    archived: filter,
                    ..
                } => {
                    assert_eq!((asked, filter), (scope, archived));
                    Reply::Page(Page {
                        rows: vec![price(1, None, false)],
                        next: None,
                        total: None,
                    })
                }
                Request::Names => Reply::Names(names()),
                _ => panic!("nothing else is loaded"),
            };
            model.apply(tag, Ok(reply));
        }
    }
    screen.press(&mut model, "Translation");
    screen.press(&mut model, &screen.tr("prices.copy"));
    assert!(matches!(
        sent(&mut screen).pop(),
        Some((_, Request::Clients { .. }))
    ));
    screen.press(&mut model, &screen.tr("policy.confirm.cancel"));

    screen.press(&mut model, &screen.tr("prices.new"));
    screen.press(&mut model, &screen.tr("prices.choose_client"));
    let (tag, _) = sent(&mut screen).pop().expect("a client search");
    let page = Page {
        rows: vec![(ClientId(id(9)), "Aster".to_owned(), "CL-1".to_owned())],
        next: None,
        total: None,
    };
    model.apply(tag, Ok(Reply::Clients(page)));
    screen.press(&mut model, "Aster · CL-1");
    assert!(model.is_dirty());
    screen.press(&mut model, &screen.tr("prices.clear_client"));
    assert!(!model.is_dirty());
}

// --- TASK-13: the commit bar of the price editor stays in the window (FR-17, FR-18) ---

#[test]
fn the_price_editor_keeps_its_commit_bar_in_the_window() {
    for (width, height) in [(900.0, 640.0), (1440.0, 900.0), (900.0, 300.0)] {
        let screen = Screen::windowed(Language::En, width, height);
        let (mut screen, mut model) = loaded_in(screen, Vec::new());
        screen.press(&mut model, &screen.tr("prices.new"));
        let save = screen.tr("shell.commit.save");
        crate::features::catalog::harness::assert_fixed_bar(&mut screen, &mut model, &save);
        model.close_editor();
        assert_eq!(model.page_layout(), PageLayout::ShellScroll);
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

fn drawn(screen: &mut Screen, model: &mut Model, dark: bool) -> Vec<roles::Drawn> {
    let language = screen.language;
    roles::buttons(
        model,
        (&mut screen.tags, &mut screen.commands),
        language,
        dark,
    )
}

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
fn the_accept_of_each_price_write_in_one_session_takes_the_role_of_that_write() {
    for dark in roles::THEMES {
        let rows = vec![price(1, None, false), price(2, Some(9), true)];
        let (mut screen, mut model) = loaded(Language::En, rows);
        screen.press(&mut model, "Translation");
        screen.press(&mut model, &screen.tr("prices.edit"));
        let field = screen.required("field.price.unit_price");
        screen.enter(&mut model, &field, "5");
        screen.press(&mut model, &screen.tr("shell.commit.save"));
        let save = accept_role(
            &mut screen,
            &mut model,
            dark,
            "prices.confirm.update_accept",
        );
        screen.press(&mut model, &screen.tr("policy.confirm.cancel"));
        model.close_editor();
        screen.settle(&mut model);

        screen.press(&mut model, "Aster");
        screen.press(&mut model, &screen.tr("prices.unarchive"));
        let unarchive = accept_role(&mut screen, &mut model, dark, "prices.unarchive");
        screen.press(&mut model, &screen.tr("policy.confirm.cancel"));

        screen.press(&mut model, "Translation");
        screen.press(&mut model, &screen.tr("prices.archive"));
        let archive = accept_role(&mut screen, &mut model, dark, "prices.archive");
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

/// FR-27: archiving a price is destructive; edit, copy, lookup and unarchive are not.
#[test]
fn archive_is_destructive_and_its_neighbours_are_not_in_both_themes() {
    for dark in roles::THEMES {
        let (mut screen, mut model) = loaded(Language::En, vec![price(1, None, false)]);
        screen.press(&mut model, "Translation");
        let buttons = drawn(&mut screen, &mut model, dark);
        assert_eq!(
            roles::destructive(&buttons),
            [screen.tr("prices.archive")],
            "dark: {dark}"
        );
        for neighbour in ["prices.edit", "prices.lookup", "prices.copy"] {
            assert_eq!(
                roles::role_of(&buttons, &screen.tr(neighbour)),
                None,
                "{neighbour}"
            );
        }

        let (mut screen, mut model) = loaded(Language::En, vec![price(2, None, true)]);
        screen.press(&mut model, "Translation");
        let buttons = drawn(&mut screen, &mut model, dark);
        assert!(roles::destructive(&buttons).is_empty(), "dark: {dark}");
        assert_eq!(
            roles::role_of(&buttons, &screen.tr("prices.unarchive")),
            None
        );
    }
}

/// FR-46, FR-47, NFR-02, NFR-03: every state of the module fits both window
/// sizes in both languages (bible 3.1, C31).
#[test]
fn price_scenes_fit_both_window_sizes_in_both_languages() {
    for size in [
        crate::layout_tests::Size::Min,
        crate::layout_tests::Size::Wide,
    ] {
        for language in [Language::It, Language::En] {
            for scene in ["prices", "new price", "price lookup", "price edit"] {
                let found = crate::layout_tests::run_scene(
                    crate::shell::Route::Prices,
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
fn price_views_keep_the_layout_rules() {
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
