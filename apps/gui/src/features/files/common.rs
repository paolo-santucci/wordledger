//! What the views of the files module share: the request in flight, the words of
//! a state and the way a refusal reads.

use eframe::egui;
use wl_backend_api::{
    BackendError, FileOwnership, FileState, RecordKind, RecordRef, UnsafePathReason,
};

use super::worker::Request;
use crate::features::Context;
use crate::i18n::Catalog;
use crate::messages::Failure;
use crate::widgets::status::Tone;
use crate::worker::{Command, RequestTag};

/// One request of a view in flight. A reply counts only for the latest one.
#[derive(Default)]
pub struct Call {
    pending: Option<RequestTag>,
}

impl Call {
    pub fn is_busy(&self) -> bool {
        self.pending.is_some()
    }

    pub fn send(&mut self, cx: &mut Context, view: &'static str, request: Request) {
        let tag = cx.tags.next(view);
        self.pending = Some(tag);
        cx.send(Command::Files(tag, request));
    }

    /// `false` for a stale reply, which changes nothing.
    pub fn answered(&mut self, tag: RequestTag) -> bool {
        if self.pending == Some(tag) {
            self.pending = None;
            return true;
        }
        false
    }

    /// A reply still on its way is then stale. `true` when one was.
    pub fn forget(&mut self) -> bool {
        self.pending.take().is_some()
    }
}

pub fn warning(ui: &mut egui::Ui, text: &str) {
    let color = ui.visuals().warn_fg_color;
    ui.colored_label(color, format!("⚠ {text}"));
}

/// A refusal in words, with the reason of an unsafe name when there is one.
pub fn refusal(ui: &mut egui::Ui, failure: Failure, texts: &'static Catalog) {
    let color = ui.visuals().error_fg_color;
    ui.colored_label(color, format!("⚠ {}", failure.message(texts)));
    if let Failure::Backend(BackendError::PathUnsafe(reason)) = failure {
        ui.label(texts.tr(unsafe_reason(reason)));
    } else if let Some(detail) = failure.detail(texts) {
        ui.label(detail);
    }
}

fn unsafe_reason(reason: UnsafePathReason) -> &'static str {
    match reason {
        UnsafePathReason::Reserved => "files.unsafe.reserved",
        UnsafePathReason::Character => "files.unsafe.character",
        UnsafePathReason::Trailing => "files.unsafe.trailing",
        UnsafePathReason::Length => "files.unsafe.length",
        UnsafePathReason::Traversal => "files.unsafe.traversal",
    }
}

/// What the owner knows a record by: its kind and its code, number or none.
pub fn record_text(record: &RecordRef, texts: &'static Catalog) -> String {
    let kind = match record.kind {
        RecordKind::Client => texts.tr("files.record.client"),
        RecordKind::Project => texts.tr("files.record.project"),
        RecordKind::Job => texts.tr("files.record.job"),
        RecordKind::Quote => texts.tr("files.record.quote"),
        RecordKind::Invoice => texts.tr("files.record.invoice"),
        RecordKind::CreditNote => texts.tr("files.record.credit_note"),
        RecordKind::Payment => texts.tr("files.record.payment"),
        RecordKind::Refund => texts.tr("files.record.refund"),
        other => other.code(),
    };
    match record.number.as_deref().or(record.code.as_deref()) {
        Some(name) => format!("{kind} {name}"),
        None => kind.to_owned(),
    }
}

/// C79: who owns the content, and what the backups carry of it.
pub fn ownership_text(ownership: FileOwnership, texts: &'static Catalog) -> &'static str {
    texts.tr(match ownership {
        FileOwnership::Managed => "files.ownership.managed",
        FileOwnership::Linked => "files.ownership.linked",
        FileOwnership::LinkedWithContent => "files.ownership.linked_content",
        FileOwnership::Protected => "files.ownership.protected",
    })
}

/// Whether the backups carry the content, as the ownership reports it.
pub fn backup_text(ownership: FileOwnership, texts: &'static Catalog) -> &'static str {
    texts.tr(match ownership {
        FileOwnership::Managed | FileOwnership::Protected => "files.backup.included",
        FileOwnership::LinkedWithContent => "files.backup.content",
        FileOwnership::Linked => "files.backup.reference_only",
    })
}

/// C79: whether the file can be reached, apart from who owns it.
pub fn state_text(state: FileState, texts: &'static Catalog) -> &'static str {
    texts.tr(match state {
        FileState::Present => "files.state.present",
        FileState::Modified => "files.state.modified",
        FileState::Missing => "files.state.missing",
        FileState::Incident => "files.state.incident",
        FileState::Removed => "files.state.removed",
    })
}

pub fn state_tone(state: FileState) -> Tone {
    match state {
        FileState::Present | FileState::Removed => Tone::Neutral,
        FileState::Modified | FileState::Missing => Tone::Warning,
        FileState::Incident => Tone::Danger,
    }
}

/// A button of a row, named for a screen reader with the row it acts on.
pub fn row_button(ui: &mut egui::Ui, action: &str, subject: &str) -> bool {
    let response = ui.button(action);
    let name = format!("{action}, {subject}");
    response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, &name));
    response.clicked()
}
