//! A headless window over one feature: keyboard driving by accessible name, and
//! a recording double of the pricing calls.

use std::cell::RefCell;

use eframe::egui::{self, accesskit};
use wl_backend_api::*;

use crate::features::{Context, Feature, PageLayout};
use crate::shell::Leave;
use crate::worker::{Command, Tags};

use super::worker::Clients;

pub struct Screen {
    ctx: egui::Context,
    /// The size of the window.
    size: egui::Vec2,
    /// Draws the page as the shell does: in its scroll area unless it scrolls itself.
    windowed: bool,
    pub tags: Tags,
    pub commands: Vec<Command>,
    pub language: Language,
    pub left: Option<Leave>,
}

/// What one frame showed.
pub struct Frame {
    /// The accessible name of the focused control.
    pub focused: String,
    /// The name of the cursor row, while a grid has the focus; empty without
    /// a cursor.
    pub row: Option<String>,
    /// The names of the grid rows in the tree.
    pub rows: Vec<String>,
    /// Where the focused control is.
    pub focus: Option<egui::Rect>,
    /// Every name and text of the tree.
    pub texts: Vec<String>,
    /// The name, role and place of every node that has one.
    pub places: Vec<(String, accesskit::Role, egui::Rect)>,
    /// The names of the nodes that are checked or selected.
    pub checked: Vec<String>,
    /// Every text that was painted.
    pub painted: Vec<String>,
}

impl Frame {
    pub fn shows(&self, text: &str) -> bool {
        self.texts.iter().any(|found| found.contains(text))
    }

    /// Where the button with this name is.
    pub fn button(&self, name: &str) -> Option<egui::Rect> {
        let found = self
            .places
            .iter()
            .find(|(found, role, _)| found == name && *role == accesskit::Role::Button);
        found.map(|(_, _, rect)| *rect)
    }
}

fn painted(shapes: &[egui::epaint::ClippedShape]) -> Vec<String> {
    fn walk(shape: &egui::Shape, texts: &mut Vec<String>) {
        match shape {
            egui::Shape::Text(text) => texts.push(text.galley.text().to_owned()),
            egui::Shape::Vec(inner) => inner.iter().for_each(|shape| walk(shape, texts)),
            _ => {}
        }
    }
    let mut texts = Vec::new();
    shapes
        .iter()
        .for_each(|clipped| walk(&clipped.shape, &mut texts));
    texts
}

fn place(node: &accesskit::Node) -> Option<egui::Rect> {
    let bounds = node.bounds()?;
    let (min, max) = ((bounds.x0, bounds.y0), (bounds.x1, bounds.y1));
    let point = |(x, y): (f64, f64)| egui::pos2(x as f32, y as f32);
    Some(egui::Rect::from_min_max(point(min), point(max)))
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
            size: egui::vec2(900.0, 4000.0),
            windowed: false,
            tags: Tags::default(),
            commands: Vec::new(),
            language,
            left: None,
        }
    }

    /// A window of this size in which the page is drawn as the shell does.
    pub fn windowed(language: Language, width: f32, height: f32) -> Self {
        Self {
            size: egui::vec2(width, height),
            windowed: true,
            ..Self::new(language)
        }
    }

    pub fn frame(&mut self, feature: &mut impl Feature, events: Vec<egui::Event>) -> Frame {
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, self.size)),
            events,
            ..Default::default()
        };
        let (language, tags, commands) = (self.language, &mut self.tags, &mut self.commands);
        let mut left = None;
        let windowed = self.windowed;
        let output = self.ctx.run(input, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                let mut cx = Context::new(language, tags, commands);
                if windowed && feature.page_layout() == PageLayout::ShellScroll {
                    let area = egui::ScrollArea::vertical();
                    crate::widgets::scroll::show(ui, area, |ui| feature.show(ui, &mut cx));
                } else {
                    feature.show(ui, &mut cx);
                }
                left = cx.requested();
            });
        });
        self.left = left.or(self.left);
        let update = output.platform_output.accesskit_update.expect("a tree");
        let focused = update.nodes.iter().find(|(id, _)| *id == update.focus);
        let named = |(_, node): &(accesskit::NodeId, accesskit::Node)| name_of(&update, node);
        let grid = focused.filter(|(_, node)| node.role() == accesskit::Role::Grid);
        let row = grid.map(|(_, node)| {
            let cursor = node.active_descendant();
            let found = update.nodes.iter().find(|(id, _)| Some(*id) == cursor);
            found.map_or_else(String::new, &named)
        });
        Frame {
            focused: focused.map_or_else(String::new, &named),
            row,
            rows: (update.nodes.iter())
                .filter(|(_, node)| node.role() == accesskit::Role::Row)
                .map(named)
                .collect(),
            focus: focused.and_then(|(_, node)| place(node)),
            places: (update.nodes.iter())
                .filter_map(|found| Some((named(found), found.1.role(), place(&found.1)?)))
                .collect(),
            checked: (update.nodes.iter())
                .filter(|(_, node)| node.toggled() == Some(accesskit::Toggled::True))
                .map(named)
                .collect(),
            painted: painted(&output.shapes),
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

    /// With a grid in focus, moves its cursor to the row that has this cell.
    fn cursor_to(&mut self, feature: &mut impl Feature, name: &str) -> bool {
        let found = |row: &String| row.split(", ").any(|part| part == name);
        let mut last = String::new();
        let mut row = self.key(feature, egui::Key::Home).row.unwrap_or_default();
        while row != last {
            if found(&row) {
                return true;
            }
            last = row;
            let next = self.key(feature, egui::Key::ArrowDown);
            row = next.row.unwrap_or_default();
        }
        false
    }

    /// Moves the focus by Tab alone to the control with this name; a row of a
    /// grid, which is one stop, by the arrows from there.
    pub fn tab_to(&mut self, feature: &mut impl Feature, name: &str) {
        let mut frame = self.settle(feature);
        let mut seen = Vec::new();
        for _ in 0..80 {
            // The cursor moves only for a row the grid shows, so that passing
            // by a grid leaves it as it was.
            let mut rows = frame.rows.iter();
            let listed = rows.any(|row| row.split(", ").any(|part| part == name));
            let on_row = listed && frame.row.is_some() && self.cursor_to(feature, name);
            // A control of a row is named with what it acts on.
            if on_row || frame.focused.split(", ").any(|part| part == name) {
                return;
            }
            seen.push(frame.focused);
            frame = self.key(feature, egui::Key::Tab);
        }
        panic!("Tab never reaches {name:?}: {seen:?}");
    }

    /// Scrolls the page by the wheel, `delta` points (negative: towards the end).
    pub fn wheel(&mut self, feature: &mut impl Feature, delta: f32) -> Frame {
        let over = egui::pos2(self.size.x / 2.0, self.size.y / 3.0);
        let wheel = egui::Event::MouseWheel {
            unit: egui::MouseWheelUnit::Point,
            delta: egui::vec2(0.0, delta),
            modifiers: egui::Modifiers::default(),
        };
        self.frame(feature, vec![egui::Event::PointerMoved(over), wheel]);
        self.settle(feature)
    }

    /// The control names that Tab visits from here, up to the first repeat,
    /// each with where the control was.
    pub fn tab_cycle(&mut self, feature: &mut impl Feature) -> Vec<(String, Option<egui::Rect>)> {
        let mut seen: Vec<(String, Option<egui::Rect>)> = Vec::new();
        for _ in 0..300 {
            let frame = self.key(feature, egui::Key::Tab);
            if seen.iter().any(|(name, _)| *name == frame.focused) {
                return seen;
            }
            seen.push((frame.focused, frame.focus));
        }
        panic!("Tab never comes back: {seen:?}");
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

/// How far a focus outline reaches beyond its control.
const OUTLINE: f32 = 3.0;

/// FR-17 and FR-18 for an editor that is open in a window made by
/// `Screen::windowed`: the commit actions stay inside the window at the top, in
/// the middle and at the end of the body, Tab visits the fields, then `action`,
/// then Cancel, and the last field with its outline is above the bar.
pub fn assert_fixed_bar(screen: &mut Screen, feature: &mut impl Feature, action: &str) {
    assert_eq!(feature.page_layout(), PageLayout::OwnScroll, "while open");
    let cancel = screen.tr("shell.commit.cancel");
    let window = egui::Rect::from_min_size(egui::Pos2::ZERO, screen.size);
    let mut bar = None;
    for delta in [0.0, -250.0, -100_000.0] {
        let frame = screen.wheel(feature, delta);
        let save = frame.button(action).unwrap_or_else(|| panic!("{action}"));
        let stop = frame.button(&cancel).expect("Cancel");
        assert!(window.contains_rect(save), "{action} at {delta}: {save:?}");
        assert!(window.contains_rect(stop), "Cancel at {delta}: {stop:?}");
        assert!(save.right() <= stop.left(), "Cancel is rightmost");
        assert_eq!(*bar.get_or_insert(save), save, "the bar stays at {delta}");
    }
    let bar = bar.expect("a bar");
    let mut cycle = screen.tab_cycle(feature);
    // Tab goes round: start after Cancel, with the first control of the form.
    let at = cycle.iter().position(|(name, _)| *name == cancel);
    cycle.rotate_left(at.expect("Tab reaches Cancel") + 1);
    let names: Vec<_> = cycle.iter().map(|(name, _)| name.as_str()).collect();
    let [.., last_save, last] = names[..] else {
        panic!("{names:?}");
    };
    assert_eq!((last_save, last), (action, cancel.as_str()), "{names:?}");
    // The body comes before the bar in the reading order of the tree too.
    let (field, place) = &cycle[cycle.len() - 3];
    let texts = screen.settle(feature).texts;
    let at = |name: &str| texts.iter().position(|text| text == name);
    assert!(at(field) < at(action), "{field} before {action}: {texts:?}");
    let field = place.expect("the last field has a place");
    assert!(
        field.bottom() + OUTLINE <= bar.top(),
        "{field:?} above {bar:?}"
    );
}
