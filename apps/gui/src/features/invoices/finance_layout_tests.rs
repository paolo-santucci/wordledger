//! Layout of the finance pages (canon plan TASK-35, FR-43, FR-46, FR-47,
//! NFR-02, NFR-03): invoices, credit notes and payments, their record views and
//! review stages, at both window sizes, in both languages and at scale 2.0.

use wl_backend_api::Language;

use crate::acceptance_tests::{Window, written};
use crate::layout_tests::{Size, run_scene};
use crate::shell::Route;

const LANGUAGES: [Language; 2] = [Language::It, Language::En];

/// The scenes of the harness that belong to the finance modules.
const SCENES: [(Route, &str); 9] = [
    (Route::Invoices, "invoices"),
    (Route::Invoices, "invoice record"),
    (Route::Invoices, "new invoice"),
    (Route::CreditNotes, "credit notes"),
    (Route::CreditNotes, "credit note record"),
    (Route::CreditNotes, "new credit note"),
    (Route::Payments, "payments"),
    (Route::Payments, "payment record"),
    (Route::Payments, "new payment"),
];

#[test]
fn every_finance_scene_has_no_violation_at_both_sizes_in_both_languages() {
    for size in [Size::Min, Size::Wide] {
        for language in LANGUAGES {
            for (route, scene) in SCENES {
                let found = run_scene(route, scene, size, language);
                assert!(found.is_empty(), "{scene} {size:?} {language:?}: {found:?}");
            }
        }
    }
}

/// What leaves the window or cannot be reached, at the stage just drawn.
fn problems(window: &mut Window, stage: &str, into: &mut Vec<String>) {
    let mut found = window.outside(false);
    // The reading order of the shell chrome at the wide size is not a page matter.
    found.extend(
        window
            .walk(false)
            .into_iter()
            .filter(|p| !p.starts_with("Tab goes back")),
    );
    let at = format!(
        "{stage} {:?} x{} {:?}",
        window.canvas, window.scale, window.language
    );
    into.extend(found.into_iter().map(|problem| format!("{at}: {problem}")));
}

/// Through the module menu of the narrow window, straight to the module of the wide one.
fn go(window: &mut Window, route: Route) {
    if window.canvas == Size::Wide.dims() {
        window.show(route);
    } else {
        window.go(route);
    }
}

/// Draft, review and issue an invoice, record its payment, then credit it:
/// the form, record and review stages of the three modules.
fn flow(window: &mut Window, into: &mut Vec<String>) {
    let total = written(window.language, "1000.00");
    let client = format!("Aster · {}", window.world.finance.client_code);
    go(window, Route::Invoices);
    window.press("invoices.new");
    window.press("invoices.client.choose");
    window.press_named(&client);
    window.press_named(&format!("JB-3 · {total}"));
    problems(window, "invoice form", into);
    window.press("shell.commit.save");
    problems(window, "invoice draft", into);
    window.press("invoices.review");
    window.press("invoices.review.plan");
    problems(window, "invoice review", into);
    window.press("invoices.issue");
    problems(window, "invoice issued with its action row", into);

    go(window, Route::Payments);
    window.press("payments.record");
    window.press("payments.client.choose");
    window.press_named(&client);
    problems(window, "payment form", into);
    let name = window.required("payments.field.currency");
    window.enter(&name, "EUR");
    let name = window.required("payments.field.amount");
    window.enter(&name, "1000");
    window.press("payments.allocation.add");
    window.press_named(&format!("2026-0001 · {total}"));
    let name = window.required("payments.field.allocation_amount");
    window.enter(&name, "1000");
    problems(window, "payment allocation", into);
    window.press("payments.review");
    problems(window, "payment review", into);
    window.press("payments.record.confirm");
    problems(window, "payment record", into);

    go(window, Route::CreditNotes);
    window.press("credit_notes.new");
    window.press("credit_notes.invoice.choose");
    window.press_named("2026-0001 · Aster");
    problems(window, "credit form", into);
    window.press("credit_notes.review");
    window.press("credit_notes.review.plan");
    problems(window, "credit review", into);
    window.press("credit_notes.issue");
    problems(window, "credit record", into);
}

#[test]
fn the_form_record_and_review_stages_keep_every_control_inside_the_window_and_reachable() {
    let mut found = Vec::new();
    for (size, scale) in [(Size::Min, 1.0), (Size::Wide, 1.0), (Size::Min, 2.0)] {
        for language in LANGUAGES {
            flow(&mut Window::open(language, scale, size), &mut found);
        }
    }
    assert!(found.is_empty(), "{found:#?}");
}

#[test]
fn the_finance_views_have_no_page_scroll_beside_the_shell_and_no_literal_widths() {
    let files = [
        ("invoices/view.rs", include_str!("view.rs")),
        ("invoices/view_record.rs", include_str!("view_record.rs")),
        ("invoices/view_draft.rs", include_str!("view_draft.rs")),
        ("invoices/view_review.rs", include_str!("view_review.rs")),
        ("invoices/view_actions.rs", include_str!("view_actions.rs")),
        (
            "credit_notes/view.rs",
            include_str!("../credit_notes/view.rs"),
        ),
        (
            "credit_notes/view_record.rs",
            include_str!("../credit_notes/view_record.rs"),
        ),
        (
            "credit_notes/view_form.rs",
            include_str!("../credit_notes/view_form.rs"),
        ),
        (
            "credit_notes/view_review.rs",
            include_str!("../credit_notes/view_review.rs"),
        ),
        ("payments/view.rs", include_str!("../payments/view.rs")),
        (
            "payments/view_record.rs",
            include_str!("../payments/view_record.rs"),
        ),
        (
            "payments/view_form.rs",
            include_str!("../payments/view_form.rs"),
        ),
        (
            "payments/view_allocation.rs",
            include_str!("../payments/view_allocation.rs"),
        ),
    ];
    let mut found = Vec::new();
    for (name, source) in files {
        let code = source.split("#[cfg(test)]").next().unwrap_or(source);
        for (number, line) in code.lines().enumerate() {
            let line_text = line.trim();
            if line_text.starts_with("//") {
                continue;
            }
            let loose_area = line_text.contains("egui::ScrollArea")
                && !line_text.contains("::vertical()")
                && !line_text.contains("::both()");
            let area_without_pass =
                line_text.contains(".show(ui") && line_text.contains("ScrollArea");
            let width_literal = [
                "set_width(",
                "set_min_width(",
                "desired_width(",
                "exact_width(",
            ]
            .iter()
            .any(|call| {
                line_text
                    .split(call)
                    .nth(1)
                    .is_some_and(|rest| rest.chars().next().is_some_and(|c| c.is_ascii_digit()))
            });
            let wrapped_frame = line_text.contains("horizontal_wrapped")
                && code
                    .lines()
                    .skip(number)
                    .take(8)
                    .any(|next| next.contains("Frame") || next.contains("frame"));
            let bad = loose_area || area_without_pass || width_literal || wrapped_frame;
            if bad {
                found.push(format!("{name}:{}: {line_text}", number + 1));
            }
        }
    }
    assert!(found.is_empty(), "{found:#?}");
}

/// The main action of a commit bar, in the window and above the footer.
fn action_is_in_the_window(window: &Window, context: &'static str) -> Result<(), String> {
    const FOOTER: f64 = 28.0;
    let name = window.tr(context);
    let tree = window.tree();
    let bounds = tree
        .nodes
        .iter()
        .find(|(_, node)| window.name_of(node) == name)
        .and_then(|(_, node)| node.bounds())
        .ok_or_else(|| format!("no {name:?}"))?;
    let bottom = f64::from(window.canvas.y) - FOOTER;
    if bounds.y0 < 0.0 || bounds.y1 > bottom + 0.5 {
        return Err(format!(
            "{name:?} {:?}..{:?} against {bottom}",
            bounds.y0, bounds.y1
        ));
    }
    Ok(())
}

#[test]
fn the_commit_bar_of_each_form_stays_above_the_footer_even_at_scale_two() {
    let forms = [
        (Route::Invoices, "invoices.new", "shell.commit.save"),
        (Route::Payments, "payments.record", "payments.review"),
        (
            Route::CreditNotes,
            "credit_notes.new",
            "credit_notes.review",
        ),
    ];
    for language in LANGUAGES {
        for (route, start, action) in forms {
            let mut window = Window::open(language, 2.0, Size::Min);
            go(&mut window, route);
            window.press(start);
            assert_eq!(
                action_is_in_the_window(&window, action),
                Ok(()),
                "{route:?} {language:?}"
            );
            let mut found = Vec::new();
            problems(&mut window, "form", &mut found);
            assert!(found.is_empty(), "{found:#?}");
        }
    }
}
