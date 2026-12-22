//! The catalog list over the core grid (C38 to C40, C42, V33) and its shortcut
//! hooks (FR-18, FR-26). The window driver is shared with the prices list.

use eframe::egui::{self, accesskit};
use wl_backend_api::*;

use super::Model;
use super::model::{Names, Record, Tab};
use super::worker::{Reply, Request};
use crate::acceptance_tests::{Size, Window};
use crate::features::handoff::Handoff;
use crate::features::{Context, Feature};
use crate::i18n::{self, Catalog};
use crate::layout_tests::run_scene;
use crate::messages::Failure;
use crate::shell::Route;
use crate::shell::keys::{self, Shortcut};
use crate::widgets::grid::view::row_id;
use crate::worker::{Command, Tags};

/// One module alone in a window of the wide size.
pub(crate) struct Stage<M> {
    pub(crate) ctx: egui::Context,
    pub(crate) model: M,
    pub(crate) language: Language,
    pub(crate) tags: Tags,
    pub(crate) commands: Vec<Command>,
    tree: Option<accesskit::TreeUpdate>,
    time: f64,
}

impl<M: Feature + Default> Stage<M> {
    pub(crate) fn new(language: Language) -> Self {
        let ctx = egui::Context::default();
        ctx.enable_accesskit();
        Self {
            ctx,
            model: M::default(),
            language,
            tags: Tags::default(),
            commands: Vec::new(),
            tree: None,
            time: 0.0,
        }
    }

    pub(crate) fn texts(&self) -> &'static Catalog {
        i18n::catalog(self.language)
    }

    pub(crate) fn tr(&self, context: &'static str) -> String {
        self.texts().tr(context).to_owned()
    }

    pub(crate) fn frame(&mut self, events: Vec<egui::Event>) {
        // Far enough apart that two clicks are a double click only when a
        // test sends them in one go.
        self.time += 0.05;
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                Size::Wide.dims(),
            )),
            time: Some(self.time),
            events,
            ..Default::default()
        };
        let (language, tags, commands) = (self.language, &mut self.tags, &mut self.commands);
        let model = &mut self.model;
        let output = self.ctx.run(input, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                model.show(ui, &mut Context::new(language, tags, commands));
            });
        });
        self.tree = output.platform_output.accesskit_update;
    }

    pub(crate) fn settle(&mut self) {
        self.time += 1.0;
        for _ in 0..3 {
            self.frame(Vec::new());
        }
    }

    fn nodes(&self) -> impl Iterator<Item = &(accesskit::NodeId, accesskit::Node)> {
        self.tree.as_ref().expect("a tree").nodes.iter()
    }

    pub(crate) fn names(&self) -> Vec<String> {
        self.nodes()
            .flat_map(|(_, node)| [node.label(), node.value()])
            .flatten()
            .map(str::to_owned)
            .collect()
    }

    pub(crate) fn shows(&self, text: &str) -> bool {
        self.names().iter().any(|found| found.contains(text))
    }

    pub(crate) fn spinners(&self) -> usize {
        let spinner = accesskit::Role::ProgressIndicator;
        self.nodes()
            .filter(|(_, node)| node.role() == spinner)
            .count()
    }

    pub(crate) fn focused(&self) -> String {
        let tree = self.tree.as_ref().expect("a tree");
        let found = tree.nodes.iter().find(|(node, _)| *node == tree.focus);
        found
            .and_then(|(_, node)| node.label())
            .unwrap_or_default()
            .to_owned()
    }

    fn button(&self, context: &'static str) -> Option<&(accesskit::NodeId, accesskit::Node)> {
        let name = self.tr(context);
        self.nodes().find(|(_, node)| {
            node.role() == accesskit::Role::Button && node.label() == Some(name.as_str())
        })
    }

    /// Whether the button with this name is there and can be used.
    pub(crate) fn enabled(&self, context: &'static str) -> Option<bool> {
        self.button(context).map(|(_, node)| !node.is_disabled())
    }

    pub(crate) fn bounds(&self, context: &'static str) -> egui::Pos2 {
        let (_, node) = self.button(context).expect("a button");
        let bounds = node.bounds().expect("bounds");
        egui::pos2(
            ((bounds.x0 + bounds.x1) / 2.0) as f32,
            ((bounds.y0 + bounds.y1) / 2.0) as f32,
        )
    }

    pub(crate) fn click(&mut self, context: &'static str) {
        let id = self
            .button(context)
            .map(|(id, _)| *id)
            .unwrap_or_else(|| panic!("no button {context}: {:?}", self.names()));
        self.frame(vec![egui::Event::AccessKitActionRequest(
            accesskit::ActionRequest {
                action: accesskit::Action::Click,
                target: id,
                data: None,
            },
        )]);
        self.settle();
    }

    pub(crate) fn row(&self, salt: &str, record: &impl std::hash::Hash) -> Option<egui::Rect> {
        let found = self.ctx.read_response(row_id(salt, record));
        found.map(|response| response.rect)
    }

    fn pointer(at: egui::Pos2, pressed: bool) -> egui::Event {
        egui::Event::PointerButton {
            pos: at,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        }
    }

    pub(crate) fn click_at(&mut self, at: egui::Pos2) {
        self.frame(vec![egui::Event::PointerMoved(at), Self::pointer(at, true)]);
        self.frame(vec![Self::pointer(at, false)]);
        self.settle();
    }

    pub(crate) fn double_click_at(&mut self, at: egui::Pos2) {
        self.frame(vec![egui::Event::PointerMoved(at), Self::pointer(at, true)]);
        self.frame(vec![Self::pointer(at, false)]);
        self.frame(vec![Self::pointer(at, true)]);
        self.frame(vec![Self::pointer(at, false)]);
        self.settle();
    }

    pub(crate) fn press(&mut self, pressed: egui::Key) {
        self.frame(vec![egui::Event::Key {
            key: pressed,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        }]);
        self.settle();
    }
}

fn id(n: u8) -> RecordId {
    RecordId::from_bytes([n; 16])
}

fn service(n: u8) -> Record {
    Record::Service(ServiceView {
        id: ServiceId(id(n)),
        group: ServiceGroupId(id(30)),
        name: format!("Service {n}"),
        service_type: "DTP".to_owned(),
        source_language: None,
        target_language: None,
        archived_at: None,
        revision: 1,
    })
}

fn page(numbers: &[u8], next: bool) -> std::result::Result<Page<Record>, Failure> {
    Ok(Page {
        rows: numbers.iter().map(|n| service(*n)).collect(),
        next: next.then(|| Cursor("next".to_owned())),
        total: None,
    })
}

const SALT: &str = "catalog-services";

fn services(language: Language) -> Stage<Model> {
    let mut stage = Stage::<Model>::new(language);
    stage.model.tab = Tab::Services;
    stage
}

/// Answers each list request with the next page and every other read with an
/// empty one.
fn sync(stage: &mut Stage<Model>, pages: Vec<std::result::Result<Page<Record>, Failure>>) {
    let mut pages = pages.into_iter();
    loop {
        stage.settle();
        let commands = std::mem::take(&mut stage.commands);
        if commands.is_empty() {
            return;
        }
        for command in commands {
            let Command::Catalog(tag, request) = command else {
                panic!("only catalog commands");
            };
            let reply = match request {
                Request::List { .. } => match pages.next() {
                    Some(page) => page.map(Reply::Page),
                    None => continue,
                },
                Request::Names => Ok(Reply::Names(Names::default())),
                _ => continue,
            };
            stage.model.apply(tag, reply);
        }
    }
}

fn loaded(numbers: &[u8]) -> Stage<Model> {
    let mut stage = services(Language::En);
    sync(&mut stage, vec![page(numbers, false)]);
    stage
}

fn click_row(stage: &mut Stage<Model>, n: u8) {
    let row = stage.row(SALT, &id(n)).expect("the row is drawn");
    stage.click_at(row.center());
}

fn selected(stage: &Stage<Model>) -> Vec<RecordId> {
    stage.model.grid().selection().ids().copied().collect()
}

fn reload(stage: &mut Stage<Model>, numbers: &[u8]) {
    stage.model.invalidate();
    sync(stage, vec![page(numbers, false)]);
}

#[test]
fn the_list_is_the_core_grid_and_a_click_selects_by_id_without_opening() {
    let mut stage = loaded(&[1, 2]);

    for context in [
        "field.service.name",
        "field.service.group",
        "catalog.column.status",
    ] {
        assert!(stage.shows(&stage.tr(context)), "{context}");
    }
    assert_eq!(stage.row(SALT, &id(1)).expect("a row").height(), 36.0);
    let footer = stage
        .texts()
        .tr_plural("grid.footer.loaded", 2, &[("n", "2")]);
    assert!(stage.shows(&footer), "{:?}", stage.names());
    assert_eq!(stage.enabled("catalog.edit"), Some(false));
    assert_eq!(stage.enabled("catalog.archive"), Some(false));

    click_row(&mut stage, 2);

    assert_eq!(selected(&stage), [id(2)]);
    assert_eq!(stage.enabled("catalog.edit"), Some(true));
    assert_eq!(stage.enabled("catalog.archive"), Some(true));
    assert!(stage.model.edit.open.is_none(), "a click does not open");
}

#[test]
fn a_refresh_keeps_the_selection_by_id_and_drops_it_with_the_record() {
    let mut stage = loaded(&[1, 2]);
    click_row(&mut stage, 2);

    reload(&mut stage, &[2, 1]);
    assert_eq!(selected(&stage), [id(2)]);
    assert_eq!(stage.enabled("catalog.edit"), Some(true));

    reload(&mut stage, &[1, 3]);
    assert_eq!(selected(&stage), []);
    assert_eq!(stage.model.grid().cursor(), None);
    assert_eq!(stage.enabled("catalog.edit"), Some(false));
    assert_eq!(stage.enabled("catalog.archive"), Some(false));
}

#[test]
fn the_grid_is_one_named_tab_stop_with_a_cursor_that_the_keys_move() {
    let mut stage = loaded(&[1, 2, 3]);
    click_row(&mut stage, 1);
    assert_eq!(stage.focused(), stage.tr("catalog.title"), "the row area");

    stage.press(egui::Key::ArrowDown);
    assert_eq!(stage.model.grid().cursor(), Some(&id(2)));
    stage.press(egui::Key::End);
    assert_eq!(stage.model.grid().cursor(), Some(&id(3)));
    stage.press(egui::Key::Home);
    assert_eq!(stage.model.grid().cursor(), Some(&id(1)));

    stage.press(egui::Key::Tab);
    assert_ne!(
        stage.focused(),
        stage.tr("catalog.title"),
        "left in one press"
    );
}

#[test]
fn enter_on_the_cursor_row_and_a_double_click_edit_the_entry() {
    let mut stage = loaded(&[1, 2]);
    click_row(&mut stage, 1);
    stage.press(egui::Key::ArrowDown);
    stage.press(egui::Key::Enter);
    let open = stage.model.edit.open.as_ref().expect("an editor");
    assert_eq!(open.target.map(|target| target.id), Some(id(2)));

    let mut stage = loaded(&[1, 2]);
    let row = stage.row(SALT, &id(1)).expect("a row");
    stage.double_click_at(row.center());
    let open = stage.model.edit.open.as_ref().expect("an editor");
    assert_eq!(open.target.map(|target| target.id), Some(id(1)));
}

#[test]
fn an_empty_list_shows_the_empty_state_without_header_or_footer() {
    let mut stage = services(Language::En);
    stage.frame(Vec::new());
    assert_eq!(stage.spinners(), 1, "one C48");
    assert!(!stage.shows(&stage.tr("shell.state.no_data")));

    sync(&mut stage, vec![page(&[], false)]);

    assert!(stage.shows(&stage.tr("shell.state.no_data")));
    assert!(!stage.shows(&stage.tr("field.service.name")), "no header");
    let footer = stage
        .texts()
        .tr_plural("grid.footer.loaded", 0, &[("n", "0")]);
    assert!(!stage.shows(&footer), "no footer");
}

#[test]
fn a_filter_without_matches_offers_to_clear_it() {
    let mut stage = services(Language::En);
    stage.model.filter = ArchivedFilter::Archived;
    sync(&mut stage, vec![page(&[], false)]);

    assert!(stage.shows(&stage.tr("shell.state.no_matches")));
    assert!(!stage.shows(&stage.tr("shell.state.no_data")));
    stage.click("invoices.filter.clear");
    sync(&mut stage, vec![page(&[1], false)]);

    assert_eq!(stage.model.filter, ArchivedFilter::Active);
    assert!(stage.row(SALT, &id(1)).is_some());
}

#[test]
fn a_failed_first_page_offers_a_retry_and_is_not_an_empty_list() {
    let mut stage = services(Language::En);
    sync(&mut stage, vec![Err(Failure::BackendUnavailable)]);

    assert!(stage.shows(Failure::BackendUnavailable.message(stage.texts())));
    assert_eq!(stage.enabled("shell.state.retry"), Some(true));
    assert!(!stage.shows(&stage.tr("shell.state.no_data")));
}

#[test]
fn a_failed_later_page_keeps_rows_selection_and_cursor() {
    let mut stage = services(Language::En);
    sync(&mut stage, vec![page(&[1, 2], true)]);
    click_row(&mut stage, 2);

    stage.click("grid.footer.more");
    sync(&mut stage, vec![Err(Failure::BackendUnavailable)]);

    assert!(stage.shows(Failure::BackendUnavailable.message(stage.texts())));
    assert!(stage.row(SALT, &id(1)).is_some(), "rows stay");
    assert_eq!(selected(&stage), [id(2)]);
    assert_eq!(stage.model.grid().cursor(), Some(&id(2)));
    assert!(stage.model.grid().has_failed());
}

#[test]
fn closing_the_editor_restores_selection_and_filter() {
    let mut stage = services(Language::En);
    stage.model.filter = ArchivedFilter::All;
    sync(&mut stage, vec![page(&[1, 2], false)]);
    click_row(&mut stage, 2);
    stage.press(egui::Key::Enter);
    stage.model.close_editor();
    stage.settle();

    assert_eq!(selected(&stage), [id(2)]);
    assert_eq!(stage.model.filter, ArchivedFilter::All);

    stage.press(egui::Key::Enter);
    stage.model.close_editor();
    reload(&mut stage, &[1]);
    assert_eq!(selected(&stage), []);
    assert_eq!(stage.model.filter, ArchivedFilter::All);
    assert!(stage.row(SALT, &id(1)).is_some());
}

#[test]
fn closing_the_editor_keeps_the_scroll_offset_of_a_long_list() {
    let numbers: Vec<u8> = (1..=60).collect();
    let mut stage = loaded(&numbers);
    click_row(&mut stage, 1);
    stage.press(egui::Key::End);
    let before = stage.row(SALT, &id(60)).expect("the last row is in view");

    stage.press(egui::Key::Enter);
    assert!(stage.model.edit.open.is_some());
    stage.model.close_editor();
    stage.settle();

    assert_eq!(stage.row(SALT, &id(60)), Some(before));
    assert_eq!(selected(&stage), [id(1)]);
}

#[test]
fn the_header_offers_no_sort() {
    let mut stage = loaded(&[1]);
    let title = stage.tr("field.service.name");
    let node = stage
        .nodes()
        .find(|(_, node)| node.label() == Some(title.as_str()))
        .and_then(|(_, node)| node.bounds())
        .expect("the header");
    let at = egui::pos2((node.x0 + 4.0) as f32, ((node.y0 + node.y1) / 2.0) as f32);
    let button = |pressed| egui::Event::PointerButton {
        pos: at,
        button: egui::PointerButton::Secondary,
        pressed,
        modifiers: egui::Modifiers::NONE,
    };
    stage.frame(vec![egui::Event::PointerMoved(at), button(true)]);
    stage.frame(vec![button(false)]);
    stage.settle();

    assert!(
        stage.shows(&stage.tr("grid.header.hide")),
        "the menu is open"
    );
    let sorting = stage
        .names()
        .into_iter()
        .filter(|name| name.contains("Sort"));
    assert_eq!(sorting.collect::<Vec<_>>(), Vec::<String>::new());
}

#[test]
fn a_new_entry_can_start_only_from_an_idle_list() {
    let mut stage = loaded(&[1]);
    assert!(stage.model.can_start_new());
    assert_eq!(stage.model.local_search(), None);
    assert!(!stage.model.escape());

    stage.model.receive(Handoff::New);
    assert!(stage.model.edit.open.is_some(), "the New intent");
    assert!(!stage.model.can_start_new());

    stage.model.close_editor();
    click_row(&mut stage, 1);
    stage.click("catalog.archive");
    assert!(!stage.model.can_start_new(), "a write under review");
}

#[test]
fn the_new_button_tooltip_shows_the_shortcut_in_both_languages() {
    for language in [Language::En, Language::It] {
        let mut stage = services(language);
        sync(&mut stage, vec![page(&[1], false)]);
        let at = stage.bounds("catalog.new");

        stage.frame(vec![egui::Event::PointerMoved(at)]);
        stage.settle();

        let hint = keys::hint(Shortcut::New, stage.texts());
        assert!(hint.ends_with("(Ctrl+N)"), "{hint}");
        assert!(stage.shows(&hint), "{:?}", stage.names());
    }
}

#[test]
fn ctrl_n_on_the_route_opens_a_new_entry() {
    let mut window = Window::open(Language::En, 1.0, Size::Wide);
    window.show(Route::Catalog);
    assert!(window.app.shell.features.catalog.edit.open.is_none());

    window.key(egui::Key::N, egui::Modifiers::COMMAND);
    window.settle();

    let open = window.app.shell.features.catalog.edit.open.as_ref();
    assert!(open.is_some_and(|open| open.target.is_none()));
}

#[test]
fn the_route_lays_out_without_violations() {
    for size in [Size::Min, Size::Wide] {
        for language in [Language::It, Language::En] {
            let found = run_scene(Route::Catalog, "catalog groups", size, language);
            assert!(found.is_empty(), "{size:?} {language:?}: {found:?}");
        }
    }
}
