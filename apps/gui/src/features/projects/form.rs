//! The text of one edited project and the requests it becomes. Entries stay as
//! typed; the backend validates their meaning.

use wl_backend_api::{
    ClientId, FieldError, FieldId, FieldReason, Language, NewProject, Patch, ProjectPatch,
    ProjectView, SpecialStatusId,
    input::{ForLanguage, RegionalFormat, format_date_time},
};

use crate::forms::input::Input;

/// The fields of the form, in reading order.
pub const FIELDS: [FieldId; 6] = [
    FieldId::ProjectClient,
    FieldId::ProjectName,
    FieldId::ProjectStartAt,
    FieldId::ProjectDeadlineAt,
    FieldId::ProjectSpecialStatuses,
    FieldId::ProjectDescription,
];

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Form {
    /// Chosen for a new project; a project never moves to another client.
    pub client: Option<ClientId>,
    pub name: String,
    pub description: String,
    pub start: String,
    pub deadline: String,
    /// Sorted, so that toggling twice leaves the draft unchanged.
    pub statuses: Vec<SpecialStatusId>,
}

impl Form {
    pub fn stored(view: &ProjectView, language: Language) -> Self {
        let format = RegionalFormat::for_language(language);
        let date = |at: Option<_>| at.map(|at| format_date_time(format, at));
        let mut statuses = view.special_statuses.clone();
        statuses.sort();
        Self {
            client: Some(view.client),
            name: view.name.clone(),
            description: view.description.clone().unwrap_or_default(),
            start: date(view.start_at).unwrap_or_default(),
            deadline: date(view.deadline_at).unwrap_or_default(),
            statuses,
        }
    }

    pub fn same(&self, other: &Self, field: FieldId) -> bool {
        match field {
            FieldId::ProjectClient => self.client == other.client,
            FieldId::ProjectName => self.name == other.name,
            FieldId::ProjectDescription => self.description == other.description,
            FieldId::ProjectStartAt => self.start == other.start,
            FieldId::ProjectDeadlineAt => self.deadline == other.deadline,
            FieldId::ProjectSpecialStatuses => self.statuses == other.statuses,
            _ => true,
        }
    }

    pub fn copy(&mut self, from: &Self, field: FieldId) {
        match field {
            FieldId::ProjectClient => self.client = from.client,
            FieldId::ProjectName => self.name.clone_from(&from.name),
            FieldId::ProjectDescription => self.description.clone_from(&from.description),
            FieldId::ProjectStartAt => self.start.clone_from(&from.start),
            FieldId::ProjectDeadlineAt => self.deadline.clone_from(&from.deadline),
            FieldId::ProjectSpecialStatuses => self.statuses.clone_from(&from.statuses),
            _ => {}
        }
    }

    pub fn toggle(&mut self, status: SpecialStatusId) {
        match self.statuses.binary_search(&status) {
            Ok(index) => {
                self.statuses.remove(index);
            }
            Err(index) => self.statuses.insert(index, status),
        }
    }

    pub fn new_project(&self, language: Language) -> Result<NewProject, Vec<FieldError>> {
        let mut input = Input::new(language);
        let start_at = input.date_time(FieldId::ProjectStartAt, &self.start);
        let deadline_at = input.date_time(FieldId::ProjectDeadlineAt, &self.deadline);
        let dates = input.finish(());
        let Some(client) = self.client else {
            let mut errors = vec![FieldError {
                field: FieldId::ProjectClient,
                reason: FieldReason::Required,
            }];
            errors.extend(dates.err().unwrap_or_default());
            return Err(errors);
        };
        dates.map(|()| NewProject {
            client,
            name: self.name.clone(),
            description: present(&self.description),
            start_at,
            deadline_at,
            special_statuses: self.statuses.clone(),
        })
    }

    /// Only what differs from `saved`.
    pub fn patch(&self, saved: &Self, language: Language) -> Result<ProjectPatch, Vec<FieldError>> {
        let mut input = Input::new(language);
        let changed = |field| !self.same(saved, field);
        let start = changed(FieldId::ProjectStartAt)
            .then(|| input.date_time(FieldId::ProjectStartAt, &self.start));
        let deadline = changed(FieldId::ProjectDeadlineAt)
            .then(|| input.date_time(FieldId::ProjectDeadlineAt, &self.deadline));
        let description = changed(FieldId::ProjectDescription).then(|| present(&self.description));
        input.finish(ProjectPatch {
            name: changed(FieldId::ProjectName).then(|| self.name.clone()),
            description: cleared_or_set(description),
            start_at: cleared_or_set(start),
            deadline_at: cleared_or_set(deadline),
            special_statuses: changed(FieldId::ProjectSpecialStatuses)
                .then(|| self.statuses.clone()),
        })
    }
}

/// A blank entry is absent.
fn present(text: &str) -> Option<String> {
    (!text.trim().is_empty()).then(|| text.to_owned())
}

/// `None` keeps the stored value.
fn cleared_or_set<T>(change: Option<Option<T>>) -> Patch<T> {
    match change {
        None => Patch::Keep,
        Some(None) => Patch::Clear,
        Some(Some(value)) => Patch::Set(value),
    }
}
