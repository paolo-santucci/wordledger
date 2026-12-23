//! The knowledgebase views: the topic tree and the article (V82, C35, C69) and
//! the comparison of a file edited outside (V136, C53). They draw what the model
//! holds and return what the owner asked for.
// <!-- CANON GAP: C69 asks for a preview of the article; the Markdown is parsed by
// the backend into blocks only when it is stored, so the preview shows the text
// last stored, and says so. -->
// <!-- CANON GAP: V82 asks for a "Modified" column and V136 for the category and a
// missing-file state; ArticleSummary and ArticleView carry no modification time
// and no missing-file field, so neither is shown. -->
// <!-- CANON GAP: an attachment is a FileEntryId; the knowledge contract reads no
// file name, so the list shows the identifier prefix of each registered file. -->

use eframe::egui;
use wl_backend_api::{ArticleId, FieldId};

use super::model::{Conflict, Deleting, Disk, Intent, Model, Open, Tab, TopState, TreeItem};
use super::render;
use crate::features::{Context, Feature};
use crate::forms::flow::{failed, figure};
use crate::i18n::Catalog;
use crate::widgets::button::{self, ActionRole};
use crate::widgets::dialog::{self, Confirmation};
use crate::widgets::form::{self, Field};
use crate::widgets::metrics::{FIELD_GAP, SECTION_GAP};
use crate::widgets::scroll;
use crate::widgets::state::{self, Panel, PanelAction};

/// The width of the topic tree (C35).
const TREE_WIDTH: f32 = 220.0;
const INDENT: f32 = 16.0;
/// Below this width the topics stack above the article.
const STACKED: f32 = 720.0;
/// From this width of the article the source and the preview sit side by side
/// (C69: two panes from a window of 1100 points).
const TWO_PANES: f32 = 840.0;
const SOURCE_ROWS: usize = 18;
/// The characters of a file identifier that name an attachment.
const ATTACHMENT_NAME_CHARS: usize = 8;

impl Feature for Model {
    fn show(&mut self, ui: &mut egui::Ui, cx: &mut Context) {
        self.load(cx);
        let texts = cx.texts;
        let items = self.items();
        let top = self.top_state();
        let choices = self.parent_choices();
        let parent_name = self
            .open
            .as_ref()
            .and_then(|open| open.parent)
            .map(|id| self.title_of(id).unwrap_or_else(|| short(id)));
        let unsaved = self.unsaved;
        let stacked = ui.available_width() < STACKED;
        let open = &mut self.open;
        let tree_pane = |ui: &mut egui::Ui| tree(ui, &items, top, texts);
        let mut article_pane = |ui: &mut egui::Ui| {
            let area = egui::ScrollArea::vertical().id_salt("kb-article");
            scroll::show(ui, area, |ui| {
                article_or_hint(
                    ui,
                    open.as_mut(),
                    &choices,
                    parent_name.as_deref(),
                    unsaved,
                    texts,
                )
            })
        };
        let mut intent = None;
        if stacked {
            ui.vertical(|ui| {
                intent = tree_pane(ui);
                ui.separator();
                intent = intent.or(article_pane(ui));
            });
        } else {
            ui.horizontal_top(|ui| {
                ui.allocate_ui(egui::vec2(TREE_WIDTH, ui.available_height()), |ui| {
                    intent = tree_pane(ui);
                });
                ui.separator();
                ui.vertical(|ui| intent = intent.or(article_pane(ui)));
            });
        }
        if let Some(intent) = intent {
            self.act(intent, cx);
            ui.ctx().request_repaint();
        }
    }

    fn invalidate(&mut self) {
        Model::invalidate(self);
    }

    fn is_dirty(&self) -> bool {
        Model::is_dirty(self)
    }

    fn is_saving(&self) -> bool {
        Model::is_saving(self)
    }

    fn save(&mut self, cx: &mut Context) {
        Model::save(self, cx);
    }

    fn discard(&mut self) {
        self.close();
    }

    fn close_editor(&mut self) {
        self.close();
    }
}

fn short(id: ArticleId) -> String {
    id.0.to_string()
        .chars()
        .take(ATTACHMENT_NAME_CHARS)
        .collect()
}

/// The topic tree (C35). The arrows open and close a topic and Enter opens the
/// article; the expander of the pointer is no stop of the keyboard.
fn tree(
    ui: &mut egui::Ui,
    items: &[TreeItem],
    top: TopState,
    texts: &'static Catalog,
) -> Option<Intent> {
    ui.strong(texts.tr("knowledge.tree.label"));
    match top {
        TopState::Loading => {
            state::show(ui, Panel::Loading, None, texts);
            None
        }
        TopState::Failed(failure) => (state::error(ui, failure, texts) == Some(PanelAction::Retry))
            .then_some(Intent::ReloadTree),
        TopState::Empty => {
            let action = state::show(ui, Panel::NoData, Some(texts.tr("knowledge.new")), texts);
            (action == Some(PanelAction::Create)).then_some(Intent::New)
        }
        TopState::Rows => {
            let new = crate::widgets::button::primary(ui, texts.tr("knowledge.new")).clicked();
            let area = egui::ScrollArea::vertical().id_salt("kb-tree");
            let chosen = scroll::show(ui, area, |ui| rows(ui, items, texts));
            new.then_some(Intent::New).or(chosen)
        }
    }
}

fn rows(ui: &mut egui::Ui, items: &[TreeItem], texts: &'static Catalog) -> Option<Intent> {
    let mut intent = None;
    for item in items {
        match item {
            TreeItem::Article {
                id,
                title,
                depth,
                expanded,
                external_edit,
                selected,
            } => {
                ui.horizontal(|ui| {
                    ui.add_space(*depth as f32 * INDENT);
                    intent = intent.or(expander(ui, *id, title, *expanded, texts));
                    let row = ui.selectable_label(*selected, title.as_str());
                    intent = intent.or(keyboard(ui, &row, *id, *expanded));
                    if *external_edit {
                        ui.label(format!("⚠ {}", texts.tr("knowledge.tree.edited")));
                    }
                });
            }
            TreeItem::Failed { depth, failure } => {
                ui.horizontal(|ui| {
                    ui.add_space(*depth as f32 * INDENT);
                    failed(ui, *failure, texts);
                });
            }
        }
    }
    intent
}

/// A button for the pointer: the keyboard opens and closes with the arrows.
fn expander(
    ui: &mut egui::Ui,
    id: ArticleId,
    title: &str,
    expanded: bool,
    texts: &'static Catalog,
) -> Option<Intent> {
    let (glyph, context) = if expanded {
        ("▾", "knowledge.tree.collapse")
    } else {
        ("▸", "knowledge.tree.expand")
    };
    let name = texts.tr_args(context, &[("title", title)]);
    let button = egui::Button::new(glyph)
        .small()
        .frame(false)
        .sense(egui::Sense::CLICK);
    let response = ui.add(button);
    response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, &name));
    response.clicked().then_some(if expanded {
        Intent::Collapse(id)
    } else {
        Intent::Expand(id)
    })
}

fn keyboard(
    ui: &mut egui::Ui,
    row: &egui::Response,
    id: ArticleId,
    expanded: bool,
) -> Option<Intent> {
    let mut intent = row.clicked().then_some(Intent::Open(id));
    if row.has_focus() {
        let filter = egui::EventFilter {
            horizontal_arrows: true,
            ..egui::EventFilter::default()
        };
        ui.memory_mut(|memory| memory.set_focus_lock_filter(row.id, filter));
        let pressed = |key| ui.input(|input| input.key_pressed(key));
        if pressed(egui::Key::Enter) {
            intent = Some(Intent::Open(id));
        } else if pressed(egui::Key::ArrowRight) && !expanded {
            intent = Some(Intent::Expand(id));
        } else if pressed(egui::Key::ArrowLeft) && expanded {
            intent = Some(Intent::Collapse(id));
        }
    }
    intent
}

fn article_or_hint(
    ui: &mut egui::Ui,
    open: Option<&mut Open>,
    choices: &[(ArticleId, String)],
    parent_name: Option<&str>,
    unsaved: bool,
    texts: &'static Catalog,
) -> Option<Intent> {
    let Some(open) = open else {
        ui.add_space(SECTION_GAP);
        ui.label(texts.tr("knowledge.hint"));
        if unsaved {
            notice(ui, texts);
        }
        return None;
    };
    let intent = if open.conflict.is_some() {
        conflict(ui, open, texts)
    } else {
        article(ui, open, choices, parent_name, texts)
    };
    if unsaved {
        notice(ui, texts);
    }
    intent.or(dialogs(ui, open, texts))
}

fn notice(ui: &mut egui::Ui, texts: &'static Catalog) {
    let color = ui.visuals().warn_fg_color;
    ui.colored_label(color, format!("⚠ {}", texts.tr("knowledge.unsaved")));
}

/// The confirmations: the deletion and the rewrite of the file.
fn dialogs(ui: &mut egui::Ui, open: &mut Open, texts: &'static Catalog) -> Option<Intent> {
    if let Some(Deleting { count, focus, .. }) = &mut open.deleting {
        let title = texts.tr_args("knowledge.delete.title", &[("title", &open.title)]);
        let removed = texts.tr_args("knowledge.delete.removed", &[("count", &count.to_string())]);
        let dialog = Confirmation {
            id: "kb-delete",
            title: &title,
            consequences: &[removed.as_str()],
            accept: texts.tr("knowledge.delete.accept"),
            role: ActionRole::Destructive,
        };
        return dialog::show(ui.ctx(), &dialog, focus, texts).map(Intent::DeleteAnswer);
    }
    let conflict = open
        .conflict
        .as_mut()
        .filter(|conflict| conflict.confirming_app)?;
    let dialog = Confirmation {
        id: "kb-keep-app",
        title: texts.tr("knowledge.conflict.app.title"),
        consequences: &[texts.tr("knowledge.conflict.app.consequence")],
        accept: texts.tr("knowledge.conflict.app.accept"),
        role: ActionRole::Destructive,
    };
    dialog::show(ui.ctx(), &dialog, &mut conflict.focus, texts).map(Intent::KeepAppAnswer)
}

fn article(
    ui: &mut egui::Ui,
    open: &mut Open,
    choices: &[(ArticleId, String)],
    parent_name: Option<&str>,
    texts: &'static Catalog,
) -> Option<Intent> {
    if open.reading {
        state::show(ui, Panel::Loading, None, texts);
        return None;
    }
    if let (Some(failure), true) = (open.failure, open.is_unread()) {
        let retry = state::error(ui, failure, texts);
        return (retry == Some(PanelAction::Retry)).then_some(Intent::Reread);
    }
    let mut intent = toolbar(ui, open, texts);
    if let Some(failure) = open.failure {
        failed(ui, failure, texts);
    }
    ui.add_space(FIELD_GAP);
    let field = |label, field_id, required, open: &Open| Field {
        label,
        required,
        error: open
            .refused
            .filter(|error| error.field == field_id)
            .map(|error| error.reason),
        focus: false,
    };
    let title = field(texts.tr("field.kb.title"), FieldId::KbTitle, true, open);
    form::text(ui, title, &mut open.title, texts);
    location(ui, open, choices, parent_name, texts);
    ui.add_space(FIELD_GAP);
    body(ui, open, texts);
    ui.add_space(SECTION_GAP);
    intent = intent.or(attachments(ui, open, texts));
    intent
}

fn toolbar(ui: &mut egui::Ui, open: &Open, texts: &'static Catalog) -> Option<Intent> {
    let mut intent = None;
    ui.horizontal(|ui| {
        let idle = !open.is_busy();
        let save = ui.add_enabled(
            idle && open.is_dirty(),
            egui::Button::new(texts.tr("knowledge.save")),
        );
        if save.clicked() {
            intent = Some(Intent::Save);
        }
        if open.is_dirty() {
            let label = texts.tr("knowledge.discard");
            let discard = button::add(ui, ActionRole::Destructive, idle, label);
            if discard.clicked() {
                intent = Some(Intent::Discard);
            }
        }
        if open.id.is_some() {
            let label = texts.tr("knowledge.delete");
            let delete = button::add(ui, ActionRole::Destructive, idle, label);
            if delete.clicked() {
                intent = Some(Intent::Delete);
            }
        }
        if open.is_busy() {
            ui.spinner();
        }
        if open.external_edit {
            ui.label(format!("⚠ {}", texts.tr("knowledge.tree.edited")));
        }
    });
    intent
}

/// Where the article sits: the top of the tree or under another article.
fn location(
    ui: &mut egui::Ui,
    open: &mut Open,
    choices: &[(ArticleId, String)],
    parent_name: Option<&str>,
    texts: &'static Catalog,
) {
    let label = ui.label(texts.tr("field.kb.parent"));
    let top = texts.tr("knowledge.parent.top");
    let current = parent_name.unwrap_or(top).to_owned();
    let combo = egui::ComboBox::from_id_salt("kb-parent")
        .selected_text(current)
        .show_ui(ui, |ui| {
            ui.selectable_value(&mut open.parent, None, top);
            for (id, name) in choices {
                ui.selectable_value(&mut open.parent, Some(*id), name.as_str());
            }
        });
    combo.response.labelled_by(label.id);
    if let Some(error) = open
        .refused
        .filter(|error| error.field == FieldId::KbParent)
    {
        form::validation(ui, error.reason, texts);
    }
}

/// The source and the preview (C69): two panes when there is room, else two tabs.
fn body(ui: &mut egui::Ui, open: &mut Open, texts: &'static Catalog) {
    if ui.available_width() >= TWO_PANES {
        ui.columns(2, |columns| {
            source(&mut columns[0], open, texts);
            preview(&mut columns[1], open, texts);
        });
        return;
    }
    ui.horizontal(|ui| {
        ui.selectable_value(&mut open.tab, Tab::Edit, texts.tr("knowledge.tab.edit"));
        ui.selectable_value(
            &mut open.tab,
            Tab::Preview,
            texts.tr("knowledge.tab.preview"),
        );
    });
    match open.tab {
        Tab::Edit => source(ui, open, texts),
        Tab::Preview => preview(ui, open, texts),
    }
}

fn source(ui: &mut egui::Ui, open: &mut Open, texts: &'static Catalog) {
    let label = ui.label(texts.tr("field.kb.body"));
    let edit = egui::TextEdit::multiline(&mut open.body)
        .font(egui::TextStyle::Monospace)
        .desired_rows(SOURCE_ROWS)
        .desired_width(f32::INFINITY);
    ui.add(edit).labelled_by(label.id);
    if let Some(error) = open.refused.filter(|error| error.field == FieldId::KbBody) {
        form::validation(ui, error.reason, texts);
    }
}

fn preview(ui: &mut egui::Ui, open: &Open, texts: &'static Catalog) {
    ui.strong(texts.tr("knowledge.preview"));
    ui.weak(texts.tr("knowledge.preview.note"));
    render::show(ui, &open.blocks);
}

/// The files of the article: their registration only, never their content.
fn attachments(ui: &mut egui::Ui, open: &mut Open, texts: &'static Catalog) -> Option<Intent> {
    ui.strong(texts.tr("knowledge.attachments.title"));
    if open.id.is_none() {
        ui.label(texts.tr("knowledge.attachments.save_first"));
        return None;
    }
    if open.attachments.is_empty() {
        ui.label(texts.tr("knowledge.attachments.none"));
    }
    for entry in &open.attachments {
        let name: String = entry
            .0
            .to_string()
            .chars()
            .take(ATTACHMENT_NAME_CHARS)
            .collect();
        ui.label(texts.tr_args("knowledge.attachment.item", &[("id", &name)]));
    }
    let label = ui.label(texts.tr("knowledge.attach.path"));
    ui.add(crate::widgets::form::line(&mut open.attach_path))
        .labelled_by(label.id);
    let ready = !open.attach_path.trim().is_empty() && !open.is_busy();
    let attach = ui.add_enabled(ready, egui::Button::new(texts.tr("knowledge.attach")));
    ui.weak(texts.tr("knowledge.attach.note"));
    attach.clicked().then_some(Intent::Attach)
}

/// V136: the file as it is on disk beside the typed text. The typed text is kept
/// until one of the two versions is chosen; the app version is asked twice.
fn conflict(ui: &mut egui::Ui, open: &Open, texts: &'static Catalog) -> Option<Intent> {
    let Some(conflict) = &open.conflict else {
        return None;
    };
    ui.strong(texts.tr("knowledge.conflict.title"));
    figure(ui, texts.tr("knowledge.conflict.article"), &open.title);
    figure(
        ui,
        texts.tr("knowledge.conflict.change"),
        texts.tr("knowledge.conflict.detected"),
    );
    figure(
        ui,
        texts.tr("knowledge.conflict.draft"),
        texts.tr("knowledge.conflict.draft_kept"),
    );
    figure(
        ui,
        texts.tr("knowledge.conflict.resolution"),
        texts.tr("knowledge.conflict.resolution_text"),
    );
    ui.add_space(FIELD_GAP);
    let versions = |ui: &mut egui::Ui| disk_version(ui, conflict, texts);
    let draft = |ui: &mut egui::Ui| read_only(ui, texts.tr("knowledge.conflict.app"), &open.body);
    if ui.available_width() >= STACKED {
        ui.columns(2, |columns| {
            versions(&mut columns[0]);
            draft(&mut columns[1]);
        });
    } else {
        versions(ui);
        draft(ui);
    }
    if let Some(failure) = conflict.failure {
        failed(ui, failure, texts);
    }
    ui.add_space(FIELD_GAP);
    conflict_actions(ui, conflict, texts)
}

fn disk_version(ui: &mut egui::Ui, conflict: &Conflict, texts: &'static Catalog) {
    match &conflict.disk {
        Disk::Text(text) => read_only(ui, texts.tr("knowledge.conflict.disk"), text),
        Disk::Wanted | Disk::Reading(_) => {
            ui.strong(texts.tr("knowledge.conflict.disk"));
            state::show(ui, Panel::Loading, None, texts);
        }
        Disk::Failed(failure) => {
            ui.strong(texts.tr("knowledge.conflict.disk"));
            failed(ui, *failure, texts);
        }
    }
}

fn read_only(ui: &mut egui::Ui, label: &str, text: &str) {
    let label = ui.strong(label);
    let mut shown = text;
    let edit = egui::TextEdit::multiline(&mut shown)
        .font(egui::TextStyle::Monospace)
        .desired_rows(SOURCE_ROWS)
        .desired_width(f32::INFINITY);
    ui.add(edit).labelled_by(label.id);
}

fn conflict_actions(
    ui: &mut egui::Ui,
    conflict: &Conflict,
    texts: &'static Catalog,
) -> Option<Intent> {
    let mut intent = None;
    ui.horizontal(|ui| {
        let editing = ui.add_enabled(
            !conflict.is_resolving(),
            egui::Button::new(texts.tr("knowledge.conflict.keep_editing")),
        );
        let disk = ui.add_enabled(
            conflict.can_keep_disk(),
            egui::Button::new(texts.tr("knowledge.conflict.keep_disk")),
        );
        let app = button::add(
            ui,
            ActionRole::Destructive,
            conflict.can_keep_app(),
            texts.tr("knowledge.conflict.keep_app"),
        );
        if conflict.is_resolving() {
            ui.spinner();
        }
        intent = editing
            .clicked()
            .then_some(Intent::KeepEditing)
            .or(disk.clicked().then_some(Intent::KeepDisk))
            .or(app.clicked().then_some(Intent::KeepApp));
    });
    intent
}
