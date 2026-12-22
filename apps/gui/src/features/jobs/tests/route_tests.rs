//! The jobs list behind the shell hooks: Ctrl+N, Ctrl+F, Esc and the shortcut
//! tooltips (FR-18, FR-19, FR-23, FR-26), and the query layer unchanged under
//! them (FR-04). `jobs_query_layer_asks_what_it_asked` uses only calls that
//! exist at 22e3d4e: its expected requests were recorded there.

use super::*;
use crate::features::Context;
use crate::features::jobs::model::Intent;
use crate::widgets::grid::view_bar;
use crate::widgets::grid::view_codec::StoredQueryCodec;
use eframe::egui;

const COLUMNS: [&str; 6] = ["code", "name", "client", "deadline", "status", "total"];

/// Draws until the list asks nothing more; two pages, the second the last one.
fn pump(screen: &mut Screen, model: &mut Model, asked: &mut Vec<String>) -> Frame {
    loop {
        let frame = screen.settle(model);
        let commands = std::mem::take(&mut screen.commands);
        if commands.is_empty() {
            return frame;
        }
        for command in commands {
            let Command::Jobs(tag, Request::List { query, cursor }) = command else {
                panic!("only list reads");
            };
            asked.push(format!("{query:?} {cursor:?}"));
            let page = Page {
                rows: vec![row(if cursor.is_some() { 2 } else { 1 })],
                next: cursor.is_none().then(|| Cursor("next".to_owned())),
                total: Some(2),
            };
            model.apply(tag, Ok(Reply::Page(page)));
        }
    }
}

fn row(n: u8) -> Listed {
    let row = JobRow {
        id: JobId(id(n)),
        code: format!("JB-{n}"),
        name: format!("Job {n}"),
        client: ClientId(id(1)),
        project: None,
        deadline_at: None,
        status: coded(WorkStatus::Open, "open"),
        total: eur("85.00"),
        revision: 1,
        billing: JobBilling::Unbilled,
    };
    Listed {
        row,
        client: "Aster".to_owned(),
    }
}

fn stored_view() -> SavedView {
    let columns = (0u16..)
        .zip(COLUMNS)
        .map(|(order, name)| ColumnState {
            id: ColumnId::new(name).expect("a column"),
            width: 130 + order,
            visible: name != "client",
            order,
        })
        .collect();
    SavedView {
        id: ViewId(id(1)),
        revision: 1,
        module: ModuleId::new("jobs").expect("a module"),
        kind: ViewKind::View,
        name: "Stored".to_owned(),
        definition: ViewDefinition {
            v: ViewDefinition::VERSION,
            filter: r#"{"client":null,"date":null,"membership":null,"search":null,"status":"completed"}"#
                .to_owned(),
            sort: Some(r#"{"direction":"desc","group":null,"key":"name"}"#.to_owned()),
            columns,
            group_by: None,
            widgets: Vec::new(),
        },
        dropped_columns: Vec::new(),
    }
}

#[test]
fn jobs_query_layer_asks_what_it_asked() {
    let mut screen = Screen::new(Language::En);
    let mut model = Model::default();
    let mut asked = Vec::new();
    pump(&mut screen, &mut model, &mut asked);

    let code = screen.tr("jobs.column.code");
    screen.press(&mut model, &code);
    pump(&mut screen, &mut model, &mut asked);
    // "Open" also names the rows; this filter names one control only.
    let cancelled = screen.tr("jobs.status.cancelled");
    screen.press(&mut model, &cancelled);
    pump(&mut screen, &mut model, &mut asked);

    let view = stored_view();
    let applied = view_bar::apply(&mut model.browse.grid, &view, &StoredQueryCodec);
    assert_eq!(applied.expect("a readable view").dropped, 0);
    assert_eq!(model.browse.grid.layout().states(), view.definition.columns);
    act(&mut model, &mut screen, Intent::Requery);
    pump(&mut screen, &mut model, &mut asked);

    let more = screen.tr("grid.footer.more");
    screen.press(&mut model, &more);
    let frame = pump(&mut screen, &mut model, &mut asked);

    assert!(frame.shows("2 of 2 rows loaded"), "{:?}", frame.texts);
    assert_eq!(asked, RECORDED);
}

const RECORDED: [&str; 5] = [
    r#"JobQuery { client: None, membership: None, status: None, sort: SortSpec { group: None, key: DeadlineAt, direction: Asc }, search: None, date: None } None"#,
    r#"JobQuery { client: None, membership: None, status: None, sort: SortSpec { group: None, key: Code, direction: Asc }, search: None, date: None } None"#,
    r#"JobQuery { client: None, membership: None, status: Some(Cancelled), sort: SortSpec { group: None, key: Code, direction: Asc }, search: None, date: None } None"#,
    r#"JobQuery { client: None, membership: None, status: Some(Completed), sort: SortSpec { group: None, key: Name, direction: Desc }, search: None, date: None } None"#,
    r#"JobQuery { client: None, membership: None, status: Some(Completed), sort: SortSpec { group: None, key: Name, direction: Desc }, search: None, date: None } Some(Cursor("next"))"#,
];

fn act(model: &mut Model, screen: &mut Screen, intent: Intent) {
    let mut cx = Context::new(Language::En, &mut screen.tags, &mut screen.commands);
    model.act(intent, &mut cx);
}

use crate::acceptance_tests::{LANGUAGES, Size, Window};
use crate::layout_tests::run_scene;
use crate::shell::Route;
use crate::shell::keys::{self, Shortcut};

fn typed(desk: &mut Desk, text: &str) {
    desk.model.browse.search = text.to_owned();
}

#[test]
fn hooks_ctrl_n_is_offered_by_the_list_and_the_form_only() {
    let mut desk = Desk::new(Language::En, job());
    assert!(desk.model.can_start_new());
    desk.press("jobs.new");
    assert!(desk.model.can_start_new(), "one more beside the form");
    assert_eq!(desk.model.local_search(), None);

    let mut desk = Desk::new(Language::En, job());
    desk.open_record();
    assert!(!desk.model.can_start_new(), "a record offers no New");
    assert_eq!(desk.model.local_search(), None);
}

#[test]
fn hooks_ctrl_n_is_refused_while_saving() {
    let mut desk = Desk::new(Language::En, job());
    desk.new_job();
    let _write = desk.save();
    assert!(desk.model.is_saving());
    assert!(!desk.model.can_start_new());
}

#[test]
fn hooks_escape_clears_the_search_once_and_keeps_the_filters() {
    let mut desk = Desk::new(Language::En, job());
    assert!(desk.model.local_search().is_some());
    assert!(!desk.model.escape(), "nothing to clear");

    desk.press("jobs.status.cancelled");
    typed(&mut desk, "Manual");
    desk.press("jobs.search.apply");
    assert!(desk.model.browse.query().search.is_some());
    assert!(desk.model.escape());
    assert_eq!(desk.model.browse.search, "");
    desk.sync();
    let query = desk.reads.iter().rev().find_map(|(_, read)| match read {
        Request::List { query, .. } => Some(query.clone()),
        _ => None,
    });
    let query = query.expect("the list was asked for");
    assert_eq!(query.search, None);
    assert_eq!(query.status, Some(WorkStatus::Cancelled));
    assert!(!desk.model.escape());
}

fn texts_after(open: impl FnOnce(&mut Window)) -> Vec<String> {
    let mut window = Window::open(Language::En, 1.0, Size::Wide);
    window.show(Route::Jobs);
    open(&mut window);
    window.texts()
}

#[test]
fn ctrl_n_opens_the_form_of_the_new_button() {
    let by_button = texts_after(|window| window.press("jobs.new"));
    let by_key = texts_after(|window| window.key(egui::Key::N, egui::Modifiers::COMMAND));
    assert_eq!(by_key, by_button);
}

/// A module that keeps records opens one more: nothing is lost, so V43 has
/// nothing to ask (FR-39, EC-19).
#[test]
fn ctrl_n_over_a_dirty_job_opens_one_more_form() {
    let mut window = Window::open(Language::En, 1.0, Size::Wide);
    window.show(Route::Jobs);
    window.press("jobs.new");
    let name = window.required("field.job.name");
    window.enter(&name, "Kept");
    window.key(egui::Key::N, egui::Modifiers::COMMAND);
    assert!(!window.texts().contains(&window.tr("shell.unsaved.title")));
    let open = window
        .app
        .shell
        .features
        .jobs
        .records()
        .map(|host| host.summaries());
    assert_eq!(open.expect("jobs keep records").len(), 2);
}

#[test]
fn ctrl_f_focuses_the_search_and_esc_clears_it_once() {
    let mut window = Window::open(Language::En, 1.0, Size::Wide);
    window.show(Route::Jobs);
    window.key(egui::Key::F, egui::Modifiers::COMMAND);
    assert_eq!(window.focused(), window.tr("jobs.search"));
    window.frame(vec![egui::Event::Text("Manual".to_owned())], false);
    window.settle();
    assert_eq!(window.app.shell.features.jobs.browse.search, "Manual");
    window.key(egui::Key::Escape, egui::Modifiers::NONE);
    assert_eq!(window.app.shell.features.jobs.browse.search, "");
    assert_eq!(window.app.shell.routes.current(), Route::Jobs);
}

/// Rests the pointer on the control called `name` until its tooltip is drawn.
fn hover(window: &mut Window, name: &str) {
    let tree = window.tree();
    let bounds = tree
        .nodes
        .iter()
        .find(|(_, node)| {
            node.supports_action(egui::accesskit::Action::Focus) && window.name_of(node) == name
        })
        .and_then(|(_, node)| node.bounds())
        .expect("the control is drawn");
    let at = egui::pos2(
        ((bounds.x0 + bounds.x1) / 2.0) as f32,
        ((bounds.y0 + bounds.y1) / 2.0) as f32,
    );
    window.frame(vec![egui::Event::PointerMoved(at)], false);
    for _ in 0..90 {
        window.frame(Vec::new(), false);
    }
}

#[test]
fn the_new_button_and_the_search_say_their_shortcut() {
    for language in LANGUAGES {
        for (context, shortcut, keys_text) in [
            ("jobs.new", Shortcut::New, "(Ctrl+N)"),
            ("jobs.search", Shortcut::LocalSearch, "(Ctrl+F)"),
        ] {
            let mut window = Window::open(language, 1.0, Size::Wide);
            window.show(Route::Jobs);
            let hint = keys::hint(shortcut, window.app.texts());
            assert!(hint.ends_with(keys_text), "{hint}");
            let name = window.tr(context);
            hover(&mut window, &name);
            assert!(window.texts().contains(&hint), "{language:?} {context}");
        }
    }
}

#[test]
fn the_jobs_list_fits_both_window_sizes() {
    for size in [Size::Min, Size::Wide] {
        for language in LANGUAGES {
            let found = run_scene(Route::Jobs, "jobs", size, language);
            assert!(found.is_empty(), "{size:?} {language:?}: {found:?}");
        }
    }
}
