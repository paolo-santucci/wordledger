//! The dry run then confirm of a definitive financial operation: the plan a
//! form holds, the request in flight and how a refusal is shown. A plan counts
//! only for the entries it was asked for, a busy store keeps it so that the
//! same commit can be sent again, and a changed record withdraws it (C53).

use eframe::egui;
use wl_backend_api::input::{ForLanguage, RegionalFormat, format_date};
use wl_backend_api::{
    BackendError, CivilDate, Execution, FieldError, FieldId, FieldReason, Language, Plan,
    RuleViolation,
};

use crate::i18n::Catalog;
use crate::messages::Failure;
use crate::widgets::button::{self, ActionRole};
use crate::widgets::form::{self, Field};
use crate::widgets::metrics::ROW_HEIGHT;
use crate::widgets::paged::Remote;
use crate::worker::RequestTag;

pub fn refused(field: FieldId, reason: FieldReason) -> FieldError {
    FieldError { field, reason }
}

pub fn shown_date(on: CivilDate, language: Language) -> String {
    format_date(RegionalFormat::for_language(language), on)
}

/// What a form holds while it is typed.
pub trait Typed: Clone + Default + PartialEq {}

impl<E: Clone + Default + PartialEq> Typed for E {}

/// The entries of a form whose date is today until another one is typed.
pub trait Dated: Typed {
    fn on_mut(&mut self) -> &mut String;
}

/// What a reply did to a flow.
pub enum Answer {
    #[allow(
        dead_code,
        reason = "the reply carries what the backend answered; the view reacts to its arrival and reads nothing from it"
    )]
    Planned(Box<Plan>),
    Saved,
}

/// One definitive operation: its entries, the plan they were given and the
/// request in flight.
#[derive(Default)]
pub struct Flow<E> {
    pub entries: E,
    /// The entries of an untouched form.
    baseline: E,
    /// The plan and the entries it was asked for.
    planned: Option<(E, Box<Plan>)>,
    /// The request in flight, with its entries when it is a dry run.
    pending: Option<(RequestTag, Option<E>)>,
    pub errors: Vec<FieldError>,
    pub failure: Option<Failure>,
    /// The record changed elsewhere (C53).
    pub stale: bool,
    /// The first refused field takes the focus once.
    pub focus: Option<FieldId>,
    pub today: Remote<CivilDate>,
}

impl<E: Dated> Flow<E> {
    /// Without a reply the owner types the date.
    pub fn date_today(&mut self, tag: RequestTag, today: Result<CivilDate, Failure>, to: Language) {
        if self.today.accept(tag, today)
            && let Some(&today) = self.today.value()
            && self.entries.on_mut().is_empty()
        {
            let shown = shown_date(today, to);
            self.entries.on_mut().clone_from(&shown);
            *self.baseline.on_mut() = shown;
        }
    }
}

impl<E: Typed> Flow<E> {
    /// A form opened with entries of its own, which are not yet the owner's.
    pub fn prefilled(entries: E) -> Self {
        Self {
            baseline: entries.clone(),
            entries,
            planned: None,
            pending: None,
            errors: Vec::new(),
            failure: None,
            stale: false,
            focus: None,
            today: Remote::default(),
        }
    }

    /// The same commit can no longer succeed: it is off until a new plan.
    pub fn drop_plan(&mut self) {
        self.planned = None;
    }

    pub fn is_dirty(&self) -> bool {
        self.entries != self.baseline
    }

    pub fn is_pending(&self) -> bool {
        self.pending.is_some()
    }

    pub fn is_committing(&self) -> bool {
        matches!(self.pending, Some((_, None)))
    }

    /// The plan of the entries as they are now; a changed entry withdraws it.
    pub fn plan(&self) -> Option<&Plan> {
        let planned = self.planned.as_ref();
        let current = planned.filter(|(entries, _)| *entries == self.entries);
        current.map(|(_, plan)| plan.as_ref())
    }

    pub fn withdraw(&mut self) {
        self.planned = None;
        self.failure = None;
    }

    /// A dry run, or the confirmation of the plan now shown.
    pub fn execution(&self, confirm: bool) -> Option<Execution> {
        if self.is_pending() || self.stale {
            return None;
        }
        match self.plan() {
            Some(plan) if confirm => Some(Execution::Confirm(plan.token.clone())),
            _ if confirm => None,
            _ => Some(Execution::DryRun),
        }
    }

    pub fn sent(&mut self, tag: RequestTag, confirm: bool) {
        self.errors.clear();
        self.failure = None;
        self.pending = Some((tag, (!confirm).then(|| self.entries.clone())));
    }

    pub fn unreadable(&mut self, errors: Vec<FieldError>) {
        self.focus = errors.first().map(|error| error.field);
        self.errors = errors;
        self.failure = None;
    }

    /// `None` for a stale reply and for a failure, which is kept here.
    pub fn answer(
        &mut self,
        tag: RequestTag,
        result: Result<Option<Box<Plan>>, Failure>,
    ) -> Option<Answer> {
        let (_, asked) = self.pending.take_if(|(sent, _)| *sent == tag)?;
        match (result, asked) {
            (Ok(Some(plan)), Some(entries)) => {
                self.planned = Some((entries, plan.clone()));
                Some(Answer::Planned(plan))
            }
            (Ok(None), None) => Some(Answer::Saved),
            (Ok(_), _) => {
                self.failure = Some(Failure::BackendUnavailable);
                None
            }
            (Err(failure), _) => {
                self.refused(failure);
                None
            }
        }
    }

    /// Where a refusal is shown: beside its field, or as the failure. A busy
    /// store keeps the plan, so that the same commit can be sent again.
    fn refused(&mut self, failure: Failure) {
        match failure {
            Failure::Backend(BackendError::Validation(refused)) => {
                self.errors = vec![refused];
                self.focus = Some(refused.field);
            }
            Failure::Backend(BackendError::Rule(
                RuleViolation::RateRequired | RuleViolation::RateNotAllowed,
            )) => self.focus = Some(FieldId::CashRate),
            Failure::Backend(BackendError::PlanStale | BackendError::Conflict) => {
                self.planned = None;
            }
            _ => {}
        }
        self.failure = Some(failure);
    }

    pub fn error(&self, field: FieldId) -> Option<FieldReason> {
        let found = self.errors.iter().find(|error| error.field == field);
        found.map(|error| error.reason)
    }

    pub fn invalidate(&mut self) {
        self.planned = None;
        self.today.invalidate();
        if self.pending.take().is_some() {
            self.failure = Some(Failure::BackendUnavailable);
        }
    }
}

/// What a change elsewhere does to a form that holds a plan.
pub fn outdated<E: Typed>(flow: &mut Flow<E>) -> bool {
    let changed = matches!(
        flow.failure,
        Some(Failure::Backend(
            BackendError::PlanStale | BackendError::Conflict
        ))
    );
    if changed {
        flow.stale = true;
        flow.failure = None;
    }
    changed
}

/// The C53 answer: keep the draft, or reload and drop it.
pub fn resolve<E: Typed>(flow: &mut Flow<E>, reload: bool) {
    flow.stale = false;
    if reload {
        *flow = Flow::default();
    }
}

/// The field of `id`, with its refusal and the focus it takes once.
pub fn entry<'a, E: Typed>(
    flow: &mut Flow<E>,
    id: FieldId,
    label: &'a str,
    required: bool,
) -> Field<'a> {
    let focus = flow.focus == Some(id);
    if focus {
        flow.focus = None;
    }
    Field {
        label,
        required,
        error: flow.error(id),
        focus,
    }
}

/// What a refused form says about the fields of its repeated rows.
pub struct Refused<'a> {
    pub errors: &'a [FieldError],
    pub focus: &'a mut Option<FieldId>,
}

impl Refused<'_> {
    /// The field of one row: a missing value is marked on the empty inputs
    /// only, any other refusal on the filled ones.
    pub fn field<'b>(
        &mut self,
        id: FieldId,
        label: &'b str,
        required: bool,
        text: &str,
    ) -> Field<'b> {
        let empty = text.trim().is_empty();
        let error = self
            .errors
            .iter()
            .find(|error| error.field == id)
            .map(|error| error.reason)
            .filter(|reason| (*reason == FieldReason::Required) == empty);
        let focus = error.is_some() && *self.focus == Some(id);
        if focus {
            *self.focus = None;
        }
        Field {
            label,
            required,
            error,
            focus,
        }
    }
}

/// C84: the label at the left, the figure of the backend at the right.
pub fn figure(ui: &mut egui::Ui, label: &str, value: &str) {
    ui.horizontal(|ui| {
        ui.set_min_height(ROW_HEIGHT);
        let label = ui.weak(label);
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let value = egui::Label::new(value).selectable(true).wrap();
            ui.add(value).labelled_by(label.id);
        });
    });
}

/// The C74 words of a failure where the next action is another control.
pub fn failed(ui: &mut egui::Ui, failure: Failure, texts: &'static Catalog) {
    let color = ui.visuals().error_fg_color;
    ui.colored_label(color, format!("⚠ {}", failure.message(texts)));
    if let Some(detail) = failure.detail(texts) {
        ui.label(detail);
    }
}

/// Which of the two commit buttons was pressed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    Plan,
    Commit,
}

/// What the commit buttons need of a flow, copied out so that the body of an
/// editor can keep the flow while the bar is drawn.
#[derive(Debug, Clone, Copy, Default)]
pub struct Readiness {
    pending: bool,
    stale: bool,
    planned: bool,
}

impl<E: Typed> Flow<E> {
    pub fn readiness(&self) -> Readiness {
        Readiness {
            pending: self.is_pending(),
            stale: self.stale,
            planned: self.plan().is_some(),
        }
    }
}

/// Show the plan, then commit it: the commit names the action and is off until
/// the plan of these entries is here. Enter never accepts (C51).
/// `role` is the look of the accept: `Some(Destructive)` for a commit that
/// ends or removes something (C12), `None` for the neutral button of the rest.
pub fn commit_buttons<E: Typed>(
    ui: &mut egui::Ui,
    flow: &Flow<E>,
    plan: &'static str,
    (accept, role): (&'static str, Option<ActionRole>),
    texts: &'static Catalog,
) -> Option<Step> {
    buttons(ui, flow.readiness(), plan, (accept, role), texts)
}

/// A button of an action: in `role` when it has one, egui's own otherwise. The
/// label always names the action.
pub fn action_button(
    ui: &mut egui::Ui,
    role: Option<ActionRole>,
    enabled: bool,
    text: &str,
) -> egui::Response {
    match role {
        Some(role) => button::add(ui, role, enabled, text),
        None => ui.add_enabled(enabled, egui::Button::new(text)),
    }
}

fn buttons(
    ui: &mut egui::Ui,
    state: Readiness,
    plan: &'static str,
    (accept, role): (&'static str, Option<ActionRole>),
    texts: &'static Catalog,
) -> Option<Step> {
    let mut step = None;
    let idle = !state.pending && !state.stale;
    if state.pending {
        ui.spinner();
        ui.label(texts.tr("shell.state.loading"));
    }
    if !state.planned {
        let show = egui::Button::new(texts.tr(plan));
        if ui.add_enabled(idle, show).clicked() {
            step = Some(Step::Plan);
        }
    }
    let enabled = idle && state.planned;
    let accepted = action_button(ui, role, enabled, texts.tr(accept)).clicked();
    if accepted && !ui.input(|input| input.key_pressed(egui::Key::Enter)) {
        step = Some(Step::Commit);
    }
    step
}

/// What the bar of an editor asked for.
#[derive(Debug, Clone, Copy, Default)]
pub struct Barred {
    pub step: Option<Step>,
    pub cancel: bool,
}

/// The two labels of the commit buttons: the dry run and the confirmation.
#[derive(Debug, Clone, Copy)]
pub struct Actions {
    pub plan: &'static str,
    pub accept: &'static str,
}

/// C31 for a financial flow (C-7): the fields, the failure and the C53
/// comparison scroll in the body; the bar below keeps the commit buttons and
/// then Cancel, rightmost, in view. `body` returns the flow's readiness as the
/// frame leaves it. There is no Ctrl+S: a definitive operation is committed
/// from its review only.
pub fn framed(
    ui: &mut egui::Ui,
    salt: &'static str,
    actions: Actions,
    texts: &'static Catalog,
    body: impl FnOnce(&mut egui::Ui) -> Readiness,
) -> Barred {
    framed_as(ui, salt, (actions, None), texts, body)
}

/// `framed` for a reversal: its accept is a destructive action (C12, C51).
pub fn framed_destructive(
    ui: &mut egui::Ui,
    salt: &'static str,
    (plan, accept): (&'static str, &'static str),
    texts: &'static Catalog,
    body: impl FnOnce(&mut egui::Ui) -> Readiness,
) -> Barred {
    let role = Some(ActionRole::Destructive);
    framed_as(ui, salt, (Actions { plan, accept }, role), texts, body)
}

fn framed_as(
    ui: &mut egui::Ui,
    salt: &'static str,
    (actions, role): (Actions, Option<ActionRole>),
    texts: &'static Catalog,
    body: impl FnOnce(&mut egui::Ui) -> Readiness,
) -> Barred {
    let ready = std::cell::Cell::new(Readiness::default());
    let id = egui::Id::new(salt);
    let bar = |ui: &mut egui::Ui| bar(ui, ready.get(), (actions, role), texts);
    let ((), barred) = form::editor(ui, id, |ui| ready.set(body(ui)), bar);
    barred
}

fn bar(
    ui: &mut egui::Ui,
    state: Readiness,
    (actions, role): (Actions, Option<ActionRole>),
    texts: &'static Catalog,
) -> Barred {
    ui.separator();
    // Laid out left to right so that Tab reads the action before Cancel, and
    // pushed right by the width the pair took in the previous frame.
    ui.horizontal(|ui| {
        let width_id = ui.id().with("financial-actions");
        let last = ui
            .data(|data| data.get_temp::<f32>(width_id))
            .unwrap_or(0.0);
        ui.add_space((ui.available_width() - last).max(0.0));
        let pair = ui.horizontal(|ui| {
            let step = buttons(ui, state, actions.plan, (actions.accept, role), texts);
            let cancel = ui.button(texts.tr("shell.commit.cancel")).clicked();
            Barred { step, cancel }
        });
        let width = pair.response.rect.width();
        if (width - last).abs() > 0.5 {
            ui.data_mut(|data| data.insert_temp(width_id, width));
            ui.ctx().request_repaint();
        }
        pair.inner
    })
    .inner
}

/// A headless window of a given size over one feature, for the geometry of the
/// fixed commit bar.
#[cfg(test)]
pub(crate) mod window {
    use eframe::egui::{self, accesskit};
    use wl_backend_api::Language;

    use crate::features::{Context, Feature};
    use crate::widgets::form::BAR_HEIGHT;
    use crate::worker::{Command, Tags};

    /// What one frame showed: the focused control and every named control.
    pub struct Seen {
        pub focused: String,
        pub focus: Option<egui::Rect>,
        pub nodes: Vec<(String, egui::Rect)>,
        /// Every filled rectangle that was painted, in paint order.
        pub fills: Vec<(egui::Rect, egui::Color32)>,
    }

    /// How far a painted frame may lie from the bounds of its control.
    const FRAME_SLACK: f32 = 2.0;

    impl Seen {
        /// The fill painted behind the control with this name, the last one
        /// over it.
        pub fn fill_of(&self, name: &str) -> Option<egui::Color32> {
            let place = self.rect_of(name)?;
            let near = |rect: egui::Rect| {
                (rect.min - place.min).abs().max_elem() <= FRAME_SLACK
                    && (rect.max - place.max).abs().max_elem() <= FRAME_SLACK
            };
            let found = self.fills.iter().rev().find(|(rect, _)| near(*rect));
            found.map(|(_, fill)| *fill)
        }

        pub fn rect_of(&self, name: &str) -> Option<egui::Rect> {
            let found = self.nodes.iter().find(|(found, _)| found == name);
            found.map(|(_, rect)| *rect)
        }
    }

    pub struct Window {
        ctx: egui::Context,
        size: egui::Vec2,
        language: Language,
        tags: Tags,
        pub commands: Vec<Command>,
        clock: f64,
    }

    /// Seconds the input clock advances per frame.
    const FRAME_SECONDS: f64 = 0.2;
    /// Frames that let a fade-in or a scroll animation end.
    const SETTLE_FRAMES: usize = 8;

    fn fills(shapes: &[egui::epaint::ClippedShape]) -> Vec<(egui::Rect, egui::Color32)> {
        fn walk(shape: &egui::Shape, found: &mut Vec<(egui::Rect, egui::Color32)>) {
            match shape {
                egui::Shape::Rect(rect) if rect.fill != egui::Color32::TRANSPARENT => {
                    found.push((rect.rect, rect.fill));
                }
                egui::Shape::Vec(inner) => inner.iter().for_each(|shape| walk(shape, found)),
                _ => {}
            }
        }
        let mut found = Vec::new();
        shapes
            .iter()
            .for_each(|clipped| walk(&clipped.shape, &mut found));
        found
    }

    /// C12: the fill of a destructive button in the theme.
    pub fn danger_fill(dark: bool) -> egui::Color32 {
        let theme = if dark {
            wl_design_system::Theme::Dark
        } else {
            wl_design_system::Theme::Light
        };
        let colour = wl_design_system::ColorRole::DangerBg.color(theme);
        egui::Color32::from_rgb(colour.0, colour.1, colour.2)
    }

    fn bounds(node: &accesskit::Node) -> Option<egui::Rect> {
        let rect = node.bounds()?;
        let min = egui::pos2(rect.x0 as f32, rect.y0 as f32);
        Some(egui::Rect::from_min_max(
            min,
            egui::pos2(rect.x1 as f32, rect.y1 as f32),
        ))
    }

    impl Window {
        pub fn new(language: Language, width: f32, height: f32) -> Self {
            let ctx = egui::Context::default();
            ctx.enable_accesskit();
            Self {
                ctx,
                size: egui::vec2(width, height),
                language,
                tags: Tags::default(),
                commands: Vec::new(),
                clock: 0.0,
            }
        }

        /// Draws the next frames in the dark theme, or in the light one.
        pub fn dark_mode(&self, dark: bool) {
            let visuals = if dark {
                egui::Visuals::dark()
            } else {
                egui::Visuals::light()
            };
            self.ctx.set_visuals(visuals);
        }

        pub fn modal(&self, open: bool) {
            crate::widgets::form::set_shell_modal(&self.ctx, open);
        }

        pub fn frame(&mut self, feature: &mut impl Feature, events: Vec<egui::Event>) -> Seen {
            // Animations (the fade-in of a modal) follow the input clock.
            self.clock += FRAME_SECONDS;
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, self.size)),
                time: Some(self.clock),
                events,
                ..Default::default()
            };
            let (language, tags, commands) = (self.language, &mut self.tags, &mut self.commands);
            let output = self.ctx.run(input, |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    feature.show(ui, &mut Context::new(language, tags, commands));
                });
            });
            let update = output.platform_output.accesskit_update.expect("a tree");
            // A field is named by its label.
            let name = |node: &accesskit::Node| {
                let labelled = node.labelled_by().iter().find_map(|id| {
                    let (_, label) = update.nodes.iter().find(|(found, _)| found == id)?;
                    label.label().or_else(|| label.value())
                });
                let own = node.label().or_else(|| node.value());
                labelled.or(own).unwrap_or_default().to_owned()
            };
            let focus = update.nodes.iter().find(|(id, _)| *id == update.focus);
            Seen {
                focused: focus.map(|(_, node)| name(node)).unwrap_or_default(),
                focus: focus.and_then(|(_, node)| bounds(node)),
                nodes: (update.nodes.iter())
                    .filter_map(|(_, node)| Some((name(node), bounds(node)?)))
                    .collect(),
                fills: fills(&output.shapes),
            }
        }

        pub fn settle(&mut self, feature: &mut impl Feature) -> Seen {
            for _ in 0..SETTLE_FRAMES {
                self.frame(feature, Vec::new());
            }
            self.frame(feature, Vec::new())
        }

        /// Scrolls the body by `delta` points (negative: towards the end).
        pub fn scroll(&mut self, feature: &mut impl Feature, delta: f32) -> Seen {
            let over = egui::Event::PointerMoved(egui::pos2(200.0, 100.0));
            self.frame(feature, vec![over]);
            let wheel = egui::Event::MouseWheel {
                unit: egui::MouseWheelUnit::Point,
                delta: egui::vec2(0.0, delta),
                modifiers: egui::Modifiers::default(),
            };
            self.frame(feature, vec![wheel]);
            for _ in 0..40 {
                self.frame(feature, Vec::new());
            }
            self.settle(feature)
        }

        pub fn tab(&mut self, feature: &mut impl Feature) -> Seen {
            let key = egui::Event::Key {
                key: egui::Key::Tab,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::default(),
            };
            self.frame(feature, vec![key]);
            // The scroll to the focused field is animated.
            for _ in 0..40 {
                self.frame(feature, Vec::new());
            }
            self.settle(feature)
        }
    }

    /// C12 and C51 in both themes: the buttons named in `destructive` are
    /// drawn with the danger fill, those in `other` are there and are not.
    pub fn assert_roles(
        feature: &mut impl Feature,
        language: Language,
        (destructive, other): (&[String], &[String]),
        label: &str,
    ) {
        let mut window = Window::new(language, 1000.0, 4000.0);
        for dark in [false, true] {
            window.dark_mode(dark);
            let seen = window.settle(feature);
            let danger = danger_fill(dark);
            for name in destructive {
                let at = format!("{label}: {name} (dark {dark})");
                assert!(seen.rect_of(name).is_some(), "{at}: not there");
                assert_eq!(seen.fill_of(name), Some(danger), "{at}");
            }
            for name in other {
                let at = format!("{label}: {name} (dark {dark})");
                assert!(seen.rect_of(name).is_some(), "{at}: not there");
                assert_ne!(seen.fill_of(name), Some(danger), "{at}");
            }
        }
    }

    /// FR-17: at three scroll positions the action and Cancel lie inside the
    /// window, in the bar; Tab runs through the fields, then the action, then
    /// Cancel; a focused field and its outline stay above the bar.
    pub fn assert_fixed_bar(
        feature: &mut impl Feature,
        language: Language,
        (action, cancel): (&str, &str),
        label: &str,
    ) {
        for (width, height) in [(900.0, 640.0), (1440.0, 900.0), (900.0, 300.0)] {
            let mut window = Window::new(language, width, height);
            window.settle(feature);
            for delta in [0.0, -300.0, -100_000.0] {
                let seen = window.scroll(feature, delta);
                let at = format!("{label} {width}x{height} at {delta}");
                for name in [action, cancel] {
                    let rect = seen
                        .rect_of(name)
                        .unwrap_or_else(|| panic!("{at}: no {name}"));
                    assert!(
                        rect.min.y >= height - BAR_HEIGHT - 0.5,
                        "{at}: {name} {rect:?}"
                    );
                    assert!(rect.max.y <= height + 0.5, "{at}: {name} {rect:?}");
                }
                let (act, can) = (seen.rect_of(action), seen.rect_of(cancel));
                assert!(
                    act.unwrap().min.x < can.unwrap().min.x,
                    "{at}: Cancel is rightmost"
                );
            }
            let mut order: Vec<String> = Vec::new();
            for _ in 0..120 {
                let seen = window.tab(feature);
                // The scroll bar of the body takes the focus without a name.
                if seen.focused.is_empty() {
                    continue;
                }
                if order.contains(&seen.focused) {
                    break;
                }
                if seen.focused != action && seen.focused != cancel {
                    let rect = seen.focus.expect("a focused rectangle");
                    let at = format!("{label} {width}x{height}: {}", seen.focused);
                    assert!(rect.max.y + 2.0 <= height - BAR_HEIGHT, "{at} {rect:?}");
                }
                order.push(seen.focused);
            }
            let tail: Vec<&str> = order.iter().rev().take(2).map(String::as_str).collect();
            let at = format!("{label} {width}x{height}: {order:?}");
            assert_eq!(tail, [cancel, action], "{at}");
        }
    }
}
