//! Scroll areas for keyboard use. egui makes a dragged content area and every
//! scroll bar a focus stop with no name, and does not bring the focused control
//! into view. Here the keyboard passes over the areas and scrolling follows the
//! focus; the wheel and the bars stay for the pointer.
// <!-- CANON GAP: the canon does not say how a scroll area takes the keyboard.
// Dragging the content to scroll (touch) is given up, as its area cannot be
// named; scroll bars are not focus stops. -->

use eframe::egui::{self, accesskit, scroll_area::ScrollSource};

use super::metrics::FIELD_GAP;

/// No content dragging: its area would be a nameless focus stop.
pub const SOURCE: ScrollSource = ScrollSource {
    scroll_bar: true,
    drag: false,
    mouse_wheel: true,
};

/// The bars of every area drawn so far and the way Tab was last going.
#[derive(Clone, Default)]
struct Bars {
    ids: std::collections::HashSet<egui::Id>,
    backwards: bool,
}

/// The focus that an area has already been scrolled to.
#[derive(Clone, Copy)]
struct Followed(egui::Id);

/// A scroll area whose content the focus brings into view.
pub fn show<R>(
    ui: &mut egui::Ui,
    area: egui::ScrollArea,
    add: impl FnOnce(&mut egui::Ui) -> R,
) -> R {
    let shown = area.scroll_source(SOURCE).show(ui, |ui| {
        let inner = add(ui);
        follow_focus(ui);
        inner
    });
    unfocusable(ui, shown.id);
    shown.inner
}

/// The one vertical scroll owner of a page (`PageLayout::ShellScroll`): it
/// fills the whole content width and height, whatever the page holds (canon
/// 3.1), so a short page never shrinks to its widest line.
pub fn page<R>(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
    show(
        ui,
        egui::ScrollArea::vertical().auto_shrink([false, false]),
        add,
    )
}

/// Scrolls to a newly focused control of this content. Only the innermost area
/// does, so it runs once for each change of focus and never fights the wheel.
fn follow_focus(ui: &egui::Ui) {
    let ctx = ui.ctx();
    let Some(focused) = ctx.memory(|memory| memory.focused()) else {
        return;
    };
    let followed = ctx.data(|data| data.get_temp::<Followed>(key()));
    if followed.is_some_and(|Followed(id)| id == focused) {
        return;
    }
    let Some(response) = ctx.read_response(focused) else {
        return;
    };
    if response.layer_id != ui.layer_id() || !ui.min_rect().contains_rect(response.rect) {
        return;
    }
    // With room around it: the edge of an area clips a few points inside.
    ui.scroll_to_rect(response.rect.expand(FIELD_GAP), None);
    ctx.data_mut(|data| data.insert_temp(key(), Followed(focused)));
    ctx.request_repaint();
}

fn key() -> egui::Id {
    egui::Id::new("scroll-bars")
}

/// Takes the bars of the area with this output identifier out of the keyboard
/// and the accessibility tree. Called after the area is shown.
pub fn unfocusable(ui: &egui::Ui, area: egui::Id) {
    let ctx = ui.ctx();
    for bar in [area.with(0), area.with(1)] {
        if ctx.read_response(bar).is_none() {
            continue;
        }
        ctx.accesskit_node_builder(bar, |node| {
            node.set_role(accesskit::Role::ScrollBar);
            node.remove_action(accesskit::Action::Focus);
        });
        ctx.data_mut(|data| data.get_temp_mut_or_default::<Bars>(key()).ids.insert(bar));
    }
}

/// Moves a focus that Tab left on a bar to the next control. Called once a
/// frame, before anything is drawn.
pub fn pass_over(ctx: &egui::Context) {
    let pressed = ctx.input(|input| {
        input
            .key_pressed(egui::Key::Tab)
            .then_some(input.modifiers.shift)
    });
    let focused = ctx.memory(|memory| memory.focused());
    let bars = ctx.data_mut(|data| {
        let bars = data.get_temp_mut_or_default::<Bars>(key());
        bars.backwards = pressed.unwrap_or(bars.backwards);
        bars.clone()
    });
    if pressed.is_none() && focused.is_some_and(|id| bars.ids.contains(&id)) {
        let direction = if bars.backwards {
            egui::FocusDirection::Previous
        } else {
            egui::FocusDirection::Next
        };
        ctx.memory_mut(|memory| memory.move_focus(direction));
        ctx.request_repaint();
    }
}
