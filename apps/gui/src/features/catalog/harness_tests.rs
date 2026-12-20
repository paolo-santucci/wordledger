//! A headless window over one feature: keyboard driving by accessible name, and
//! a recording double of the pricing calls.

use std::cell::RefCell;

use eframe::egui::{self, accesskit};
use wl_backend_api::*;

use crate::features::{Context, Feature};
use crate::shell::Leave;
use crate::worker::{Command, Tags};

use super::worker::Clients;

pub struct Screen {
    ctx: egui::Context,
    pub tags: Tags,
    pub commands: Vec<Command>,
    pub language: Language,
    pub left: Option<Leave>,
}

/// What one frame showed.
pub struct Frame {
    /// The accessible name of the focused control.
    pub focused: String,
    /// Every name and text of the tree.
    pub texts: Vec<String>,
}

impl Frame {
    pub fn shows(&self, text: &str) -> bool {
        self.texts.iter().any(|found| found.contains(text))
    }
}

/// The nodes of an update depth first from the root, then any not reached.
fn tree_order(update: &accesskit::TreeUpdate) -> Vec<&accesskit::Node> {
    let by_id: std::collections::HashMap<_, _> =
        update.nodes.iter().map(|(id, node)| (*id, node)).collect();
    let mut seen = std::collections::HashSet::new();
    let mut ordered = Vec::new();
    let children: std::collections::HashSet<_> = update
        .nodes
        .iter()
        .flat_map(|(_, node)| node.children().iter().copied())
        .collect();
    let mut stack: Vec<accesskit::NodeId> = update
        .nodes
        .iter()
        .map(|(id, _)| *id)
        .filter(|id| !children.contains(id))
        .collect();
    stack.reverse();
    while let Some(id) = stack.pop() {
        let Some(node) = by_id.get(&id) else { continue };
        if !seen.insert(id) {
            continue;
        }
        ordered.push(*node);
        stack.extend(node.children().iter().rev().copied());
    }
    for (id, node) in &update.nodes {
        if seen.insert(*id) {
            ordered.push(node);
        }
    }
    ordered
}

fn name_of(update: &accesskit::TreeUpdate, node: &accesskit::Node) -> String {
    let own = node.label().or_else(|| node.value());
    let labelled = node.labelled_by().iter().find_map(|id| {
        let (_, label) = update.nodes.iter().find(|(found, _)| found == id)?;
        label.label().or_else(|| label.value())
    });
    labelled.or(own).unwrap_or_default().to_owned()
}

impl Screen {
    pub fn new(language: Language) -> Self {
        let ctx = egui::Context::default();
        ctx.enable_accesskit();
        Self {
            ctx,
            tags: Tags::default(),
            commands: Vec::new(),
            language,
            left: None,
        }
    }

    pub fn frame(&mut self, feature: &mut impl Feature, events: Vec<egui::Event>) -> Frame {
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(900.0, 4000.0),
            )),
            events,
            ..Default::default()
        };
        let (language, tags, commands) = (self.language, &mut self.tags, &mut self.commands);
        let mut left = None;
        let output = self.ctx.run(input, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                let mut cx = Context::new(language, tags, commands);
                feature.show(ui, &mut cx);
                left = cx.requested();
            });
        });
        self.left = left.or(self.left);
        let update = output.platform_output.accesskit_update.expect("a tree");
        let focused = update.nodes.iter().find(|(id, _)| *id == update.focus);
        Frame {
            focused: focused.map_or_else(String::new, |(_, node)| name_of(&update, node)),
            texts: {
                // In tree order, so that a test can read the order of rows.
                let nodes = tree_order(&update);
                nodes
                    .iter()
                    .map(|node| name_of(&update, node))
                    .chain(
                        nodes
                            .iter()
                            .filter_map(|node| node.value().map(str::to_owned)),
                    )
                    .collect()
            },
        }
    }

    /// Two quiet frames, so that dialogs are measured and focus has settled.
    pub fn settle(&mut self, feature: &mut impl Feature) -> Frame {
        self.frame(feature, Vec::new());
        self.frame(feature, Vec::new())
    }

    fn key(&mut self, feature: &mut impl Feature, key: egui::Key) -> Frame {
        let event = egui::Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::default(),
        };
        self.frame(feature, vec![event]);
        self.settle(feature)
    }

    /// Moves the focus by Tab alone to the control with this name.
    pub fn tab_to(&mut self, feature: &mut impl Feature, name: &str) {
        let mut seen = vec![self.settle(feature).focused];
        for _ in 0..80 {
            // A grid row is named by all of its cells.
            let found = |focused: &String| focused.split(", ").any(|part| part == name);
            if seen.last().is_some_and(found) {
                return;
            }
            seen.push(self.key(feature, egui::Key::Tab).focused);
        }
        panic!("Tab never reaches {name:?}: {seen:?}");
    }

    /// Reaches the control with Tab and activates it with Space.
    pub fn press(&mut self, feature: &mut impl Feature, name: &str) -> Frame {
        self.tab_to(feature, name);
        self.key(feature, egui::Key::Space)
    }

    /// Reaches the input with Tab and types into it.
    pub fn enter(&mut self, feature: &mut impl Feature, name: &str, text: &str) {
        self.tab_to(feature, name);
        self.frame(feature, vec![egui::Event::Text(text.to_owned())]);
        self.settle(feature);
    }

    pub fn tr(&self, context: &'static str) -> String {
        crate::i18n::catalog(self.language).tr(context).to_owned()
    }

    /// The label of a required field.
    pub fn required(&self, context: &'static str) -> String {
        let label = self.tr(context);
        crate::i18n::catalog(self.language).tr_args("shell.field.required", &[("label", &label)])
    }
}

macro_rules! unsupported {
    ($(fn $name:ident($($argument:ty),*) -> $output:ty;)*) => {
        $(
            fn $name(&self, $(_: $argument),*) -> Result<$output> {
                Err(BackendError::Unsupported)
            }
        )*
    };
}

/// Records each write with how it was authorised.
#[derive(Default)]
pub struct Recorder {
    pub writes: RefCell<Vec<(String, Option<Execution>)>>,
}

impl Recorder {
    fn wrote<T>(&self, write: String, execution: Option<Execution>) -> Result<T> {
        self.writes.borrow_mut().push((write, execution));
        Err(BackendError::Conflict)
    }
}

impl Clients for Recorder {
    fn search(&self, _: &str, _: Option<Cursor>) -> Result<Page<(ClientId, String, String)>> {
        Err(BackendError::Unsupported)
    }

    fn name_of(&self, _: ClientId) -> Result<String> {
        Err(BackendError::Unsupported)
    }
}

impl PricingBackend for Recorder {
    unsupported! {
        fn list_service_groups(&CatalogQuery, &PageRequest) -> Page<ServiceGroupView>;
        fn update_service_group(ServiceGroupId, i64, &ServiceGroupPatch) -> ServiceGroupView;
        fn unarchive_service_group(ServiceGroupId, i64) -> ServiceGroupView;
        fn list_services(&ServiceQuery, &PageRequest) -> Page<ServiceView>;
        fn service(ServiceId) -> ServiceView;
        fn update_service(ServiceId, i64, &ServicePatch) -> ServiceView;
        fn archive_service(ServiceId, i64) -> ServiceView;
        fn unarchive_service(ServiceId, i64) -> ServiceView;
        fn list_units(&CatalogQuery, &PageRequest) -> Page<UnitView>;
        fn list_ratios(&CatalogQuery, &PageRequest) -> Page<UnitRatioView>;
        fn list_prices(&PriceQuery, &PageRequest) -> Page<PriceView>;
        fn price(PriceId) -> PriceView;
        fn resolve_price(&PriceKey) -> PriceResolution;
        fn preview_item(&ItemPreview) -> PricingView;
    }

    fn create_service_group(
        &self,
        r: &NewServiceGroup,
        _: Option<&IdempotencyKey>,
    ) -> Result<ServiceGroupView> {
        self.wrote(format!("group {}", r.name), None)
    }

    fn archive_service_group(&self, _: ServiceGroupId, _: i64) -> Result<ServiceGroupView> {
        self.wrote("archive group".to_owned(), None)
    }

    fn create_service(&self, r: &NewService, _: Option<&IdempotencyKey>) -> Result<ServiceView> {
        self.wrote(format!("service {}", r.name), None)
    }

    fn create_unit(
        &self,
        r: &NewUnit,
        _: Option<&IdempotencyKey>,
        ex: Execution,
    ) -> Result<Outcome<UnitView>> {
        self.wrote(format!("unit {}", r.name), Some(ex))
    }

    fn update_unit(
        &self,
        _: UnitId,
        _: i64,
        _: &UnitPatch,
        ex: Execution,
    ) -> Result<Outcome<UnitView>> {
        self.wrote("update unit".to_owned(), Some(ex))
    }

    fn archive_unit(&self, _: UnitId, _: i64, ex: Execution) -> Result<Outcome<UnitView>> {
        self.wrote("archive unit".to_owned(), Some(ex))
    }

    fn unarchive_unit(&self, _: UnitId, _: i64, ex: Execution) -> Result<Outcome<UnitView>> {
        self.wrote("unarchive unit".to_owned(), Some(ex))
    }

    fn create_ratio(
        &self,
        r: &NewUnitRatio,
        _: Option<&IdempotencyKey>,
        ex: Execution,
    ) -> Result<Outcome<UnitRatioView>> {
        self.wrote(format!("ratio {}", r.ratio), Some(ex))
    }

    fn update_ratio(
        &self,
        _: UnitRatioId,
        _: i64,
        _: &UnitRatioPatch,
        ex: Execution,
    ) -> Result<Outcome<UnitRatioView>> {
        self.wrote("update ratio".to_owned(), Some(ex))
    }

    fn archive_ratio(
        &self,
        _: UnitRatioId,
        _: i64,
        ex: Execution,
    ) -> Result<Outcome<UnitRatioView>> {
        self.wrote("archive ratio".to_owned(), Some(ex))
    }

    fn create_price(
        &self,
        r: &NewPrice,
        _: Option<&IdempotencyKey>,
        ex: Execution,
    ) -> Result<Outcome<PriceView>> {
        self.wrote(format!("price {} {}", r.unit_price, r.currency), Some(ex))
    }

    fn update_price(
        &self,
        _: PriceId,
        _: i64,
        p: &PricePatch,
        ex: Execution,
    ) -> Result<Outcome<PriceView>> {
        let price = p.unit_price.clone().unwrap_or_default();
        self.wrote(format!("update price {price}"), Some(ex))
    }

    fn archive_price(&self, _: PriceId, _: i64, ex: Execution) -> Result<Outcome<PriceView>> {
        self.wrote("archive price".to_owned(), Some(ex))
    }

    fn unarchive_price(&self, _: PriceId, _: i64, ex: Execution) -> Result<Outcome<PriceView>> {
        self.wrote("unarchive price".to_owned(), Some(ex))
    }

    fn copy_prices_to_client(
        &self,
        r: &CopyPrices,
        _: Option<&IdempotencyKey>,
        ex: Execution,
    ) -> Result<Outcome<Vec<PriceView>>> {
        self.wrote(format!("copy {}", r.sources.len()), Some(ex))
    }
}
