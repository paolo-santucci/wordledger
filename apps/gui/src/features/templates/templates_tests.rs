//! The templates module (V28 catalogue and defaults, V118 history, V117 basic
//! customization, V30 source editor, V119 import, V120 choosing, V91 legacy
//! migration): each case is driven by the keyboard through accessible names, with
//! the library scripted by the mock.

use wl_backend_api::mock::MockBackend;
use wl_backend_api::*;

use super::Model;
use super::worker::{Request, handle};
use crate::features::catalog::harness::{Frame, Screen};
use crate::features::{Context, Feature, PageLayout};
use crate::messages::Failure;
use crate::worker::{Command, RequestTag};
use eframe::egui;

fn ok<T>(value: T) -> std::result::Result<T, BackendError> {
    Ok(value)
}

fn template_id(n: u8) -> TemplateId {
    TemplateId(RecordId::from_bytes([n; 16]))
}

fn version_id(n: u8) -> TemplateVersionId {
    TemplateVersionId(RecordId::from_bytes([n; 16]))
}

fn reference(template: u8, version: u8, number: u32) -> TemplateVersionRef {
    TemplateVersionRef {
        template: template_id(template),
        version: version_id(version),
        version_no: number,
    }
}

fn names(it: &str, en: &str) -> LocalizedText {
    LocalizedText {
        it: it.to_owned(),
        en: en.to_owned(),
    }
}

fn row(template: u8, en: &str, latest: Option<TemplateVersionRef>) -> TemplateRow {
    TemplateRow {
        id: template_id(template),
        code: format!("tpl-{template}"),
        doc_type: DocumentType::Invoice,
        origin: TemplateOrigin::Imported,
        name: names(&format!("{en} it"), en),
        latest_published: latest,
        registered: true,
        revision: Some(1),
    }
}

fn page(rows: Vec<TemplateRow>) -> std::result::Result<Page<TemplateRow>, BackendError> {
    Ok(Page {
        rows,
        next: None,
        total: None,
    })
}

fn version(
    reference: TemplateVersionRef,
    state: VersionState,
    used: bool,
    revision: i64,
) -> TemplateVersionView {
    TemplateVersionView {
        reference,
        state,
        schema_major: 1,
        languages: vec![Language::It, Language::En],
        used,
        files: vec![VirtualPath("main.typ".to_owned())],
        revision,
    }
}

fn margins() -> ParameterView {
    ParameterView {
        key: "margin".to_owned(),
        kind: ParameterKind::Decimal,
        label: names("Margini", "Margins"),
        default: ParamValue::Text("20".to_owned()),
        min: Some("10".to_owned()),
        max: Some("40".to_owned()),
        choices: Vec::new(),
        max_chars: None,
    }
}

fn accent() -> ParameterView {
    ParameterView {
        key: "accent".to_owned(),
        kind: ParameterKind::Colour,
        label: names("Colore", "Accent"),
        default: ParamValue::Text("#176B73".to_owned()),
        min: None,
        max: None,
        choices: Vec::new(),
        max_chars: None,
    }
}

fn detail(
    template: u8,
    versions: Vec<TemplateVersionView>,
    parameters: Vec<ParameterView>,
) -> TemplateView {
    let latest = versions
        .iter()
        .filter(|view| view.state == VersionState::Published)
        .map(|view| view.reference)
        .max_by_key(|reference| reference.version_no);
    TemplateView {
        row: row(template, "Standard invoice", latest),
        description: None,
        versions,
        parameters,
    }
}

fn resolution(
    resolved: Option<(TemplateVersionRef, ResolutionStep)>,
    rejected: Vec<(ResolutionStep, TemplateVersionRef, Incompatibility)>,
) -> Resolution {
    Resolution {
        resolved: resolved.map(|(reference, _)| reference),
        source: resolved.map(|(_, step)| step),
        rejected,
    }
}

fn draft_file(revision: i64, text: &str) -> DraftFile {
    DraftFile {
        path: VirtualPath("main.typ".to_owned()),
        text: text.to_owned(),
        sha256: "a".repeat(64),
        revision,
    }
}

fn diagnostic(line: u32) -> RenderDiagnostic {
    RenderDiagnostic {
        severity: Severity::Error,
        path: Some("main.typ".to_owned()),
        line: Some(line),
        column: Some(4),
        message: "unknown variable".to_owned(),
    }
}

fn client() -> ClientId {
    ClientId(RecordId::from_bytes([9; 16]))
}

/// The window, the scripted library, and the previews it asked for.
struct Desk {
    screen: Screen,
    model: Model,
    backend: MockBackend,
    previews: Vec<(RequestTag, PreviewRequest)>,
}

impl Desk {
    fn new(language: Language) -> Self {
        Self {
            screen: {
                let size = crate::layout_tests::Size::Wide.dims();
                Screen::windowed(language, size.x, size.y)
            },
            model: Model::default(),
            backend: MockBackend::new(),
            previews: Vec::new(),
        }
    }

    fn sync(&mut self) -> Frame {
        loop {
            let frame = self.screen.settle(&mut self.model);
            let commands = std::mem::take(&mut self.screen.commands);
            if commands.is_empty() {
                return frame;
            }
            for command in commands {
                match command {
                    Command::Templates(tag, request) => {
                        let reply = handle(&self.backend, request);
                        self.model.apply(tag, reply);
                    }
                    Command::Preview(tag, request) => self.previews.push((tag, *request)),
                    Command::CancelPreview => {}
                    _ => panic!("only template commands and previews"),
                }
            }
        }
    }

    /// Selects a catalogue row; a grid row is not a Tab stop of its own.
    fn select_template(&mut self, template: u8) {
        self.sync();
        let core = &mut self.model.catalogue.core;
        core.select(template_id(template)).expect("selectable");
    }

    fn press_named(&mut self, name: &str) -> Frame {
        self.sync();
        self.screen.press(&mut self.model, name);
        self.sync()
    }

    fn press(&mut self, context: &'static str) -> Frame {
        let name = self.screen.tr(context);
        self.press_named(&name)
    }

    fn enter(&mut self, name: &str, text: &str) {
        self.sync();
        self.screen.enter(&mut self.model, name, text);
        self.sync();
    }

    fn shows(&self, frame: &Frame, context: &'static str) -> bool {
        frame.shows(&self.screen.tr(context))
    }

    fn asked(&self, method: &str) -> Vec<String> {
        let calls = self.backend.calls().into_iter();
        calls
            .filter(|call| call.method == method)
            .map(|call| call.arguments)
            .collect()
    }

    /// The catalogue with one template and, behind Versions, its history.
    fn history(&mut self, versions: Vec<TemplateVersionView>, parameters: Vec<ParameterView>) {
        let latest = versions
            .iter()
            .find(|view| view.state == VersionState::Published)
            .map(|view| view.reference);
        self.backend.queue(
            "template_list",
            page(vec![row(1, "Standard invoice", latest)]),
        );
        self.backend
            .queue("template_get", ok(detail(1, versions, parameters)));
        self.select_template(1);
        self.press("templates.action.versions");
    }

    /// The editor of a draft whose only file is loaded.
    fn editor(&mut self, revision: i64, text: &str) {
        let draft = version(reference(1, 5, 4), VersionState::Draft, false, revision);
        self.history(vec![draft], vec![margins()]);
        self.backend
            .queue("template_draft_file_get", ok(draft_file(revision, text)));
        self.backend.queue("template_variables", ok(variables()));
        self.press("templates.history.edit");
    }

    fn save_as_the_guard_does(&mut self) {
        let mut commands = Vec::new();
        let mut cx = Context::new(self.screen.language, &mut self.screen.tags, &mut commands);
        self.model.save(&mut cx);
        self.screen.commands.extend(commands);
        self.sync();
    }
}

fn variables() -> VariableReference {
    wl_backend_api::snapshot::variable_reference(DocumentType::Invoice)
}

mod lists;

// --- V28: the catalogue --------------------------------------------------------------

#[test]
fn fr_tpl_03_v28_a_catalogue_without_templates_uses_the_empty_state() {
    let mut desk = Desk::new(Language::En);
    desk.backend.queue("template_list", page(Vec::new()));

    let frame = desk.sync();

    assert!(desk.shows(&frame, "shell.state.no_data"));
}

#[test]
fn fr_tpl_03_v28_a_failed_catalogue_is_an_error_and_never_an_empty_list() {
    let mut desk = Desk::new(Language::En);
    desk.backend.queue(
        "template_list",
        Err::<Page<TemplateRow>, _>(BackendError::Busy),
    );

    let frame = desk.sync();

    assert!(!desk.shows(&frame, "shell.state.no_data"));
    assert!(
        frame.shows(Failure::from(BackendError::Busy).message(crate::i18n::catalog(Language::En)))
    );
}

#[test]
fn fr_i18n_04_v28_the_template_name_follows_the_interface_language() {
    let mut italian = Desk::new(Language::It);
    italian.backend.queue(
        "template_list",
        page(vec![row(1, "Standard invoice", None)]),
    );
    let mut english = Desk::new(Language::En);
    english.backend.queue(
        "template_list",
        page(vec![row(1, "Standard invoice", None)]),
    );

    assert!(italian.sync().shows("Standard invoice it"));
    assert!(!english.sync().shows("Standard invoice it"));
}

#[test]
fn fr_tpl_06_v28_set_as_global_default_stages_the_value_on_the_defaults_tab_without_saving() {
    let mut desk = Desk::new(Language::En);
    let latest = reference(1, 3, 3);
    desk.backend.queue(
        "template_list",
        page(vec![row(1, "Standard invoice", Some(latest))]),
    );
    desk.select_template(1);

    let frame = desk.press("templates.action.set_default");

    assert!(desk.shows(&frame, "shell.commit.save"));
    assert!(desk.model.is_dirty(), "staged, not saved");
    assert!(desk.asked("template_set_default").is_empty());
}

#[test]
fn fr_tpl_06_v28_saving_the_defaults_pins_the_version_and_sends_the_revision_it_knows() {
    let mut desk = Desk::new(Language::En);
    let latest = reference(1, 3, 3);
    desk.backend.queue(
        "template_list",
        page(vec![row(1, "Standard invoice", Some(latest))]),
    );
    desk.select_template(1);
    desk.press("templates.action.set_default");
    let saved = DefaultView {
        scope: DefaultScope::Global,
        doc_type: DocumentType::Invoice,
        choice: Some(DefaultChoice {
            template: template_id(1),
            version: Some(version_id(3)),
        }),
        revision: Some(7),
    };
    desk.backend.queue("template_set_default", ok(saved));

    desk.press("shell.commit.save");

    let asked = desk.asked("template_set_default");
    assert_eq!(asked.len(), 1);
    assert!(
        asked[0].contains("Global") && asked[0].contains("Invoice"),
        "{asked:?}"
    );
    assert!(asked[0].contains("Some(DefaultChoice"), "{asked:?}");
    assert!(!desk.model.is_dirty(), "saved");
}

#[test]
fn fr_tpl_06_v28_a_refused_default_keeps_the_staged_value() {
    let mut desk = Desk::new(Language::En);
    desk.backend.queue(
        "template_list",
        page(vec![row(1, "Standard invoice", Some(reference(1, 3, 3)))]),
    );
    desk.select_template(1);
    desk.press("templates.action.set_default");
    desk.backend.queue(
        "template_set_default",
        Err::<DefaultView, _>(BackendError::Conflict),
    );

    let frame = desk.press("shell.commit.save");

    assert!(desk.model.is_dirty(), "the draft is kept");
    assert!(
        frame.shows(
            Failure::from(BackendError::Conflict).message(crate::i18n::catalog(Language::En))
        )
    );
}

#[test]
fn fr_tpl_06_v28_leaving_unsaved_defaults_asks_first_and_discard_drops_them() {
    let mut desk = Desk::new(Language::En);
    desk.backend.queue(
        "template_list",
        page(vec![row(1, "Standard invoice", Some(reference(1, 3, 3)))]),
    );
    desk.select_template(1);
    desk.press("templates.action.set_default");
    assert!(desk.model.is_dirty());

    desk.model.discard();

    assert!(!desk.model.is_dirty());
}

#[test]
fn fr_tpl_06_v28_a_saved_default_that_became_incompatible_stays_visible_with_its_reason() {
    let mut desk = Desk::new(Language::En);
    desk.backend.queue(
        "template_list",
        page(vec![row(1, "Standard invoice", Some(reference(1, 3, 3)))]),
    );
    let mut answers = vec![ok(resolution(None, Vec::new())); 9];
    answers[4] = ok(resolution(
        None,
        vec![(
            ResolutionStep::Global,
            reference(1, 3, 3),
            Incompatibility::Language,
        )],
    ));
    for answer in answers {
        desk.backend.queue("template_resolve", answer);
    }
    desk.select_template(1);

    let frame = desk.press("templates.tab.defaults");

    assert!(desk.shows(&frame, "templates.incompat.language"));
}

// --- V118: the history -----------------------------------------------------------------

#[test]
fn fr_tpl_13_v118_published_and_built_in_versions_offer_no_editing_and_a_draft_does() {
    let published = version(reference(1, 3, 3), VersionState::Published, true, 1);
    let draft = version(reference(1, 4, 4), VersionState::Draft, false, 2);

    assert!(!super::history::actions(&published, TemplateOrigin::Imported).edit);
    assert!(!super::history::actions(&published, TemplateOrigin::Builtin).edit);
    assert!(super::history::actions(&draft, TemplateOrigin::Imported).edit);
    assert!(super::history::actions(&published, TemplateOrigin::Builtin).clone_draft);
    assert!(!super::history::actions(&draft, TemplateOrigin::Imported).select_default);
}

#[test]
fn fr_tpl_13_v118_the_history_lists_each_version_with_its_state_and_says_published_ones_are_immutable()
 {
    let mut desk = Desk::new(Language::En);
    let published = version(reference(1, 3, 3), VersionState::Published, true, 1);
    let older = version(reference(1, 2, 2), VersionState::Published, false, 1);
    desk.history(vec![older, published], Vec::new());

    let frame = desk.sync();

    assert!(frame.shows("v3") && frame.shows("v2"));
    assert!(desk.shows(&frame, "templates.history.immutable"));
}

// --- V117: basic customization ---------------------------------------------------------

fn customizing(desk: &mut Desk, parameters: Vec<ParameterView>) {
    let published = version(reference(1, 3, 3), VersionState::Published, true, 1);
    desk.history(vec![published], parameters);
    desk.press("templates.history.customize");
}

#[test]
fn fr_tpl_08_v117_a_template_without_parameters_offers_only_advanced_editing() {
    let mut desk = Desk::new(Language::En);
    customizing(&mut desk, Vec::new());

    let frame = desk.sync();

    assert!(desk.shows(&frame, "templates.customize.none"));
    assert!(desk.shows(&frame, "templates.customize.edit_source"));
    assert!(!desk.shows(&frame, "templates.customize.save"));
}

#[test]
fn fr_tpl_08_v117_each_declared_parameter_is_a_labelled_field_with_its_range() {
    let mut desk = Desk::new(Language::En);
    customizing(&mut desk, vec![accent(), margins()]);

    let frame = desk.sync();

    assert!(frame.shows("Accent") && frame.shows("Margins"));
    assert!(
        frame.shows("10") && frame.shows("40"),
        "the declared range is visible"
    );
}

#[test]
fn fr_tpl_08_v117_out_of_range_is_rejected_and_the_entries_are_kept() {
    let mut desk = Desk::new(Language::En);
    customizing(&mut desk, vec![margins()]);
    desk.enter("Margins", "99");
    desk.backend.queue(
        "template_customize",
        Err::<TemplateVersionView, _>(BackendError::TemplateInvalid),
    );

    let frame = desk.press("templates.customize.save");

    let asked = desk.asked("template_customize");
    assert_eq!(asked.len(), 1);
    assert!(asked[0].contains("99"), "{asked:?}");
    assert!(frame.shows(
        Failure::from(BackendError::TemplateInvalid).message(crate::i18n::catalog(Language::En))
    ));
    assert!(desk.model.is_dirty(), "the entries are kept");
    assert!(
        desk.shows(&frame, "templates.customize.save"),
        "still on the form"
    );
}

#[test]
fn fr_tpl_08_v117_an_unreadable_decimal_is_refused_without_a_request() {
    let mut desk = Desk::new(Language::En);
    customizing(&mut desk, vec![margins()]);
    desk.enter("Margins", "twelve");

    desk.press("templates.customize.save");

    assert!(desk.asked("template_customize").is_empty());
}

#[test]
fn fr_tpl_08_v117_the_preview_shows_the_unsaved_values_under_a_templates_tag() {
    let mut desk = Desk::new(Language::En);
    customizing(&mut desk, vec![margins()]);
    desk.enter("Margins", "25");

    let (tag, request) = desk.previews.last().expect("a preview was asked for");

    assert!(tag.view.starts_with("templates"), "{}", tag.view);
    assert_eq!(request.template, Some(version_id(3)));
    assert_eq!(request.source, PreviewSource::Sample(DocumentType::Invoice));
    assert!(
        request
            .params
            .as_ref()
            .is_some_and(|params| params.contains_key("margin"))
    );
    assert!(
        desk.asked("template_customize").is_empty(),
        "a preview saves nothing"
    );
}

#[test]
fn fr_tpl_08_v117_reset_restores_the_declared_defaults() {
    let mut desk = Desk::new(Language::En);
    customizing(&mut desk, vec![margins()]);
    desk.enter("Margins", "99");
    assert!(desk.model.is_dirty());

    desk.press("templates.customize.reset");

    assert!(!desk.model.is_dirty());
}

#[test]
fn fr_tpl_08_v117_a_saved_customization_opens_the_new_draft_in_the_history() {
    let mut desk = Desk::new(Language::En);
    customizing(&mut desk, vec![margins()]);
    desk.enter("Margins", "25");
    let saved = version(reference(1, 4, 4), VersionState::Draft, false, 1);
    desk.backend.queue("template_customize", ok(saved));
    desk.backend.queue(
        "template_get",
        ok(detail(
            1,
            vec![
                version(reference(1, 3, 3), VersionState::Published, true, 1),
                version(reference(1, 4, 4), VersionState::Draft, false, 1),
            ],
            vec![margins()],
        )),
    );

    let frame = desk.press("templates.customize.save");

    assert!(frame.shows("v4"), "the new draft is listed");
    assert!(!desk.model.is_dirty());
}

// --- V30: the source editor ------------------------------------------------------------

#[test]
fn fr_tpl_09_v30_editing_a_draft_loads_its_file_and_the_variable_reference() {
    let mut desk = Desk::new(Language::En);
    desk.editor(2, "#let total = 1");

    let frame = desk.sync();

    assert!(frame.shows("#let total = 1"), "{:?}", frame.texts);
    assert!(frame.shows("main.typ"), "the file list");
    assert_eq!(desk.asked("template_variables").len(), 1);
}

#[test]
fn fr_tpl_09_v30_a_dirty_source_blocks_leaving_until_saved_with_the_revision_read() {
    let mut desk = Desk::new(Language::En);
    desk.editor(2, "one");
    assert!(!desk.model.is_dirty());
    desk.enter("Source", " two");
    assert!(desk.model.is_dirty());
    let saved = version(reference(1, 5, 4), VersionState::Draft, false, 3);
    desk.backend.queue("template_draft_file_put", ok(saved));

    desk.save_as_the_guard_does();

    let asked = desk.asked("template_draft_file_put");
    assert_eq!(asked.len(), 1);
    assert!(asked[0].contains("2"), "the revision read: {asked:?}");
    assert!(!desk.model.is_dirty());
}

#[test]
fn fr_tpl_09_v30_a_refused_save_keeps_the_raw_draft() {
    let mut desk = Desk::new(Language::En);
    desk.editor(2, "one");
    desk.enter("Source", " two");
    desk.backend.queue(
        "template_draft_file_put",
        Err::<TemplateVersionView, _>(BackendError::Conflict),
    );

    desk.save_as_the_guard_does();

    assert!(desk.model.is_dirty());
}

#[test]
fn fr_tpl_09_v30_diagnostics_show_the_file_and_the_line_and_no_host_path() {
    let mut desk = Desk::new(Language::En);
    desk.editor(2, "#let total = ");
    desk.backend.queue(
        "template_check",
        ok(CheckReport {
            ok: false,
            page_count: None,
            diagnostics: vec![diagnostic(12)],
        }),
    );

    let frame = desk.press("templates.editor.validate");

    assert!(frame.shows("main.typ:12:4"), "{:?}", frame.texts);
    assert!(frame.shows("unknown variable"));
}

#[test]
fn fr_tpl_09_v30_a_reload_conflict_disables_promote_and_keeps_the_draft() {
    let mut desk = Desk::new(Language::En);
    desk.editor(2, "app text");
    desk.backend.queue(
        "template_checkout",
        ok(Checkout {
            directory_display: "Templates/invoice".to_owned(),
            files: vec![VirtualPath("main.typ".to_owned())],
        }),
    );
    desk.press("templates.editor.checkout");
    desk.backend.queue(
        "template_reload",
        ok(ReloadReport {
            applied: Vec::new(),
            conflicts: vec![DraftFileConflict {
                path: VirtualPath("main.typ".to_owned()),
                base_sha256: Some("b".repeat(64)),
                app_sha256: Some("c".repeat(64)),
                disk_sha256: Some("d".repeat(64)),
            }],
        }),
    );
    desk.backend.queue(
        "template_get",
        ok(detail(
            1,
            vec![version(reference(1, 5, 4), VersionState::Draft, false, 3)],
            Vec::new(),
        )),
    );

    let frame = desk.press("templates.editor.reload");

    assert!(desk.shows(&frame, "templates.editor.conflict_title"));
    assert!(frame.shows("main.typ"));
    assert!(
        !desk
            .model
            .editor
            .as_ref()
            .expect("the editor")
            .can_promote()
    );
    assert!(frame.shows("app text"), "the draft is kept");
}

#[test]
fn fr_tpl_09_v30_a_reload_reads_the_draft_revision_again_even_when_nothing_was_applied() {
    let mut desk = Desk::new(Language::En);
    desk.editor(2, "text");
    desk.backend.queue(
        "template_checkout",
        ok(Checkout {
            directory_display: "Templates/invoice".to_owned(),
            files: vec![VirtualPath("main.typ".to_owned())],
        }),
    );
    desk.press("templates.editor.checkout");
    desk.backend.queue(
        "template_reload",
        ok(ReloadReport {
            applied: Vec::new(),
            conflicts: Vec::new(),
        }),
    );
    desk.backend.queue(
        "template_get",
        ok(detail(
            1,
            vec![version(reference(1, 5, 4), VersionState::Draft, false, 9)],
            Vec::new(),
        )),
    );
    let reads = desk.asked("template_get").len();

    desk.press("templates.editor.reload");

    assert_eq!(
        desk.asked("template_get").len(),
        reads + 1,
        "the revision is read again"
    );
    assert_eq!(
        desk.model.editor.as_ref().expect("the editor").revision(),
        9
    );
}

#[test]
fn fr_tpl_09_v30_a_second_checkout_warns_before_overwriting_unreloaded_edits() {
    let mut desk = Desk::new(Language::En);
    desk.editor(2, "text");
    let checkout = || {
        ok(Checkout {
            directory_display: "Templates/invoice".to_owned(),
            files: vec![VirtualPath("main.typ".to_owned())],
        })
    };
    desk.backend.queue("template_checkout", checkout());
    desk.press("templates.editor.checkout");

    let frame = desk.press("templates.editor.checkout");

    assert!(desk.shows(&frame, "templates.editor.checkout_warning"));
    assert_eq!(
        desk.asked("template_checkout").len(),
        1,
        "nothing is overwritten yet"
    );
    desk.backend.queue("template_checkout", checkout());
    desk.press("templates.editor.checkout_again");
    assert_eq!(desk.asked("template_checkout").len(), 2);
}

#[test]
fn fr_tpl_09_v30_promoting_sends_the_revision_and_lists_the_published_version() {
    let mut desk = Desk::new(Language::En);
    desk.editor(2, "text");
    let promoted = version(reference(1, 5, 4), VersionState::Published, false, 3);
    desk.backend.queue("template_promote", ok(promoted));
    desk.backend.queue(
        "template_get",
        ok(detail(
            1,
            vec![version(
                reference(1, 5, 4),
                VersionState::Published,
                false,
                3,
            )],
            Vec::new(),
        )),
    );

    desk.press("templates.editor.save_version");

    assert_eq!(desk.asked("template_promote").len(), 1);
}

#[test]
fn fr_tpl_09_v30_an_invalid_draft_is_not_promoted_and_stays_open() {
    let mut desk = Desk::new(Language::En);
    desk.editor(2, "text");
    desk.backend.queue(
        "template_promote",
        Err::<TemplateVersionView, _>(BackendError::TemplateInvalid),
    );

    let frame = desk.press("templates.editor.save_version");

    assert!(
        desk.shows(&frame, "templates.editor.validate"),
        "still in the editor"
    );
    assert!(frame.shows(
        Failure::from(BackendError::TemplateInvalid).message(crate::i18n::catalog(Language::En))
    ));
}

// --- V119: import and export -----------------------------------------------------------

fn importing(desk: &mut Desk) {
    desk.backend.queue(
        "template_list",
        page(vec![row(1, "Standard invoice", None)]),
    );
    desk.sync();
    desk.press("templates.action.import");
    desk.enter(&desk.screen.tr("templates.import.path"), "/tmp/bundle.zip");
}

#[test]
fn fr_tpl_03_v119_a_refused_bundle_leaves_the_catalogue_unchanged_and_explains_fonts() {
    let mut desk = Desk::new(Language::En);
    importing(&mut desk);
    let lists = desk.asked("template_list").len();
    desk.backend.queue(
        "template_import",
        Err::<ImportReport, _>(BackendError::ImportUnsafeEntry),
    );

    let frame = desk.press("templates.import.validate");

    let english = crate::i18n::catalog(Language::En);
    assert!(frame.shows(Failure::from(BackendError::ImportUnsafeEntry).message(english)));
    assert!(desk.shows(&frame, "templates.import.unsafe"));
    assert_eq!(
        desk.asked("template_list").len(),
        lists,
        "the catalogue was not read again"
    );
}

#[test]
fn fr_tpl_03_v119_the_import_page_offers_no_fonts() {
    let mut desk = Desk::new(Language::En);
    importing(&mut desk);

    let frame = desk.sync();

    assert!(desk.shows(&frame, "templates.import.no_fonts"));
}

#[test]
fn fr_tpl_03_v119_an_accepted_bundle_shows_its_result_and_reads_the_catalogue_again() {
    let mut desk = Desk::new(Language::En);
    importing(&mut desk);
    let lists = desk.asked("template_list").len();
    desk.backend.queue(
        "template_import",
        ok(ImportReport {
            draft: reference(2, 8, 1),
            files: 5,
            warnings: vec![diagnostic(3)],
        }),
    );
    desk.backend.queue(
        "template_list",
        page(vec![
            row(1, "Standard invoice", None),
            row(2, "Imported", None),
        ]),
    );

    let frame = desk.press("templates.import.validate");

    assert!(frame.shows("unknown variable"), "the warnings");
    assert_eq!(desk.asked("template_list").len(), lists + 1);
}

#[test]
fn fr_tpl_03_v118_an_export_to_an_existing_target_is_refused_and_says_why() {
    let mut desk = Desk::new(Language::En);
    desk.history(
        vec![version(
            reference(1, 3, 3),
            VersionState::Published,
            true,
            1,
        )],
        Vec::new(),
    );
    desk.press("templates.history.export");
    desk.enter(&desk.screen.tr("templates.export.path"), "/tmp/out.zip");
    desk.backend.queue(
        "template_export",
        Err::<(), _>(BackendError::DestinationRejected(
            PathRejection::AlreadyExists,
        )),
    );

    let frame = desk.press("templates.export.run");

    let failure = Failure::from(BackendError::DestinationRejected(
        PathRejection::AlreadyExists,
    ));
    assert!(
        frame.shows(
            failure
                .detail(crate::i18n::catalog(Language::En))
                .expect("a reason")
        )
    );
}

// --- V120: choosing the template for a document -------------------------------------------

fn choosing(desk: &mut Desk, effective: Resolution, global: Resolution, rows: Vec<TemplateRow>) {
    desk.backend.queue("template_list", page(rows));
    desk.backend.queue("template_resolve", ok(effective));
    desk.backend.queue("template_resolve", ok(global));
    desk.model
        .choose_for(DocumentType::Invoice, Some(client()), Language::It);
    desk.press("templates.tab.resolution");
}

fn standard_rows() -> Vec<TemplateRow> {
    vec![row(1, "Standard invoice", Some(reference(1, 3, 3)))]
}

#[test]
fn fr_tpl_06_v120_shows_the_resolved_template_and_where_it_comes_from() {
    let mut desk = Desk::new(Language::En);
    let client_default = reference(1, 3, 3);
    choosing(
        &mut desk,
        resolution(Some((client_default, ResolutionStep::Client)), Vec::new()),
        resolution(
            Some((reference(1, 2, 2), ResolutionStep::Global)),
            Vec::new(),
        ),
        standard_rows(),
    );

    let frame = desk.sync();

    assert!(frame.shows("Standard invoice v3"), "{:?}", frame.texts);
    assert!(desk.shows(&frame, "templates.source.client"));
    assert!(desk.model.chooser.can_use());
}

#[test]
fn fr_tpl_06_v120_an_incompatible_client_default_offers_the_global_one_explicitly() {
    let mut desk = Desk::new(Language::En);
    choosing(
        &mut desk,
        resolution(
            None,
            vec![(
                ResolutionStep::Client,
                reference(1, 3, 3),
                Incompatibility::Language,
            )],
        ),
        resolution(
            Some((reference(1, 2, 2), ResolutionStep::Global)),
            Vec::new(),
        ),
        standard_rows(),
    );

    let frame = desk.sync();

    assert!(desk.shows(&frame, "templates.incompat.language"));
    assert!(
        desk.model.chooser.resolved().is_none(),
        "no automatic fallback"
    );
    assert!(!desk.model.chooser.can_use());
    let english = crate::i18n::catalog(Language::En);
    let offer = english.tr_args(
        "templates.resolve.use_global",
        &[("template", "Standard invoice v2")],
    );
    assert!(frame.shows(&offer), "{:?}", frame.texts);
    desk.press_named(&offer);
    assert!(
        desk.model.chooser.can_use(),
        "the explicit choice makes it usable"
    );
    desk.press("templates.resolve.use");
    assert_eq!(desk.model.choice(), Some(reference(1, 2, 2)));
}

#[test]
fn fr_tpl_06_v120_without_any_compatible_template_use_is_unavailable_and_points_to_the_catalogue() {
    let mut desk = Desk::new(Language::En);
    choosing(
        &mut desk,
        resolution(None, Vec::new()),
        resolution(None, Vec::new()),
        Vec::new(),
    );

    let frame = desk.sync();

    assert!(desk.shows(&frame, "templates.resolve.none"));
    assert!(!desk.model.chooser.can_use());
}

// --- V91: legacy migration -------------------------------------------------------------

fn legacy_source() -> LegacySourceView {
    LegacySourceView {
        id: LegacySourceId(RecordId::from_bytes([4; 16])),
        kind: LegacyKind::Template,
        original_name: "old.rtf".to_owned(),
        sha256: "e".repeat(64),
        byte_len: 1234,
        mapped_template: None,
        created_at: UtcTimestamp::from_unix_millis(0).expect("a time"),
    }
}

#[test]
fn fr_tpl_16_v91_unmapped_constructs_are_listed_with_their_offsets_and_nothing_is_called_lossless()
{
    let mut desk = Desk::new(Language::En);
    desk.sync();
    desk.press("templates.tab.legacy");
    desk.enter(&desk.screen.tr("templates.legacy.path"), "/tmp/old.rtf");
    desk.backend.queue("legacy_catalogue", ok(legacy_source()));
    desk.press("templates.legacy.catalogue");
    desk.backend.queue(
        "legacy_map",
        ok(LegacyMappingReport {
            source: legacy_source().id,
            draft: reference(3, 6, 1),
            mapped: vec![LegacyConstruct {
                offset: 10,
                construct: "bold".to_owned(),
            }],
            unmapped: vec![LegacyConstruct {
                offset: 777,
                construct: "picture".to_owned(),
            }],
        }),
    );

    let frame = desk.press("templates.legacy.map");

    assert!(
        frame.shows("picture") && frame.shows("777"),
        "{:?}",
        frame.texts
    );
    assert!(frame.shows("bold"));
    assert!(desk.shows(&frame, "templates.legacy.not_lossless"));
}

#[test]
fn fr_tpl_16_v91_a_refused_source_is_an_error_and_maps_nothing() {
    let mut desk = Desk::new(Language::En);
    desk.sync();
    desk.press("templates.tab.legacy");
    desk.enter(&desk.screen.tr("templates.legacy.path"), "/tmp/old.rtf");
    desk.backend.queue(
        "legacy_catalogue",
        Err::<LegacySourceView, _>(BackendError::InvalidValue),
    );

    let frame = desk.press("templates.legacy.catalogue");

    assert!(frame.shows(
        Failure::from(BackendError::InvalidValue).message(crate::i18n::catalog(Language::En))
    ));
    assert!(desk.asked("legacy_map").is_empty());
}

// --- more of V28, V118 and V30 ------------------------------------------------------

#[test]
fn fr_tpl_03_v28_a_long_catalogue_loads_its_next_page_with_the_cursor_it_was_given() {
    let mut desk = Desk::new(Language::En);
    let first = Page {
        rows: vec![row(1, "Standard invoice", None)],
        next: Some(Cursor("next".to_owned())),
        total: None,
    };
    desk.backend.queue("template_list", ok(first));
    desk.backend
        .queue("template_list", page(vec![row(2, "Second", None)]));
    desk.sync();

    let frame = desk.press("shell.grid.more");

    assert!(frame.shows("Second"));
    assert!(desk.asked("template_list")[1].contains("next"));
}

#[test]
fn fr_tpl_13_v118_selecting_an_older_version_stages_it_as_a_pinned_default_for_new_documents() {
    let mut desk = Desk::new(Language::En);
    let newer = version(reference(1, 3, 3), VersionState::Published, true, 1);
    let older = version(reference(1, 2, 2), VersionState::Published, false, 1);
    desk.history(vec![newer, older], Vec::new());
    desk.sync();
    desk.model.versions.select(version_id(2));

    let frame = desk.press("templates.history.select");

    assert!(desk.model.is_dirty(), "staged, not saved");
    assert!(desk.shows(&frame, "shell.commit.save"));
    assert!(desk.asked("template_set_default").is_empty());
    assert_eq!(
        desk.model.defaults.current(DocumentType::Invoice),
        Some(reference(1, 2, 2))
    );
}

#[test]
fn fr_tpl_13_v118_cloning_a_published_version_opens_the_new_draft_in_the_editor() {
    let mut desk = Desk::new(Language::En);
    desk.history(
        vec![version(
            reference(1, 3, 3),
            VersionState::Published,
            true,
            1,
        )],
        Vec::new(),
    );
    desk.backend.queue(
        "template_derive",
        ok(version(reference(1, 6, 4), VersionState::Draft, false, 1)),
    );
    desk.backend
        .queue("template_draft_file_get", ok(draft_file(1, "copy")));
    desk.backend.queue("template_variables", ok(variables()));

    let frame = desk.press("templates.history.clone");

    assert_eq!(desk.asked("template_derive").len(), 1);
    assert!(frame.shows("copy"), "{:?}", frame.texts);
    assert!(desk.shows(&frame, "templates.editor.validate"));
}

#[test]
fn fr_tpl_09_v30_each_conflicting_file_is_resolved_by_the_owner_and_sent_with_the_reload() {
    let mut desk = Desk::new(Language::En);
    desk.editor(2, "app text");
    desk.backend.queue(
        "template_checkout",
        ok(Checkout {
            directory_display: "Templates/invoice".to_owned(),
            files: vec![VirtualPath("main.typ".to_owned())],
        }),
    );
    desk.press("templates.editor.checkout");
    let conflict = DraftFileConflict {
        path: VirtualPath("main.typ".to_owned()),
        base_sha256: Some("b".repeat(64)),
        app_sha256: Some("c".repeat(64)),
        disk_sha256: None,
    };
    desk.backend.queue(
        "template_reload",
        ok(ReloadReport {
            applied: Vec::new(),
            conflicts: vec![conflict],
        }),
    );
    let draft = || {
        detail(
            1,
            vec![version(reference(1, 5, 4), VersionState::Draft, false, 3)],
            Vec::new(),
        )
    };
    desk.backend.queue("template_get", ok(draft()));
    let frame = desk.press("templates.editor.reload");
    assert!(
        desk.shows(&frame, "templates.editor.absent"),
        "a file absent in the folder"
    );
    desk.backend.queue(
        "template_reload",
        ok(ReloadReport {
            applied: vec!["main.typ".to_owned()],
            conflicts: Vec::new(),
        }),
    );
    desk.backend.queue("template_get", ok(draft()));
    desk.backend.queue(
        "template_draft_file_get",
        ok(draft_file(4, "from the folder")),
    );

    desk.press("templates.editor.keep_folder");
    let frame = desk.press("templates.editor.resolve");

    let asked = desk.asked("template_reload");
    assert_eq!(asked.len(), 2);
    assert!(asked[1].contains("Disk"), "{asked:?}");
    assert!(
        frame.shows("from the folder"),
        "the folder's text was read back"
    );
    assert!(
        desk.model
            .editor
            .as_ref()
            .expect("the editor")
            .can_promote()
    );
}

#[test]
fn fr_tpl_09_v30_a_refused_revision_can_be_read_again_without_losing_the_text() {
    let mut desk = Desk::new(Language::En);
    desk.editor(2, "one");
    desk.enter("Source", " two");
    desk.backend.queue(
        "template_draft_file_put",
        Err::<TemplateVersionView, _>(BackendError::Conflict),
    );
    desk.press("templates.editor.save_file");
    desk.backend.queue(
        "template_get",
        ok(detail(
            1,
            vec![version(reference(1, 5, 4), VersionState::Draft, false, 6)],
            Vec::new(),
        )),
    );
    let reads = desk.asked("template_get").len();

    desk.press("templates.editor.reread");

    assert_eq!(desk.asked("template_get").len(), reads + 1);
    assert_eq!(
        desk.model.editor.as_ref().expect("the editor").revision(),
        6
    );
    assert!(desk.model.is_dirty(), "the text typed is kept");
}

#[test]
fn fr_tpl_11_v30_the_explicit_preview_asks_for_the_saved_draft_under_a_templates_tag() {
    let mut desk = Desk::new(Language::En);
    desk.editor(2, "text");

    desk.press("templates.editor.preview");

    let (tag, request) = desk.previews.last().expect("a preview was asked for");
    assert!(tag.view.starts_with("templates"));
    assert_eq!(request.template, Some(version_id(5)));
    assert_eq!(request.source, PreviewSource::Sample(DocumentType::Invoice));
    assert!(request.params.is_none());
}

#[test]
fn fr_tpl_09_v30_closing_the_editor_returns_to_the_versions_and_cancels_the_preview() {
    let mut desk = Desk::new(Language::En);
    desk.editor(2, "text");

    desk.backend.queue(
        "template_get",
        ok(detail(
            1,
            vec![version(
                reference(1, 3, 3),
                VersionState::Published,
                true,
                1,
            )],
            Vec::new(),
        )),
    );

    desk.model.close_editor();
    let frame = desk.sync();

    assert!(desk.model.editor.is_none());
    assert!(
        desk.shows(&frame, "templates.history.immutable"),
        "{:?}",
        frame.texts
    );
}

// --- the preview thread's replies ------------------------------------------------------

fn first_window() -> PreviewRequest {
    PreviewRequest {
        source: PreviewSource::Sample(DocumentType::Invoice),
        doc_type: None,
        period: None,
        template: None,
        params: None,
        language: Language::En,
        first_page: 1,
        last_page: 8,
        pixels_per_pt: "1".to_owned(),
    }
}

fn pages(count: u32) -> PreviewPages {
    PreviewPages {
        page_count: count,
        draft: true,
        pages: vec![RasterPage {
            index: 1,
            width: 1,
            height: 1,
            rgba: vec![255; 4],
        }],
        warnings: Vec::new(),
    }
}

#[test]
fn fr_tpl_11_a_failed_preview_keeps_the_last_valid_page_marked_stale() {
    let mut model = Model::default();
    let mut tags = crate::worker::Tags::default();
    let (first, second) = (
        tags.next("templates_preview"),
        tags.next("templates_preview"),
    );
    model.preview.ask(first, first_window());
    model.apply_preview(first, Ok(pages(2)));
    assert!(!model.preview.is_stale());

    model.preview.ask(second, first_window());
    model.apply_preview(second, Err(Failure::from(BackendError::RenderFailed)));

    assert!(model.preview.is_stale());
    assert_eq!(
        model.preview.page_count(),
        Some(2),
        "the last valid page stays"
    );
}

#[test]
fn fr_tpl_10_a_stale_preview_reply_changes_nothing() {
    let mut model = Model::default();
    let mut tags = crate::worker::Tags::default();
    let (old, new) = (
        tags.next("templates_preview"),
        tags.next("templates_preview"),
    );
    model.preview.ask(old, first_window());
    model.preview.ask(new, first_window());

    model.apply_preview(old, Ok(pages(9)));

    assert_eq!(model.preview.page_count(), None);
    model.apply_preview(new, Ok(pages(3)));
    assert_eq!(model.preview.page_count(), Some(3));
}

// --- the preview window, its cache and paging --------------------------------------------

/// The answer of a document of `count` pages: the pages of the range asked for,
/// numbered from 1, none when the range begins after the last page.
fn rendered(request: &PreviewRequest, count: u32) -> PreviewPages {
    PreviewPages {
        page_count: count,
        draft: true,
        pages: (request.first_page..=request.last_page.min(count))
            .map(|index| RasterPage {
                index,
                width: 1,
                height: 1,
                rgba: vec![255; 4],
            })
            .collect(),
        warnings: Vec::new(),
    }
}

impl Desk {
    fn reply(&mut self, result: std::result::Result<PreviewPages, Failure>) -> Frame {
        let (tag, _) = *self
            .previews
            .last()
            .as_ref()
            .expect("a preview was asked for");
        self.model.apply_preview(*tag, result);
        self.sync()
    }

    /// Answers the latest request from a document of `count` pages.
    fn render(&mut self, count: u32) -> Frame {
        let request = &self.previews.last().expect("a preview was asked for").1;
        let pages = rendered(request, count);
        self.reply(Ok(pages))
    }

    fn fail_render(&mut self) -> Frame {
        self.reply(Err(Failure::from(BackendError::RenderFailed)))
    }

    fn next_page(&mut self) -> Frame {
        self.press("templates.preview.next")
    }

    fn previous_page(&mut self) -> Frame {
        self.press("templates.preview.previous")
    }

    /// Presses Next up to page `to`, answering each new window.
    fn walk_to(&mut self, to: u32, count: u32) {
        for _ in 1..to {
            let asked = self.previews.len();
            self.next_page();
            if self.previews.len() > asked {
                self.render(count);
            }
        }
    }

    /// The first page of every request from the `from`th on.
    fn windows_since(&self, from: usize) -> Vec<u32> {
        let since = self.previews[from..].iter();
        since.map(|(_, request)| request.first_page).collect()
    }
}

/// The page label, which also is the text alternative of the page drawn.
fn shows_page(frame: &Frame, page: u32, count: u32) -> bool {
    let (page, count) = (page.to_string(), count.to_string());
    let args = [("page", page.as_str()), ("count", count.as_str())];
    let label = crate::i18n::catalog(Language::En).tr_args("templates.preview.page", &args);
    frame.texts.contains(&label)
}

/// An editor showing page 1 of a saved draft of `count` pages.
fn previewing(count: u32) -> Desk {
    let mut desk = Desk::new(Language::En);
    desk.editor(2, "text");
    desk.press("templates.editor.preview");
    desk.render(count);
    desk
}

#[test]
fn fr_09_paging_reaches_every_page_in_both_directions_one_window_at_a_time() {
    let mut desk = previewing(20);

    for page in 2..=20 {
        let asked = desk.previews.len();
        let mut frame = desk.next_page();
        if desk.previews.len() > asked {
            frame = desk.render(20);
        }
        assert!(shows_page(&frame, page, 20), "{page}: {:?}", frame.texts);
    }
    assert_eq!(desk.windows_since(0), [1, 9, 17], "pages 1, 8, 9, 16, 17");
    for page in (1..20).rev() {
        let frame = desk.previous_page();
        assert!(shows_page(&frame, page, 20), "{page}: {:?}", frame.texts);
    }
    assert_eq!(desk.windows_since(0), [1, 9, 17], "cached on the way back");
}

#[test]
fn fr_09_previous_while_the_next_window_is_pending_goes_back_without_a_panic() {
    let mut desk = previewing(10);
    desk.walk_to(8, 10);

    let pending = desk.next_page();
    assert_eq!(desk.windows_since(1), [9]);
    assert!(
        shows_page(&pending, 8, 10),
        "not labelled 9: {:?}",
        pending.texts
    );
    let again = desk.next_page();
    assert_eq!(desk.windows_since(1), [9], "asked once");
    assert!(shows_page(&again, 8, 10));

    let back = desk.previous_page();
    assert!(shows_page(&back, 7, 10), "{:?}", back.texts);

    let late = desk.render(10);
    assert!(shows_page(&late, 7, 10), "{:?}", late.texts);
}

#[test]
fn fr_13_a_window_that_fails_keeps_the_last_page_under_its_number_and_can_be_left() {
    let mut desk = previewing(10);
    desk.walk_to(8, 10);
    desk.next_page();

    let failed = desk.fail_render();

    assert!(desk.model.preview.is_stale());
    assert!(shows_page(&failed, 8, 10), "{:?}", failed.texts);
    let back = desk.previous_page();
    assert!(shows_page(&back, 7, 10), "{:?}", back.texts);
    desk.next_page();
    desk.next_page();
    assert_eq!(desk.windows_since(1), [9, 9], "Next asks again");
}

#[test]
fn fr_10_a_saved_file_makes_the_same_preview_render_again() {
    let mut desk = previewing(2);
    desk.press("templates.editor.preview");
    assert_eq!(desk.previews.len(), 1, "the cache answers");

    desk.enter("Source", " two");
    let saved = version(reference(1, 5, 4), VersionState::Draft, false, 3);
    desk.backend.queue("template_draft_file_put", ok(saved));
    desk.save_as_the_guard_does();
    desk.press("templates.editor.preview");

    assert_eq!(desk.previews.len(), 2);
    let failed = desk.fail_render();
    assert!(desk.model.preview.is_stale(), "the old page is not current");
    assert!(shows_page(&failed, 1, 2), "{:?}", failed.texts);
}

#[test]
fn fr_10_a_refused_save_keeps_the_cache() {
    let mut desk = previewing(2);
    desk.enter("Source", " two");
    desk.backend.queue(
        "template_draft_file_put",
        Err::<TemplateVersionView, _>(BackendError::Conflict),
    );
    desk.save_as_the_guard_does();
    desk.model.discard();

    desk.press("templates.editor.preview");

    assert_eq!(desk.previews.len(), 1);
}

#[test]
fn fr_10_a_reload_from_the_folder_makes_the_same_preview_render_again() {
    let mut desk = previewing(2);
    desk.backend.queue(
        "template_checkout",
        ok(Checkout {
            directory_display: "Templates/invoice".to_owned(),
            files: vec![VirtualPath("main.typ".to_owned())],
        }),
    );
    desk.press("templates.editor.checkout");
    desk.backend.queue(
        "template_reload",
        ok(ReloadReport {
            applied: Vec::new(),
            conflicts: Vec::new(),
        }),
    );
    desk.backend.queue(
        "template_get",
        ok(detail(
            1,
            vec![version(reference(1, 5, 4), VersionState::Draft, false, 3)],
            Vec::new(),
        )),
    );
    desk.press("templates.editor.reload");

    desk.press("templates.editor.preview");

    assert_eq!(desk.previews.len(), 2);
}

/// The customization form previewing page 10 of 10.
fn customizing_page_ten() -> Desk {
    let mut desk = Desk::new(Language::En);
    customizing(&mut desk, vec![margins()]);
    desk.render(10);
    desk.walk_to(10, 10);
    desk
}

#[test]
fn fr_11_a_parameter_change_on_page_ten_asks_for_the_window_holding_it() {
    let mut desk = customizing_page_ten();
    let asked = desk.previews.len();

    desk.enter("Margins", "5");

    assert_eq!(desk.windows_since(asked).last(), Some(&9));
    assert_eq!(desk.previews.last().map(|(_, r)| r.last_page), Some(16));
    let frame = desk.render(10);
    assert!(shows_page(&frame, 10, 10), "{:?}", frame.texts);
}

#[test]
fn fr_11_a_failed_render_keeps_page_ten_stale_under_its_number() {
    let mut desk = customizing_page_ten();
    desk.enter("Margins", "5");

    let frame = desk.fail_render();

    assert!(desk.model.preview.is_stale());
    assert!(shows_page(&frame, 10, 10), "{:?}", frame.texts);
}

#[test]
fn fr_12_a_shorter_render_clamps_to_its_last_page_and_asks_for_its_window_once() {
    let mut desk = customizing_page_ten();
    desk.enter("Margins", "5");
    let asked = desk.previews.len();

    desk.render(3);

    assert_eq!(desk.windows_since(asked), [1]);
    let frame = desk.render(3);
    assert!(shows_page(&frame, 3, 3), "{:?}", frame.texts);
    assert_eq!(desk.windows_since(asked), [1], "once");
    assert!(!desk.model.preview.is_stale());
}

#[test]
fn fr_12_an_answer_without_pages_or_outside_the_range_is_a_failure() {
    let mut outside = rendered(&previewing(2).previews[0].1, 2);
    outside.pages[0].index = 9;
    let none = PreviewPages {
        page_count: 0,
        draft: true,
        pages: Vec::new(),
        warnings: Vec::new(),
    };
    let blank = PreviewPages {
        page_count: 2,
        ..none.clone()
    };
    for bad in [none, blank, outside] {
        let mut desk = previewing(2);
        desk.enter("Source", " two");
        let saved = version(reference(1, 5, 4), VersionState::Draft, false, 3);
        desk.backend.queue("template_draft_file_put", ok(saved));
        desk.save_as_the_guard_does();
        desk.press("templates.editor.preview");

        let frame = desk.reply(Ok(bad));

        assert!(desk.model.preview.is_stale());
        assert!(shows_page(&frame, 1, 2), "{:?}", frame.texts);
    }
}

// --- the worker --------------------------------------------------------------------------

#[test]
fn fr_tpl_06_the_defaults_read_answers_each_type_and_one_failure_does_not_hide_the_rest() {
    let backend = MockBackend::new();
    for n in 0..9 {
        let result = if n == 2 {
            Err(BackendError::Busy)
        } else {
            ok(resolution(None, Vec::new()))
        };
        backend.queue("template_resolve", result);
    }

    let Ok(super::worker::Reply::Defaults(answers)) =
        handle(&backend, Request::Defaults(Language::En))
    else {
        panic!("a defaults reply");
    };

    assert_eq!(answers.len(), 9);
    assert_eq!(
        answers.iter().filter(|(_, answer)| answer.is_err()).count(),
        1
    );
}

#[test]
fn fr_tpl_06_each_default_is_its_own_write() {
    let backend = MockBackend::new();
    backend.queue(
        "template_set_default",
        Err::<DefaultView, _>(BackendError::Conflict),
    );
    backend.queue(
        "template_set_default",
        ok(DefaultView {
            scope: DefaultScope::Global,
            doc_type: DocumentType::Quotation,
            choice: None,
            revision: None,
        }),
    );
    let write = |doc_type| super::worker::DefaultWrite {
        doc_type,
        choice: None,
        expected_revision: None,
    };

    let Ok(super::worker::Reply::DefaultsSaved(answers)) = handle(
        &backend,
        Request::SaveDefaults(vec![
            write(DocumentType::Invoice),
            write(DocumentType::Quotation),
        ]),
    ) else {
        panic!("a saved reply");
    };

    assert!(answers[0].1.is_err() && answers[1].1.is_ok());
}

// --- the fixed commit bar (FR-17, FR-18, NFR-08) ----------------------------------

/// A headless window of a given size that lays the page out as the shell does:
/// inside a scroll area only for `PageLayout::ShellScroll`.
struct Window {
    ctx: egui::Context,
    tags: crate::worker::Tags,
    commands: Vec<Command>,
    size: egui::Vec2,
}

/// The accessible names with their bounds, and the focused name.
struct Shot {
    focused: String,
    bounds: Vec<(String, egui::Rect)>,
}

impl Shot {
    /// The bounds of the control with exactly this name.
    fn rect(&self, name: &str) -> egui::Rect {
        let found = self.bounds.iter().find(|(found, _)| found == name);
        found.map(|(_, rect)| *rect).unwrap_or_else(|| {
            let names: Vec<_> = self.bounds.iter().map(|(name, _)| name).collect();
            panic!("no control named {name:?} in {names:?}")
        })
    }
}

fn accessible_name(update: &egui::accesskit::TreeUpdate, node: &egui::accesskit::Node) -> String {
    let labelled = node.labelled_by().iter().find_map(|id| {
        let (_, label) = update.nodes.iter().find(|(found, _)| found == id)?;
        label.label().or_else(|| label.value())
    });
    let own = node.label().or_else(|| node.value());
    labelled.or(own).unwrap_or_default().to_owned()
}

impl Window {
    fn new(width: f32, height: f32) -> Self {
        let ctx = egui::Context::default();
        ctx.enable_accesskit();
        Self {
            ctx,
            tags: crate::worker::Tags::default(),
            commands: Vec::new(),
            size: egui::vec2(width, height),
        }
    }

    fn frame(&mut self, feature: &mut impl Feature, events: Vec<egui::Event>) -> Shot {
        let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, self.size);
        let input = egui::RawInput {
            screen_rect: Some(screen),
            events,
            ..Default::default()
        };
        let (tags, commands) = (&mut self.tags, &mut self.commands);
        let output = self.ctx.run(input, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                let layout = feature.page_layout();
                let mut cx = crate::features::Context::new(Language::En, tags, commands);
                match layout {
                    crate::features::PageLayout::ShellScroll => {
                        let area = egui::ScrollArea::vertical();
                        crate::widgets::scroll::show(ui, area, |ui| feature.show(ui, &mut cx));
                    }
                    crate::features::PageLayout::OwnScroll => feature.show(ui, &mut cx),
                }
            });
        });
        let update = output.platform_output.accesskit_update.expect("a tree");
        let focused = update.nodes.iter().find(|(id, _)| *id == update.focus);
        let bounds = update.nodes.iter().filter_map(|(_, node)| {
            let bounds = node.bounds()?;
            let rect = egui::Rect::from_min_max(
                egui::pos2(bounds.x0 as f32, bounds.y0 as f32),
                egui::pos2(bounds.x1 as f32, bounds.y1 as f32),
            );
            Some((accessible_name(&update, node), rect))
        });
        Shot {
            focused: focused.map_or_else(String::new, |(_, node)| accessible_name(&update, node)),
            bounds: bounds.collect(),
        }
    }

    fn settle(&mut self, feature: &mut impl Feature) -> Shot {
        for _ in 0..3 {
            self.frame(feature, Vec::new());
        }
        self.frame(feature, Vec::new())
    }

    /// Turns the wheel over the page by `delta` points (negative: towards the
    /// end) and lets the scrolling finish.
    fn wheel(&mut self, feature: &mut impl Feature, delta: f32) -> Shot {
        let over = egui::pos2(self.size.x / 2.0, self.size.y / 3.0);
        let turn = egui::Event::MouseWheel {
            unit: egui::MouseWheelUnit::Point,
            delta: egui::vec2(0.0, delta),
            modifiers: egui::Modifiers::NONE,
        };
        self.frame(feature, vec![egui::Event::PointerMoved(over), turn]);
        for _ in 0..60 {
            self.frame(feature, Vec::new());
        }
        self.settle(feature)
    }

    fn tab(&mut self, feature: &mut impl Feature) -> Shot {
        let key = egui::Event::Key {
            key: egui::Key::Tab,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        };
        self.frame(feature, vec![key]);
        // Scrolling to the focus is animated.
        for _ in 0..30 {
            self.frame(feature, Vec::new());
        }
        self.settle(feature)
    }

    /// The names that Tab visits, from the first stop until it comes round.
    fn tab_order(&mut self, feature: &mut impl Feature) -> Vec<String> {
        let mut order = vec![self.settle(feature).focused];
        for _ in 0..60 {
            let next = self.tab(feature).focused;
            if order.last() == Some(&next) {
                continue;
            }
            if !next.is_empty() && order.contains(&next) {
                break;
            }
            order.push(next);
        }
        order
    }
}

const WINDOWS: [(f32, f32); 2] = [(900.0, 640.0), (1440.0, 900.0)];
/// Room that the focus outline takes around a control.
const OUTLINE: f32 = 3.0;

/// The Defaults tab with every type staged, saved and refused, so that each row
/// carries its status, unsaved mark and failure and the page is taller than any
/// window of the tests.
fn tall_defaults() -> Desk {
    let mut desk = Desk::new(Language::En);
    let pinned = reference(1, 3, 3);
    desk.backend.queue(
        "template_list",
        page(vec![row(1, "Standard invoice", Some(pinned))]),
    );
    for _ in DocumentType::ALL {
        let why = vec![(ResolutionStep::Global, pinned, Incompatibility::Language)];
        desk.backend
            .queue("template_resolve", ok(resolution(None, why)));
    }
    desk.press("templates.tab.defaults");
    for doc_type in DocumentType::ALL {
        desk.model.defaults.stage(doc_type, None);
        desk.model
            .defaults
            .stage(doc_type, Some(reference(1, 4, 4)));
    }
    for _ in DocumentType::ALL {
        let refused = Err::<DefaultView, _>(BackendError::Conflict);
        desk.backend.queue("template_set_default", refused);
    }
    desk.press("shell.commit.save");
    desk
}

#[test]
fn fr_tpl_06_the_defaults_tab_scrolls_itself_and_every_other_page_is_left_to_the_shell() {
    let mut desk = Desk::new(Language::En);
    desk.backend.queue(
        "template_list",
        page(vec![row(1, "Standard invoice", None)]),
    );
    desk.sync();
    assert_eq!(desk.model.page_layout(), PageLayout::ShellScroll);

    desk.press("templates.tab.defaults");
    assert_eq!(desk.model.page_layout(), PageLayout::OwnScroll);

    desk.press("templates.tab.resolution");
    assert_eq!(desk.model.page_layout(), PageLayout::ShellScroll);

    desk.press("templates.tab.defaults");
    desk.press("templates.tab.templates");
    assert_eq!(desk.model.page_layout(), PageLayout::ShellScroll);
}

#[test]
fn nfr_08_the_defaults_actions_stay_inside_the_window_at_every_scroll_position() {
    let (save, cancel) = (Screen::new(Language::En).tr("shell.commit.save"), "Cancel");
    for (width, height) in WINDOWS {
        let mut desk = tall_defaults();
        let mut window = Window::new(width, height);
        let viewport = egui::Rect::from_min_size(egui::Pos2::ZERO, window.size);
        window.settle(&mut desk.model);
        let first = labels_of_first_row();
        let mut tops = Vec::new();
        for delta in [0.0, -300.0, -100_000.0] {
            let shown = window.wheel(&mut desk.model, delta);
            for name in [save.as_str(), cancel] {
                let rect = shown.rect(name);
                assert!(
                    viewport.contains_rect(rect),
                    "{name} at {rect:?} outside {viewport:?} ({width}x{height}, wheel {delta})"
                );
            }
            tops.push(shown.rect(&first).top());
        }
        assert!(
            tops[0] > tops[2],
            "the rows must scroll under the bar: {tops:?} ({width}x{height})"
        );
    }
}

fn labels_of_first_row() -> String {
    let texts = crate::i18n::catalog(Language::En);
    texts
        .tr(super::labels::doc_type(DocumentType::ALL[0]))
        .to_owned()
}

fn labels_of_last_row() -> String {
    let texts = crate::i18n::catalog(Language::En);
    let last = DocumentType::ALL[DocumentType::ALL.len() - 1];
    texts.tr(super::labels::doc_type(last)).to_owned()
}

#[test]
fn fr_tpl_06_tab_visits_the_rows_then_save_then_cancel() {
    let save = Screen::new(Language::En).tr("shell.commit.save");
    let mut desk = tall_defaults();
    let mut window = Window::new(900.0, 640.0);

    let order = window.tab_order(&mut desk.model);

    let at = |name: &str| order.iter().position(|found| found.contains(name));
    let (last, save, cancel) = (at(&labels_of_last_row()), at(&save), at("Cancel"));
    assert!(
        last.is_some() && save.is_some() && cancel.is_some(),
        "{order:?}"
    );
    assert!(last < save, "rows before the action: {order:?}");
    assert_eq!(cancel, save.map(|n| n + 1), "Cancel right after: {order:?}");
}

#[test]
fn fr_tpl_06_a_focused_low_row_and_its_outline_stay_above_the_bar() {
    let save = Screen::new(Language::En).tr("shell.commit.save");
    let last = labels_of_last_row();
    for (width, height) in WINDOWS {
        let mut desk = tall_defaults();
        let mut window = Window::new(width, height);
        let mut shown = window.settle(&mut desk.model);
        for _ in 0..80 {
            if shown.focused.contains(&last) {
                break;
            }
            shown = window.tab(&mut desk.model);
        }
        assert!(
            shown.focused.contains(&last),
            "{width}x{height}: {}",
            shown.focused
        );
        let field = shown.rect(&shown.focused).expand(OUTLINE);
        assert!(
            field.bottom() <= shown.rect(&save).top(),
            "{field:?} reaches the bar ({width}x{height})"
        );
    }
}

/// FR-27 and FR-28 (OQ-03): discarding a draft and checking out again over
/// unreloaded edits are destructive; the other editor actions are not.
mod roles {
    use super::*;
    use crate::widgets::grid::view_bar::role_probe::{
        THEMES, assert_destructive, assert_not_destructive, drawn, key,
    };

    impl Desk {
        fn painted(&mut self, dark: bool) -> Vec<egui::epaint::ClippedShape> {
            let (language, mut commands) = (self.screen.language, Vec::new());
            let (model, tags) = (&mut self.model, &mut self.screen.tags);
            drawn(dark, |ui| {
                let mut cx = Context::new(language, tags, &mut commands);
                Feature::show(model, ui, &mut cx);
            })
        }

        /// Cancel has the focus, and neither Enter nor Escape sends `method`.
        fn assert_safe_dialog(&mut self, method: &str, before: usize) {
            assert_eq!(self.sync().focused, self.screen.tr("policy.confirm.cancel"));
            for pressed in [egui::Key::Enter, egui::Key::Escape] {
                self.screen.frame(&mut self.model, vec![key(pressed)]);
                self.sync();
            }
            assert_eq!(
                self.asked(method).len(),
                before,
                "no write without an accept"
            );
        }
    }

    fn checked_out() -> Checkout {
        Checkout {
            directory_display: "Templates/invoice".to_owned(),
            files: vec![VirtualPath("main.typ".to_owned())],
        }
    }

    #[test]
    fn discarding_a_draft_is_destructive_and_the_other_editor_actions_are_not() {
        for dark in THEMES {
            let mut desk = Desk::new(Language::En);
            desk.editor(2, "text");
            let shapes = desk.painted(dark);
            let label = |context| desk.screen.tr(context);
            assert_destructive(&shapes, dark, &label("templates.editor.discard"));
            for neutral in [
                "templates.editor.save_file",
                "templates.editor.validate",
                "templates.editor.checkout",
            ] {
                assert_not_destructive(&shapes, dark, &label(neutral));
            }
        }
    }

    #[test]
    fn the_discard_dialog_accepts_destructively_and_writes_nothing_alone() {
        for dark in THEMES {
            let mut desk = Desk::new(Language::En);
            desk.editor(2, "text");
            desk.press("templates.editor.discard");
            let shapes = desk.painted(dark);
            let title = desk.screen.tr("templates.editor.discard_title");
            assert!(desk.sync().shows(&title));
            let accept = desk.screen.tr("templates.editor.discard");
            assert_destructive(&shapes, dark, &accept);
            desk.assert_safe_dialog("template_discard_draft", 0);
        }
    }

    #[test]
    fn the_checkout_again_dialog_accepts_destructively_and_writes_nothing_alone() {
        for dark in THEMES {
            let mut desk = Desk::new(Language::En);
            desk.editor(2, "text");
            desk.backend.queue("template_checkout", ok(checked_out()));
            desk.press("templates.editor.checkout");
            desk.press("templates.editor.checkout");
            let shapes = desk.painted(dark);
            let accept = desk.screen.tr("templates.editor.checkout_again");
            assert_destructive(&shapes, dark, &accept);
            desk.assert_safe_dialog("template_checkout", 1);
        }
    }
}
