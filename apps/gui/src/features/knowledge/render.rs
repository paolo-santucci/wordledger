//! The rendered article (C69): the typed blocks of the backend drawn as text.
//! Raw HTML is already text in the blocks and is shown as it is. A link shows
//! its target beside its words and is never a control: nothing here opens a
//! URL, a file or a program.

use eframe::egui;
use wl_backend_api::{ArticleBlock, Inline};

const INDENT: f32 = 20.0;

pub fn show(ui: &mut egui::Ui, blocks: &[ArticleBlock]) {
    for block in blocks {
        match block {
            ArticleBlock::Heading { level, text } => heading(ui, *level, text),
            ArticleBlock::Paragraph(inlines) => inline_row(ui, inlines),
            ArticleBlock::List { ordered, items } => list(ui, *ordered, items),
            ArticleBlock::Code { text } => {
                ui.label(egui::RichText::new(text).monospace());
            }
            ArticleBlock::Quote(inlines) => quote(ui, inlines),
            ArticleBlock::Rule => {
                ui.separator();
            }
        }
        ui.add_space(6.0);
    }
}

fn heading(ui: &mut egui::Ui, level: u8, text: &str) {
    let size = match level {
        0 | 1 => 26.0,
        2 => 22.0,
        3 => 19.0,
        _ => 16.0,
    };
    ui.label(egui::RichText::new(text).size(size).strong());
}

fn list(ui: &mut egui::Ui, ordered: bool, items: &[Vec<Inline>]) {
    for (index, item) in items.iter().enumerate() {
        ui.horizontal_wrapped(|ui| {
            ui.add_space(INDENT);
            let mark = if ordered {
                format!("{}.", index + 1)
            } else {
                "•".to_owned()
            };
            ui.label(mark);
            inlines(ui, item);
        });
    }
}

fn quote(ui: &mut egui::Ui, content: &[Inline]) {
    let stroke = ui.visuals().widgets.noninteractive.fg_stroke;
    egui::Frame::new()
        .inner_margin(egui::Margin {
            left: 12,
            ..egui::Margin::ZERO
        })
        .show(ui, |ui| {
            let top = ui.cursor().min;
            inline_row(ui, content);
            let bottom = ui.min_rect().max.y;
            let x = top.x - 6.0;
            ui.painter()
                .line_segment([egui::pos2(x, top.y), egui::pos2(x, bottom)], stroke);
        });
}

fn inline_row(ui: &mut egui::Ui, content: &[Inline]) {
    ui.horizontal_wrapped(|ui| inlines(ui, content));
}

fn inlines(ui: &mut egui::Ui, content: &[Inline]) {
    for inline in content {
        match inline {
            Inline::Text(text) => {
                ui.label(text);
            }
            Inline::Strong(text) => {
                ui.label(egui::RichText::new(text).strong());
            }
            Inline::Emphasis(text) => {
                ui.label(egui::RichText::new(text).italics());
            }
            Inline::Code(text) => {
                ui.label(egui::RichText::new(text).monospace());
            }
            Inline::Link { text, target } => link(ui, text, target),
        }
    }
}

/// The words underlined, the target after them as text. Neither senses a click.
fn link(ui: &mut egui::Ui, text: &str, target: &str) {
    let color = ui.visuals().hyperlink_color;
    ui.label(egui::RichText::new(text).color(color).underline());
    ui.label(egui::RichText::new(format!("({target})")).monospace());
}
