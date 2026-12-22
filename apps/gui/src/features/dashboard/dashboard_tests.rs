//! The dashboard (V44, V131): every figure is the backend's, per currency and never
//! summed, the widget order is a saved `dashboard` view moved by keyboard, and an
//! empty dataset has its own words in both languages.

use eframe::egui::{self, accesskit};
use wl_backend_api::mock::MockBackend;
use wl_backend_api::*;

use super::Model;
use super::worker::{Reply, Request, handle};
use crate::features::{Context, Feature};
use crate::i18n::{self, po};
use crate::layout_tests::{Size, run_scene};
use crate::messages::Failure;
use crate::shell::Route;
use crate::worker::{Command, RequestTag, Tags};

const ITALIAN: &str = include_str!("../../../../../locales/it/LC_MESSAGES/fragments/dashboard.po");
const ENGLISH: &str = include_str!("../../../../../locales/en/LC_MESSAGES/fragments/dashboard.po");

fn id(n: u8) -> RecordId {
    RecordId::from_bytes([n; 16])
}

fn money(currency: &str, amount: &str) -> Amount {
    Amount {
        currency: currency.to_owned(),
        amount: amount.to_owned(),
    }
}

fn widget_ids(names: &[&str]) -> Vec<WidgetId> {
    names
        .iter()
        .map(|name| WidgetId::new(name).expect("a widget id"))
        .collect()
}

fn reminder() -> ReminderView {
    ReminderView {
        id: ReminderId(id(3)),
        revision: 1,
        subject: RecordRef {
            kind: RecordKind::Job,
            id: id(4),
            code: Some("JB-4".to_owned()),
            number: None,
        },
        due_at: UtcTimestamp::from_unix_millis(1_800_000_000_000).expect("a time"),
        note: Some("Call the client".to_owned()),
        state: ReminderState::Pending,
        notified_at: None,
    }
}

/// The six cards in the backend's order, with two currencies outstanding.
fn busy() -> DashboardView {
    DashboardView {
        widgets: vec![
            Widget::OpenJobs { count: 3 },
            Widget::DueThisWeek { count: 1 },
            Widget::OverdueInvoices { count: 2 },
            Widget::Outstanding {
                totals: vec![money("EUR", "1200.00"), money("USD", "300.00")],
            },
            Widget::RevenueThisYear {
                totals: vec![money("EUR", "5000.00")],
            },
            Widget::UpcomingReminders {
                reminders: vec![reminder()],
            },
        ],
        as_of: CivilDate::new(2026, 12, 16).expect("a date"),
    }
}

fn empty() -> DashboardView {
    DashboardView {
        widgets: vec![
            Widget::OpenJobs { count: 0 },
            Widget::DueThisWeek { count: 0 },
            Widget::OverdueInvoices { count: 0 },
            Widget::Outstanding { totals: Vec::new() },
            Widget::RevenueThisYear { totals: Vec::new() },
            Widget::UpcomingReminders {
                reminders: Vec::new(),
            },
        ],
        as_of: CivilDate::new(2026, 12, 16).expect("a date"),
    }
}

fn saved(revision: i64, order: &[&str]) -> SavedView {
    SavedView {
        id: ViewId(id(9)),
        revision,
        module: ModuleId::new("dashboard").expect("a module"),
        kind: ViewKind::Dashboard,
        name: "layout".to_owned(),
        definition: ViewDefinition {
            v: ViewDefinition::VERSION,
            filter: "{}".to_owned(),
            sort: None,
            columns: Vec::new(),
            group_by: None,
            widgets: widget_ids(order),
        },
        dropped_columns: Vec::new(),
    }
}

struct Rig {
    model: Model,
    tags: Tags,
    commands: Vec<Command>,
    waiting: Vec<(RequestTag, Request)>,
    ctx: egui::Context,
    language: Language,
}

fn kind(request: &Request) -> &'static str {
    match request {
        Request::Load => "load",
        Request::Layout => "layout",
        Request::Save { .. } => "save",
        Request::Reset { .. } => "reset",
    }
}

impl Rig {
    fn new(language: Language) -> Self {
        let ctx = egui::Context::default();
        ctx.enable_accesskit();
        Self {
            model: Model::default(),
            tags: Tags::default(),
            commands: Vec::new(),
            waiting: Vec::new(),
            ctx,
            language,
        }
    }

    /// The window with the figures and the saved layout read.
    fn opened(language: Language, view: DashboardView, layout: Vec<SavedView>) -> Self {
        let mut rig = Self::new(language);
        rig.load();
        rig.answer("load", Ok(Reply::Dashboard(Box::new(view))));
        rig.answer("layout", Ok(Reply::Layout(layout)));
        rig
    }

    fn load(&mut self) {
        let mut cx = Context::new(self.language, &mut self.tags, &mut self.commands);
        self.model.load(&mut cx);
        self.collect();
    }

    fn collect(&mut self) {
        for command in std::mem::take(&mut self.commands) {
            if let Command::Dashboard(tag, request) = command {
                self.waiting.push((tag, request));
            }
        }
    }

    fn requests(&mut self) -> Vec<&'static str> {
        self.collect();
        self.waiting
            .iter()
            .map(|(_, request)| kind(request))
            .collect()
    }

    /// Takes the one waiting request of this kind and answers it.
    fn take(&mut self, wanted: &str) -> (RequestTag, Request) {
        self.collect();
        let at = self
            .waiting
            .iter()
            .position(|(_, request)| kind(request) == wanted)
            .unwrap_or_else(|| panic!("no {wanted} request is waiting"));
        self.waiting.remove(at)
    }

    fn answer(&mut self, wanted: &str, result: std::result::Result<Reply, Failure>) {
        let (tag, _) = self.take(wanted);
        self.model.apply(tag, result);
    }

    fn frame(&mut self, key: Option<egui::Key>) -> egui::FullOutput {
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
                egui::vec2(900.0, 3000.0),
            )),
            events,
            ..Default::default()
        };
        let output = self.ctx.run(input, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                let mut cx = Context::new(self.language, &mut self.tags, &mut self.commands);
                self.model.show(ui, &mut cx);
            });
        });
        self.collect();
        output
    }

    fn tree(&mut self) -> Vec<(accesskit::NodeId, accesskit::Node)> {
        self.frame(None);
        nodes(&self.frame(None))
    }

    fn shown(&mut self) -> Vec<String> {
        let texts = |(_, node): (_, accesskit::Node)| {
            [node.label(), node.value()].map(|text| text.map(str::to_owned))
        };
        self.tree().into_iter().flat_map(texts).flatten().collect()
    }

    fn shows(&mut self, text: &str) -> bool {
        self.shown().iter().any(|shown| shown.contains(text))
    }

    /// Whether a tile is one named node: the static text of its name and value.
    fn tile(&mut self, name: &str) -> bool {
        self.tree()
            .iter()
            .any(|(_, node)| node.role() == accesskit::Role::Label && node.value() == Some(name))
    }

    /// Whether Tab lands on the control with this name.
    fn reaches(&mut self, name: &str) -> bool {
        self.frame(None);
        self.frame(None);
        for _ in 0..80 {
            let output = self.frame(None);
            let focus = output
                .platform_output
                .accesskit_update
                .as_ref()
                .map(|update| update.focus);
            let found = nodes(&output)
                .into_iter()
                .any(|(id, node)| Some(id) == focus && node.label() == Some(name));
            if found {
                return true;
            }
            self.frame(Some(egui::Key::Tab));
        }
        false
    }

    /// Tabs to the control and presses Space on it.
    fn activate(&mut self, name: &str) {
        assert!(self.reaches(name), "{name} is not reached by Tab");
        self.frame(Some(egui::Key::Space));
        self.frame(None);
    }
}

fn nodes(output: &egui::FullOutput) -> Vec<(accesskit::NodeId, accesskit::Node)> {
    let update = output.platform_output.accesskit_update.as_ref();
    update
        .map(|update| update.nodes.clone())
        .unwrap_or_default()
}

fn catalog(source: &str) -> Vec<po::Entry> {
    po::parse(source).expect("a catalog")
}

#[test]
fn fr_other_01_gui_dashboard() {
    two_currencies_are_two_tiles_and_never_one_sum();
    moving_a_widget_by_keyboard_saves_the_dashboard_view();
    a_second_move_replaces_the_saved_view_at_its_revision();
    the_saved_order_arranges_the_cards();
    reset_deletes_the_saved_view();
    an_empty_dataset_has_its_words_in_both_languages();
    a_failed_read_is_an_error_and_never_the_empty_state();
    a_refused_save_is_shown_and_the_layout_is_read_again();
}

fn two_currencies_are_two_tiles_and_never_one_sum() {
    let mut rig = Rig::opened(Language::En, busy(), Vec::new());
    assert!(rig.tile("Outstanding (EUR): 1,200.00 EUR"));
    assert!(rig.tile("Outstanding (USD): 300.00 USD"));
    assert!(rig.tile("Revenue this year (EUR): 5,000.00 EUR"));
    assert!(rig.tile("Open jobs: 3"));
    assert!(!rig.shows("1,500.00"), "no figure is a sum of currencies");
    assert!(rig.shows("JB-4"), "a reminder names its record");
    assert!(rig.shows("Call the client"));
}

fn moving_a_widget_by_keyboard_saves_the_dashboard_view() {
    let mut rig = Rig::opened(Language::En, busy(), Vec::new());
    rig.activate("Arrange widgets");
    rig.activate("Move Outstanding up");
    let (_, request) = rig.take("save");
    let Request::Save { existing, widgets } = request else {
        panic!("a save request");
    };
    assert_eq!(existing, None);
    assert_eq!(
        widgets,
        widget_ids(&[
            "open_jobs",
            "due_this_week",
            "outstanding",
            "overdue_invoices",
            "revenue_this_year",
            "upcoming_reminders",
        ])
    );
}

fn a_second_move_replaces_the_saved_view_at_its_revision() {
    let first = saved(
        1,
        &[
            "open_jobs",
            "due_this_week",
            "outstanding",
            "overdue_invoices",
            "revenue_this_year",
            "upcoming_reminders",
        ],
    );
    let mut rig = Rig::opened(Language::En, busy(), vec![first]);
    rig.activate("Arrange widgets");
    rig.activate("Move Open jobs down");
    let (_, request) = rig.take("save");
    let Request::Save { existing, widgets } = request else {
        panic!("a save request");
    };
    assert_eq!(existing, Some((ViewId(id(9)), 1)));
    assert_eq!(widgets[0], WidgetId::new("due_this_week").expect("an id"));
    assert_eq!(widgets[1], WidgetId::new("open_jobs").expect("an id"));
    assert!(rig.model.is_saving());
}

fn the_saved_order_arranges_the_cards() {
    let view = saved(2, &["outstanding", "open_jobs"]);
    let rig = Rig::opened(Language::En, busy(), vec![view]);
    // Listed cards first in their saved order, the others after in the
    // backend's order; an unknown id is ignored.
    assert_eq!(
        rig.model.order(),
        widget_ids(&[
            "outstanding",
            "open_jobs",
            "due_this_week",
            "overdue_invoices",
            "revenue_this_year",
            "upcoming_reminders",
        ])
    );
}

fn reset_deletes_the_saved_view() {
    let view = saved(2, &["outstanding"]);
    let mut rig = Rig::opened(Language::En, busy(), vec![view]);
    rig.activate("Arrange widgets");
    rig.activate("Reset to the default order");
    let (_, request) = rig.take("reset");
    assert_eq!(
        request,
        Request::Reset {
            id: ViewId(id(9)),
            revision: 2
        }
    );
}

fn an_empty_dataset_has_its_words_in_both_languages() {
    let mut texts = Vec::new();
    for (language, source) in [(Language::It, ITALIAN), (Language::En, ENGLISH)] {
        let words = i18n::catalog(language)
            .tr("dashboard.empty.title")
            .to_owned();
        assert_ne!(words, "dashboard.empty.title", "the empty state has words");
        let entry = catalog(source)
            .into_iter()
            .find(|entry| entry.context.as_deref() == Some("dashboard.empty.title"))
            .expect("an entry");
        assert_eq!(entry.translations, vec![words.clone()]);
        let mut rig = Rig::opened(language, empty(), Vec::new());
        assert!(rig.shows(&words), "{language:?}: {words}");
        assert!(
            !rig.tile("Open jobs: 0"),
            "no tile of zeros beside the empty state"
        );
        texts.push(words);
    }
    assert_ne!(texts[0], texts[1], "the two languages differ");
}

fn a_failed_read_is_an_error_and_never_the_empty_state() {
    let mut rig = Rig::new(Language::En);
    rig.load();
    let failure = Failure::from(BackendError::Storage);
    rig.answer("load", Err(failure));
    rig.answer("layout", Ok(Reply::Layout(Vec::new())));
    let texts = i18n::catalog(Language::En);
    assert!(rig.shows(failure.message(texts)));
    assert!(!rig.shows(texts.tr("dashboard.empty.title")));
    rig.activate(texts.tr("shell.state.retry"));
    assert!(rig.requests().contains(&"load"));
}

fn a_refused_save_is_shown_and_the_layout_is_read_again() {
    let mut rig = Rig::opened(Language::En, busy(), vec![saved(1, &[])]);
    rig.activate("Arrange widgets");
    rig.activate("Move Outstanding up");
    let failure = Failure::from(BackendError::Conflict);
    rig.answer("save", Err(failure));
    let texts = i18n::catalog(Language::En);
    assert!(rig.shows(failure.message(texts)));
    assert!(!rig.is_saving_now());
    rig.frame(None);
    assert!(
        rig.requests().contains(&"layout"),
        "the layout is read again"
    );
}

impl Rig {
    fn is_saving_now(&self) -> bool {
        self.model.is_saving()
    }
}

#[test]
fn fr_other_01_gui_dashboard_worker_reads_and_writes_the_dashboard_view() {
    let backend = MockBackend::new();
    backend.queue("dashboard", Ok(busy()));
    let reply = handle(&backend, &backend, Request::Load).expect("a dashboard");
    assert!(matches!(reply, Reply::Dashboard(view) if view.widgets.len() == 6));

    backend.queue("list_views", Ok(vec![saved(1, &["outstanding"])]));
    let reply = handle(&backend, &backend, Request::Layout).expect("views");
    assert!(matches!(reply, Reply::Layout(views) if views.len() == 1));

    backend.queue("save_view", Ok(saved(1, &["outstanding"])));
    backend.queue("list_views", Ok(vec![saved(1, &["outstanding"])]));
    let widgets = widget_ids(&["outstanding"]);
    let request = Request::Save {
        existing: None,
        widgets,
    };
    handle(&backend, &backend, request).expect("saved");
    let calls = backend.calls();
    let save = calls
        .iter()
        .find(|call| call.method == "save_view")
        .expect("a save call");
    for part in [
        "module: ModuleId(\"dashboard\")",
        "kind: Dashboard",
        "filter: \"{}\"",
        "id: None",
    ] {
        assert!(
            save.arguments.contains(part),
            "{part} in {}",
            save.arguments
        );
    }
    assert_eq!(calls.last().map(|call| call.method), Some("list_views"));
}

#[test]
fn fr_other_01_gui_dashboard_reads_take_the_read_lane_and_writes_the_write_lane() {
    assert!(super::worker::is_read(&Request::Load));
    assert!(super::worker::is_read(&Request::Layout));
    let save = Request::Save {
        existing: None,
        widgets: Vec::new(),
    };
    assert!(!super::worker::is_read(&save));
    let reset = Request::Reset {
        id: ViewId(id(9)),
        revision: 1,
    };
    assert!(!super::worker::is_read(&reset));
}

/// Every card, with the long figures that a narrow tile must not break.
fn long_figures() -> DashboardView {
    let mut view = busy();
    view.widgets[3] = Widget::Outstanding {
        totals: vec![money("EUR", "1234567.00"), money("USD", "300.00")],
    };
    view
}

/// One frame of a content area exactly `width` wide, with the canon theme.
fn drawn(language: Language, view: DashboardView, width: f32) -> egui::FullOutput {
    let mut rig = Rig::opened(language, view, Vec::new());
    crate::widgets::palette::install(&rig.ctx);
    let mut output = None;
    for _ in 0..3 {
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(width, 900.0),
            )),
            ..Default::default()
        };
        output = Some(rig.ctx.run(input, |ctx| {
            let panel = egui::CentralPanel::default().frame(egui::Frame::NONE);
            panel.show(ctx, |ui| {
                let mut cx = Context::new(language, &mut rig.tags, &mut rig.commands);
                rig.model.show(ui, &mut cx);
            });
        }));
    }
    output.expect("a frame")
}

/// The rectangles of the metric tiles, each one named node.
fn tile_rects(output: &egui::FullOutput) -> Vec<egui::Rect> {
    nodes(output)
        .into_iter()
        .filter(|(_, node)| node.value().is_some_and(|value| value.contains(": ")))
        .filter_map(|(_, node)| node.bounds())
        .map(|bounds| {
            egui::Rect::from_min_max(
                egui::pos2(bounds.x0 as f32, bounds.y0 as f32),
                egui::pos2(bounds.x1 as f32, bounds.y1 as f32),
            )
        })
        .collect()
}

/// How many lines the painted text `wanted` takes.
fn painted_rows(output: &egui::FullOutput, wanted: &str) -> Option<usize> {
    output
        .shapes
        .iter()
        .find_map(|clipped| match &clipped.shape {
            egui::Shape::Text(text) if text.galley.text() == wanted => Some(text.galley.rows.len()),
            _ => None,
        })
}

#[test]
fn fr_48_tiles_reflow_in_equal_rows_without_overlap_at_every_width() {
    for language in [Language::It, Language::En] {
        for width in [700.0, 840.0, 1000.0, 1200.0, 1400.0] {
            let output = drawn(language, long_figures(), width);
            let tiles = tile_rects(&output);
            let at = format!("{language:?} at {width}: {tiles:?}");
            assert_eq!(tiles.len(), 6, "{at}");
            for (n, a) in tiles.iter().enumerate() {
                assert!(a.left() >= -0.5 && a.right() <= width + 0.5, "cut, {at}");
                assert!(
                    a.width() >= 180.0 - 0.5 && a.height() >= 104.0 - 0.5,
                    "{at}"
                );
                assert!((a.width() - tiles[0].width()).abs() < 0.5, "widths, {at}");
                for b in &tiles[n + 1..] {
                    let shared = a.intersect(*b);
                    assert!(
                        shared.width() <= 0.5 || shared.height() <= 0.5,
                        "overlap, {at}"
                    );
                    if (a.top() - b.top()).abs() < 0.5 {
                        assert!((a.height() - b.height()).abs() < 0.5, "row, {at}");
                    }
                }
            }
            // The rows fill the width: no ragged right edge in a full row.
            let right = tiles.iter().map(|tile| tile.right()).fold(0.0, f32::max);
            assert!((right - width).abs() < 1.5, "not filled, {at}");
        }
    }
}

#[test]
fn fr_48_a_figure_is_never_broken_over_two_lines() {
    for width in [700.0, 840.0, 1200.0] {
        let output = drawn(Language::En, long_figures(), width);
        assert_eq!(
            painted_rows(&output, "1,234,567.00 EUR"),
            Some(1),
            "{width}"
        );
    }
}

#[test]
fn fr_48_scene_has_no_layout_violation_at_both_sizes_and_languages() {
    for size in [Size::Min, Size::Wide] {
        for language in [Language::It, Language::En] {
            let found = run_scene(Route::Dashboard, "dashboard", size, language);
            assert!(found.is_empty(), "{size:?} {language:?}: {found:?}");
        }
    }
}

#[test]
fn fr_48_the_view_reflows_by_width_and_takes_its_type_from_the_theme() {
    let source = include_str!("view.rs");
    assert!(!source.contains("horizontal_wrapped"));
    let sized = source
        .match_indices(".size(")
        .any(|(at, found)| !source[at + found.len()..].starts_with(')'));
    assert!(!sized, "a type-scale token, not a size");
}

#[test]
fn fr_48_an_empty_dataset_draws_no_tile_at_any_width() {
    for width in [700.0, 1400.0] {
        let output = drawn(Language::It, empty(), width);
        assert!(tile_rects(&output).is_empty(), "{width}");
    }
}
