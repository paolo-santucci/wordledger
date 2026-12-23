//! The application shortcuts (bible 4.4, AM-15 Ctrl+Z): the one table of them,
//! the only production code that consumes their keys, and the list V93 draws.
//! None acts behind a modal dialog.

use eframe::egui::{self, Event, InputState, Key, Modifiers};

use crate::i18n::Catalog;
use crate::widgets::form;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Shortcut {
    New,
    Save,
    LocalSearch,
    GlobalSearch,
    CloseRecord,
    NextRecord,
    PreviousRecord,
    Back,
    Help,
    /// Esc at shell level: the drawer, the local search.
    Escape,
    /// Undoes what the AM-15 toast names.
    Undo,
}

#[derive(Debug, Clone, Copy)]
pub struct Binding {
    pub shortcut: Shortcut,
    pub modifiers: Modifiers,
    pub key: Key,
    /// Catalog context of the key display.
    pub keys_text: &'static str,
    /// Catalog context of what it does.
    pub action_text: &'static str,
    pub when: When,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum When {
    /// Still gated by modals.
    Always,
    /// Not while a text edit, which has its own use of the key, has the focus.
    NoTextFocus,
}

const CTRL: Modifiers = Modifiers::COMMAND;
const CTRL_SHIFT: Modifiers = Modifiers::COMMAND.plus(Modifiers::SHIFT);

const fn bind(
    shortcut: Shortcut,
    (modifiers, key): (Modifiers, Key),
    (keys_text, action_text): (&'static str, &'static str),
) -> Binding {
    Binding {
        shortcut,
        modifiers,
        key,
        keys_text,
        action_text,
        when: When::Always,
    }
}

const fn outside_text(binding: Binding) -> Binding {
    Binding {
        when: When::NoTextFocus,
        ..binding
    }
}

/// Its order is the order of the V93 list. On one key the longer chord comes
/// first, so that the logical matching of modifiers cannot take the wrong one.
pub const REGISTRY: [Binding; 11] = [
    bind(
        Shortcut::New,
        (CTRL, Key::N),
        ("help.key.ctrl_n", "help.shortcut.new"),
    ),
    bind(
        Shortcut::Save,
        (CTRL, Key::S),
        ("help.key.ctrl_s", "help.shortcut.save"),
    ),
    bind(
        Shortcut::GlobalSearch,
        (CTRL_SHIFT, Key::F),
        ("help.key.ctrl_shift_f", "help.shortcut.global_search"),
    ),
    bind(
        Shortcut::LocalSearch,
        (CTRL, Key::F),
        ("help.key.ctrl_f", "help.shortcut.local_search"),
    ),
    bind(
        Shortcut::CloseRecord,
        (CTRL, Key::W),
        ("help.key.ctrl_w", "help.shortcut.close_record"),
    ),
    outside_text(bind(
        Shortcut::PreviousRecord,
        (CTRL_SHIFT, Key::Tab),
        ("help.key.ctrl_shift_tab", "help.shortcut.previous_record"),
    )),
    outside_text(bind(
        Shortcut::NextRecord,
        (CTRL, Key::Tab),
        ("help.key.ctrl_tab", "help.shortcut.next_record"),
    )),
    bind(
        Shortcut::Back,
        (Modifiers::ALT, Key::ArrowLeft),
        ("help.key.alt_left", "help.shortcut.back"),
    ),
    bind(
        Shortcut::Help,
        (Modifiers::NONE, Key::F1),
        ("help.key.f1", "help.shortcut.help"),
    ),
    bind(
        Shortcut::Escape,
        (Modifiers::NONE, Key::Escape),
        ("help.key.escape", "help.shortcut.escape"),
    ),
    outside_text(bind(
        Shortcut::Undo,
        (CTRL, Key::Z),
        ("help.key.ctrl_z", "help.shortcut.undo"),
    )),
];

/// For a view that acts on a contextual shortcut. Consumes the key and returns
/// true only when no modal is above `ui`, the binding's `When` holds and the
/// key was pressed this frame; otherwise it touches nothing.
pub fn take(ui: &egui::Ui, shortcut: Shortcut) -> bool {
    !form::modal_open(ui) && consume(ui.ctx(), shortcut)
}

/// [`take`] for the window as a whole, which has no `Ui` of its own to be
/// inside a modal.
pub fn take_in_window(ctx: &egui::Context, shortcut: Shortcut) -> bool {
    !form::any_modal_open(ctx) && consume(ctx, shortcut)
}

/// The first shell shortcut pressed this frame, under the same gate as
/// [`take`]. Save and Undo belong to their views and are never returned.
// The window dispatches the whole set from TASK-11 of the canon plan.
#[cfg_attr(not(test), allow(dead_code))]
pub fn take_shell(ui: &egui::Ui) -> Option<Shortcut> {
    if form::modal_open(ui) {
        return None;
    }
    REGISTRY
        .iter()
        .map(|binding| binding.shortcut)
        .filter(|shortcut| !matches!(shortcut, Shortcut::Save | Shortcut::Undo))
        .find(|&shortcut| consume(ui.ctx(), shortcut))
}

fn consume(ctx: &egui::Context, shortcut: Shortcut) -> bool {
    let Some(binding) = binding(shortcut) else {
        return false;
    };
    if held_back(ctx, binding) {
        keep_text_focus(ctx, binding);
        return false;
    }
    ctx.input_mut(|input| {
        let longer = REGISTRY
            .iter()
            .take_while(|other| other.shortcut != shortcut)
            .any(|other| other.key == binding.key && pressed(input, other));
        !longer && input.consume_key(binding.modifiers, binding.key)
    })
}

fn binding(shortcut: Shortcut) -> Option<&'static Binding> {
    REGISTRY.iter().find(|binding| binding.shortcut == shortcut)
}

/// Whether something with its own use of the key is in the way.
fn held_back(ctx: &egui::Context, binding: &Binding) -> bool {
    // An open popup closes on Esc by itself, before anything under it.
    let popup = binding.shortcut == Shortcut::Escape && popup_open(ctx);
    popup
        || (binding.when == When::NoTextFocus
            && (text_focused(ctx) || text_field_before(ctx).is_some()))
}

/// What a popup opened with `open_bool`, which egui does not list, tells the
/// shell: whether it was open when its owner last drew, and in which pass.
#[derive(Clone, Copy)]
struct OwnPopup {
    open: bool,
    pass: u64,
}

fn own_popup_id() -> egui::Id {
    egui::Id::new("shell-keys-own-popup")
}

/// Called by the owner of such a popup each pass it draws, with whether the
/// popup is still open after the pass.
pub fn note_own_popup(ctx: &egui::Context, open: bool) {
    let state = OwnPopup {
        open,
        pass: ctx.cumulative_pass_nr(),
    };
    ctx.data_mut(|data| data.insert_temp(own_popup_id(), state));
}

/// Whether a popup has the Esc: one of egui's own, or one noted by its owner
/// in this pass or the one before.
pub fn popup_open(ctx: &egui::Context) -> bool {
    let noted = ctx
        .data(|data| data.get_temp::<OwnPopup>(own_popup_id()))
        .is_some_and(|state| state.open && state.pass + 1 >= ctx.cumulative_pass_nr());
    noted || egui::Popup::is_any_open(ctx)
}

fn text_focus_id() -> egui::Id {
    egui::Id::new("shell-keys-text-focus")
}

/// Called at the end of each frame. egui moves the focus on any Tab before the
/// page is drawn, so a chord on Tab asks where the focus was in the frame
/// before.
pub fn note_text_focus(ctx: &egui::Context) {
    let field = ctx
        .memory(|memory| memory.focused())
        .filter(|&id| egui::TextEdit::load_state(ctx, id).is_some());
    ctx.data_mut(|data| data.insert_temp(text_focus_id(), field));
}

/// The text field that had the focus when the last frame ended.
fn text_field_before(ctx: &egui::Context) -> Option<egui::Id> {
    ctx.data(|data| data.get_temp::<Option<egui::Id>>(text_focus_id()))
        .flatten()
}

/// A chord on Tab held back by a text field must not take the focus out of
/// it: egui moves the focus on any Tab, so put it back.
fn keep_text_focus(ctx: &egui::Context, binding: &Binding) {
    if binding.key != Key::Tab || binding.when != When::NoTextFocus {
        return;
    }
    let asked = ctx.input(|input| pressed(input, binding));
    if let (true, Some(field)) = (asked, text_field_before(ctx)) {
        ctx.memory_mut(|memory| {
            memory.move_focus(egui::FocusDirection::None);
            memory.request_focus(field);
        });
    }
}

fn text_focused(ctx: &egui::Context) -> bool {
    ctx.memory(|memory| memory.focused())
        .is_some_and(|id| egui::TextEdit::load_state(ctx, id).is_some())
}

fn pressed(input: &InputState, binding: &Binding) -> bool {
    input.events.iter().any(|event| {
        matches!(
            event,
            Event::Key { key, pressed: true, modifiers, .. }
                if *key == binding.key && modifiers.matches_logically(binding.modifiers)
        )
    })
}

/// Tooltip text of a shortcut: what it does and its keys (FR-26).
// The first tooltips arrive with TASK-11 of the canon plan.
#[cfg_attr(not(test), allow(dead_code))]
pub fn hint(shortcut: Shortcut, texts: &'static Catalog) -> String {
    let Some(binding) = binding(shortcut) else {
        return String::new();
    };
    let keys = key_display(binding, texts);
    let Some(name) = found(binding.action_text, texts) else {
        return keys;
    };
    match found("help.key.hint", texts) {
        Some(_) => texts.tr_args("help.key.hint", &[("name", name), ("keys", &keys)]),
        None => format!("{name} ({keys})"),
    }
}

/// The localised keys of a binding; without a translation, the names egui has.
pub fn key_display(binding: &Binding, texts: &'static Catalog) -> String {
    if let Some(keys) = found(binding.keys_text, texts) {
        return keys.to_owned();
    }
    let held = [
        (binding.modifiers.command, "Ctrl+"),
        (binding.modifiers.alt, "Alt+"),
        (binding.modifiers.shift, "Shift+"),
    ];
    let prefix: String = held
        .iter()
        .filter_map(|&(on, name)| on.then_some(name))
        .collect();
    format!("{prefix}{}", binding.key.name())
}

fn found(context: &'static str, texts: &'static Catalog) -> Option<&'static str> {
    let text = texts.tr(context);
    (text != context).then_some(text)
}
