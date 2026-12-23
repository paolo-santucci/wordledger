//! The templates module (V28 catalogue and defaults, V30 source editor, V91 legacy
//! migration, V117 basic customization, V118 version history, V119 import, V120
//! choosing a template).
//!
//! Its previews use request tags whose view starts with `templates`, which is how
//! their replies find it. Every call of the library runs on the library thread.
//!
//! A tab change keeps what is staged on the Defaults tab, so it loses nothing and
//! asks nothing; leaving the module, or the customization or source page, with
//! unsaved changes goes through the V43 guard of the shell.

mod catalogue;
mod chooser;
mod customize;
mod defaults;
mod editor;
mod history;
mod labels;
mod legacy;
mod lists;
mod preview;
mod transfer;
pub mod worker;

use eframe::egui;
#[cfg(test)]
use wl_backend_api::{ClientId, DocumentType, TemplateVersionRef};
use wl_backend_api::{
    Language, LocalizedText, PreviewPages, TemplateId, TemplateVersionId, TemplateVersionView,
    TemplateView,
};

use crate::features::{Context, Feature, PageLayout};
use crate::messages::Failure;
use crate::widgets::form::Commit;
use crate::widgets::paged::Remote;
use crate::worker::{Command, RequestTag};
use catalogue::Catalogue;
use chooser::Chooser;
use customize::Customize;
use defaults::Defaults;
use editor::Editor;
use legacy::Legacy;
use preview::Preview;
use transfer::{Export, Import};
use worker::{Reply, Request};

const DETAIL: &str = "templates_detail";
const DERIVE: &str = "templates_derive";

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
enum Tab {
    #[default]
    Templates,
    Defaults,
    Resolution,
    Legacy,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
enum Screen {
    #[default]
    Tabs,
    History,
    Customize,
    Editor,
    Import,
    Export,
}

/// What the last action did, said once.
#[derive(Debug, Clone, Copy)]
enum Notice {
    CustomizationSaved(u32),
    Promoted(u32),
    Cloned(u32),
    Discarded,
}

#[derive(Default)]
pub struct Model {
    tab: Tab,
    screen: Screen,
    catalogue: Catalogue,
    defaults: Defaults,
    chooser: Chooser,
    legacy: Legacy,
    /// The template whose versions are open, and what is known of it.
    open: Option<TemplateId>,
    detail: Remote<TemplateView>,
    versions: history::Versions,
    customize: Option<Customize>,
    editor: Option<Editor>,
    import: Import,
    export: Option<Export>,
    preview: Preview,
    deriving: Option<RequestTag>,
    failure: Option<Failure>,
    notice: Option<Notice>,
    cancel_preview: bool,
}

impl Model {
    /// A stale tag must change nothing.
    pub fn apply(&mut self, tag: RequestTag, result: Result<Reply, Failure>) {
        match tag.view {
            catalogue::LIST => self.catalogue.apply(tag, result),
            defaults::LOAD => self.defaults.apply_loaded(tag, result),
            defaults::SAVE => self.defaults.apply_saved(tag, result),
            chooser::CHOOSE => self.chooser.apply(tag, result),
            DETAIL => self.detail_read(tag, result),
            DERIVE => self.derived(tag, result),
            customize::SAVE => self.customization_saved(tag, result),
            editor::FILE
            | editor::EDIT
            | editor::HIGHLIGHT
            | editor::VARIABLES
            | editor::REREAD => {
                self.editor_answer(tag, result);
            }
            transfer::IMPORT => self.imported(tag, result),
            transfer::EXPORT => {
                if let Some(export) = &mut self.export {
                    export.apply(tag, result);
                }
            }
            legacy::CATALOGUE => self.legacy.apply_source(tag, result),
            legacy::MAP => self.legacy.apply_report(tag, result),
            _ => {}
        }
    }

    pub fn apply_preview(&mut self, tag: RequestTag, result: Result<PreviewPages, Failure>) {
        self.preview.apply(tag, result);
    }

    /// Opens V120 for a document of this type, client and language. What the
    /// owner chose is read with [`Self::choice`].
    #[cfg(test)]
    pub fn choose_for(
        &mut self,
        doc_type: DocumentType,
        client: Option<ClientId>,
        language: Language,
    ) {
        self.chooser.open(doc_type, client, language);
        self.tab = Tab::Resolution;
        self.screen = Screen::Tabs;
    }

    /// The version the owner chose with Use template.
    #[cfg(test)]
    pub fn choice(&self) -> Option<TemplateVersionRef> {
        self.chooser.choice()
    }

    fn detail_read(&mut self, tag: RequestTag, result: Result<Reply, Failure>) {
        let result = result.and_then(|reply| match reply {
            Reply::Template(view) => Ok(*view),
            _ => Err(Failure::BackendUnavailable),
        });
        if self.detail.accept(tag, result)
            && let Some(view) = self.detail.value()
        {
            self.versions.loaded(view);
        }
    }

    fn derived(&mut self, tag: RequestTag, result: Result<Reply, Failure>) {
        if self.deriving.take_if(|asked| *asked == tag).is_none() {
            return;
        }
        match result {
            Ok(Reply::Version(draft)) => {
                let Some(view) = self.detail.value() else {
                    return;
                };
                self.notice = Some(Notice::Cloned(draft.reference.version_no));
                self.editor = Some(Editor::open(view, &draft));
                self.preview.clear();
                self.screen = Screen::Editor;
                self.detail.invalidate();
                self.catalogue.invalidate();
            }
            Ok(_) => self.failure = Some(Failure::BackendUnavailable),
            Err(failure) => self.failure = Some(failure),
        }
    }

    fn customization_saved(&mut self, tag: RequestTag, result: Result<Reply, Failure>) {
        let Some(customize) = &mut self.customize else {
            return;
        };
        if let Some(draft) = customize.apply_saved(tag, result) {
            self.notice = Some(Notice::CustomizationSaved(draft.reference.version_no));
            self.leave_to_history();
        }
    }

    fn editor_answer(&mut self, tag: RequestTag, result: Result<Reply, Failure>) {
        let Some(editor) = &mut self.editor else {
            return;
        };
        match editor.apply(tag, result) {
            editor::Outcome::Nothing => {}
            editor::Outcome::Rewritten => self.preview.forget(),
            editor::Outcome::Promoted(version) => {
                self.notice = Some(Notice::Promoted(version.reference.version_no));
                self.leave_to_history();
                self.catalogue.invalidate();
                self.defaults.invalidate();
            }
            editor::Outcome::Discarded => {
                self.notice = Some(Notice::Discarded);
                self.leave_to_history();
                self.catalogue.invalidate();
            }
        }
    }

    fn imported(&mut self, tag: RequestTag, result: Result<Reply, Failure>) {
        // A refused bundle stores nothing, so the catalogue is read again only
        // when one was stored.
        if self.import.apply(tag, result) {
            self.catalogue.invalidate();
        }
    }

    /// Back to the versions of the open template, read again.
    fn leave_to_history(&mut self) {
        self.customize = None;
        self.editor = None;
        self.export = None;
        self.cancel_preview = true;
        self.detail.invalidate();
        self.versions.returning();
        self.screen = Screen::History;
    }

    fn open_template(&mut self, template: TemplateId) {
        self.open = Some(template);
        self.versions = history::Versions::default();
        self.failure = None;
        self.notice = None;
        self.detail.invalidate();
        self.screen = Screen::History;
    }

    fn version_of(&self, id: TemplateVersionId) -> Option<(&TemplateView, &TemplateVersionView)> {
        let view = self.detail.value()?;
        let version = view
            .versions
            .iter()
            .find(|version| version.reference.version == id)?;
        Some((view, version))
    }

    fn dirty_part(&self) -> bool {
        self.defaults.is_dirty()
            || self.customize.as_ref().is_some_and(Customize::is_dirty)
            || self.editor.as_ref().is_some_and(Editor::is_dirty)
    }

    // --- drawing ---------------------------------------------------------------

    fn show_tabs(&mut self, ui: &mut egui::Ui, cx: &mut Context) {
        let texts = cx.texts;
        ui.horizontal(|ui| {
            let tabs = [
                (Tab::Templates, "templates.tab.templates"),
                (Tab::Defaults, "templates.tab.defaults"),
                (Tab::Resolution, "templates.tab.resolution"),
                (Tab::Legacy, "templates.tab.legacy"),
            ];
            for (tab, context) in tabs {
                ui.selectable_value(&mut self.tab, tab, texts.tr(context));
            }
        });
        ui.separator();
        match self.tab {
            Tab::Templates => self.show_catalogue(ui, cx),
            Tab::Defaults => self.show_defaults(ui, cx),
            Tab::Resolution => {
                let intent = self
                    .chooser
                    .show(ui, self.catalogue.rows(), cx.language, texts);
                if intent.is_some() {
                    self.tab = Tab::Templates;
                }
            }
            Tab::Legacy => {
                if let Some(legacy::Intent::OpenDraft(template)) = self.legacy.show(ui, cx) {
                    self.open_template(template);
                }
            }
        }
    }

    fn show_catalogue(&mut self, ui: &mut egui::Ui, cx: &mut Context) {
        let language = cx.language;
        match self.catalogue.show(ui, &self.defaults, language, cx) {
            Some(catalogue::Intent::Import) => {
                self.import.reset();
                self.screen = Screen::Import;
            }
            Some(catalogue::Intent::Open(template)) => self.open_template(template),
            Some(catalogue::Intent::SetDefault(doc_type, version)) => {
                self.defaults.stage(doc_type, Some(version));
                self.tab = Tab::Defaults;
            }
            None => {}
        }
    }

    fn show_defaults(&mut self, ui: &mut egui::Ui, cx: &mut Context) {
        let language = cx.language;
        let rows = self.catalogue.rows();
        match self.defaults.show(ui, rows, language, cx.texts) {
            Some(Commit::Save) => self.defaults.save(cx),
            Some(Commit::Cancel) => self.defaults.discard(),
            None => {}
        }
    }

    fn show_history(&mut self, ui: &mut egui::Ui, cx: &mut Context) {
        let texts = cx.texts;
        if let Some(failure) = self.failure {
            labels::failure(ui, failure, texts);
        }
        self.show_notice(ui, texts);
        if let Some(failure) = self.detail.failure() {
            labels::failure(ui, failure, texts);
            if ui.button(texts.tr("shell.state.retry")).clicked() {
                self.detail.invalidate();
            }
            if ui.button(texts.tr("templates.history.back")).clicked() {
                self.screen = Screen::Tabs;
            }
            return;
        }
        let Some(view) = self.detail.value() else {
            ui.spinner();
            return;
        };
        let held = self.defaults.default_version(view.row.id);
        let intent = history::show(ui, view, &mut self.versions, held, cx.language, texts);
        if let Some(intent) = intent {
            self.history_intent(intent, cx);
        }
    }

    fn show_notice(&self, ui: &mut egui::Ui, texts: &'static crate::i18n::Catalog) {
        let Some(notice) = self.notice else {
            return;
        };
        let (context, number) = match notice {
            Notice::CustomizationSaved(n) => ("templates.notice.customized", n),
            Notice::Promoted(n) => ("templates.notice.promoted", n),
            Notice::Cloned(n) => ("templates.notice.cloned", n),
            Notice::Discarded => ("templates.notice.discarded", 0),
        };
        let number = labels::version_no(number);
        ui.label(texts.tr_args(context, &[("version", &number)]));
    }

    fn history_intent(&mut self, intent: history::Intent, cx: &mut Context) {
        use history::Intent;
        self.notice = None;
        self.failure = None;
        match intent {
            Intent::Back => {
                self.open = None;
                self.catalogue.returning();
                self.screen = Screen::Tabs;
            }
            Intent::Customize(id) => self.start_customize(id, cx.language),
            Intent::CloneDraft(id) => self.clone_draft(id, cx),
            Intent::Edit(id) => self.start_editor(id),
            Intent::SelectDefault(id) => self.stage_default(id),
            Intent::Export(id) => {
                if let Some((_, version)) = self.version_of(id) {
                    self.export = Some(Export::new(version.reference));
                    self.screen = Screen::Export;
                }
            }
        }
    }

    fn start_customize(&mut self, id: TemplateVersionId, language: Language) {
        let Some((view, version)) = self.version_of(id) else {
            return;
        };
        let customize = Customize::new(version, view.row.doc_type, &view.parameters, language);
        self.customize = Some(customize);
        self.preview.clear();
        self.screen = Screen::Customize;
    }

    fn start_editor(&mut self, id: TemplateVersionId) {
        let Some((view, version)) = self.version_of(id) else {
            return;
        };
        self.editor = Some(Editor::open(view, version));
        self.preview.clear();
        self.screen = Screen::Editor;
    }

    fn stage_default(&mut self, id: TemplateVersionId) {
        let Some((view, version)) = self.version_of(id) else {
            return;
        };
        let (doc_type, reference) = (view.row.doc_type, version.reference);
        self.defaults.stage(doc_type, Some(reference));
        self.tab = Tab::Defaults;
        self.screen = Screen::Tabs;
    }

    fn clone_draft(&mut self, id: TemplateVersionId, cx: &mut Context) {
        let Some(view) = self.detail.value() else {
            return;
        };
        if self.deriving.is_some() {
            return;
        }
        let name = copy_of(&view.row.name);
        let tag = cx.tags.next(DERIVE);
        self.deriving = Some(tag);
        cx.send(Command::Templates(tag, Request::Derive { from: id, name }));
    }

    fn show_customize(&mut self, ui: &mut egui::Ui, cx: &mut Context) {
        let Some(customize) = &mut self.customize else {
            return;
        };
        let Some(intent) = customize.show(ui, &mut self.preview, cx) else {
            return;
        };
        match intent {
            customize::Intent::Back => cx.leave_editor(),
            customize::Intent::Save => customize.save(cx),
            customize::Intent::Reset => customize.reset(),
            customize::Intent::EditSource => {
                let id = customize.base.version;
                self.customize = None;
                self.screen = Screen::History;
                self.clone_draft(id, cx);
            }
        }
    }

    fn show_editor(&mut self, ui: &mut egui::Ui, cx: &mut Context) {
        let Some(editor) = &mut self.editor else {
            return;
        };
        if editor.show(ui, &mut self.preview, cx) == Some(editor::Intent::Back) {
            cx.leave_editor();
        }
    }

    fn show_import(&mut self, ui: &mut egui::Ui, cx: &mut Context) {
        match self.import.show(ui, cx) {
            Some(transfer::Intent::Back) => self.screen = Screen::Tabs,
            Some(transfer::Intent::OpenDraft(template)) => self.open_template(template),
            None => {}
        }
    }

    fn show_export(&mut self, ui: &mut egui::Ui, cx: &mut Context) {
        let Some(export) = &mut self.export else {
            return;
        };
        if export.show(ui, cx) == Some(transfer::Intent::Back) {
            self.export = None;
            self.screen = Screen::History;
        }
    }

    /// The reads the screen is missing.
    fn load(&mut self, cx: &mut Context) {
        self.catalogue.load(cx);
        let wants_defaults = match self.screen {
            Screen::Tabs => matches!(self.tab, Tab::Templates | Tab::Defaults),
            Screen::History => true,
            _ => false,
        };
        if wants_defaults && self.defaults.needs_load(cx.language) {
            self.defaults.load(cx);
        }
        if self.screen == Screen::Tabs && self.tab == Tab::Resolution && self.chooser.needs_load() {
            self.chooser.load(cx);
        }
        if self.screen == Screen::History
            && let Some(template) = self.open
            && self.detail.needs_load()
        {
            let tag = self.detail.begin(cx.tags, DETAIL);
            cx.send(Command::Templates(tag, Request::Get(template)));
        }
        if std::mem::take(&mut self.cancel_preview) {
            cx.send(Command::CancelPreview);
        }
    }
}

/// The name of a clone: the name of the template and a note that it is a copy.
fn copy_of(name: &LocalizedText) -> LocalizedText {
    LocalizedText {
        it: format!("{} (copia)", name.it),
        en: format!("{} (copy)", name.en),
    }
}

impl Feature for Model {
    fn show(&mut self, ui: &mut egui::Ui, cx: &mut Context) {
        match self.screen {
            Screen::Tabs => self.show_tabs(ui, cx),
            Screen::History => self.show_history(ui, cx),
            Screen::Customize => self.show_customize(ui, cx),
            Screen::Editor => self.show_editor(ui, cx),
            Screen::Import => self.show_import(ui, cx),
            Screen::Export => self.show_export(ui, cx),
        }
        self.load(cx);
    }

    fn invalidate(&mut self) {
        self.catalogue.invalidate();
        self.defaults.invalidate();
        self.chooser.invalidate();
        self.legacy.invalidate();
        self.detail.invalidate();
        self.import.invalidate();
        if let Some(export) = &mut self.export {
            export.invalidate();
        }
        if let Some(customize) = &mut self.customize {
            customize.invalidate();
        }
        if let Some(editor) = &mut self.editor {
            editor.invalidate();
        }
        self.deriving = None;
    }

    fn page_layout(&self) -> PageLayout {
        match (self.screen, self.tab) {
            (Screen::Tabs, Tab::Defaults) => PageLayout::OwnScroll,
            _ => PageLayout::ShellScroll,
        }
    }

    fn is_dirty(&self) -> bool {
        self.dirty_part()
    }

    fn is_saving(&self) -> bool {
        self.defaults.is_saving()
            || self.customize.as_ref().is_some_and(Customize::is_saving)
            || self.editor.as_ref().is_some_and(Editor::is_saving)
    }

    fn save(&mut self, cx: &mut Context) {
        if let Some(editor) = self.editor.as_mut().filter(|editor| editor.is_dirty()) {
            editor.save(cx);
        } else if let Some(customize) = self.customize.as_mut().filter(|c| c.is_dirty()) {
            customize.save(cx);
        } else {
            self.defaults.save(cx);
        }
    }

    fn discard(&mut self) {
        if let Some(editor) = &mut self.editor {
            editor.discard_edits();
        }
        if let Some(customize) = &mut self.customize {
            customize.reset();
        }
        self.defaults.discard();
    }

    fn close_editor(&mut self) {
        match self.screen {
            Screen::Customize | Screen::Editor | Screen::Export => self.leave_to_history(),
            Screen::Import => self.screen = Screen::Tabs,
            Screen::Tabs | Screen::History => {}
        }
    }
}

#[cfg(test)]
mod templates_tests;
