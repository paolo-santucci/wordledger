//! TASK-26: the three template lists on the grid core, driven by pointer and
//! keyboard at the wide window size.

use eframe::egui::accesskit::{Node, NodeId, Role};

use super::*;
use crate::layout_tests::{Size, run_scene};
use crate::shell::Route;
use crate::widgets::grid::SelectionMode;
use crate::widgets::grid::view::row_id;

const CATALOGUE: &str = "templates-catalogue";
const VERSIONS: &str = "templates-versions";
const LEGACY: &str = "templates-legacy";

/// A wide window in which the page is drawn as the shell does, answering the
/// library calls from the mock.
struct Bench {
    desk: Desk,
    ctx: egui::Context,
    tags: crate::worker::Tags,
    commands: Vec<Command>,
    nodes: Vec<(NodeId, Node)>,
    focus: NodeId,
    time: f64,
    /// Requests are kept unanswered while set.
    held: bool,
}

impl Bench {
    fn new() -> Self {
        let ctx = egui::Context::default();
        ctx.enable_accesskit();
        Self {
            desk: Desk::new(Language::En),
            ctx,
            tags: crate::worker::Tags::default(),
            commands: Vec::new(),
            nodes: Vec::new(),
            focus: NodeId(0),
            time: 0.0,
            held: false,
        }
    }

    /// A catalogue of these templates, loaded and drawn.
    fn catalogue(numbers: &[u8]) -> Self {
        let mut bench = Self::new();
        bench.queue_rows(numbers);
        bench.settle();
        bench
    }

    fn queue_rows(&self, numbers: &[u8]) {
        let rows = numbers.iter().map(|n| template(*n)).collect();
        self.desk.backend.queue("template_list", page(rows));
    }

    fn frame(&mut self, events: Vec<egui::Event>) {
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
        let (model, tags, commands) = (&mut self.desk.model, &mut self.tags, &mut self.commands);
        let output = self.ctx.run(input, |ctx| {
            crate::widgets::scroll::pass_over(ctx);
            egui::CentralPanel::default().show(ctx, |ui| {
                let mut cx = Context::new(Language::En, tags, commands);
                let area = egui::ScrollArea::vertical();
                crate::widgets::scroll::show(ui, area, |ui| model.show(ui, &mut cx));
            });
        });
        let update = output.platform_output.accesskit_update.expect("a tree");
        self.focus = update.focus;
        self.nodes = update.nodes;
    }

    fn settle(&mut self) {
        // A later click is never the second of a double click.
        self.time += 1.0;
        for _ in 0..4 {
            self.frame(Vec::new());
            if self.held {
                continue;
            }
            for command in std::mem::take(&mut self.commands) {
                if let Command::Templates(tag, request) = command {
                    let reply = handle(&self.desk.backend, request);
                    self.desk.model.apply(tag, reply);
                }
            }
        }
        for _ in 0..3 {
            self.frame(Vec::new());
        }
    }

    fn texts(&self) -> Vec<String> {
        let texts = self.nodes.iter();
        let texts = texts.filter_map(|(_, node)| node.label().or_else(|| node.value()));
        texts.map(str::to_owned).collect()
    }

    fn count(&self, text: &str) -> usize {
        let nodes = self
            .nodes
            .iter()
            .filter(|(_, node)| node.role() != Role::TextRun);
        nodes
            .filter(|(_, node)| node.label().or_else(|| node.value()) == Some(text))
            .count()
    }

    fn shows(&self, context: &'static str) -> bool {
        self.count(&tr(context)) > 0
    }

    fn contains(&self, part: &str) -> bool {
        self.texts().iter().any(|text| text.contains(part))
    }

    fn rows(&self) -> Vec<&Node> {
        let nodes = self.nodes.iter().map(|(_, node)| node);
        nodes.filter(|node| node.role() == Role::Row).collect()
    }

    fn selected(&self) -> Vec<String> {
        let rows = self.rows().into_iter();
        rows.filter(|node| node.is_selected() == Some(true))
            .filter_map(|node| node.label().map(str::to_owned))
            .collect()
    }

    fn only_selected(&self, part: &str) {
        let selected = self.selected();
        assert!(
            selected.len() == 1 && selected[0].contains(part),
            "{part}: {selected:?}"
        );
    }

    fn rect(node: &Node) -> egui::Rect {
        let bounds = node.bounds().expect("bounds");
        egui::Rect::from_min_max(
            egui::pos2(bounds.x0 as f32, bounds.y0 as f32),
            egui::pos2(bounds.x1 as f32, bounds.y1 as f32),
        )
    }

    fn button(&self, context: &'static str) -> &Node {
        let name = tr(context);
        let found = self
            .nodes
            .iter()
            .map(|(_, node)| node)
            .find(|node| node.role() == Role::Button && node.label() == Some(name.as_str()));
        found.unwrap_or_else(|| panic!("no button {name:?}"))
    }

    fn click_at(&mut self, at: egui::Pos2) {
        for pressed in [true, false] {
            let button = egui::Event::PointerButton {
                pos: at,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: egui::Modifiers::NONE,
            };
            self.frame(vec![egui::Event::PointerMoved(at), button]);
        }
    }

    fn row_rect(&self, salt: &str, id: &impl std::hash::Hash) -> egui::Rect {
        self.ctx
            .read_response(row_id(salt, id))
            .expect("a row")
            .rect
    }

    fn click_row(&mut self, salt: &str, id: &impl std::hash::Hash) {
        let at = self.row_rect(salt, id).center();
        self.click_at(at);
        self.settle();
    }

    fn click(&mut self, context: &'static str) {
        let at = Self::rect(self.button(context)).center();
        self.click_at(at);
        self.settle();
    }

    fn key(&mut self, key: egui::Key) {
        let event = egui::Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        };
        self.frame(vec![event]);
        self.settle();
    }

    fn body(salt: &str) -> egui::Id {
        egui::Id::new((salt, "body"))
    }

    fn focus_body(&mut self, salt: &str) {
        let body = Self::body(salt);
        self.ctx.memory_mut(|memory| memory.request_focus(body));
        self.settle();
    }

    fn has_focus(&self, salt: &str) -> bool {
        self.ctx.memory(|memory| memory.has_focus(Self::body(salt)))
    }

    fn cursor(&self) -> Option<TemplateId> {
        self.desk.model.catalogue.core.cursor().copied()
    }

    /// The history of template 1 with these versions, opened from its row.
    fn history(versions: Vec<TemplateVersionView>) -> Self {
        let mut bench = Self::catalogue(&[1]);
        bench
            .desk
            .backend
            .queue("template_get", ok(detail(1, versions, Vec::new())));
        bench.click_row(CATALOGUE, &template_id(1));
        bench.click("templates.action.versions");
        bench
    }

    /// The mapping report of a legacy file.
    fn legacy() -> Self {
        let mut bench = Self::catalogue(&[1]);
        let report = LegacyMappingReport {
            source: legacy_source().id,
            draft: reference(1, 4, 2),
            mapped: vec![LegacyConstruct {
                offset: 40,
                construct: "bold".to_owned(),
            }],
            unmapped: vec![LegacyConstruct {
                offset: 90,
                construct: "field".to_owned(),
            }],
        };
        bench
            .desk
            .backend
            .queue("legacy_catalogue", ok(legacy_source()));
        bench.desk.backend.queue("legacy_map", ok(report));
        bench.desk.model.tab = super::super::Tab::Legacy;
        let model = &mut bench.desk.model;
        "/synthetic/old.rtf".clone_into(&mut model.legacy.path);
        let mut cx = Context::new(Language::En, &mut bench.tags, &mut bench.commands);
        model.legacy.catalogue(&mut cx);
        bench.settle();
        bench.click("templates.legacy.map");
        bench
    }
}

fn tr(context: &'static str) -> String {
    crate::i18n::catalog(Language::En).tr(context).to_owned()
}

fn template(n: u8) -> TemplateRow {
    row(n, &format!("Template {n:02}"), Some(reference(n, n, 1)))
}

fn loaded(n: u64) -> String {
    let count = n.to_string();
    crate::i18n::catalog(Language::En).tr_plural("grid.footer.loaded", n, &[("n", &count)])
}

fn two_versions() -> Vec<TemplateVersionView> {
    vec![
        version(reference(1, 2, 1), VersionState::Published, true, 1),
        version(reference(1, 3, 2), VersionState::Published, false, 1),
    ]
}

fn enabled(bench: &Bench, context: &'static str) -> bool {
    !bench.button(context).is_disabled()
}

#[test]
fn fr_05_the_catalogue_is_a_grid_with_one_line_rows_and_a_loaded_count() {
    let mut bench = Bench::catalogue(&[1, 2]);

    assert_eq!(bench.rows().len(), 2);
    for n in [1, 2] {
        assert_eq!(bench.row_rect(CATALOGUE, &template_id(n)).height(), 36.0);
    }
    assert!(bench.shows("templates.column.template"));
    assert!(bench.contains(&loaded(2)));

    bench.click_row(CATALOGUE, &template_id(2));

    bench.only_selected("Template 02");
    assert!(
        bench.desk.asked("template_get").is_empty(),
        "a click opens nothing"
    );
}

#[test]
fn fr_05_the_versions_are_a_grid_keyed_by_version() {
    let mut bench = Bench::history(two_versions());

    assert_eq!(bench.rows().len(), 2);
    for n in [2, 3] {
        assert_eq!(bench.row_rect(VERSIONS, &version_id(n)).height(), 36.0);
    }
    assert!(bench.contains(&loaded(2)));
    bench.only_selected("v2");

    bench.click_row(VERSIONS, &version_id(2));

    bench.only_selected("v1");
    assert_eq!(bench.desk.model.versions.selected(), Some(version_id(2)));
}

#[test]
fn fr_05_the_legacy_mapping_report_is_a_grid_with_a_loaded_count() {
    let bench = Bench::legacy();

    assert_eq!(bench.rows().len(), 2);
    for id in [(90_u64, false), (40, true)] {
        assert_eq!(bench.row_rect(LEGACY, &id).height(), 36.0);
    }
    assert!(bench.contains(&loaded(2)));
}

/// OQ-29: a construct of the mapping report carries no key, so
/// `templates/legacy.rs` `report_grid` selects nothing.
#[test]
fn fr_12_legacy_rs_report_grid_has_no_key_and_selects_nothing() {
    let mut bench = Bench::legacy();

    bench.click_row(LEGACY, &(90_u64, false));
    bench.focus_body(LEGACY);
    bench.key(egui::Key::Space);

    assert_eq!(bench.desk.model.legacy.core.mode(), SelectionMode::None);
    assert!(bench.desk.model.legacy.core.selection().is_empty());
    assert!(bench.rows().iter().all(|row| row.is_selected().is_none()));
}

#[test]
fn fr_06_the_selection_follows_its_template_across_a_refresh_and_leaves_with_it() {
    let mut bench = Bench::catalogue(&[1, 2, 3]);
    bench.click_row(CATALOGUE, &template_id(2));

    bench.queue_rows(&[2, 3, 1]);
    bench.desk.model.invalidate();
    bench.settle();
    bench.only_selected("Template 02");
    assert!(enabled(&bench, "templates.action.versions"));

    bench.queue_rows(&[3, 1]);
    bench.desk.model.invalidate();
    bench.settle();

    assert_eq!(bench.selected(), Vec::<String>::new());
    assert!(bench.desk.model.catalogue.core.selection().is_empty());
    assert_eq!(bench.cursor(), None);
    assert!(!enabled(&bench, "templates.action.versions"));
    assert!(!enabled(&bench, "templates.action.set_default"));
}

#[test]
fn fr_06_a_version_that_left_is_not_replaced_by_another() {
    let mut bench = Bench::history(two_versions());
    bench.click_row(VERSIONS, &version_id(2));

    let remaining = vec![version(
        reference(1, 3, 2),
        VersionState::Published,
        false,
        1,
    )];
    bench
        .desk
        .backend
        .queue("template_get", ok(detail(1, remaining, Vec::new())));
    bench.desk.model.invalidate();
    bench.settle();

    assert_eq!(bench.rows().len(), 1);
    assert_eq!(bench.selected(), Vec::<String>::new());
    assert!(!enabled(&bench, "templates.history.select"));
    assert!(!enabled(&bench, "templates.history.export"));
}

#[test]
fn fr_07_the_catalogue_is_one_tab_stop_and_enter_and_double_click_select() {
    let mut bench = Bench::catalogue(&[1, 2, 3]);
    bench.focus_body(CATALOGUE);

    bench.key(egui::Key::ArrowDown);
    bench.key(egui::Key::ArrowDown);
    assert_eq!(bench.cursor(), Some(template_id(2)));
    bench.key(egui::Key::End);
    assert_eq!(bench.cursor(), Some(template_id(3)));
    bench.key(egui::Key::Home);
    assert_eq!(bench.cursor(), Some(template_id(1)));
    assert!(bench.selected().is_empty(), "moving selects nothing");

    bench.key(egui::Key::Enter);
    bench.only_selected("Template 01");

    bench.key(egui::Key::Tab);
    assert!(!bench.has_focus(CATALOGUE));
    let versions = tr("templates.action.versions");
    let focused = bench.nodes.iter().find(|(id, _)| *id == bench.focus);
    assert_eq!(
        focused.and_then(|(_, node)| node.label()),
        Some(versions.as_str())
    );

    let at = bench.row_rect(CATALOGUE, &template_id(3)).center();
    bench.click_at(at);
    bench.click_at(at);
    bench.settle();
    bench.only_selected("Template 03");
}

#[test]
fn fr_07_enter_selects_a_version() {
    let mut bench = Bench::history(two_versions());
    bench.focus_body(VERSIONS);

    bench.key(egui::Key::End);
    bench.key(egui::Key::Enter);

    bench.only_selected("v1");
}

#[test]
fn fr_14_an_empty_catalogue_shows_its_text_and_no_grid() {
    let bench = Bench::catalogue(&[]);

    assert!(bench.shows("shell.state.no_data"));
    assert!(bench.rows().is_empty());
    assert!(!bench.shows("templates.column.template"));
    assert!(!bench.contains(&loaded(0)));
}

#[test]
fn fr_14_no_match_offers_to_clear_the_filter() {
    let mut bench = Bench::catalogue(&[1]);
    bench.queue_rows(&[]);
    bench.desk.model.catalogue.filter = Some(DocumentType::Quotation);
    bench.settle();

    assert!(bench.shows("shell.state.no_matches"));
    assert!(!bench.shows("shell.state.no_data"));

    bench.queue_rows(&[1]);
    bench.click("invoices.filter.clear");

    assert_eq!(bench.desk.model.catalogue.filter, None);
    assert_eq!(bench.rows().len(), 1);
}

#[test]
fn fr_14_a_failed_first_page_is_an_error_with_retry() {
    let mut bench = Bench::new();
    bench.desk.backend.queue(
        "template_list",
        Err::<Page<TemplateRow>, _>(BackendError::Busy),
    );
    bench.settle();

    let message = Failure::from(BackendError::Busy).message(crate::i18n::catalog(Language::En));
    assert!(bench.contains(message));
    assert!(!bench.shows("shell.state.no_data"));
    assert!(bench.rows().is_empty());

    bench.queue_rows(&[1]);
    bench.click("shell.state.retry");

    assert_eq!(bench.rows().len(), 1);
}

#[test]
fn fr_14_a_failed_later_page_keeps_the_rows_and_the_selection() {
    let mut bench = Bench::new();
    bench.desk.backend.queue(
        "template_list",
        Ok::<_, BackendError>(Page {
            rows: vec![template(1), template(2)],
            next: Some(Cursor("next".to_owned())),
            total: None,
        }),
    );
    bench.desk.backend.queue(
        "template_list",
        Err::<Page<TemplateRow>, _>(BackendError::Busy),
    );
    bench.settle();
    bench.click_row(CATALOGUE, &template_id(2));

    bench.click("grid.footer.more");

    let message = Failure::from(BackendError::Busy).message(crate::i18n::catalog(Language::En));
    assert!(bench.contains(message));
    assert_eq!(bench.rows().len(), 2);
    bench.only_selected("Template 02");
    assert_eq!(bench.cursor(), Some(template_id(2)));
    let error = bench.nodes.iter().map(|(_, node)| node);
    let error = error
        .filter(|node| {
            node.value()
                .or_else(|| node.label())
                .is_some_and(|t| t.contains(message))
        })
        .map(Bench::rect)
        .next()
        .expect("the error line");
    assert!(error.bottom() <= bench.row_rect(CATALOGUE, &template_id(1)).top());

    bench.queue_rows(&[3]);
    bench.click("shell.state.retry");

    assert_eq!(bench.rows().len(), 3);
}

#[test]
fn fr_14_a_pending_first_page_shows_one_loading_state() {
    let mut bench = Bench::new();
    bench.held = true;
    bench.settle();

    assert_eq!(bench.count(&tr("shell.state.loading")), 1);
    assert!(!bench.shows("grid.loading"));
    assert!(bench.rows().is_empty());
}

#[test]
fn fr_13_back_from_the_versions_restores_selection_filter_and_scroll() {
    let numbers: Vec<u8> = (1..=60).collect();
    let mut bench = Bench::catalogue(&[1]);
    bench.queue_rows(&numbers);
    bench.desk.model.catalogue.filter = Some(DocumentType::Invoice);
    bench.settle();
    bench.focus_body(CATALOGUE);
    bench.key(egui::Key::End);
    // Away from the edge, so that only the kept offset puts it back there.
    for _ in 0..3 {
        bench.key(egui::Key::ArrowUp);
    }
    bench.key(egui::Key::Space);
    let before = bench.row_rect(CATALOGUE, &template_id(57));
    bench
        .desk
        .backend
        .queue("template_get", ok(detail(57, two_versions(), Vec::new())));
    bench.click("templates.action.versions");

    bench.click("templates.history.back");

    bench.only_selected("Template 57");
    assert_eq!(bench.row_rect(CATALOGUE, &template_id(57)), before);
    assert_eq!(
        bench.desk.model.catalogue.filter,
        Some(DocumentType::Invoice)
    );
}

#[test]
fn fr_13_back_after_the_template_left_selects_nothing_and_says_no_error() {
    let mut bench = Bench::catalogue(&[1, 2]);
    bench.click_row(CATALOGUE, &template_id(2));
    bench
        .desk
        .backend
        .queue("template_get", ok(detail(2, two_versions(), Vec::new())));
    bench.click("templates.action.versions");

    bench.queue_rows(&[1]);
    bench.desk.model.catalogue.invalidate();
    bench.click("templates.history.back");

    assert_eq!(bench.rows().len(), 1);
    assert_eq!(bench.selected(), Vec::<String>::new());
    assert!(!bench.shows("shell.state.retry"));
}

#[test]
fn fr_11_a_header_click_asks_for_nothing_and_keeps_the_order() {
    let mut bench = Bench::catalogue(&[2, 1]);
    let title = tr("templates.column.template");
    let header = bench.nodes.iter().map(|(_, node)| node);
    let at = header
        .filter(|node| node.label().or_else(|| node.value()) == Some(title.as_str()))
        .map(|node| Bench::rect(node).center())
        .next()
        .expect("a header");

    bench.click_at(at);
    bench.settle();

    assert_eq!(bench.desk.asked("template_list").len(), 1);
    let first = bench.row_rect(CATALOGUE, &template_id(2)).top();
    assert!(first < bench.row_rect(CATALOGUE, &template_id(1)).top());
    assert!(!bench.contains("Sort"));
}

#[test]
fn the_migrated_lists_name_no_legacy_grid_and_no_row_position() {
    let sources = [
        include_str!("../catalogue.rs"),
        include_str!("../history.rs"),
        include_str!("../legacy.rs"),
        include_str!("../mod.rs"),
        include_str!("../lists.rs"),
    ];
    let banned = [
        "selected: Option<usize>",
        "Select(usize)",
        "Open(usize)",
        "Edit(usize)",
        "GridEvent",
        "grid::show",
        "grid::legacy",
    ];
    for source in sources {
        for text in banned {
            assert!(!source.contains(text), "{text}");
        }
    }
}

#[test]
fn the_catalogue_actions_stay_in_sight_below_a_long_list() {
    let numbers: Vec<u8> = (1..=60).collect();
    let bench = Bench::catalogue(&numbers);

    let versions = Bench::rect(bench.button("templates.action.versions"));

    assert!(versions.bottom() <= Size::Wide.dims().y, "{versions:?}");
}

#[test]
fn the_templates_route_has_no_layout_violation_at_either_size() {
    for size in [Size::Min, Size::Wide] {
        for language in [Language::It, Language::En] {
            let found = run_scene(Route::Templates, "templates", size, language);
            assert!(found.is_empty(), "{size:?} {language:?}: {found:?}");
        }
    }
}
