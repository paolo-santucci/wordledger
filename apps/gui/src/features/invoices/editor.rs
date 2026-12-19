//! The draft editor (V19): one form, one save in flight and one idempotency
//! key, kept until the draft is stored.

use wl_backend_api::{
    BackendError, BillableJob, BillableQuery, ClientId, Cursor, IdempotencyKey, InvoiceDetail,
    InvoiceId, JobId, Language, RuleViolation,
};

use super::Model;
use super::form::{ComponentEntry, DraftForm, new_key};
use super::model::{Intent, Shown};
use super::worker::{Record, Reply, Request, Target};
use crate::features::Context;
use crate::forms::draft::Draft;
use crate::messages::Failure;
use crate::widgets::amount::amount;
use crate::widgets::paged::{PagedList, Remote};
use crate::widgets::picker::{Choice, Picker, PickerEvent};
use crate::worker::{Command, RequestTag};

pub(super) const SAVE: &str = "invoices_save";
pub(super) const PICKER: &str = "invoices_picker";
pub(super) const CURRENCY: &str = "invoices_currency";
pub(super) const JOBS: &str = "invoices_jobs";

/// A line of the stored draft, named as the record names it.
pub struct SavedLine {
    pub job: JobId,
    pub name: String,
}

pub struct Editor {
    /// Absent for a new draft.
    pub saved: Option<(InvoiceId, i64)>,
    pub client_name: String,
    pub lines: Vec<SavedLine>,
    pub draft: Draft<DraftForm>,
    base: DraftForm,
    pub picker: Picker<ClientId>,
    pub jobs: PagedList<BillableJob>,
    /// The client and currency the jobs were asked for.
    jobs_for: Option<(ClientId, String)>,
    pub(super) currency: Remote<String>,
    key: IdempotencyKey,
    pub pending: Option<RequestTag>,
    pub failure: Option<Failure>,
    /// The draft was changed elsewhere (C53).
    pub stale: bool,
    /// The record is being read again: whether the entries are kept.
    rebase: Option<bool>,
}

fn saved_lines(detail: &InvoiceDetail, language: Language) -> Vec<SavedLine> {
    let lines = detail.lines.iter().map(|line| SavedLine {
        job: line.job,
        name: format!("{} · {}", line.job_code, amount(&line.amount, language)),
    });
    lines.collect()
}

impl Editor {
    fn new(form: DraftForm) -> Self {
        Self {
            saved: None,
            client_name: String::new(),
            lines: Vec::new(),
            draft: Draft::new(form.clone()),
            base: form,
            picker: Picker::default(),
            jobs: PagedList::default(),
            jobs_for: None,
            currency: Remote::default(),
            key: new_key(),
            pending: None,
            failure: None,
            stale: false,
            rebase: None,
        }
    }

    fn of(detail: &InvoiceDetail, client_name: String, language: Language) -> Self {
        Self {
            saved: Some((detail.id, detail.revision)),
            client_name,
            lines: saved_lines(detail, language),
            ..Self::new(DraftForm::of(detail, language))
        }
    }

    /// The client and currency to list jobs for, once both are entered.
    fn wanted_jobs(&self) -> Option<(ClientId, String)> {
        let form = self.draft.value();
        let currency = form.currency.trim().to_uppercase();
        let client = form.client?;
        (currency.len() == 3).then_some((client, currency))
    }

    fn jobs_query(client: ClientId, currency: String) -> BillableQuery {
        BillableQuery {
            client: Some(client),
            project: None,
            currency: Some(currency),
            include_excluded: true,
        }
    }

    /// Sends what the job list is missing. Another client or currency is
    /// another list, and what was chosen of the old one is dropped.
    pub(super) fn load(&mut self, cx: &mut Context) {
        let Some(wanted) = self.wanted_jobs() else {
            return;
        };
        if self.jobs_for.as_ref() != Some(&wanted) {
            if self.jobs_for.is_some() {
                self.draft.value_mut().jobs.clear();
            }
            self.jobs.invalidate();
            self.jobs_for = Some(wanted.clone());
        }
        if self.jobs.needs_load() {
            let tag = self.jobs.refresh(cx.tags, JOBS, true);
            let query = Self::jobs_query(wanted.0, wanted.1);
            let cursor = None;
            cx.send(Command::Invoices(tag, Request::Jobs { query, cursor }));
        }
    }

    pub(super) fn invalidate(&mut self) {
        self.picker = Picker::default();
        self.jobs.invalidate();
        self.currency.invalidate();
        if self.pending.take().is_some() {
            self.draft.save_failed(BackendError::Storage);
            self.failure = Some(Failure::BackendUnavailable);
        }
    }

    fn search(&mut self, cursor: Option<Cursor>, tag: RequestTag, cx: &mut Context) {
        let search = self.picker.search.clone();
        cx.send(Command::Invoices(tag, Request::Clients { search, cursor }));
    }

    fn picked(&mut self, event: PickerEvent<ClientId>, cx: &mut Context) {
        match event {
            PickerEvent::Search => {
                let filtered = !self.picker.search.is_empty();
                let tag = self.picker.choices.refresh(cx.tags, PICKER, filtered);
                self.search(None, tag, cx);
            }
            PickerEvent::More => {
                if let Some((tag, cursor)) = self.picker.choices.more(cx.tags, PICKER) {
                    self.search(Some(cursor), tag, cx);
                }
            }
            PickerEvent::Create => {}
            PickerEvent::Chosen(client) => {
                let rows = self.picker.choices.rows();
                let name = rows.iter().find(|choice| choice.id == client);
                self.client_name = name.map(|choice| choice.name.clone()).unwrap_or_default();
                let form = self.draft.value_mut();
                form.client = Some(client);
                form.currency.clear();
                form.jobs.clear();
                let tag = self.currency.begin(cx.tags, CURRENCY);
                cx.send(Command::Invoices(tag, Request::Currency(client)));
            }
        }
    }
}

impl Model {
    pub(super) fn new_draft(&mut self) {
        self.editor = Some(Editor::new(DraftForm::default()));
    }

    pub(super) fn edit_draft(&mut self) {
        let language = self.language();
        let client = self.shown.as_ref().map(|shown| shown.client.clone());
        let Some(Record::Invoice(invoice)) = self.record.value() else {
            return;
        };
        let editor = Editor::of(&invoice.detail, client.unwrap_or_default(), language);
        self.editor = Some(editor);
    }

    pub(super) fn draft_intent(&mut self, intent: Intent, cx: &mut Context) {
        let Some(editor) = &mut self.editor else {
            return;
        };
        match intent {
            Intent::ChooseClient => {
                editor.picker.open();
                editor.picked(PickerEvent::Search, cx);
            }
            Intent::Picker(event) => editor.picked(event, cx),
            Intent::ToggleJob(job) => {
                let jobs = &mut editor.draft.value_mut().jobs;
                match jobs.iter().position(|chosen| *chosen == job) {
                    Some(at) => {
                        jobs.remove(at);
                    }
                    None => jobs.push(job),
                }
            }
            Intent::MoreJobs => {
                let wanted = editor.wanted_jobs();
                if let Some((client, currency)) = wanted
                    && let Some((tag, cursor)) = editor.jobs.more(cx.tags, JOBS)
                {
                    let query = Editor::jobs_query(client, currency);
                    let cursor = Some(cursor);
                    cx.send(Command::Invoices(tag, Request::Jobs { query, cursor }));
                }
            }
            Intent::RetryJobs => editor.jobs.invalidate(),
            Intent::AddComponent => {
                let components = &mut editor.draft.value_mut().components;
                components.push(ComponentEntry::default());
            }
            Intent::RemoveComponent(index) => {
                let components = &mut editor.draft.value_mut().components;
                if index < components.len() {
                    components.remove(index);
                }
            }
            Intent::Keep | Intent::Reload => {
                editor.rebase = Some(matches!(intent, Intent::Keep));
                editor.stale = false;
                editor.failure = None;
                self.record.invalidate();
            }
            Intent::Save => self.save_draft(cx),
            Intent::Close => cx.leave_editor(),
            _ => {}
        }
    }

    /// Sends at most one write; unreadable input sends none.
    pub(super) fn save_draft(&mut self, cx: &mut Context) {
        let Some(editor) = &mut self.editor else {
            return;
        };
        // A conflict is resolved first: there is no forced save.
        if editor.stale || editor.rebase.is_some() {
            return;
        }
        let language = cx.language;
        let (saved, base, key) = (editor.saved, editor.base.clone(), editor.key.clone());
        let request = editor.draft.submit(|form| match saved {
            Some((id, revision)) => {
                let patch = form.patch(&base, language)?;
                Ok(Request::Update(id, revision, Box::new(patch)))
            }
            None => Ok(Request::Create(Box::new(form.create(language)?), key)),
        });
        let Some(request) = request else {
            return;
        };
        editor.failure = None;
        let tag = cx.tags.next(SAVE);
        editor.pending = Some(tag);
        cx.send(Command::Invoices(tag, request));
    }

    pub(super) fn apply_save(&mut self, tag: RequestTag, result: Result<Reply, Failure>) {
        let Some(editor) = &mut self.editor else {
            return;
        };
        if editor.pending != Some(tag) {
            return;
        }
        editor.pending = None;
        let failure = match result {
            Ok(Reply::Saved(id)) => {
                let client = std::mem::take(&mut editor.client_name);
                self.editor = None;
                self.show_record(Shown {
                    target: Target::Invoice(id),
                    client,
                });
                self.list.invalidate();
                return;
            }
            Ok(_) => Failure::BackendUnavailable,
            Err(failure) => failure,
        };
        let error = match failure {
            Failure::Backend(error) => error,
            Failure::BackendUnavailable => BackendError::Storage,
        };
        editor.draft.save_failed(error);
        editor.failure = Some(failure);
        editor.stale = error == BackendError::Conflict && editor.saved.is_some();
    }

    /// After a conflict: the entries are kept over the record read again, or
    /// replaced by it.
    pub(super) fn rebase_draft(&mut self) {
        let language = self.language();
        let (Some(editor), Some(Record::Invoice(invoice))) =
            (&mut self.editor, self.record.value())
        else {
            return;
        };
        let Some(keep) = editor.rebase.take() else {
            return;
        };
        let detail = &invoice.detail;
        let current = DraftForm::of(detail, language);
        let typed = editor.draft.value().clone();
        editor.draft = Draft::new(current.clone());
        if keep {
            *editor.draft.value_mut() = typed;
        }
        editor.base = current;
        editor.saved = Some((detail.id, detail.revision));
        editor.lines = saved_lines(detail, language);
    }

    pub(super) fn apply_choices(&mut self, tag: RequestTag, result: Result<Reply, Failure>) {
        let Some(editor) = &mut self.editor else {
            return;
        };
        let page = result.and_then(|reply| match reply {
            Reply::Clients(page) => {
                let rows = page.rows.into_iter();
                Ok(wl_backend_api::Page {
                    rows: rows
                        .map(|(id, name, detail)| Choice { id, name, detail })
                        .collect(),
                    next: page.next,
                    total: None,
                })
            }
            _ => Err(Failure::BackendUnavailable),
        });
        editor.picker.choices.accept(tag, page);
    }

    pub(super) fn apply_currency(&mut self, tag: RequestTag, result: Result<Reply, Failure>) {
        let Some(editor) = &mut self.editor else {
            return;
        };
        let currency = result.and_then(|reply| match reply {
            Reply::Currency(currency) => Ok(currency),
            _ => Err(Failure::BackendUnavailable),
        });
        if editor.currency.accept(tag, currency)
            && let Some(currency) = editor.currency.value()
        {
            editor.draft.value_mut().currency = currency.clone();
        }
    }

    pub(super) fn apply_jobs(&mut self, tag: RequestTag, result: Result<Reply, Failure>) {
        let Some(editor) = &mut self.editor else {
            return;
        };
        let page = result.and_then(|reply| match reply {
            Reply::Jobs(page) => Ok(page),
            _ => Err(Failure::BackendUnavailable),
        });
        editor.jobs.accept(tag, page);
    }

    /// Whether the refusal of the last save was a negative net amount.
    pub(super) fn net_refused(failure: Option<Failure>) -> bool {
        let negative = BackendError::Rule(RuleViolation::NegativeNet);
        failure == Some(Failure::Backend(negative))
    }
}
