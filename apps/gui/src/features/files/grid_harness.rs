//! A headless wide window over one list, as the shell draws it, for the grid
//! tests of this module and of the proposals: nodes with their state, and the
//! rects of the rows, which have no accessible bounds of their own.

use eframe::egui::{self, accesskit};
use wl_backend_api::Language;

use crate::features::{Context, Feature, PageLayout};
use crate::widgets::scroll;
use crate::worker::{Command, Tags};

pub struct Window {
    ctx: egui::Context,
    tags: Tags,
    pub commands: Vec<Command>,
}

pub struct Frame {
    focus: accesskit::NodeId,
    nodes: Vec<(accesskit::NodeId, accesskit::Node)>,
    pub painted: Vec<String>,
}

fn name_of(node: &accesskit::Node) -> &str {
    node.label().or_else(|| node.value()).unwrap_or_default()
}

impl Frame {
    pub fn shows(&self, text: &str) -> bool {
        let named = self
            .nodes
            .iter()
            .any(|(_, node)| name_of(node).contains(text));
        named || self.painted.iter().any(|found| found.contains(text))
    }

    pub fn find(&self, role: accesskit::Role, name: &str) -> Option<&accesskit::Node> {
        let found = self
            .nodes
            .iter()
            .find(|(_, node)| node.role() == role && name_of(node) == name);
        found.map(|(_, node)| node)
    }

    /// The row whose accessible name holds `cell`.
    pub fn row(&self, cell: &str) -> Option<&accesskit::Node> {
        let found = self.nodes.iter().find(|(_, node)| {
            node.role() == accesskit::Role::Row
                && name_of(node).split(", ").any(|part| part == cell)
        });
        found.map(|(_, node)| node)
    }

    pub fn has_grid(&self) -> bool {
        self.nodes
            .iter()
            .any(|(_, node)| node.role() == accesskit::Role::Grid)
    }

    pub fn grid_focused(&self) -> bool {
        self.nodes
            .iter()
            .any(|(id, node)| *id == self.focus && node.role() == accesskit::Role::Grid)
    }

    pub fn names(&self) -> impl Iterator<Item = &str> {
        self.nodes.iter().map(|(_, node)| name_of(node))
    }
}

fn painted(shape: &egui::Shape, texts: &mut Vec<String>) {
    match shape {
        egui::Shape::Text(text) => texts.push(text.galley.text().to_owned()),
        egui::Shape::Vec(inner) => inner.iter().for_each(|shape| painted(shape, texts)),
        _ => {}
    }
}

fn key_event(key: egui::Key) -> egui::Event {
    egui::Event::Key {
        key,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: egui::Modifiers::NONE,
    }
}

impl Window {
    pub fn wide() -> Self {
        let ctx = egui::Context::default();
        ctx.enable_accesskit();
        Self {
            ctx,
            tags: Tags::default(),
            commands: Vec::new(),
        }
    }

    pub fn frame(&mut self, model: &mut impl Feature, events: Vec<egui::Event>) -> Frame {
        let size = egui::vec2(1440.0, 900.0);
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, size)),
            events,
            ..Default::default()
        };
        let (tags, commands) = (&mut self.tags, &mut self.commands);
        let output = self.ctx.run(input, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                let mut cx = Context::new(Language::En, tags, commands);
                if model.page_layout() == PageLayout::ShellScroll {
                    let area = egui::ScrollArea::vertical();
                    scroll::show(ui, area, |ui| model.show(ui, &mut cx));
                } else {
                    model.show(ui, &mut cx);
                }
            });
        });
        let update = output.platform_output.accesskit_update.expect("a tree");
        let mut texts = Vec::new();
        output
            .shapes
            .iter()
            .for_each(|clipped| painted(&clipped.shape, &mut texts));
        Frame {
            focus: update.focus,
            nodes: update.nodes,
            painted: texts,
        }
    }

    /// Lets scrolling and focus settle.
    pub fn settle(&mut self, model: &mut impl Feature) -> Frame {
        for _ in 0..30 {
            self.frame(model, Vec::new());
        }
        self.frame(model, Vec::new())
    }

    pub fn key(&mut self, model: &mut impl Feature, key: egui::Key) -> Frame {
        self.frame(model, vec![key_event(key)]);
        self.settle(model)
    }

    pub fn tab_to_grid(&mut self, model: &mut impl Feature) {
        for _ in 0..60 {
            if self.key(model, egui::Key::Tab).grid_focused() {
                return;
            }
        }
        panic!("Tab never reaches the grid");
    }

    /// Where a drawn widget is.
    pub fn rect(&mut self, model: &mut impl Feature, id: egui::Id) -> Option<egui::Rect> {
        self.settle(model);
        self.ctx.read_response(id).map(|response| response.rect)
    }

    pub fn click_at(&mut self, model: &mut impl Feature, at: egui::Pos2, times: usize) -> Frame {
        let button = |pressed| egui::Event::PointerButton {
            pos: at,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        for _ in 0..times {
            let events = vec![egui::Event::PointerMoved(at), button(true), button(false)];
            self.frame(model, events);
        }
        self.settle(model)
    }

    pub fn click(&mut self, model: &mut impl Feature, id: egui::Id, times: usize) -> Frame {
        let rect = self.rect(model, id).expect("the widget is drawn");
        self.click_at(model, rect.center(), times)
    }

    /// Clicks the button with this name.
    pub fn press(&mut self, model: &mut impl Feature, name: &str) -> Frame {
        let shown = self.settle(model);
        let button = shown.find(accesskit::Role::Button, name);
        let bounds = button.and_then(accesskit::Node::bounds).expect("a button");
        let x = ((bounds.x0 + bounds.x1) / 2.0) as f32;
        let y = ((bounds.y0 + bounds.y1) / 2.0) as f32;
        self.click_at(model, egui::pos2(x, y), 1)
    }
}
