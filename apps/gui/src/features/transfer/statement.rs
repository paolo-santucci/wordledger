//! What the account statement action holds (V132): the client, the language of
//! the document, and the document the backend generated. The language is
//! independent of the language of the window.
// <!-- CANON GAP: V132 has a period row; document.generate takes one, but no
// field of the registry names it, so the statement covers all activity. -->

use wl_backend_api::{
    ClientId, DesktopOutcome, DocumentType, GenerateDocument, IdempotencyKey, Language, PdfFormat,
    RecordKind, RecordRef,
};

use super::worker::{Reply, Request};
use crate::features::Context;
use crate::forms::key::new_key;
use crate::messages::Failure;
use crate::widgets::picker::{Choice, Picker, PickerEvent};
use crate::worker::{Command, RequestTag};

pub(super) const CLIENTS: &str = "transfer_clients";
pub(super) const STATEMENT: &str = "transfer_statement";

/// What the last generation did.
pub enum Outcome {
    Idle,
    Pending(RequestTag),
    /// Generated; the desktop opened it, or said why not.
    Generated(Result<DesktopOutcome, Failure>),
    Failed(Failure),
}

pub struct Statement {
    pub picker: Picker<usize>,
    offered: Vec<(ClientId, String)>,
    pub client: Option<(ClientId, String)>,
    /// Until one is chosen the statement follows the window.
    pub language: Option<Language>,
    pub outcome: Outcome,
    /// Names one attempt: a retry after a failure sends it again.
    key: Option<IdempotencyKey>,
}

impl Default for Statement {
    fn default() -> Self {
        Self {
            picker: Picker::default(),
            offered: Vec::new(),
            client: None,
            language: None,
            outcome: Outcome::Idle,
            key: None,
        }
    }
}

impl Statement {
    pub fn is_pending(&self) -> bool {
        matches!(self.outcome, Outcome::Pending(_))
    }

    pub fn can_generate(&self) -> bool {
        self.client.is_some() && !self.is_pending()
    }

    /// An entry changed: it is another statement.
    pub fn edited(&mut self) {
        self.key = None;
        if !self.is_pending() {
            self.outcome = Outcome::Idle;
        }
    }

    pub fn open_picker(&mut self, cx: &mut Context) {
        self.picker.open();
        self.offered.clear();
        self.pick(PickerEvent::Search, cx);
    }

    pub fn pick(&mut self, event: PickerEvent<usize>, cx: &mut Context) {
        let ask = |picker: &Picker<usize>, cursor| Request::Clients {
            search: picker.search.clone(),
            cursor,
        };
        match event {
            PickerEvent::Search => {
                let filtered = !self.picker.search.is_empty();
                let tag = self.picker.choices.refresh(cx.tags, CLIENTS, filtered);
                cx.send(Command::Transfer(tag, ask(&self.picker, None)));
            }
            PickerEvent::More => {
                if let Some((tag, cursor)) = self.picker.choices.more(cx.tags, CLIENTS) {
                    cx.send(Command::Transfer(tag, ask(&self.picker, Some(cursor))));
                }
            }
            PickerEvent::Create => {}
            PickerEvent::Chosen(index) => {
                if let Some(client) = self.offered.get(index) {
                    self.client = Some(client.clone());
                    self.edited();
                }
            }
        }
    }

    pub fn generate(&mut self, window: Language, cx: &mut Context) {
        let Some((client, _)) = self.client.clone().filter(|_| self.can_generate()) else {
            return;
        };
        let generate = GenerateDocument {
            record: RecordRef {
                kind: RecordKind::Client,
                id: client.0,
                code: None,
                number: None,
            },
            doc_type: DocumentType::AccountStatement,
            period: None,
            template: None,
            language: self.language.unwrap_or(window),
            format: PdfFormat::default(),
        };
        let key = self.key.get_or_insert_with(new_key).clone();
        let tag = cx.tags.next(STATEMENT);
        self.outcome = Outcome::Pending(tag);
        cx.send(Command::Transfer(
            tag,
            Request::Statement {
                generate: Box::new(generate),
                key,
            },
        ));
    }

    pub fn apply(&mut self, tag: RequestTag, result: Result<Reply, Failure>) {
        match result {
            Ok(Reply::Clients(page)) => {
                let rows = page.rows.into_iter().map(|(id, name, code)| {
                    self.offered.push((id, name.clone()));
                    Choice {
                        id: self.offered.len() - 1,
                        name,
                        detail: code,
                    }
                });
                let rows = rows.collect();
                let page = wl_backend_api::Page {
                    rows,
                    next: page.next,
                    total: None,
                };
                self.picker.choices.accept(tag, Ok(page));
            }
            Ok(Reply::Statement(generated)) => {
                if matches!(self.outcome, Outcome::Pending(asked) if asked == tag) {
                    self.key = None;
                    self.outcome = Outcome::Generated(generated.opened);
                }
            }
            Ok(_) => self.fail(tag, Failure::BackendUnavailable),
            Err(failure) => self.fail(tag, failure),
        }
    }

    fn fail(&mut self, tag: RequestTag, failure: Failure) {
        if matches!(self.outcome, Outcome::Pending(asked) if asked == tag) {
            self.outcome = Outcome::Failed(failure);
        } else {
            self.picker.choices.accept(tag, Err(failure));
        }
    }

    pub fn invalidate(&mut self) {
        self.picker.choices.invalidate();
    }
}
