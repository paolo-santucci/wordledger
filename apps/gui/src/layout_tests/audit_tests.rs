//! Each violation on a synthetic ui, and the fixtures that must pass.

use eframe::egui::{self, Rect, pos2, vec2};

use super::audit::{Frame, Panels, Violation, audit_frame};

const SAVE: &str = "Save";

fn screen() -> Rect {
    Rect::from_min_size(egui::Pos2::ZERO, vec2(900.0, 640.0))
}

fn panel() -> Rect {
    Rect::from_min_size(egui::Pos2::ZERO, vec2(400.0, 300.0))
}

/// Draws `add` in the panel and audits the third frame.
fn found(mut add: impl FnMut(&mut egui::Ui)) -> Vec<Violation> {
    let ctx = egui::Context::default();
    ctx.enable_accesskit();
    let mut last = None;
    for _ in 0..3 {
        let input = egui::RawInput {
            screen_rect: Some(screen()),
            ..Default::default()
        };
        last = Some(ctx.run(input, |ctx| {
            egui::CentralPanel::default()
                .frame(egui::Frame::NONE)
                .show(ctx, |ui| {
                    ui.scope_builder(egui::UiBuilder::new().max_rect(panel()), |ui| add(ui));
                });
        }));
    }
    let output = last.expect("a frame");
    let tree = output.platform_output.accesskit_update.expect("a tree");
    let panels = Panels {
        regions: vec![panel()],
        content: Some(panel()),
        drawer: None,
        save: SAVE.to_owned(),
    };
    audit_frame(&Frame {
        ctx: &ctx,
        tree: &tree,
        shapes: &output.shapes,
        panels,
    })
}

fn button_at(ui: &mut egui::Ui, x: f32, y: f32, text: &str) {
    let rect = Rect::from_min_size(pos2(x, y), vec2(100.0, 30.0));
    ui.put(rect, egui::Button::new(text));
}

#[test]
fn a_button_outside_the_panel_and_any_scroll_area_is_found() {
    let found = found(|ui| button_at(ui, 500.0, 10.0, "Lost"));

    assert!(
        matches!(&found[..], [Violation::OutsidePanel { widget, .. }] if widget.contains("Lost")),
        "{found:?}"
    );
}

/// A table wider than its page, below the fold: each axis has its own area.
#[test]
fn a_cell_past_both_edges_of_nested_scroll_areas_is_reached() {
    let found = found(|ui| {
        egui::ScrollArea::vertical()
            .auto_shrink(false)
            .show(ui, |ui| {
                ui.add_space(400.0);
                egui::ScrollArea::horizontal().show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.add_space(600.0);
                        ui.label("Far cell");
                    });
                });
            });
    });

    assert_eq!(found, []);
}

#[test]
fn a_button_below_the_fold_of_a_scroll_area_is_reached() {
    let found = found(|ui| {
        egui::ScrollArea::vertical()
            .auto_shrink(false)
            .show(ui, |ui| {
                for row in 0..30 {
                    let _ = ui.button(format!("Row {row}"));
                }
            });
    });

    assert_eq!(found, []);
}

fn area_narrower_by(points: f32) -> Vec<Violation> {
    found(|ui| {
        egui::ScrollArea::vertical()
            .max_width(panel().width() - points)
            .auto_shrink(false)
            .show(ui, |ui| {
                let _ = ui.button("Inside");
            });
    })
}

#[test]
fn a_scroll_area_1_1_points_narrower_than_the_panel_is_found() {
    let found = area_narrower_by(1.1);

    assert!(
        matches!(found[..], [Violation::NotFullWidth { panel, .. }] if panel == 400.0),
        "{found:?}"
    );
}

#[test]
fn a_scroll_area_0_9_points_narrower_than_the_panel_passes() {
    assert_eq!(area_narrower_by(0.9), []);
}

fn overlapping_by(points: f32) -> Vec<Violation> {
    found(|ui| {
        button_at(ui, 10.0, 10.0, "First");
        button_at(ui, 110.0 - points, 10.0, "Second");
    })
}

#[test]
fn controls_overlapping_by_1_5_points_are_found() {
    let found = overlapping_by(1.5);

    assert!(
        matches!(found[..], [Violation::Overlap { by, .. }] if (by - 1.5).abs() < 0.01),
        "{found:?}"
    );
}

#[test]
fn controls_overlapping_by_half_a_point_pass() {
    assert_eq!(overlapping_by(0.5), []);
}

fn bar(height: f32, above_bottom: f32) -> Vec<Violation> {
    found(|ui| {
        let bottom = panel().bottom() - above_bottom;
        let rect = Rect::from_min_max(pos2(0.0, bottom - height), pos2(400.0, bottom));
        ui.scope_builder(egui::UiBuilder::new().max_rect(rect), |ui| {
            ui.set_clip_rect(rect);
            let _ = ui.button(SAVE);
        });
    })
}

#[test]
fn a_commit_bar_of_48_points_is_found() {
    let found = bar(48.0, 0.0);

    assert!(
        matches!(found[..], [Violation::CommitBar { height, .. }] if (height - 48.0).abs() < 0.5),
        "{found:?}"
    );
}

#[test]
fn a_commit_bar_20_points_above_the_bottom_is_found() {
    let found = bar(56.0, 20.0);

    assert!(
        matches!(found[..], [Violation::CommitBar { gap_to_bottom, .. }]
            if (gap_to_bottom - 20.0).abs() < 0.5),
        "{found:?}"
    );
}

#[test]
fn a_commit_bar_of_56_points_at_the_bottom_passes() {
    assert_eq!(bar(56.0, 0.0), []);
}

const LONG: &str = "A label far longer than forty points";

#[test]
fn an_elided_button_label_is_found() {
    let found = found(|ui| {
        ui.add_sized(vec2(60.0, 20.0), egui::Button::new(LONG).truncate());
    });

    assert!(
        matches!(&found[..], [Violation::Truncated { widget }] if widget.contains(LONG)),
        "{found:?}"
    );
}

#[test]
fn a_button_label_cut_by_its_clip_is_found() {
    let found = found(|ui| {
        let cut = Rect::from_min_size(pos2(0.0, 0.0), vec2(40.0, 30.0));
        ui.scope_builder(egui::UiBuilder::new().max_rect(panel()), |ui| {
            ui.set_clip_rect(cut);
            let _ = ui.button(LONG);
        });
    });

    assert!(
        matches!(&found[..], [Violation::Truncated { widget }] if widget.contains(LONG)),
        "{found:?}"
    );
}

#[test]
fn an_elided_grid_title_with_its_full_name_is_excepted() {
    let found = found(|ui| {
        let title = ui.add_sized(vec2(60.0, 20.0), egui::Button::new(LONG).truncate());
        ui.ctx().accesskit_node_builder(title.id, |node| {
            node.set_role(egui::accesskit::Role::ColumnHeader);
        });
    });

    assert_eq!(found, []);
}

#[test]
fn a_clean_ui_has_no_violation() {
    let found = found(|ui| {
        let _ = ui.button("One");
        let _ = ui.button("Two");
        ui.label("A note");
    });

    assert_eq!(found, []);
}

#[test]
fn a_grid_cell_that_declares_truncation_is_excepted() {
    let found = found(|ui| {
        let (rect, response) = ui.allocate_exact_size(vec2(300.0, 30.0), egui::Sense::click());
        let name = format!("{LONG}, Aster");
        response.widget_info(|| {
            egui::WidgetInfo::selected(egui::WidgetType::SelectableLabel, true, false, &name)
        });
        let cell = Rect::from_min_size(rect.min, vec2(60.0, 30.0));
        ui.scope_builder(egui::UiBuilder::new().max_rect(cell), |ui| {
            ui.add(egui::Label::new(LONG).truncate().selectable(false));
        });
    });

    assert_eq!(found, []);
}
