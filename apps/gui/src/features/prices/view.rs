//! The price views (V10 list, V11 and V59 editor, V41 rate lookup). They draw
//! what the model holds and return what the owner asked for.
// <!-- CANON GAP: V11 picks the service and unit with C19 and the currency as a
// finite choice; no currency list exists, so the ISO code is typed. Effective
// date and Notes have no stored field. -->

use std::cell::RefCell;

use eframe::egui;
use wl_backend_api::{
    ArchivedFilter, ColumnId, FieldError, FieldId, Language, PriceId, PriceScope, ResolutionSource,
    ServiceId,
};

use super::Model;
use super::model::{COLUMNS, Intent, Lookup, Names, Pick, PriceForm, PriceRow, Write, can_copy};
use crate::features::catalog::editing::{self, EditIntent};
use crate::features::handoff::Handoff;
use crate::features::{Context, Feature, PageLayout};
use crate::forms::pricing_editor::localized;
use crate::i18n::Catalog;
use crate::shell::Route;
use crate::shell::keys::{self, Shortcut};
use crate::widgets::button::{self, ActionRole};
use crate::widgets::form::{self, Field};
use crate::widgets::grid::core_view::{self, CoreAction, CoreSpec};
use crate::widgets::grid::view::{Cell, ColumnInfo, GridRows};
use crate::widgets::state::{self, Panel, PanelAction};
use crate::widgets::status::Tone;

const FILTERS: [(ArchivedFilter, &str); 3] = [
    (ArchivedFilter::Active, "catalog.filter.active"),
    (ArchivedFilter::Archived, "catalog.filter.archived"),
    (ArchivedFilter::All, "catalog.filter.all"),
];

impl Feature for Model {
    fn show(&mut self, ui: &mut egui::Ui, cx: &mut Context) {
        self.load(cx);
        let texts = cx.texts;
        let mut intent = if self.edit.open.is_some() {
            editor(ui, self, texts)
        } else if self.lookup.is_some() {
            lookup(ui, self, texts)
        } else {
            list(ui, self, texts)
        };
        let picked = self
            .picker
            .show(ui.ctx(), texts.tr("prices.choose_client"), None, texts);
        intent = picked.map(Intent::Picker).or(intent);
        let (count, client) = self.copying.clone();
        let confirmed = self.edit.confirmation(
            ui.ctx(),
            |write| describe(write, count, &client, texts),
            role,
            texts,
        );
        intent = confirmed.map(Intent::Editor).or(intent);
        if let Some(intent) = intent {
            self.act(intent, cx);
            ui.ctx().request_repaint();
        }
    }

    fn invalidate(&mut self) {
        self.invalidate_all();
    }

    fn can_start_new(&self) -> bool {
        let idle = !self.edit.is_saving() && !self.edit.is_reviewing();
        idle && self.edit.open.is_none() && self.lookup.is_none()
    }

    fn receive(&mut self, handoff: Handoff) {
        debug_assert!(
            matches!(handoff, Handoff::New),
            "prices are only asked for New"
        );
        if matches!(handoff, Handoff::New) {
            self.start_new();
        }
    }

    fn page_layout(&self) -> PageLayout {
        if self.edit.open.is_some() {
            PageLayout::OwnScroll
        } else {
            PageLayout::ShellScroll
        }
    }

    fn is_dirty(&self) -> bool {
        self.edit.is_dirty()
    }

    fn is_saving(&self) -> bool {
        self.edit.is_saving()
    }

    fn save(&mut self, cx: &mut Context) {
        self.act(Intent::Editor(EditIntent::Save), cx);
    }

    fn discard(&mut self) {
        self.edit.discard();
    }

    fn close_editor(&mut self) {
        self.edit.close();
    }
}

/// FR-28: only the write that ends something is confirmed in the destructive role.
fn role(write: &Write) -> ActionRole {
    match write {
        Write::Archive(_) => ActionRole::Destructive,
        _ => ActionRole::Primary,
    }
}

fn describe(
    write: &Write,
    count: usize,
    client: &str,
    texts: &'static Catalog,
) -> (String, String, String) {
    let (title, body, accept) = match write {
        Write::Create(_) => (
            "prices.confirm.create_title",
            "prices.confirm.create_body",
            "prices.confirm.create_accept",
        ),
        Write::Update(..) => (
            "prices.confirm.update_title",
            "prices.confirm.update_body",
            "prices.confirm.update_accept",
        ),
        Write::Archive(_) => (
            "prices.confirm.archive_title",
            "prices.confirm.archive_body",
            "prices.archive",
        ),
        Write::Unarchive(_) => (
            "prices.confirm.unarchive_title",
            "prices.confirm.unarchive_body",
            "prices.unarchive",
        ),
        Write::Copy(_) => (
            "prices.confirm.copy_title",
            "prices.confirm.copy_body",
            "prices.confirm.copy_accept",
        ),
    };
    let count = count.to_string();
    let body = texts.tr_args(body, &[("n", &count), ("client", client)]);
    (
        texts.tr(title).to_owned(),
        body,
        texts.tr(accept).to_owned(),
    )
}

fn list(ui: &mut egui::Ui, model: &mut Model, texts: &'static Catalog) -> Option<Intent> {
    let mut intent = filters(ui, model, texts);
    intent = actions(ui, model, texts).or(intent);
    model.edit.show_failure(ui, texts);
    if let Some(failure) = model.names.failure() {
        state::error(ui, failure, texts);
    }
    if let Some(panel) = model.list.panel() {
        return states(ui, panel, texts).or(intent);
    }
    if let Some(failure) = model.list.failure() {
        intent = state::error(ui, failure, texts)
            .map(|_| Intent::More)
            .or(intent);
    }
    table(ui, model, texts).or(intent)
}

/// What stands in place of the grid (C47, C48, C74, V42).
fn states(ui: &mut egui::Ui, panel: Panel, texts: &'static Catalog) -> Option<Intent> {
    let action = state::show(ui, panel, Some(texts.tr("prices.new")), texts);
    let clear = panel == Panel::NoMatches
        && ui
            .vertical_centered(|ui| ui.button(texts.tr("invoices.filter.clear")).clicked())
            .inner;
    if clear {
        return Some(Intent::ClearFilters);
    }
    action.map(|action| match action {
        PanelAction::Create => Intent::New,
        PanelAction::Retry => Intent::Retry,
    })
}

fn filters(ui: &mut egui::Ui, model: &Model, texts: &'static Catalog) -> Option<Intent> {
    let mut intent = None;
    ui.horizontal_wrapped(|ui| {
        let all = model.scope == PriceScope::All;
        if ui.radio(all, texts.tr("prices.scope.all")).clicked() {
            intent = Some(Intent::ShowAll);
        }
        let general = model.scope == PriceScope::General;
        if ui
            .radio(general, texts.tr("prices.scope.general"))
            .clicked()
        {
            intent = Some(Intent::ShowGeneral);
        }
        let client = matches!(model.scope, PriceScope::Client(_));
        let label = if client {
            texts.tr_args("prices.scope.of", &[("client", &model.scope_name)])
        } else {
            texts.tr("prices.scope.client").to_owned()
        };
        if ui.radio(client, label).clicked() {
            intent = Some(Intent::Choose(Pick::Scope));
        }
    });
    ui.horizontal_wrapped(|ui| {
        for (filter, name) in FILTERS {
            if ui.radio(model.filter == filter, texts.tr(name)).clicked() {
                intent = Some(Intent::Filter(filter));
            }
        }
    });
    intent
}

/// The actions of the list and of its selected row.
fn actions(ui: &mut egui::Ui, model: &Model, texts: &'static Catalog) -> Option<Intent> {
    let mut intent = None;
    let mut button = |ui: &mut egui::Ui, name, chosen: Intent| {
        let response = match chosen {
            Intent::New => {
                button::primary(ui, texts.tr(name)).on_hover_text(keys::hint(Shortcut::New, texts))
            }
            Intent::Archive(_) => button::add(ui, ActionRole::Destructive, true, texts.tr(name)),
            _ => ui.button(texts.tr(name)),
        };
        if response.clicked() {
            intent = Some(chosen);
        }
    };
    ui.horizontal_wrapped(|ui| {
        button(ui, "prices.new", Intent::New);
        button(ui, "prices.lookup", Intent::OpenLookup);
        if model.list.rows().iter().any(can_copy) {
            button(ui, "prices.copy_all", Intent::Copy(None));
        }
        let Some(row) = model.selected() else {
            if !model.list.rows().is_empty() {
                unavailable(ui, model.filter, texts);
            }
            return;
        };
        let id = row.price.id;
        if row.price.archived_at.is_some() {
            button(ui, "prices.unarchive", Intent::Unarchive(id));
            return;
        }
        button(ui, "prices.edit", Intent::Edit(id));
        button(ui, "prices.archive", Intent::Archive(id));
        if can_copy(row) {
            button(ui, "prices.copy", Intent::Copy(Some(id)));
        }
    });
    intent
}

/// The record actions while no price is selected.
fn unavailable(ui: &mut egui::Ui, filter: ArchivedFilter, texts: &'static Catalog) {
    if filter == ArchivedFilter::Archived {
        let unarchive = egui::Button::new(texts.tr("prices.unarchive"));
        ui.add_enabled(false, unarchive);
        return;
    }
    ui.add_enabled(false, egui::Button::new(texts.tr("prices.edit")));
    let archive = texts.tr("prices.archive");
    button::add(ui, ActionRole::Destructive, false, archive);
}

/// The name of a service, and of its group.
fn service_names(names: &Names, id: ServiceId) -> (String, String) {
    let Some(service) = names.services.iter().find(|service| service.id == id) else {
        return Default::default();
    };
    let group = names.groups.iter().find(|group| group.id == service.group);
    let group = group.map(|group| group.name.clone()).unwrap_or_default();
    (group, service.name.clone())
}

/// The loaded prices as the grid reads them, formatted only when in view.
struct Prices<'a> {
    rows: &'a [PriceRow],
    names: &'a Names,
    language: Language,
    texts: &'static Catalog,
}

impl GridRows<PriceId> for Prices<'_> {
    fn len(&self) -> usize {
        self.rows.len()
    }

    fn id(&self, index: usize) -> PriceId {
        self.rows[index].price.id
    }

    fn cell(&self, index: usize, column: &ColumnId) -> Cell {
        let row = &self.rows[index];
        let price = &row.price;
        let texts = self.texts;
        let text = match column.as_str() {
            "group" => service_names(self.names, price.service).0,
            "service" => service_names(self.names, price.service).1,
            "unit" => {
                let unit = self.names.units.iter().find(|unit| unit.id == price.unit);
                unit.map(|unit| unit.name.clone()).unwrap_or_default()
            }
            "unit_price" => localized(self.language, &price.unit_price),
            "currency" => price.currency.clone(),
            "source" if price.client.is_some() => texts.tr("pricing.source.client").to_owned(),
            "source" => texts.tr("pricing.source.general").to_owned(),
            "client" => row.client_name.clone().unwrap_or_default(),
            _ if price.archived_at.is_some() => {
                return Cell::status(Tone::Warning, texts.tr("catalog.status.archived"));
            }
            _ => return Cell::status(Tone::Neutral, texts.tr("catalog.status.active")),
        };
        Cell::text(text)
    }
}

fn table(ui: &mut egui::Ui, model: &mut Model, texts: &'static Catalog) -> Option<Intent> {
    let columns = COLUMNS.map(|(name, title, _, numeric)| ColumnInfo {
        id: ColumnId::new(name).expect("a valid column id"),
        title: texts.tr(title).to_owned(),
        numeric,
    });
    let spec = CoreSpec {
        id_salt: "prices",
        columns: &columns,
        label: texts.tr(Route::Prices.title()),
        has_more: model.list.has_more(),
        loading: model.loading_more,
        texts,
    };
    let empty = Names::default();
    let prices = Prices {
        rows: model.list.rows(),
        names: model.names.value().unwrap_or(&empty),
        language: model.language(),
        texts,
    };
    let actions = core_view::show(ui, &mut model.grid, &prices, &spec);
    actions.into_iter().last().map(|action| match action {
        CoreAction::Selected(id) => Intent::Select(id),
        CoreAction::Open(id) => Intent::Edit(id),
        CoreAction::More => Intent::More,
    })
}

/// The entry of a field, with its error and the focus it may take once.
fn field<'a>(label: &'a str, id: FieldId, errors: &[FieldError], focus: &mut bool) -> Field<'a> {
    let error = errors.iter().find(|error| error.field == id);
    let first = errors.first().is_none_or(|error| error.field == id);
    Field {
        label,
        required: true,
        error: error.map(|error| error.reason),
        focus: first && std::mem::take(focus),
    }
}

/// Client, service, unit and currency: what a price is looked up by.
fn key_fields(
    ui: &mut egui::Ui,
    form: &mut PriceForm,
    names: &Names,
    errors: &[FieldError],
    focus: &mut bool,
    texts: &'static Catalog,
) -> Option<Intent> {
    let mut intent = None;
    let general = texts.tr("prices.scope.general");
    let client = form.client.as_ref().map_or(general, |(_, name)| name);
    form::read_only(ui, texts.tr("field.price.client"), client);
    ui.horizontal_wrapped(|ui| {
        if ui.button(texts.tr("prices.choose_client")).clicked() {
            intent = Some(Intent::Choose(Pick::Form));
        }
        if form.client.is_some() && ui.button(texts.tr("prices.clear_client")).clicked() {
            intent = Some(Intent::ClearClient);
        }
    });
    let services: Vec<_> = names
        .services
        .iter()
        .filter(|service| service.archived_at.is_none())
        .map(|service| (service.id, service.name.as_str()))
        .collect();
    let units: Vec<_> = names
        .units
        .iter()
        .filter(|unit| unit.archived_at.is_none())
        .map(|unit| (unit.id, unit.name.as_str()))
        .collect();
    let label = texts.tr("field.price.service");
    let entry = field(label, FieldId::PriceService, errors, focus);
    editing::choice(ui, entry, &mut form.service, &services, texts);
    let label = texts.tr("field.price.unit");
    let entry = field(label, FieldId::PriceUnit, errors, focus);
    editing::choice(ui, entry, &mut form.unit, &units, texts);
    let label = texts.tr("field.price.currency");
    let entry = field(label, FieldId::PriceCurrency, errors, focus);
    form::text(ui, entry, &mut form.currency, texts);
    intent
}

/// The key of a saved price, which cannot change.
fn key_text(ui: &mut egui::Ui, form: &PriceForm, names: &Names, texts: &'static Catalog) {
    let general = texts.tr("prices.scope.general");
    let client = form.client.as_ref().map_or(general, |(_, name)| name);
    let service = form.service.map(|id| service_names(names, id).1);
    let unit = names.units.iter().find(|unit| Some(unit.id) == form.unit);
    for (label, value) in [
        ("field.price.client", client),
        (
            "field.price.service",
            service.as_deref().unwrap_or_default(),
        ),
        ("field.price.unit", unit.map_or("", |unit| &unit.name)),
        ("field.price.currency", &form.currency),
    ] {
        form::read_only(ui, texts.tr(label), value);
    }
}

/// The fields and the failure scroll in the body; the commit bar stays below (C31).
fn editor(ui: &mut egui::Ui, model: &mut Model, texts: &'static Catalog) -> Option<Intent> {
    let mut focus = model.edit.take_focus();
    let empty = Names::default();
    let names = model.names.value().unwrap_or(&empty);
    // The body edits the draft, the bar reads it: one after the other.
    let edit = RefCell::new(&mut model.edit);
    let body = |ui: &mut egui::Ui| {
        let mut edit = edit.borrow_mut();
        let open = edit.open.as_mut()?;
        let errors = open.draft.errors().to_vec();
        form::error_summary(ui, &errors, texts);
        let mut intent = None;
        let saved = open.target.is_some();
        let value = open.draft.value_mut();
        if saved {
            key_text(ui, value, names, texts);
        } else {
            intent = key_fields(ui, value, names, &errors, &mut focus, texts);
        }
        let label = texts.tr("field.price.unit_price");
        let entry = field(label, FieldId::PriceUnitPrice, &errors, &mut focus);
        let currency = value.currency.clone();
        form::number(ui, entry, &mut value.unit_price, &currency, texts);
        let resolved = edit.messages(ui, |_, value| value, texts);
        resolved.map(Intent::Editor).or(intent)
    };
    let bar = |ui: &mut egui::Ui| edit.borrow().bar(ui, texts);
    let (intent, commit) = form::editor(ui, egui::Id::new("price-editor"), body, bar);
    commit.map(Intent::Editor).or(intent)
}

fn lookup(ui: &mut egui::Ui, model: &mut Model, texts: &'static Catalog) -> Option<Intent> {
    let language = model.language();
    let empty = Names::default();
    let names = model.names.value().unwrap_or(&empty);
    let lookup = model.lookup.as_mut()?;
    ui.strong(texts.tr("prices.lookup"));
    let errors = lookup.errors.clone();
    let mut focus = false;
    let mut intent = key_fields(ui, &mut lookup.form, names, &errors, &mut focus, texts);
    lookup.follow_key();
    ui.horizontal_wrapped(|ui| {
        if ui.button(texts.tr("prices.lookup_run")).clicked() {
            intent = Some(Intent::RunLookup);
        }
        if ui.button(texts.tr("shell.commit.cancel")).clicked() {
            intent = Some(Intent::CloseLookup);
        }
    });
    rate(ui, lookup, language, texts);
    intent
}

/// C22 and C32: the rate found and where it comes from, never a false zero.
fn rate(
    ui: &mut egui::Ui,
    lookup: &Lookup,
    language: wl_backend_api::Language,
    texts: &'static Catalog,
) {
    if lookup.result.is_loading() {
        ui.spinner();
        ui.label(texts.tr("shell.state.loading"));
    }
    if let Some(failure) = lookup.result.failure() {
        state::error(ui, failure, texts);
    }
    let Some(found) = lookup.result.value() else {
        return;
    };
    let amount = found
        .price
        .as_ref()
        .map(|price| localized(language, &price.unit_price));
    let label = texts.tr("pricing.rate");
    let currency = found.price.as_ref().map_or("", |price| &price.currency);
    form::derived_amount(ui, label, amount.as_deref(), currency, texts);
    ui.label(texts.tr(match found.source {
        ResolutionSource::Client => "pricing.source.client",
        ResolutionSource::General => "pricing.source.general",
        ResolutionSource::None => "pricing.no_price",
    }));
}
