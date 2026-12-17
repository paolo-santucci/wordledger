//! V120: which template a document would use. The explicit choice comes first,
//! then the client default, then the global one. An incompatible or missing
//! default is reported and the resolution is left empty: the global default is
//! offered as an explicit choice and never substituted (OD-6). Defaults pin a
//! version (OD-9).
// <!-- CANON GAP: V120 belongs to a parent document, which this module cannot
// see. It is opened for a type, a client and a language by choose_for, and its
// answer is read with choice; the parent decides what Use template means. -->

use eframe::egui;
use wl_backend_api::{
    ClientId, DocumentType, Incompatibility, Language, Resolution, ResolutionStep, TemplateRow,
    TemplateVersionRef,
};

use super::defaults::candidates;
use super::labels;
use super::worker::{Reply, Request};
use crate::features::Context;
use crate::i18n::Catalog;
use crate::messages::Failure;
use crate::widgets::form;
use crate::widgets::paged::Remote;
use crate::widgets::status::{self, Tone};
use crate::worker::{Command, RequestTag};

pub const CHOOSE: &str = "templates_choose";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Intent {
    /// Opens the catalogue, where a template is added or published.
    OpenCatalogue,
}

type Question = (DocumentType, Option<ClientId>, Language);

/// The resolution with the client default, and the global one beside it.
type Answer = (Resolution, Resolution);

pub struct Chooser {
    doc_type: DocumentType,
    language: Language,
    client: Option<ClientId>,
    explicit: Option<TemplateVersionRef>,
    chosen: Option<TemplateVersionRef>,
    answer: Remote<Answer>,
    asked: Option<Question>,
}

impl Default for Chooser {
    fn default() -> Self {
        Self {
            doc_type: DocumentType::Invoice,
            language: Language::default(),
            client: None,
            explicit: None,
            chosen: None,
            answer: Remote::default(),
            asked: None,
        }
    }
}

impl Chooser {
    #[cfg(test)]
    pub fn open(&mut self, doc_type: DocumentType, client: Option<ClientId>, language: Language) {
        self.doc_type = doc_type;
        self.client = client;
        self.language = language;
        self.explicit = None;
        self.chosen = None;
        self.asked = None;
        self.answer.invalidate();
    }

    #[cfg(test)]
    pub fn choice(&self) -> Option<TemplateVersionRef> {
        self.chosen
    }

    /// What the library resolved for the document, with no substitution.
    pub fn resolved(&self) -> Option<TemplateVersionRef> {
        self.answer.value()?.0.resolved
    }

    /// Use template needs a choice or a resolution.
    pub fn can_use(&self) -> bool {
        self.explicit.or(self.resolved()).is_some()
    }

    pub fn invalidate(&mut self) {
        self.answer.invalidate();
        self.asked = None;
    }

    fn question(&self) -> Question {
        (self.doc_type, self.client, self.language)
    }

    pub fn needs_load(&self) -> bool {
        self.asked != Some(self.question()) && !self.answer.is_loading()
    }

    pub fn load(&mut self, cx: &mut Context) {
        self.asked = Some(self.question());
        let tag = self.answer.begin(cx.tags, CHOOSE);
        cx.send(Command::Templates(
            tag,
            Request::Choose {
                doc_type: self.doc_type,
                client: self.client,
                language: self.language,
            },
        ));
    }

    pub fn apply(&mut self, tag: RequestTag, result: Result<Reply, Failure>) {
        let result = result.and_then(|reply| match reply {
            Reply::Chosen { effective, global } => Ok((effective, global)),
            _ => Err(Failure::BackendUnavailable),
        });
        self.answer.accept(tag, result);
    }

    pub fn show(
        &mut self,
        ui: &mut egui::Ui,
        rows: &[TemplateRow],
        ui_language: Language,
        texts: &'static Catalog,
    ) -> Option<Intent> {
        ui.heading(texts.tr("templates.resolve.title"));
        self.inputs(ui, rows, ui_language, texts);
        if let Some(failure) = self.answer.failure() {
            labels::failure(ui, failure, texts);
        }
        if self.answer.is_loading() {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label(texts.tr("shell.state.loading"));
            });
        }
        let (effective, global) = self.answer.value().cloned()?;
        let intent = self.readouts(ui, (&effective, &global), rows, ui_language, texts);
        if ui
            .add_enabled(
                self.can_use(),
                egui::Button::new(texts.tr("templates.resolve.use")),
            )
            .clicked()
        {
            self.chosen = self.explicit.or(effective.resolved);
        }
        intent
    }

    fn inputs(
        &mut self,
        ui: &mut egui::Ui,
        rows: &[TemplateRow],
        ui_language: Language,
        texts: &'static Catalog,
    ) {
        let before = (self.doc_type, self.language);
        let type_label = ui.label(texts.tr("templates.resolve.doc_type"));
        let combo = egui::ComboBox::from_id_salt("templates-resolve-type")
            .selected_text(texts.tr(labels::doc_type(self.doc_type)))
            .show_ui(ui, |ui| {
                for doc_type in DocumentType::ALL {
                    let name = texts.tr(labels::doc_type(doc_type));
                    ui.selectable_value(&mut self.doc_type, doc_type, name);
                }
            });
        combo.response.labelled_by(type_label.id);
        let language_label = ui.label(texts.tr("templates.resolve.locale"));
        let combo = egui::ComboBox::from_id_salt("templates-resolve-locale")
            .selected_text(texts.tr(labels::language(self.language)))
            .show_ui(ui, |ui| {
                for language in [Language::It, Language::En] {
                    let name = texts.tr(labels::language(language));
                    ui.selectable_value(&mut self.language, language, name);
                }
            });
        combo.response.labelled_by(language_label.id);
        if before != (self.doc_type, self.language) {
            self.explicit = None;
            self.chosen = None;
        }
        self.explicit_selector(ui, rows, ui_language, texts);
    }

    fn explicit_selector(
        &mut self,
        ui: &mut egui::Ui,
        rows: &[TemplateRow],
        ui_language: Language,
        texts: &'static Catalog,
    ) {
        let label = ui.label(texts.tr("templates.resolve.explicit"));
        let shown = match self.explicit {
            Some(reference) => labels::version_text(reference, rows, ui_language, texts),
            None => texts.tr("templates.defaults.not_set").to_owned(),
        };
        let combo = egui::ComboBox::from_id_salt("templates-resolve-explicit")
            .selected_text(shown)
            .show_ui(ui, |ui| {
                ui.selectable_value(
                    &mut self.explicit,
                    None,
                    texts.tr("templates.defaults.not_set"),
                );
                for candidate in candidates(self.doc_type, rows) {
                    let text = labels::version_text(candidate, rows, ui_language, texts);
                    ui.selectable_value(&mut self.explicit, Some(candidate), text);
                }
            });
        combo.response.labelled_by(label.id);
    }

    fn readouts(
        &mut self,
        ui: &mut egui::Ui,
        (effective, global): (&Resolution, &Resolution),
        rows: &[TemplateRow],
        ui_language: Language,
        texts: &'static Catalog,
    ) -> Option<Intent> {
        let version = |reference| labels::version_text(reference, rows, ui_language, texts);
        if self.client.is_some() {
            let client = candidate_text(effective, ResolutionStep::Client, &version, texts);
            form::read_only(ui, texts.tr("templates.resolve.client_default"), &client);
        }
        let global_text = candidate_text(global, ResolutionStep::Global, &version, texts);
        form::read_only(
            ui,
            texts.tr("templates.resolve.global_default"),
            &global_text,
        );
        let resolved = match (self.explicit, effective.resolved, effective.source) {
            (Some(reference), _, _) => {
                let source = texts.tr(labels::step(ResolutionStep::Explicit));
                format!("{} · {source}", version(reference))
            }
            (None, Some(reference), Some(step)) => {
                format!("{} · {}", version(reference), texts.tr(labels::step(step)))
            }
            _ => texts.tr("templates.resolve.unresolved").to_owned(),
        };
        form::read_only(ui, texts.tr("templates.resolve.resolved"), &resolved);
        self.compatibility(ui, effective, texts);
        self.offers(ui, effective, global, rows, ui_language, texts)
    }

    fn compatibility(&self, ui: &mut egui::Ui, effective: &Resolution, texts: &'static Catalog) {
        let (tone, text) = if self.explicit.is_some() || effective.resolved.is_some() {
            (Tone::Neutral, texts.tr("templates.defaults.compatible"))
        } else if effective.rejected.is_empty() {
            (Tone::Warning, texts.tr("templates.resolve.unresolved"))
        } else {
            (Tone::Warning, texts.tr("templates.defaults.incompatible"))
        };
        status::label(ui, tone, text);
    }

    fn offers(
        &mut self,
        ui: &mut egui::Ui,
        effective: &Resolution,
        global: &Resolution,
        rows: &[TemplateRow],
        ui_language: Language,
        texts: &'static Catalog,
    ) -> Option<Intent> {
        if effective.resolved.is_none()
            && let Some(offered) = global.resolved
            && self.client.is_some()
        {
            let locale = texts.tr(labels::language(self.language));
            let sentence = texts.tr_args(
                "templates.resolve.incompatible_client",
                &[("locale", locale)],
            );
            ui.label(sentence);
            let name = labels::version_text(offered, rows, ui_language, texts);
            let label = texts.tr_args("templates.resolve.use_global", &[("template", &name)]);
            if ui.button(label).clicked() {
                self.explicit = Some(offered);
            }
        }
        let nothing = candidates(self.doc_type, rows).is_empty()
            && effective.resolved.is_none()
            && global.resolved.is_none();
        if !nothing {
            return None;
        }
        ui.label(texts.tr("templates.resolve.none"));
        let open = ui
            .button(texts.tr("templates.resolve.open_catalogue"))
            .clicked();
        open.then_some(Intent::OpenCatalogue)
    }
}

/// What one step offers: the version, the version and why it cannot be used, or
/// nothing.
fn candidate_text(
    resolution: &Resolution,
    step: ResolutionStep,
    version: &dyn Fn(TemplateVersionRef) -> String,
    texts: &'static Catalog,
) -> String {
    if resolution.source == Some(step)
        && let Some(reference) = resolution.resolved
    {
        return version(reference);
    }
    let rejected = resolution
        .rejected
        .iter()
        .find(|(held, _, _)| *held == step);
    match rejected {
        Some((_, reference, why)) => rejection(version(*reference), *why, texts),
        None => texts.tr("templates.defaults.not_set").to_owned(),
    }
}

fn rejection(name: String, why: Incompatibility, texts: &'static Catalog) -> String {
    format!("{name} — {}", texts.tr(labels::incompatibility(why)))
}
