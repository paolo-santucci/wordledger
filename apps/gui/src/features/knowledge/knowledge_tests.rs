//! The knowledgebase (V82, V136): the tree opens by keyboard, a save refused
//! because the file changed outside keeps the draft until the owner chooses, the
//! Markdown is shown as text and no link is opened, a deletion is a dry run then
//! a confirmation, and an attachment is metadata only.

use eframe::egui;
use wl_backend_api::mock::MockBackend;
use wl_backend_api::*;

use super::model::Model;
use super::render;
use super::worker::handle;
use crate::features::catalog::harness::{Frame, Screen};
use crate::worker::Command;

fn id(n: u8) -> ArticleId {
    ArticleId(RecordId::from_bytes([n; 16]))
}

fn ok<T>(value: T) -> std::result::Result<T, BackendError> {
    Ok(value)
}

fn summary(n: u8, parent: Option<u8>, title: &str) -> ArticleSummary {
    ArticleSummary {
        id: id(n),
        revision: 3,
        parent: parent.map(id),
        title: title.to_owned(),
        external_edit: false,
    }
}

fn article(n: u8, revision: i64, source: &str) -> ArticleView {
    ArticleView {
        id: id(n),
        revision,
        parent: None,
        title: "Guide".to_owned(),
        source: source.to_owned(),
        blocks: vec![ArticleBlock::Heading {
            level: 1,
            text: "Guide".to_owned(),
        }],
        attachments: Vec::new(),
        external_edit: false,
    }
}

fn listing(rows: Vec<ArticleSummary>) -> std::result::Result<Page<ArticleSummary>, BackendError> {
    Ok(Page {
        rows,
        next: None,
        total: None,
    })
}

struct Desk {
    screen: Screen,
    model: Model,
    backend: MockBackend,
}

impl Desk {
    fn new(language: Language, rows: Vec<ArticleSummary>) -> Self {
        let desk = Self {
            screen: Screen::new(language),
            model: Model::default(),
            backend: MockBackend::new(),
        };
        desk.backend.queue("list_articles", listing(rows));
        desk.backend.know(id(1).0, 3);
        desk
    }

    fn sync(&mut self) -> Frame {
        loop {
            let frame = self.screen.settle(&mut self.model);
            let commands = std::mem::take(&mut self.screen.commands);
            if commands.is_empty() {
                return frame;
            }
            for command in commands {
                let Command::Knowledge(tag, request) = command else {
                    panic!("only knowledge commands");
                };
                let reply = handle(&self.backend, &self.backend, request);
                self.model.apply(tag, reply);
            }
        }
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

    fn key(&mut self, key: egui::Key) -> Frame {
        self.sync();
        let event = egui::Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::default(),
        };
        self.screen.frame(&mut self.model, vec![event]);
        self.sync()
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

    /// The article "Guide" opened and its text typed over.
    fn drafted(language: Language) -> Self {
        let mut desk = Self::new(language, vec![summary(1, None, "Guide")]);
        desk.backend
            .queue("get_article", ok(article(1, 3, "# Guide\n\nsaved")));
        desk.press_named("Guide");
        let body = desk.screen.tr("field.kb.body");
        desk.enter(&body, " draft edit");
        desk
    }
}

#[test]
fn fr_other_03_gui_conflict() {
    for language in [Language::En, Language::It] {
        let mut desk = Desk::drafted(language);
        assert!(desk.model.is_dirty());
        desk.backend.queue(
            "save_article",
            Err::<ArticleView, _>(BackendError::KbExternalEdit),
        );
        desk.backend
            .queue("get_article", ok(article(1, 4, "edited on disk")));
        let frame = desk.press("knowledge.save");
        assert!(
            desk.shows(&frame, "knowledge.conflict.title"),
            "{:?}",
            frame.texts
        );
        assert!(frame.shows("edited on disk"), "{:?}", frame.texts);
        assert!(frame.shows(" draft edit"), "{:?}", frame.texts);
        assert_eq!(desk.asked("save_article").len(), 1);

        // The file was read at revision 4: that is the revision a choice names.
        desk.backend.know(id(1).0, 4);
        // A refused resolution keeps the draft and the comparison.
        desk.backend.queue(
            "resolve_conflict",
            Err::<ArticleView, _>(BackendError::Conflict),
        );
        let frame = desk.press("knowledge.conflict.keep_disk");
        assert!(desk.model.is_dirty());
        assert!(desk.shows(&frame, "knowledge.conflict.title"));

        desk.backend
            .queue("resolve_conflict", ok(article(1, 5, "edited on disk")));
        let frame = desk.press("knowledge.conflict.keep_disk");
        let sent = desk.asked("resolve_conflict");
        assert_eq!(sent.len(), 2, "{sent:?}");
        for call in &sent {
            assert!(call.contains("Disk") && call.contains(", 4)"), "{call}");
        }
        assert!(!desk.model.is_dirty());
        assert!(!desk.shows(&frame, "knowledge.conflict.title"));
        assert!(frame.shows("edited on disk"), "{:?}", frame.texts);
    }
}

#[test]
fn keeping_the_app_version_asks_before_the_file_is_rewritten() {
    let mut desk = Desk::drafted(Language::En);
    desk.backend.queue(
        "save_article",
        Err::<ArticleView, _>(BackendError::KbExternalEdit),
    );
    desk.backend
        .queue("get_article", ok(article(1, 4, "edited on disk")));
    desk.press("knowledge.save");
    desk.backend.know(id(1).0, 4);
    let frame = desk.press("knowledge.conflict.keep_app");
    assert!(desk.asked("resolve_conflict").is_empty());
    assert!(desk.shows(&frame, "knowledge.conflict.app.title"));
    desk.backend
        .queue("resolve_conflict", ok(article(1, 5, "# Guide\n\nsaved")));
    desk.press("knowledge.conflict.app.accept");
    let sent = desk.asked("resolve_conflict");
    assert_eq!(sent.len(), 1, "{sent:?}");
    assert!(
        sent[0].contains("App") && sent[0].contains(", 4)"),
        "{sent:?}"
    );
    // The typed text is still the draft, to be saved explicitly.
    assert!(desk.model.is_dirty());
}

/// One frame of the rendered blocks, with the commands the window would run.
fn rendered(
    ctx: &egui::Context,
    blocks: &[ArticleBlock],
    events: Vec<egui::Event>,
) -> egui::FullOutput {
    let input = egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(
            egui::Pos2::ZERO,
            egui::vec2(800.0, 600.0),
        )),
        events,
        ..Default::default()
    };
    ctx.run(input, |ctx| {
        egui::CentralPanel::default().show(ctx, |ui| render::show(ui, blocks));
    })
}

fn centre_of(output: &egui::FullOutput, text: &str) -> egui::Pos2 {
    let update = output
        .platform_output
        .accesskit_update
        .as_ref()
        .expect("a tree");
    let bounds = update.nodes.iter().find_map(|(_, node)| {
        let shown = node.label().or_else(|| node.value());
        shown
            .is_some_and(|shown| shown.contains(text))
            .then(|| node.bounds())?
    });
    let rect = bounds.unwrap_or_else(|| panic!("no node shows {text:?}"));
    egui::pos2(
        ((rect.x0 + rect.x1) / 2.0) as f32,
        ((rect.y0 + rect.y1) / 2.0) as f32,
    )
}

#[test]
fn fr_other_03_gui_render() {
    let blocks = vec![
        ArticleBlock::Heading {
            level: 1,
            text: "Guide".to_owned(),
        },
        ArticleBlock::Paragraph(vec![
            Inline::Text("<script>x</script> ".to_owned()),
            Inline::Link {
                text: "open me".to_owned(),
                target: "javascript:alert(1)".to_owned(),
            },
        ]),
    ];
    let ctx = egui::Context::default();
    ctx.enable_accesskit();
    let first = rendered(&ctx, &blocks, Vec::new());
    let update = first
        .platform_output
        .accesskit_update
        .as_ref()
        .expect("a tree");
    let texts: Vec<&str> = update
        .nodes
        .iter()
        .flat_map(|(_, node)| node.label().into_iter().chain(node.value()))
        .collect();
    for wanted in [
        "Guide",
        "<script>x</script>",
        "open me",
        "javascript:alert(1)",
    ] {
        assert!(
            texts.iter().any(|text| text.contains(wanted)),
            "{wanted}: {texts:?}"
        );
    }
    let at = centre_of(&first, "open me");
    let click = |pressed| egui::Event::PointerButton {
        pos: at,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: egui::Modifiers::default(),
    };
    let mut outputs = vec![rendered(&ctx, &blocks, vec![egui::Event::PointerMoved(at)])];
    outputs.push(rendered(&ctx, &blocks, vec![click(true)]));
    outputs.push(rendered(&ctx, &blocks, vec![click(false)]));
    let opened = outputs.iter().any(|output| {
        (output.platform_output.commands.iter())
            .any(|command| matches!(command, egui::OutputCommand::OpenUrl(_)))
    });
    assert!(!opened, "a link opened a URL");
}

#[test]
fn fr_other_03_gui_tree_keyboard() {
    let mut desk = Desk::new(Language::En, vec![summary(1, None, "Guide")]);
    desk.backend
        .queue("list_articles", listing(vec![summary(2, Some(1), "Setup")]));
    desk.sync();
    desk.screen.tab_to(&mut desk.model, "Guide");
    let frame = desk.key(egui::Key::ArrowRight);
    assert!(frame.shows("Setup"), "{:?}", frame.texts);
    assert_eq!(desk.asked("list_articles").len(), 2);
    let frame = desk.key(egui::Key::ArrowLeft);
    assert!(!frame.shows("Setup"), "{:?}", frame.texts);
    desk.backend
        .queue("get_article", ok(article(1, 3, "# Guide")));
    let frame = desk.key(egui::Key::Enter);
    assert_eq!(desk.asked("get_article").len(), 1);
    assert!(frame.shows(&desk.screen.tr("knowledge.save")));
}

fn planned(removed: usize) -> Outcome<DeleteOutcome> {
    let affected = (0..removed)
        .map(|n| PlannedRecord {
            kind: RecordKind::Article,
            id: RecordId::from_bytes([n as u8 + 1; 16]),
            code: None,
            revision: 3,
        })
        .collect();
    Outcome::Planned(Plan {
        operation: OperationId::KbDelete,
        affected,
        consequences: Vec::new(),
        financial: None,
        provisional: Vec::new(),
        token: PlanToken("plan-1".to_owned()),
    })
}

#[test]
fn a_deletion_is_a_dry_run_then_a_confirmation() {
    let mut desk = Desk::new(Language::En, vec![summary(1, None, "Guide")]);
    desk.backend
        .queue("get_article", ok(article(1, 3, "# Guide")));
    desk.press_named("Guide");
    desk.backend.queue("delete_article", ok(planned(2)));
    let frame = desk.press("knowledge.delete");
    assert!(
        desk.shows(&frame, "knowledge.delete.accept"),
        "{:?}",
        frame.texts
    );
    let sent = desk.asked("delete_article");
    assert_eq!(sent.len(), 1, "{sent:?}");
    assert!(sent[0].contains("DryRun"), "{sent:?}");

    desk.backend.queue(
        "delete_article",
        ok(Outcome::Applied(DeleteOutcome {
            id: id(1),
            removed: 2,
        })),
    );
    desk.backend.queue("list_articles", listing(Vec::new()));
    let frame = desk.press("knowledge.delete.accept");
    let sent = desk.asked("delete_article");
    assert_eq!(sent.len(), 2, "{sent:?}");
    assert!(
        sent[1].contains("Confirm(PlanToken(\"plan-1\"))"),
        "{sent:?}"
    );
    assert!(!sent.iter().any(|call| call.contains("Owner")));
    assert!(!frame.shows(&desk.screen.tr("knowledge.save")));
}

#[test]
fn a_new_article_is_created_without_an_identity() {
    let mut desk = Desk::new(Language::En, Vec::new());
    desk.press("knowledge.new");
    let title = desk.screen.required("field.kb.title");
    desk.enter(&title, "Setup");
    desk.backend.queue("save_article", ok(article(2, 1, "")));
    desk.backend
        .queue("list_articles", listing(vec![summary(2, None, "Setup")]));
    desk.press("knowledge.save");
    let sent = desk.asked("save_article");
    assert_eq!(sent.len(), 1, "{sent:?}");
    for part in ["id: None", "expected_revision: None", "title: \"Setup\""] {
        assert!(sent[0].contains(part), "{sent:?}");
    }
    assert!(!desk.model.is_dirty());
}

#[test]
fn an_attachment_is_registered_and_listed_as_metadata() {
    let mut desk = Desk::new(Language::En, vec![summary(1, None, "Guide")]);
    desk.backend
        .queue("get_article", ok(article(1, 3, "# Guide")));
    desk.press_named("Guide");
    let path = desk.screen.tr("knowledge.attach.path");
    desk.enter(&path, "/synthetic/notes.pdf");
    let mut attached = article(1, 4, "# Guide");
    attached.attachments = vec![FileEntryId(RecordId::from_bytes([9; 16]))];
    desk.backend.queue("attach", ok(attached));
    let frame = desk.press("knowledge.attach");
    let sent = desk.asked("attach");
    assert_eq!(sent.len(), 1, "{sent:?}");
    // The path is private to the call: only its revision shows.
    assert!(sent[0].contains(", 3)"), "{sent:?}");
    assert!(frame.shows("09090909"), "{:?}", frame.texts);
}

#[test]
fn refreshing_the_tree_reads_it_again_and_keeps_the_article_draft() {
    let mut desk = Desk::drafted(Language::En);
    let before = desk.asked("list_articles").len();
    desk.backend
        .queue("list_articles", listing(vec![summary(1, None, "Guide")]));

    desk.model.refresh_tree();
    desk.sync();

    assert_eq!(desk.asked("list_articles").len(), before + 1);
    assert!(desk.model.is_dirty(), "the draft is kept");
    let open = desk.model.open.as_ref().expect("the article stays open");
    assert!(open.failure.is_none(), "nothing is marked failed");
}

/// FR-27 and FR-28 (OQ-03): what discards, deletes or overwrites is destructive;
/// saving and keeping the owner's edits are not.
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
                let mut cx = crate::features::Context::new(language, tags, &mut commands);
                crate::features::Feature::show(model, ui, &mut cx);
            })
        }

        /// Cancel has the focus, and neither Enter nor Escape sends `method`.
        fn assert_safe_dialog(&mut self, method: &str) {
            assert_eq!(self.sync().focused, self.screen.tr("policy.confirm.cancel"));
            for pressed in [egui::Key::Enter, egui::Key::Escape] {
                self.screen.frame(&mut self.model, vec![key(pressed)]);
                self.sync();
            }
            assert!(self.asked(method).is_empty(), "no write without an accept");
        }

        /// A save refused because the file changed on disk.
        fn conflicted(language: Language) -> Self {
            let mut desk = Self::drafted(language);
            desk.backend.queue(
                "save_article",
                Err::<ArticleView, _>(BackendError::KbExternalEdit),
            );
            desk.backend
                .queue("get_article", ok(article(1, 4, "edited on disk")));
            desk.press("knowledge.save");
            desk.backend.know(id(1).0, 4);
            desk.sync();
            desk
        }
    }

    #[test]
    fn discarding_and_deleting_are_destructive_and_saving_is_not() {
        for dark in THEMES {
            let mut desk = Desk::drafted(Language::En);
            let shapes = desk.painted(dark);
            let label = |context| desk.screen.tr(context);
            assert_destructive(&shapes, dark, &label("knowledge.discard"));
            assert_destructive(&shapes, dark, &label("knowledge.delete"));
            assert_not_destructive(&shapes, dark, &label("knowledge.save"));
        }
    }

    #[test]
    fn keeping_the_app_copy_is_destructive_and_keeping_the_edits_or_the_disk_is_not() {
        for dark in THEMES {
            let mut desk = Desk::conflicted(Language::En);
            let shapes = desk.painted(dark);
            let label = |context| desk.screen.tr(context);
            assert_destructive(&shapes, dark, &label("knowledge.conflict.keep_app"));
            for neutral in [
                "knowledge.conflict.keep_editing",
                "knowledge.conflict.keep_disk",
            ] {
                assert_not_destructive(&shapes, dark, &label(neutral));
            }
        }
    }

    #[test]
    fn the_app_copy_dialog_accepts_destructively_and_writes_nothing_alone() {
        for dark in THEMES {
            let mut desk = Desk::conflicted(Language::En);
            desk.press("knowledge.conflict.keep_app");
            let shapes = desk.painted(dark);
            let accept = desk.screen.tr("knowledge.conflict.app.accept");
            assert_destructive(&shapes, dark, &accept);
            desk.assert_safe_dialog("resolve_conflict");
        }
    }

    #[test]
    fn the_delete_dialog_accepts_destructively_and_writes_nothing_alone() {
        for dark in THEMES {
            let mut desk = Desk::new(Language::En, vec![summary(1, None, "Guide")]);
            desk.backend
                .queue("get_article", ok(article(1, 3, "# Guide")));
            desk.press_named("Guide");
            desk.backend.queue("delete_article", ok(planned(2)));
            desk.press("knowledge.delete");
            let shapes = desk.painted(dark);
            assert_destructive(&shapes, dark, &desk.screen.tr("knowledge.delete.accept"));
            let before = desk.asked("delete_article").len();
            desk.assert_safe_dialog("never");
            assert_eq!(
                desk.asked("delete_article").len(),
                before,
                "only the dry run"
            );
        }
    }
}
