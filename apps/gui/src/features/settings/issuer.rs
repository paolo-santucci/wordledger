//! The Issuer group of V32: who the documents are from. A legal name and an
//! address are what a financial document cannot be issued without.

// UI-CANON-0.7 amendment AM-01 (awaiting ratification, docs/canon/ui-design-bible.md
// section 22): the Issuer group of V32 is a C55 group with C27/C28 fields; the logo
// path is typed.

use eframe::egui;
use wl_backend_api::{
    BackendError, DocumentBackend, DocumentSettingsAdmin, FieldReason, IssuerInput, IssuerView,
    Patch, UserChosenPath,
};

use crate::features::Context;
use crate::i18n::Catalog;
use crate::messages::Failure;
use crate::widgets::form::{self, Commit, Field};
use crate::widgets::paged::Remote;
use crate::widgets::state;
use crate::worker::{Command, RequestTag};

const READ: &str = "issuer_read";
const WRITE: &str = "issuer_write";

/// What the views ask for.
#[derive(Debug)]
pub enum Request {
    Get,
    Save {
        revision: Option<i64>,
        input: Box<IssuerInput>,
    },
}

/// What the backend answered.
pub enum Reply {
    Issuer(IssuerView),
    #[allow(
        dead_code,
        reason = "the reply carries what the backend answered; the view reacts to its arrival and reads nothing from it"
    )]
    Saved(IssuerView),
}

pub fn handle(
    backend: &(impl DocumentBackend + DocumentSettingsAdmin),
    request: Request,
) -> Result<Reply, Failure> {
    Ok(match request {
        Request::Get => Reply::Issuer(backend.issuer_get()?),
        Request::Save { revision, input } => Reply::Saved(backend.issuer_save(revision, &input)?),
    })
}

/// The typed entries.
#[derive(Clone, Default, PartialEq, Eq)]
struct Entries {
    legal_name: String,
    address: String,
    country: String,
    vat_id: String,
    tax_code: String,
    email: String,
    phone: String,
    payment_details: String,
    logo_path: String,
    remove_logo: bool,
}

impl From<&IssuerView> for Entries {
    fn from(view: &IssuerView) -> Self {
        let text = |value: &Option<String>| value.clone().unwrap_or_default();
        Self {
            legal_name: text(&view.legal_name),
            address: text(&view.address),
            country: text(&view.country),
            vat_id: text(&view.vat_id),
            tax_code: text(&view.tax_code),
            email: text(&view.email),
            phone: text(&view.phone),
            payment_details: text(&view.payment_details),
            logo_path: String::new(),
            remove_logo: false,
        }
    }
}

impl Entries {
    fn input(&self) -> IssuerInput {
        let given = |value: &str| (!value.trim().is_empty()).then(|| value.to_owned());
        let logo = if self.remove_logo {
            Patch::Clear
        } else if self.logo_path.is_empty() {
            Patch::Keep
        } else {
            Patch::Set(UserChosenPath::new(self.logo_path.clone().into()))
        };
        IssuerInput {
            legal_name: self.legal_name.clone(),
            address: self.address.clone(),
            country: given(&self.country),
            vat_id: given(&self.vat_id),
            tax_code: given(&self.tax_code),
            email: given(&self.email),
            phone: given(&self.phone),
            payment_details: given(&self.payment_details),
            logo,
        }
    }

    fn blank_name(&self) -> bool {
        self.legal_name.trim().is_empty()
    }

    fn blank_address(&self) -> bool {
        self.address.trim().is_empty()
    }
}

struct Editor {
    entries: Entries,
    stored: Entries,
    revision: Option<i64>,
    has_logo: bool,
    /// A save was refused for a missing field.
    refused: bool,
    /// The first missing field, or the first field, takes the focus once.
    focus: bool,
    failure: Option<Failure>,
}

impl Editor {
    fn new(view: &IssuerView) -> Self {
        let entries = Entries::from(view);
        Self {
            stored: entries.clone(),
            entries,
            revision: view.revision,
            has_logo: view.logo_sha256.is_some(),
            refused: false,
            focus: true,
            failure: None,
        }
    }
}

enum Intent {
    Edit,
    Retry,
}

#[derive(Default)]
pub struct Model {
    view: Remote<IssuerView>,
    editor: Option<Editor>,
    pending: Option<RequestTag>,
}

impl Model {
    /// A stale tag must change nothing.
    pub fn apply(&mut self, tag: RequestTag, result: Result<Reply, Failure>) {
        let wrong = Failure::BackendUnavailable;
        match tag.view {
            READ => {
                let result = result.and_then(|reply| match reply {
                    Reply::Issuer(view) => Ok(view),
                    Reply::Saved(_) => Err(wrong),
                });
                // After a conflict the typed entries stay over what is stored.
                if self.view.accept(tag, result)
                    && let (Some(editor), Some(view)) = (&mut self.editor, self.view.value())
                {
                    editor.revision = view.revision;
                    editor.stored = view.into();
                    editor.has_logo = view.logo_sha256.is_some();
                }
            }
            WRITE => self.apply_write(tag, result),
            _ => {}
        }
    }

    fn apply_write(&mut self, tag: RequestTag, result: Result<Reply, Failure>) {
        if self.pending != Some(tag) {
            return;
        }
        self.pending = None;
        let failure = match result {
            Ok(Reply::Saved(_)) => {
                self.editor = None;
                self.view.invalidate();
                return;
            }
            Ok(Reply::Issuer(_)) => Failure::BackendUnavailable,
            Err(failure) => failure,
        };
        if let Some(editor) = &mut self.editor {
            editor.failure = Some(failure);
            if matches!(failure, Failure::Backend(BackendError::IssuerIncomplete(_))) {
                editor.refused = true;
                editor.focus = true;
            }
        }
        if failure == Failure::Backend(BackendError::Conflict) {
            self.view.invalidate();
        }
    }

    pub fn invalidate(&mut self) {
        if self.pending.take().is_some()
            && let Some(editor) = &mut self.editor
        {
            editor.failure = Some(Failure::BackendUnavailable);
        }
        self.view.invalidate();
    }

    pub fn is_dirty(&self) -> bool {
        let editor = self.editor.as_ref();
        editor.is_some_and(|editor| editor.entries != editor.stored)
    }

    pub fn is_saving(&self) -> bool {
        self.pending.is_some()
    }

    pub fn is_editing(&self) -> bool {
        self.editor.is_some()
    }

    pub fn close(&mut self) {
        self.editor = None;
    }

    pub fn save(&mut self, cx: &mut Context) {
        let Some(editor) = &mut self.editor else {
            return;
        };
        if self.pending.is_some() {
            return;
        }
        editor.failure = None;
        editor.refused = editor.entries.blank_name() || editor.entries.blank_address();
        if editor.refused {
            editor.focus = true;
            return;
        }
        let tag = cx.tags.next(WRITE);
        self.pending = Some(tag);
        let request = Request::Save {
            revision: editor.revision,
            input: Box::new(editor.entries.input()),
        };
        cx.send(Command::Issuer(tag, request));
    }

    /// The group of the settings page.
    pub fn show(&mut self, ui: &mut egui::Ui, cx: &mut Context) {
        if self.view.needs_load() {
            let tag = self.view.begin(cx.tags, READ);
            cx.send(Command::Issuer(tag, Request::Get));
        }
        let texts = cx.texts;
        ui.strong(texts.tr("settings.issuer.title"));
        match self.group(ui, texts) {
            Some(Intent::Edit) => self.editor = self.view.value().map(Editor::new),
            Some(Intent::Retry) => self.view.invalidate(),
            None => return,
        }
        ui.ctx().request_repaint();
    }

    fn group(&self, ui: &mut egui::Ui, texts: &'static Catalog) -> Option<Intent> {
        if let Some(failure) = self.view.failure() {
            return state::error(ui, failure, texts).map(|_| Intent::Retry);
        }
        let Some(view) = self.view.value() else {
            ui.spinner();
            ui.label(texts.tr("shell.state.loading"));
            return None;
        };
        for (label, value) in [
            ("settings.issuer.legal_name", &view.legal_name),
            ("settings.issuer.address", &view.address),
        ] {
            match value {
                Some(value) => form::read_only(ui, texts.tr(label), value),
                None => missing(ui, label, texts),
            }
        }
        for (label, value) in [
            ("settings.issuer.country", &view.country),
            ("settings.issuer.vat_id", &view.vat_id),
            ("settings.issuer.tax_code", &view.tax_code),
            ("settings.issuer.email", &view.email),
            ("settings.issuer.phone", &view.phone),
            ("settings.issuer.payment_details", &view.payment_details),
        ] {
            if let Some(value) = value {
                form::read_only(ui, texts.tr(label), value);
            }
        }
        let edit = ui.button(texts.tr("settings.issuer.edit")).clicked();
        edit.then_some(Intent::Edit)
    }

    /// The editor, which takes the page: the fields and the failure scroll
    /// above the fixed bar (`PageLayout::OwnScroll`).
    pub fn show_editor(&mut self, ui: &mut egui::Ui, cx: &mut Context) {
        let texts = cx.texts;
        let (saving, dirty) = (self.is_saving(), self.is_dirty());
        let Some(editor) = &mut self.editor else {
            return;
        };
        let body = |ui: &mut egui::Ui| {
            ui.strong(texts.tr("settings.issuer.edit"));
            fields(ui, editor, texts);
            if let Some(failure) = editor.failure {
                let color = ui.visuals().error_fg_color;
                ui.colored_label(color, format!("⚠ {}", failure.message(texts)));
                if let Some(detail) = failure.detail(texts) {
                    ui.label(detail);
                }
            }
        };
        let bar = |ui: &mut egui::Ui| form::commit_bar(ui, dirty, saving, texts);
        let id = egui::Id::new("settings-issuer-editor");
        match form::editor(ui, id, body, bar).1 {
            Some(Commit::Save) => self.save(cx),
            Some(Commit::Cancel) => cx.leave_editor(),
            None => return,
        }
        ui.ctx().request_repaint();
    }
}

fn missing(ui: &mut egui::Ui, field: &'static str, texts: &'static Catalog) {
    let color = ui.visuals().warn_fg_color;
    let text = texts.tr_args("settings.issuer.missing", &[("field", texts.tr(field))]);
    ui.colored_label(color, format!("⚠ {text}"));
}

fn fields(ui: &mut egui::Ui, editor: &mut Editor, texts: &'static Catalog) {
    let blank_name = editor.refused && editor.entries.blank_name();
    let blank_address = editor.refused && editor.entries.blank_address();
    if blank_name {
        missing(ui, "settings.issuer.legal_name", texts);
    }
    if blank_address {
        missing(ui, "settings.issuer.address", texts);
    }
    let focus = std::mem::take(&mut editor.focus);
    let first_is_address = editor.refused && !blank_name && blank_address;
    let field = |label: &'static str, required, blank: bool, focus| Field {
        label: texts.tr(label),
        required,
        error: blank.then_some(FieldReason::Required),
        focus,
    };
    let entries = &mut editor.entries;
    let name = field(
        "settings.issuer.legal_name",
        true,
        blank_name,
        focus && !first_is_address,
    );
    form::text(ui, name, &mut entries.legal_name, texts);
    let address = field(
        "settings.issuer.address",
        true,
        blank_address,
        focus && first_is_address,
    );
    form::multiline(ui, address, &mut entries.address, texts);
    for (label, value) in [
        ("settings.issuer.country", &mut entries.country),
        ("settings.issuer.vat_id", &mut entries.vat_id),
        ("settings.issuer.tax_code", &mut entries.tax_code),
        ("settings.issuer.email", &mut entries.email),
        ("settings.issuer.phone", &mut entries.phone),
    ] {
        form::text(ui, field(label, false, false, false), value, texts);
    }
    let payment = field("settings.issuer.payment_details", false, false, false);
    form::multiline(ui, payment, &mut entries.payment_details, texts);
    if editor.has_logo {
        ui.label(texts.tr("settings.issuer.logo_stored"));
        let label = texts.tr("settings.issuer.remove_logo");
        ui.checkbox(&mut entries.remove_logo, label);
    }
    let logo = field("settings.issuer.logo_path", false, false, false);
    form::text(ui, logo, &mut entries.logo_path, texts);
}
