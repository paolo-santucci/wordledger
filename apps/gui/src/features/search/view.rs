//! The results (V39): the hits grouped by kind, each with its plain snippet
//! (C47 for what is not a list of hits). The same list is drawn under the entry
//! and on the page of the route.

use eframe::egui;
use wl_backend_api::{SearchHit, SearchKind, SearchResults};

use super::{Ask, Model, State, open};
use crate::i18n::Catalog;
use crate::messages::Failure;
use crate::widgets::metrics::ROW_HEIGHT;
use crate::widgets::state::{self, Panel, PanelAction};

/// The indeterminate spinner of C48.
const SPINNER_SIZE: f32 = 20.0;

/// The order of the groups.
const ORDER: [SearchKind; 7] = [
    SearchKind::Client,
    SearchKind::Project,
    SearchKind::Job,
    SearchKind::Quote,
    SearchKind::Invoice,
    SearchKind::Note,
    SearchKind::Article,
];

/// The heading of a group: the name of the module, but for what has none.
fn heading(kind: SearchKind) -> &'static str {
    match kind {
        SearchKind::Client => "clients.title",
        SearchKind::Project => "projects.title",
        SearchKind::Job => "jobs.title",
        SearchKind::Quote => "quotes.title",
        SearchKind::Invoice => "invoices.title",
        SearchKind::Note => "search.kind.note",
        SearchKind::Article => "search.kind.article",
    }
}

/// Draws what the search holds; a choice is left in the model for the shell.
pub fn results(ui: &mut egui::Ui, model: &mut Model, texts: &'static Catalog) {
    let mut asked = None;
    let mut retry = false;
    match model.state() {
        State::Idle => {
            ui.weak(texts.tr("search.hint"));
        }
        State::Searching => {
            state::show(ui, Panel::Loading, None, texts);
        }
        State::Building => building(ui, texts),
        State::Failed(failure) => {
            retry = state::error(ui, *failure, texts) == Some(PanelAction::Retry);
        }
        State::BuildFailed(failure) => retry = build_failed(ui, *failure, texts),
        State::Found(found) if found.hits.is_empty() => {
            state::show(ui, Panel::NoMatches, None, texts);
        }
        State::Found(found) => {
            if model.is_searching() {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label(texts.tr("search.searching"));
                });
            }
            asked = groups(ui, found, model.searched(), texts);
        }
    }
    if retry {
        model.retry_now();
    }
    if let Some(ask) = asked {
        ui.ctx().request_repaint();
        model.ask(ask);
    }
}

/// C48: an indeterminate state with its stage, announced once.
fn building(ui: &mut egui::Ui, texts: &'static Catalog) {
    ui.horizontal(|ui| {
        ui.add(egui::Spinner::new().size(SPINNER_SIZE));
        let stage = ui.weak(texts.tr("search.building"));
        ui.ctx().accesskit_node_builder(stage.id, |node| {
            node.set_live(egui::accesskit::Live::Polite);
        });
    });
}

/// What failed, why, and the Retry that allows one more build.
fn build_failed(ui: &mut egui::Ui, failure: Failure, texts: &'static Catalog) -> bool {
    ui.strong(texts.tr("search.build_failed"));
    state::error(ui, failure, texts) == Some(PanelAction::Retry)
}

fn groups(
    ui: &mut egui::Ui,
    found: &SearchResults,
    text: &str,
    texts: &'static Catalog,
) -> Option<Ask> {
    let mut asked = None;
    for kind in ORDER {
        let hits: Vec<&SearchHit> = found.hits.iter().filter(|hit| hit.kind == kind).collect();
        if hits.is_empty() {
            continue;
        }
        ui.add_space(8.0);
        ui.strong(texts.tr(heading(kind)));
        for hit in hits {
            if row(ui, hit, texts) {
                let (hit, text) = (hit.clone(), text.to_owned());
                asked = Some(Ask::Open { hit, text });
            }
        }
        if found.truncated && more(ui, kind, texts) {
            asked = Some(Ask::Grid {
                kind,
                text: text.to_owned(),
            });
        }
    }
    if found.truncated {
        ui.add_space(8.0);
        ui.weak(texts.tr("search.truncated"));
    }
    asked
}

/// One hit: its title is the control, its snippet is plain text under it.
fn row(ui: &mut egui::Ui, hit: &SearchHit, texts: &'static Catalog) -> bool {
    let size = egui::vec2(ui.available_width(), ROW_HEIGHT);
    let response = ui.add(egui::Button::new(&hit.title).min_size(size));
    response.widget_info(|| {
        egui::WidgetInfo::labeled(egui::WidgetType::Button, true, hit.title.as_str())
    });
    if !hit.snippet.is_empty() {
        ui.weak(&hit.snippet);
    }
    if hit.archived {
        ui.weak(texts.tr("search.archived"));
    }
    response.clicked()
}

/// The action of a truncated result: the grid of the module with the same
/// text. Only a module whose grid takes a text offers it.
fn more(ui: &mut egui::Ui, kind: SearchKind, texts: &'static Catalog) -> bool {
    let Some(route) = open::grid_route(kind) else {
        return false;
    };
    let module = texts.tr(route.title());
    let label = texts.tr_args("search.see_all", &[("module", module)]);
    let response = ui.button(&label);
    response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, &label));
    response.clicked()
}
