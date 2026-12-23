//! Geometry audit (spec 5.1.6, FR-46, FR-47, NFR-02, NFR-03, bible C31).
//!
//! Read from one finished frame: the AccessKit tree says what a widget is,
//! egui's widget rectangles where it is, the shapes what text was painted and
//! how it was clipped, and the scroll area states what scrolling can reach.

use std::collections::HashMap;

use eframe::egui::{self, Rect, accesskit, containers::panel::PanelState, epaint};

use crate::acceptance_tests::Window;

/// C02, the status footer.
const FOOTER: f32 = 28.0;
/// C05, the content inset of a page.
const INSET: f32 = 24.0;
/// egui's margin of a plain central panel: startup and overlay screens.
const PLAIN_INSET: f32 = 8.0;
/// C31.
const BAR: f32 = 56.0;
/// Rounding of the layout, for containment.
const SLACK: f32 = 0.5;
/// NFR-02, NFR-03 and the commit bar.
const TOLERANCE: f32 = 1.0;
/// A shorter area is a strip of tabs, not the content of a page.
const PAGE_AREA_HEIGHT: f32 = 48.0;

#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Violation {
    /// Outside its panel, and no scroll area brings it back.
    OutsidePanel { widget: String, rect: Rect },
    /// The scroll areas of the page span less than the panel.
    NotFullWidth { outer: f32, panel: f32 },
    /// Two focusable controls share more than 1pt in both directions.
    Overlap { a: String, b: String, by: f32 },
    /// The region that holds Save is not 56pt at the bottom of the page.
    CommitBar { height: f32, gap_to_bottom: f32 },
    /// The text of a control is elided or cut.
    Truncated { widget: String },
}

/// Where widgets may be on one screen.
pub(super) struct Panels {
    pub regions: Vec<Rect>,
    /// The content rectangle the scroll areas of a page must fill.
    pub content: Option<Rect>,
    /// The module navigation: its labels may be elided (FR-50).
    pub drawer: Option<Rect>,
    /// The accessible name of the Save action of a commit bar.
    pub save: String,
}

pub(super) struct Frame<'a> {
    pub ctx: &'a egui::Context,
    pub tree: &'a accesskit::TreeUpdate,
    pub shapes: &'a [epaint::ClippedShape],
    pub panels: Panels,
}

pub(super) fn audit(window: &Window) -> Vec<Violation> {
    audit_frame(&Frame {
        ctx: &window.ctx,
        tree: window.tree(),
        shapes: &window.shapes,
        panels: panels_of(window),
    })
}

fn panels_of(window: &Window) -> Panels {
    let canvas = Rect::from_min_size(egui::Pos2::ZERO, window.canvas);
    let side = ["modules", "module-rail"]
        .into_iter()
        .find_map(|id| PanelState::load(&window.ctx, egui::Id::new(id)))
        .map(|state| state.rect);
    let save = window.tr("shell.commit.save");
    let Some(side) = side else {
        return Panels {
            regions: vec![canvas],
            content: Some(canvas.shrink(PLAIN_INSET)),
            drawer: None,
            save,
        };
    };
    let foot = canvas.bottom() - FOOTER;
    let central = Rect::from_min_max(
        egui::pos2(side.right(), canvas.top()),
        egui::pos2(canvas.right(), foot),
    );
    let footer = Rect::from_min_max(egui::pos2(canvas.left(), foot), canvas.max);
    Panels {
        regions: vec![side, central, footer],
        content: Some(central.shrink(INSET)),
        drawer: Some(side),
        save,
    }
}

pub(super) fn audit_frame(frame: &Frame<'_>) -> Vec<Violation> {
    let areas = scroll_areas(frame.ctx);
    let items = items(frame);
    let texts = painted_texts(frame.shapes);
    let mut found = Vec::new();
    found.extend(outside(&items, &areas, &frame.panels.regions));
    found.extend(narrow(frame, &areas));
    found.extend(overlaps(&items, &areas));
    found.extend(commit_bar(&items, &texts, &frame.panels));
    found.extend(truncated(&items, &areas, &texts, &frame.panels));
    found
}

/// One drawn widget that the accessibility tree knows.
struct Item {
    name: String,
    role: accesskit::Role,
    rect: Rect,
    /// The part inside its clip.
    shown: Rect,
    control: bool,
    layer: egui::LayerId,
}

impl Item {
    fn said(&self) -> String {
        format!("{:?} {:?}", self.role, self.name)
    }

    fn in_page(&self) -> bool {
        self.layer.order == egui::Order::Background
    }
}

fn widget_rects(ctx: &egui::Context) -> HashMap<u64, egui::WidgetRect> {
    ctx.viewport(|viewport| {
        let widgets = &viewport.prev_pass.widgets;
        widgets
            .layer_ids()
            .flat_map(|layer| widgets.get_layer(layer))
            .map(|widget| (widget.id.value(), *widget))
            .collect()
    })
}

fn name_of(tree: &accesskit::TreeUpdate, node: &accesskit::Node) -> String {
    let text_of = |id: accesskit::NodeId| {
        let (_, node) = tree.nodes.iter().find(|(found, _)| *found == id)?;
        node.label().or_else(|| node.value())
    };
    node.labelled_by()
        .iter()
        .find_map(|&id| text_of(id))
        .or_else(|| node.label())
        .or_else(|| node.value())
        .unwrap_or_default()
        .to_owned()
}

fn items(frame: &Frame<'_>) -> Vec<Item> {
    let rects = widget_rects(frame.ctx);
    let mut items: Vec<Item> = frame
        .tree
        .nodes
        .iter()
        .filter_map(|(id, node)| {
            let widget = rects.get(&id.0)?;
            let control = node.supports_action(accesskit::Action::Focus);
            let item = Item {
                name: name_of(frame.tree, node),
                role: node.role(),
                rect: widget.rect,
                shown: widget.interact_rect,
                control,
                layer: widget.layer_id,
            };
            let labelled = item.role == accesskit::Role::Label && !item.name.is_empty();
            (control || labelled).then_some(item)
        })
        .collect();
    // The tree has no stable order; the report must.
    items.sort_by(|a, b| {
        let key = |item: &Item| (item.rect.top(), item.rect.left());
        key(a)
            .partial_cmp(&key(b))
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| a.name.cmp(&b.name))
    });
    items
}

/// What egui keeps of a scroll area drawn in the last frame.
struct Area {
    view: Rect,
    overflows: [bool; 2],
    bars: [bool; 2],
}

/// The areas of the last pass: each registers its identifier for clash
/// detection and keeps its state under it.
fn scroll_areas(ctx: &egui::Context) -> Vec<Area> {
    let used: Vec<egui::Id> =
        ctx.viewport(|viewport| viewport.prev_pass.used_ids.keys().copied().collect());
    used.into_iter()
        .filter_map(|id| egui::scroll_area::State::load(ctx, id))
        .filter_map(|state| area_of(&format!("{state:?}")))
        .collect()
}

/// The viewport of a state is private; its `Debug` text is the only way to it.
/// The tests of `NotFullWidth` fail if an egui upgrade changes that text.
fn area_of(state: &str) -> Option<Area> {
    let field = |name: &str| state.split_once(name).map(|(_, rest)| rest);
    let flags = |name: &str| {
        let rest = field(name)?.split_once('}')?.0;
        Some([rest.contains("x: true"), rest.contains("y: true")])
    };
    let view = field("interact_rect: Some(")?.split_once(')')?.0;
    let numbers: Vec<f32> = view
        .split(|c: char| !(c.is_ascii_digit() || c == '.' || c == '-'))
        .filter_map(|word| word.parse().ok())
        .collect();
    let [left, top, right, bottom] = numbers[..] else {
        return None;
    };
    Some(Area {
        view: Rect::from_min_max(egui::pos2(left, top), egui::pos2(right, bottom)),
        overflows: flags("content_is_too_large: ")?,
        bars: flags("show_scroll: ")?,
    })
}

fn span(rect: Rect, axis: usize) -> (f32, f32) {
    (rect.min[axis], rect.max[axis])
}

fn within(inner: Rect, outer: Rect, axis: usize, slack: f32) -> bool {
    let ((a, b), (from, to)) = (span(inner, axis), span(outer, axis));
    a >= from - slack && b <= to + slack
}

/// Whether scrolling along `axis` brings the widget into an area: the area
/// overflows that way and is what clips it. The other axis is judged on its
/// own, so a cell past both edges of nested areas needs one area for each.
fn reached(item: &Item, areas: &[Area], axis: usize, margin: f32) -> bool {
    areas.iter().any(|area| {
        area.overflows[axis] && (0..2).all(|each| within(item.shown, area.view, each, margin))
    })
}

/// egui clips a scroll area this far past its viewport.
fn clip_margin(areas: &[Area]) -> f32 {
    if areas.is_empty() { SLACK } else { 3.0 + SLACK }
}

fn outside(items: &[Item], areas: &[Area], regions: &[Rect]) -> Vec<Violation> {
    let margin = clip_margin(areas);
    items
        .iter()
        .filter(|item| item.rect.is_positive())
        .filter(|item| {
            // A dialog or popup floats over the panels, inside their union.
            let all = regions.iter().copied().reduce(Rect::union);
            let holds = |region: &Rect| {
                [0, 1].into_iter().all(|axis| {
                    within(item.rect, *region, axis, SLACK) || reached(item, areas, axis, margin)
                })
            };
            if item.in_page() {
                !regions.iter().any(holds)
            } else {
                !all.iter().any(holds)
            }
        })
        .map(|item| Violation::OutsidePanel {
            widget: item.said(),
            rect: item.rect,
        })
        .collect()
}

fn narrow(frame: &Frame<'_>, areas: &[Area]) -> Option<Violation> {
    let content = frame.panels.content?;
    let bar = frame.ctx.style().spacing.scroll.allocated_width();
    let mut spans = areas
        .iter()
        .filter(|area| area.view.height() >= PAGE_AREA_HEIGHT)
        .filter(|area| content.expand(TOLERANCE).contains(area.view.center()))
        .map(|area| {
            let bar = if area.bars[1] { bar } else { 0.0 };
            (area.view.left(), area.view.right() + bar)
        });
    let first = spans.next()?;
    let (left, right) = spans.fold(first, |all, one| (all.0.min(one.0), all.1.max(one.1)));
    let outer = right - left;
    let short = content.width() - outer > TOLERANCE;
    short.then_some(Violation::NotFullWidth {
        outer,
        panel: content.width(),
    })
}

/// The part of a control the owner sees, without the few points that egui lets
/// show past the viewport of a scroll area.
fn visible(item: &Item, areas: &[Area]) -> Rect {
    let margin = clip_margin(areas);
    areas
        .iter()
        .filter(|area| {
            let scrolled = (0..2)
                .any(|axis| area.overflows[axis] && !within(item.rect, area.view, axis, SLACK));
            scrolled && (0..2).all(|axis| within(item.shown, area.view, axis, margin))
        })
        .fold(item.shown, |shown, area| shown.intersect(area.view))
}

/// A control inside another, such as the checkbox of a row, is one composite.
fn nested(a: Rect, b: Rect) -> bool {
    let holds = |outer: Rect, inner: Rect| {
        outer.expand(SLACK).contains_rect(inner) && outer.area() > inner.area() + TOLERANCE
    };
    holds(a, b) || holds(b, a)
}

fn overlaps(items: &[Item], areas: &[Area]) -> Vec<Violation> {
    let controls: Vec<_> = items
        .iter()
        // The drag area and bars of a scroll area are nameless and hold the
        // controls they scroll.
        .filter(|item| item.control && item.role != accesskit::Role::Unknown)
        .map(|item| (item, visible(item, areas)))
        .filter(|(_, shown)| shown.is_positive())
        .collect();
    let mut found = Vec::new();
    for (at, (first, a)) in controls.iter().enumerate() {
        for (second, b) in &controls[at + 1..] {
            let shared = a.intersect(*b);
            let by = shared.width().min(shared.height());
            if first.layer == second.layer && by > TOLERANCE && !nested(*a, *b) {
                found.push(Violation::Overlap {
                    a: first.said(),
                    b: second.said(),
                    by,
                });
            }
        }
    }
    found
}

/// One text as it was painted.
struct Painted<'a> {
    text: &'a str,
    elided: bool,
    rect: Rect,
    clip: Rect,
}

fn painted_texts(shapes: &[epaint::ClippedShape]) -> Vec<Painted<'_>> {
    fn collect<'a>(shape: &'a epaint::Shape, clip: Rect, found: &mut Vec<Painted<'a>>) {
        match shape {
            epaint::Shape::Text(text) => found.push(Painted {
                text: text.galley.text(),
                elided: text.galley.elided,
                rect: text.visual_bounding_rect(),
                clip,
            }),
            epaint::Shape::Vec(shapes) => {
                for shape in shapes {
                    collect(shape, clip, found);
                }
            }
            _ => {}
        }
    }
    let mut found = Vec::new();
    for clipped in shapes {
        collect(&clipped.shape, clipped.clip_rect, &mut found);
    }
    found
}

/// The C31 bar is what clips its Save action: `form::editor` narrows the clip
/// to the bar. A Save action that no such region holds is reported.
fn commit_bar(items: &[Item], texts: &[Painted<'_>], panels: &Panels) -> Option<Violation> {
    let page = panels.content?;
    let save = items
        .iter()
        .find(|item| item.control && item.in_page() && item.name == panels.save)?;
    let label = texts
        .iter()
        .find(|text| text.text == panels.save && save.rect.contains(text.rect.center()))?;
    let height = label.clip.height();
    let gap_to_bottom = page.bottom() - label.clip.bottom();
    let wrong = (height - BAR).abs() > TOLERANCE || gap_to_bottom.abs() > TOLERANCE;
    wrong.then_some(Violation::CommitBar {
        height,
        gap_to_bottom,
    })
}

/// The smallest widget that the text was painted on.
fn owner<'a>(items: &'a [Item], text: &Painted<'_>) -> Option<&'a Item> {
    items
        .iter()
        .filter(|item| item.rect.contains(text.rect.center()))
        .min_by(|a, b| a.rect.area().total_cmp(&b.rect.area()))
}

fn is_cut(item: &Item, areas: &[Area], text: &Painted<'_>) -> bool {
    let spills = text.rect.width() > item.rect.width() + TOLERANCE
        || text.rect.height() > item.rect.height() + TOLERANCE;
    let clipped = (0..2).any(|axis| {
        !within(text.rect, text.clip, axis, TOLERANCE)
            && !reached(item, areas, axis, clip_margin(areas))
    });
    text.elided || spills || clipped
}

/// A label that elides (a grid cell, a title) declares it and keeps its full
/// text for the screen reader; a text field scrolls its text. Neither is a cut
/// control, nor is an elided grid title or drawer label with its full
/// accessible name (EC-33, FR-50).
fn truncated(
    items: &[Item],
    areas: &[Area],
    texts: &[Painted<'_>],
    panels: &Panels,
) -> Vec<Violation> {
    use accesskit::Role;
    texts
        .iter()
        .filter_map(|text| {
            let item = owner(items, text)?;
            let exempt_role = matches!(
                item.role,
                Role::Label | Role::TextInput | Role::MultilineTextInput
            );
            let in_drawer = panels
                .drawer
                .is_some_and(|drawer| drawer.contains(item.rect.center()));
            // Grid column titles may elide too (EC-33).
            let title = item.role == Role::ColumnHeader;
            let named = (in_drawer || title) && item.name.contains(text.text);
            let cut = item.control && !exempt_role && is_cut(item, areas, text);
            (cut && !(text.elided && named)).then(|| Violation::Truncated {
                widget: format!("{:?} {:?}", item.role, text.text),
            })
        })
        .collect()
}
