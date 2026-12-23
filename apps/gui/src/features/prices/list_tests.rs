//! The price list over the core grid (C38 to C40, C42, V10) and its shortcut
//! hooks (FR-18, FR-26).

use eframe::egui;
use wl_backend_api::*;

use super::Model;
use super::model::{Names, PriceRow};
use super::worker::{Reply, Request};
use crate::acceptance_tests::{Size, Window};
use crate::features::Feature;
use crate::features::catalog::list_tests::Stage;
use crate::features::handoff::Handoff;
use crate::layout_tests::run_scene;
use crate::messages::Failure;
use crate::shell::Route;
use crate::shell::keys::{self, Shortcut};
use crate::worker::Command;

const SALT: &str = "prices";

fn id(n: u8) -> RecordId {
    RecordId::from_bytes([n; 16])
}

fn key(n: u8) -> PriceId {
    PriceId(id(n))
}

fn price(n: u8) -> PriceRow {
    PriceRow {
        price: PriceView {
            id: key(n),
            client: None,
            service: ServiceId(id(10)),
            unit: UnitId(id(20)),
            currency: "EUR".to_owned(),
            unit_price: format!("0.0{n}"),
            archived_at: None,
            revision: 3,
        },
        client_name: None,
    }
}

fn page(numbers: &[u8]) -> std::result::Result<Page<PriceRow>, Failure> {
    Ok(Page {
        rows: numbers.iter().map(|n| price(*n)).collect(),
        next: None,
        total: None,
    })
}

fn sync(stage: &mut Stage<Model>, pages: Vec<std::result::Result<Page<PriceRow>, Failure>>) {
    let mut pages = pages.into_iter();
    loop {
        stage.settle();
        let commands = std::mem::take(&mut stage.commands);
        if commands.is_empty() {
            return;
        }
        for command in commands {
            let Command::Prices(tag, request) = command else {
                panic!("only price commands");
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
    let mut stage = Stage::<Model>::new(Language::En);
    sync(&mut stage, vec![page(numbers)]);
    stage
}

fn click_row(stage: &mut Stage<Model>, n: u8) {
    let row = stage.row(SALT, &key(n)).expect("the row is drawn");
    stage.click_at(row.center());
}

fn selected(stage: &Stage<Model>) -> Vec<PriceId> {
    stage.model.grid.selection().ids().copied().collect()
}

fn reload(stage: &mut Stage<Model>, numbers: &[u8]) {
    stage.model.invalidate();
    sync(stage, vec![page(numbers)]);
}

#[test]
fn the_list_is_the_core_grid_and_a_click_selects_by_id_without_opening() {
    let mut stage = loaded(&[1, 2]);

    assert!(
        stage.shows(&stage.tr("field.price.unit_price")),
        "the header"
    );
    assert_eq!(stage.row(SALT, &key(1)).expect("a row").height(), 36.0);
    let footer = stage
        .texts()
        .tr_plural("grid.footer.loaded", 2, &[("n", "2")]);
    assert!(stage.shows(&footer), "{:?}", stage.names());
    assert_eq!(stage.enabled("prices.edit"), Some(false));
    assert_eq!(stage.enabled("prices.archive"), Some(false));

    click_row(&mut stage, 2);

    assert_eq!(selected(&stage), [key(2)]);
    assert_eq!(stage.enabled("prices.edit"), Some(true));
    assert!(stage.model.edit.open.is_none(), "a click does not open");
}

#[test]
fn a_refresh_keeps_the_selection_by_id_and_drops_it_with_the_record() {
    let mut stage = loaded(&[1, 2]);
    click_row(&mut stage, 2);

    reload(&mut stage, &[2, 1]);
    assert_eq!(selected(&stage), [key(2)]);

    reload(&mut stage, &[1, 3]);
    assert_eq!(selected(&stage), []);
    assert_eq!(stage.model.grid.cursor(), None);
    assert_eq!(stage.enabled("prices.edit"), Some(false));
    assert_eq!(stage.enabled("prices.archive"), Some(false));
}

#[test]
fn keys_move_the_cursor_and_enter_or_a_double_click_edit_the_price() {
    let mut stage = loaded(&[1, 2, 3]);
    click_row(&mut stage, 1);
    assert_eq!(stage.focused(), stage.tr("prices.title"), "the row area");
    stage.press(egui::Key::End);
    assert_eq!(stage.model.grid.cursor(), Some(&key(3)));
    stage.press(egui::Key::Home);
    stage.press(egui::Key::ArrowDown);
    stage.press(egui::Key::Enter);
    let open = stage.model.edit.open.as_ref().expect("an editor");
    assert_eq!(open.target.map(|target| target.id), Some(id(2)));

    stage.model.close_editor();
    stage.settle();
    assert_eq!(selected(&stage), [key(1)], "as it was before the editor");
    let row = stage.row(SALT, &key(3)).expect("a row");
    stage.double_click_at(row.center());
    let open = stage.model.edit.open.as_ref().expect("an editor");
    assert_eq!(open.target.map(|target| target.id), Some(id(3)));
}

#[test]
fn the_states_of_the_list_are_told_apart() {
    let stage = loaded(&[]);
    assert!(stage.shows(&stage.tr("shell.state.no_data")));
    assert!(
        !stage.shows(&stage.tr("field.price.unit_price")),
        "no header"
    );

    let mut stage = Stage::<Model>::new(Language::En);
    sync(&mut stage, vec![Err(Failure::BackendUnavailable)]);
    assert_eq!(stage.enabled("shell.state.retry"), Some(true));
    assert!(!stage.shows(&stage.tr("shell.state.no_data")));

    let mut stage = Stage::<Model>::new(Language::En);
    stage.model.scope = PriceScope::General;
    stage.model.filter = ArchivedFilter::Archived;
    sync(&mut stage, vec![page(&[])]);
    assert!(stage.shows(&stage.tr("shell.state.no_matches")));
    stage.click("invoices.filter.clear");
    assert_eq!(stage.model.scope, PriceScope::All);
    assert_eq!(stage.model.filter, ArchivedFilter::Active);
}

#[test]
fn a_new_price_can_start_only_from_the_idle_list() {
    let mut stage = loaded(&[1]);
    assert!(stage.model.can_start_new());
    assert_eq!(stage.model.local_search(), None);

    stage.click("prices.lookup");
    assert!(!stage.model.can_start_new(), "the rate lookup");
    stage.click("shell.commit.cancel");

    click_row(&mut stage, 1);
    stage.click("prices.archive");
    assert!(!stage.model.can_start_new(), "a write under review");

    let mut stage = loaded(&[1]);
    stage.model.receive(Handoff::New);
    let open = stage.model.edit.open.as_ref();
    assert!(open.is_some_and(|open| open.target.is_none()));
}

#[test]
fn the_new_button_tooltip_shows_the_shortcut() {
    let mut stage = loaded(&[1]);
    let at = stage.bounds("prices.new");

    stage.frame(vec![egui::Event::PointerMoved(at)]);
    stage.settle();

    assert!(stage.shows(&keys::hint(Shortcut::New, stage.texts())));
}

#[test]
fn ctrl_n_on_the_route_opens_a_new_price() {
    let mut window = Window::open(Language::En, 1.0, Size::Wide);
    window.show(Route::Prices);

    window.key(egui::Key::N, egui::Modifiers::COMMAND);
    window.settle();

    let open = window.app.shell.features.prices.edit.open.as_ref();
    assert!(open.is_some_and(|open| open.target.is_none()));
}

#[test]
fn the_route_lays_out_without_violations() {
    for size in [Size::Min, Size::Wide] {
        for language in [Language::It, Language::En] {
            let found = run_scene(Route::Prices, "prices", size, language);
            assert!(found.is_empty(), "{size:?} {language:?}: {found:?}");
        }
    }
}
