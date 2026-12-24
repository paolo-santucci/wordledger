//! V117: basic customization. Only the parameters the template declares are
//! edited, each with a typed control; the entries are previewed as they are
//! typed and become a new draft version only when saved. The source is never
//! rewritten.
// <!-- CANON GAP: C85 names a logo, a font and a section control, and C34 a path
// chooser. A parameter is a colour, a decimal, an integer, a switch, a choice or
// text; there is no logo or font parameter, and a template cannot supply fonts. -->
// <!-- CANON GAP: whether a decimal lies in its declared range is the library's
// to say; the form shows the range and shows the library's refusal. -->

use eframe::egui;
use wl_backend_api::input::{ForLanguage, RegionalFormat, format_decimal};
use wl_backend_api::{
    DocumentType, FieldId, FieldReason, Language, ParamValue, ParamValues, ParameterKind,
    ParameterView, PreviewRequest, PreviewSource, TemplateVersionRef, TemplateVersionView,
};

use super::labels;
use super::preview::{Preview, WINDOW};
use super::worker::{Reply, Request};
use crate::features::Context;
use crate::forms::input::Input;
use crate::i18n::Catalog;
use crate::messages::Failure;
use crate::widgets::form::{self, Field};
use crate::worker::{Command, RequestTag};

pub const SAVE: &str = "templates_customize";

/// One parameter as typed.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Entry {
    key: String,
    text: String,
    flag: bool,
}

pub struct Customize {
    pub base: TemplateVersionRef,
    doc_type: DocumentType,
    languages: Vec<Language>,
    parameters: Vec<ParameterView>,
    entries: Vec<Entry>,
    /// The entries no parameter has been changed from.
    baseline: Vec<Entry>,
    errors: Vec<(String, FieldReason)>,
    focus: Option<String>,
    /// The values the last preview was asked for.
    previewed: Option<ParamValues>,
    saving: Option<RequestTag>,
    failure: Option<Failure>,
}

impl Customize {
    pub fn new(
        version: &TemplateVersionView,
        doc_type: DocumentType,
        parameters: &[ParameterView],
        language: Language,
    ) -> Self {
        let entries: Vec<Entry> = parameters
            .iter()
            .map(|parameter| declared(parameter, language))
            .collect();
        Self {
            base: version.reference,
            doc_type,
            languages: version.languages.clone(),
            parameters: parameters.to_vec(),
            baseline: entries.clone(),
            entries,
            errors: Vec::new(),
            focus: None,
            previewed: None,
            saving: None,
            failure: None,
        }
    }

    pub fn is_dirty(&self) -> bool {
        self.entries != self.baseline
    }

    pub fn is_saving(&self) -> bool {
        self.saving.is_some()
    }

    pub fn reset(&mut self) {
        self.entries.clone_from(&self.baseline);
        self.errors.clear();
        self.failure = None;
    }

    /// What the entries mean, or which ones cannot be read.
    fn values(&self, language: Language) -> Result<ParamValues, Vec<(String, FieldReason)>> {
        let mut values = ParamValues::new();
        let mut errors = Vec::new();
        for (parameter, entry) in self.parameters.iter().zip(&self.entries) {
            match value_of(parameter, entry, language) {
                Ok(value) => {
                    values.insert(parameter.key.clone(), value);
                }
                Err(reason) => errors.push((parameter.key.clone(), reason)),
            }
        }
        if errors.is_empty() {
            Ok(values)
        } else {
            Err(errors)
        }
    }

    /// Sends one save; unreadable entries send none.
    pub fn save(&mut self, cx: &mut Context) {
        if self.saving.is_some() || self.parameters.is_empty() {
            return;
        }
        match self.values(cx.language) {
            Ok(params) => {
                self.errors.clear();
                self.failure = None;
                let tag = cx.tags.next(SAVE);
                self.saving = Some(tag);
                let from = self.base.version;
                cx.send(Command::Templates(tag, Request::Customize { from, params }));
            }
            Err(errors) => {
                self.focus = errors.first().map(|(key, _)| key.clone());
                self.errors = errors;
            }
        }
    }

    /// The saved draft, or why it was refused. The entries stay either way.
    pub fn apply_saved(
        &mut self,
        tag: RequestTag,
        result: Result<Reply, Failure>,
    ) -> Option<TemplateVersionView> {
        if self.saving != Some(tag) {
            return None;
        }
        self.saving = None;
        match result {
            Ok(Reply::Version(view)) => Some(*view),
            Ok(_) => {
                self.failure = Some(Failure::BackendUnavailable);
                None
            }
            Err(failure) => {
                self.failure = Some(failure);
                None
            }
        }
    }

    pub fn invalidate(&mut self) {
        if self.saving.take().is_some() {
            self.failure = Some(Failure::BackendUnavailable);
        }
    }

    /// Asks for a preview of the entries when they changed and can be read.
    fn preview_if_changed(&mut self, preview: &mut Preview, cx: &mut Context) {
        let Ok(values) = self.values(cx.language) else {
            return;
        };
        if self.previewed.as_ref() == Some(&values) {
            return;
        }
        self.previewed = Some(values.clone());
        let request = self.preview_request(Some(values), preview.window(), cx.language);
        preview.request(cx, request);
    }

    pub fn preview_request(
        &self,
        params: Option<ParamValues>,
        first_page: u32,
        ui_language: Language,
    ) -> PreviewRequest {
        let language = if self.languages.contains(&ui_language) {
            ui_language
        } else {
            self.languages.first().copied().unwrap_or(ui_language)
        };
        PreviewRequest {
            source: PreviewSource::Sample(self.doc_type),
            doc_type: Some(self.doc_type),
            period: None,
            template: Some(self.base.version),
            params,
            language,
            first_page,
            last_page: first_page + WINDOW - 1,
            pixels_per_pt: "1".to_owned(),
        }
    }

    /// What the form asks of the module.
    pub fn show(
        &mut self,
        ui: &mut egui::Ui,
        preview: &mut Preview,
        cx: &mut Context,
    ) -> Option<Intent> {
        let texts = cx.texts;
        let mut intent = None;
        if ui.button(texts.tr("templates.customize.back")).clicked() {
            intent = Some(Intent::Back);
        }
        ui.heading(texts.tr("templates.customize.title"));
        if let Some(failure) = self.failure {
            self.refusal(ui, failure, texts);
        }
        if self.parameters.is_empty() {
            ui.label(texts.tr("templates.customize.none"));
            if ui
                .button(texts.tr("templates.customize.edit_source"))
                .clicked()
            {
                intent = Some(Intent::EditSource);
            }
            return intent;
        }
        super::preview::panes(
            ui,
            &mut (&mut *self, &mut *preview, &mut *cx, &mut intent),
            |(this, _, cx, intent), ui| **intent = this.fields(ui, cx).or(**intent),
            |(this, preview, cx, _), ui| {
                if let Some(first) = preview.show(ui, texts) {
                    // Another page of what is previewed, not of what is half typed.
                    let values = this.previewed.clone();
                    preview.request(cx, this.preview_request(values, first, cx.language));
                }
            },
        );
        self.preview_if_changed(preview, cx);
        intent
    }

    fn refusal(&self, ui: &mut egui::Ui, failure: Failure, texts: &'static Catalog) {
        labels::failure(ui, failure, texts);
        if matches!(
            failure,
            Failure::Backend(wl_backend_api::BackendError::TemplateInvalid)
        ) {
            ui.label(texts.tr("templates.customize.out_of_range"));
        }
    }

    fn fields(&mut self, ui: &mut egui::Ui, cx: &mut Context) -> Option<Intent> {
        let texts = cx.texts;
        let language = cx.language;
        for index in 0..self.parameters.len() {
            self.field(ui, index, language, texts);
        }
        let mut intent = None;
        ui.horizontal(|ui| {
            if ui.button(texts.tr("templates.customize.reset")).clicked() {
                intent = Some(Intent::Reset);
            }
            let save = egui::Button::new(texts.tr("templates.customize.save"));
            if ui.add_enabled(self.saving.is_none(), save).clicked() {
                intent = Some(Intent::Save);
            }
        });
        if self.saving.is_some() {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label(texts.tr("shell.commit.saving"));
            });
        }
        intent
    }

    fn field(
        &mut self,
        ui: &mut egui::Ui,
        index: usize,
        language: Language,
        texts: &'static Catalog,
    ) {
        let parameter = &self.parameters[index];
        let entry = &mut self.entries[index];
        let label = labels::localized(&parameter.label, language);
        let key = parameter.key.as_str();
        let error = self.errors.iter().find(|(k, _)| k == key).map(|(_, r)| *r);
        let focus = self.focus.as_deref() == Some(key);
        if focus {
            self.focus = None;
        }
        let field = Field {
            label,
            required: false,
            error,
            focus,
        };
        match parameter.kind {
            ParameterKind::Boolean => {
                ui.checkbox(&mut entry.flag, label);
            }
            ParameterKind::Choice => choice(ui, parameter, entry, label),
            ParameterKind::Decimal => {
                form::number(ui, field, &mut entry.text, "", texts);
            }
            ParameterKind::Colour | ParameterKind::Integer | ParameterKind::Text => {
                form::text(ui, field, &mut entry.text, texts);
            }
        }
        hint(ui, parameter, entry, language, texts);
    }
}

fn choice(ui: &mut egui::Ui, parameter: &ParameterView, entry: &mut Entry, label: &str) {
    let name = crate::widgets::form::caption(ui, label);
    let combo = egui::ComboBox::from_id_salt(("templates-choice", &parameter.key))
        .selected_text(entry.text.clone())
        .show_ui(ui, |ui| {
            for option in &parameter.choices {
                ui.selectable_value(&mut entry.text, option.clone(), option);
            }
        });
    combo.response.labelled_by(name.id);
}

/// The range, the length or the colour form a parameter declares.
fn hint(
    ui: &mut egui::Ui,
    parameter: &ParameterView,
    entry: &Entry,
    language: Language,
    texts: &'static Catalog,
) {
    match (parameter.kind, &parameter.min, &parameter.max) {
        (ParameterKind::Decimal | ParameterKind::Integer, Some(min), Some(max)) => {
            let shown = |text: &str| shown_decimal(text, language);
            let (min, max) = (shown(min), shown(max));
            let args = [("min", min.as_str()), ("max", max.as_str())];
            ui.weak(texts.tr_args("templates.customize.range", &args));
        }
        (ParameterKind::Colour, _, _) => {
            ui.weak(texts.tr("templates.customize.colour_hint"));
        }
        (ParameterKind::Text, _, _) => {
            let used = entry.text.chars().count().to_string();
            let most = parameter.max_chars.map(|n| n.to_string());
            if let Some(most) = most {
                let args = [("used", used.as_str()), ("max", most.as_str())];
                ui.weak(texts.tr_args("templates.customize.length", &args));
            }
        }
        _ => {}
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Intent {
    Back,
    Save,
    Reset,
    /// A template with no parameters is edited as source only.
    EditSource,
}

fn shown_decimal(text: &str, language: Language) -> String {
    let format = RegionalFormat::for_language(language);
    format_decimal(format, text).unwrap_or_else(|_| text.to_owned())
}

/// The entry a parameter starts from: its declared default.
fn declared(parameter: &ParameterView, language: Language) -> Entry {
    let (text, flag) = match (&parameter.default, parameter.kind) {
        (ParamValue::Boolean(flag), _) => (String::new(), *flag),
        (ParamValue::Integer(number), _) => (number.to_string(), false),
        (ParamValue::Text(text), ParameterKind::Decimal) => (shown_decimal(text, language), false),
        (ParamValue::Text(text), _) => (text.clone(), false),
    };
    Entry {
        key: parameter.key.clone(),
        text,
        flag,
    }
}

/// The value of one entry, or why it cannot be read.
fn value_of(
    parameter: &ParameterView,
    entry: &Entry,
    language: Language,
) -> Result<ParamValue, FieldReason> {
    match parameter.kind {
        ParameterKind::Boolean => Ok(ParamValue::Boolean(entry.flag)),
        ParameterKind::Integer => match entry.text.trim().parse::<i64>() {
            Ok(number) => Ok(ParamValue::Integer(number)),
            Err(_) => Err(FieldReason::Malformed),
        },
        ParameterKind::Decimal => {
            let mut input = Input::new(language);
            // The field is only named for the error, which is not used.
            let read = input.decimal(FieldId::DocumentTemplate, &entry.text);
            match (read, input.finish(())) {
                (Some(decimal), Ok(())) => Ok(ParamValue::Text(decimal)),
                (None, Ok(())) => Err(FieldReason::Required),
                (_, Err(_)) => Err(FieldReason::Malformed),
            }
        }
        ParameterKind::Colour | ParameterKind::Choice | ParameterKind::Text => {
            Ok(ParamValue::Text(entry.text.trim().to_owned()))
        }
    }
}
