//! The V43 guard and the route stack.

use eframe::egui;
use wl_backend_api::{BackendError, Language};

use super::{Guard, Leave, Route, Routes, Shell, Tags};
use crate::features::{Context, Feature};
use crate::forms::draft::Draft;
use crate::i18n::catalog;
use crate::worker::Command;

struct Form {
    draft: Draft<String>,
    writes: usize,
    closed: bool,
}

impl Form {
    fn dirty() -> Self {
        let mut draft = Draft::new(String::new());
        draft.value_mut().push('x');
        Self {
            draft,
            writes: 0,
            closed: false,
        }
    }
}

impl Feature for Form {
    fn show(&mut self, _: &mut egui::Ui, _: &mut Context) {}
    fn invalidate(&mut self) {}
    fn is_dirty(&self) -> bool {
        self.draft.is_dirty()
    }
    fn is_saving(&self) -> bool {
        self.draft.is_saving()
    }
    fn save(&mut self, _: &mut Context) {
        if self.draft.submit(|value| Ok(value.clone())).is_some() {
            self.writes += 1;
        }
    }
    fn discard(&mut self) {
        self.draft.discard();
    }
    fn close_editor(&mut self) {
        self.closed = true;
    }
}

struct Screen {
    ctx: egui::Context,
    guard: Guard,
    form: Form,
}

impl Screen {
    fn guarding(leave: Leave) -> Self {
        let mut guard = Guard::default();
        assert_eq!(guard.request(leave, true), None);
        let mut screen = Self {
            ctx: egui::Context::default(),
            guard,
            form: Form::dirty(),
        };
        // The modal is measured, then focused.
        screen.frame(None);
        screen.frame(None);
        screen
    }

    fn frame(&mut self, key: Option<egui::Key>) -> Option<Leave> {
        let events = key
            .map(|key| egui::Event::Key {
                key,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::default(),
            })
            .into_iter()
            .collect();
        let input = egui::RawInput {
            events,
            ..Default::default()
        };
        let (mut tags, mut commands) = (Tags::default(), Vec::<Command>::new());
        let mut left = None;
        let _ = self.ctx.run(input, |ctx| {
            let mut cx = Context::new(Language::En, &mut tags, &mut commands);
            left = self.guard.show(ctx, &mut self.form, &mut cx);
        });
        left
    }

    /// Activates the control reached by `tabs` Tab presses from the default.
    fn choose(&mut self, tabs: usize, key: egui::Key) -> Option<Leave> {
        for _ in 0..tabs {
            self.frame(Some(egui::Key::Tab));
            self.frame(None);
        }
        self.frame(Some(key))
    }
}

const LEAVES: [Leave; 6] = [
    Leave::To(Route::Jobs),
    Leave::Back,
    Leave::Editor,
    Leave::Close,
    Leave::Retry,
    Leave::Restore,
];

#[test]
fn a_dirty_form_asks_before_any_way_out_and_focuses_keep_editing() {
    for leave in LEAVES {
        let mut screen = Screen::guarding(leave);
        assert!(screen.guard.is_open());
        assert_eq!(screen.choose(0, egui::Key::Enter), None, "{leave:?}");
        assert!(!screen.guard.is_open());
        assert!(screen.form.is_dirty());
        assert_eq!(screen.form.writes, 0);
    }
}

#[test]
fn a_clean_form_is_left_without_a_question() {
    for leave in LEAVES {
        let mut guard = Guard::default();
        assert_eq!(guard.request(leave, false), Some(leave));
        assert!(!guard.is_open());
    }
}

#[test]
fn discard_is_deliberate_and_enter_never_picks_it() {
    let mut screen = Screen::guarding(Leave::Retry);
    assert_eq!(screen.choose(1, egui::Key::Enter), None);
    assert!(screen.form.is_dirty());
    assert_eq!(screen.frame(Some(egui::Key::Space)), Some(Leave::Retry));
    assert!(!screen.form.is_dirty());
}

#[test]
fn save_leaves_only_after_success_and_sends_one_write() {
    let mut screen = Screen::guarding(Leave::Close);
    assert_eq!(screen.choose(2, egui::Key::Space), None);
    assert_eq!(screen.frame(Some(egui::Key::Space)), None);
    assert_eq!(screen.form.writes, 1);
    assert!(screen.guard.is_open());
    screen.form.draft.save_succeeded();
    assert_eq!(screen.frame(None), Some(Leave::Close));
    assert!(!screen.guard.is_open());
}

#[test]
fn a_failed_save_stays_with_the_draft() {
    let mut screen = Screen::guarding(Leave::Back);
    screen.choose(2, egui::Key::Space);
    screen.form.draft.save_failed(BackendError::Conflict);
    assert_eq!(screen.frame(None), None);
    assert!(!screen.guard.is_open());
    assert_eq!(screen.form.draft.value(), "x");
}

#[test]
fn routes_go_back_the_way_they_came() {
    let mut routes = Routes::default();
    assert_eq!(routes.current(), Route::Home);
    assert!(!routes.can_go_back());
    routes.go(Route::Jobs);
    routes.go(Route::Jobs);
    routes.go(Route::Clients);
    routes.back();
    assert_eq!(routes.current(), Route::Jobs);
    routes.back();
    routes.back();
    assert_eq!(routes.current(), Route::Home);
}

/// One frame of the module navigation on a window of this width.
fn navigate(
    ctx: &egui::Context,
    shell: &mut Shell,
    width: f32,
    key: Option<(egui::Key, egui::Modifiers)>,
) -> (Option<Leave>, egui::FullOutput) {
    let events = key
        .map(|(key, modifiers)| egui::Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers,
        })
        .into_iter()
        .collect();
    let input = egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(
            egui::Pos2::ZERO,
            egui::vec2(width, 640.0),
        )),
        modifiers: key.map(|(_, modifiers)| modifiers).unwrap_or_default(),
        events,
        ..Default::default()
    };
    let mut left = None;
    let output = ctx.run(input, |ctx| {
        egui::CentralPanel::default().show(ctx, |ui| {
            left = shell.navigation(ui, catalog(Language::En));
        });
    });
    (left, output)
}

fn names(output: egui::FullOutput) -> Vec<String> {
    let update = output.platform_output.accesskit_update.expect("a tree");
    let nodes = update.nodes.iter();
    nodes
        .filter(|(_, node)| node.supports_action(egui::accesskit::Action::Focus))
        .filter_map(|(_, node)| node.label().map(str::to_owned))
        .collect()
}

#[test]
fn every_module_is_named_and_reached_by_tab_and_enter() {
    let ctx = egui::Context::default();
    ctx.enable_accesskit();
    let mut shell = Shell::default();
    let found = names(navigate(&ctx, &mut shell, 1440.0, None).1);
    for route in Route::ALL {
        let name = catalog(Language::En).tr(route.title());
        assert!(found.iter().any(|label| label == name), "{name}: {found:?}");
    }
    let none = egui::Modifiers::NONE;
    // The second Tab reaches the second module.
    for _ in 0..2 {
        navigate(&ctx, &mut shell, 1440.0, Some((egui::Key::Tab, none)));
    }
    let chosen = navigate(&ctx, &mut shell, 1440.0, Some((egui::Key::Enter, none))).0;
    assert_eq!(chosen, Some(Leave::To(Route::Clients)));
}

#[test]
fn a_narrow_window_has_a_named_menu_that_opens_the_modules() {
    let ctx = egui::Context::default();
    ctx.enable_accesskit();
    let mut shell = Shell::default();
    assert_eq!(
        names(navigate(&ctx, &mut shell, 900.0, None).1),
        ["Modules"]
    );
    let none = egui::Modifiers::NONE;
    navigate(&ctx, &mut shell, 900.0, Some((egui::Key::Tab, none)));
    navigate(&ctx, &mut shell, 900.0, Some((egui::Key::Enter, none)));
    let found = names(navigate(&ctx, &mut shell, 900.0, None).1);
    assert_eq!(found.len(), 1 + Route::ALL.len(), "{found:?}");
}

#[test]
fn alt_left_goes_back_only_where_there_is_a_way_back() {
    let ctx = egui::Context::default();
    let mut shell = Shell::default();
    assert_eq!(shell.leave(Leave::Back), None);
    assert_eq!(shell.leave(Leave::To(Route::Home)), None);
    shell.arrive(Leave::To(Route::Jobs));
    let back = Some((egui::Key::ArrowLeft, egui::Modifiers::ALT));
    assert_eq!(
        navigate(&ctx, &mut shell, 1440.0, back).0,
        Some(Leave::Back)
    );
    assert_eq!(shell.leave(Leave::Back), Some(Leave::Back));
}
