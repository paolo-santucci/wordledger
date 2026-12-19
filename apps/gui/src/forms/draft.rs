//! The state of one edited record: what is saved, what is typed and the one
//! save that may be in flight. A save that fails loses nothing.

use wl_backend_api::{BackendError, FieldError, FieldId, FieldReason};

pub struct Draft<T> {
    saved: T,
    value: T,
    /// What was sent, which is what a successful save stores.
    in_flight: Option<T>,
    errors: Vec<FieldError>,
    failure: Option<BackendError>,
}

impl<T: Clone + PartialEq> Draft<T> {
    pub fn new(saved: T) -> Self {
        Self {
            value: saved.clone(),
            saved,
            in_flight: None,
            errors: Vec::new(),
            failure: None,
        }
    }

    pub fn value(&self) -> &T {
        &self.value
    }

    pub fn value_mut(&mut self) -> &mut T {
        &mut self.value
    }

    pub fn is_dirty(&self) -> bool {
        self.value != self.saved
    }

    pub fn is_saving(&self) -> bool {
        self.in_flight.is_some()
    }

    /// The field errors in the order they were found: the first gets focus.
    pub fn errors(&self) -> &[FieldError] {
        &self.errors
    }

    pub fn error(&self, field: FieldId) -> Option<FieldReason> {
        let found = self.errors.iter().find(|error| error.field == field);
        found.map(|error| error.reason)
    }

    /// Why the last save failed.
    pub fn failure(&self) -> Option<BackendError> {
        self.failure
    }

    /// The request to send. There is none while a save is in flight, or when
    /// `request` cannot read an entry.
    pub fn submit<R>(
        &mut self,
        request: impl FnOnce(&T) -> Result<R, Vec<FieldError>>,
    ) -> Option<R> {
        if self.is_saving() {
            return None;
        }
        self.failure = None;
        match request(&self.value) {
            Ok(request) => {
                self.errors.clear();
                self.in_flight = Some(self.value.clone());
                Some(request)
            }
            Err(errors) => {
                self.errors = errors;
                None
            }
        }
    }

    pub fn save_succeeded(&mut self) {
        if let Some(sent) = self.in_flight.take() {
            self.saved = sent;
        }
    }

    pub fn save_failed(&mut self, error: BackendError) {
        if self.in_flight.take().is_none() {
            return;
        }
        self.failure = Some(error);
        if let BackendError::Validation(field) = error {
            self.errors.push(field);
        }
    }

    /// Gives up waiting for the answer of the save in flight: what was typed
    /// stays unsaved, and no failure is reported because none was received.
    pub fn abandon_save(&mut self) {
        self.in_flight = None;
    }

    /// Drops what was typed and not saved.
    pub fn discard(&mut self) {
        self.value = self.saved.clone();
        self.errors.clear();
        self.failure = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use wl_backend_api::{FieldReason, Language};

    use crate::forms::input::Input;

    #[derive(Debug, Clone, PartialEq, Eq)]
    struct Form {
        volume: String,
        due: String,
    }

    fn draft() -> Draft<Form> {
        Draft::new(Form {
            volume: String::new(),
            due: String::new(),
        })
    }

    fn request(form: &Form) -> Result<(Option<String>, Option<String>), Vec<FieldError>> {
        let mut input = Input::new(Language::It);
        let volume = input.decimal(FieldId::ClientName, &form.volume);
        let due = input.date(FieldId::ClientNotes, &form.due);
        input.finish((volume, due.map(|date| format!("{date:?}"))))
    }

    fn entered(volume: &str, due: &str) -> Draft<Form> {
        let mut draft = draft();
        draft.value_mut().volume = volume.to_owned();
        draft.value_mut().due = due.to_owned();
        draft
    }

    #[test]
    fn a_draft_is_dirty_only_while_it_differs_from_what_is_saved() {
        let mut draft = draft();
        assert!(!draft.is_dirty());
        draft.value_mut().volume.push('1');
        assert!(draft.is_dirty());
        draft.value_mut().volume.clear();
        assert!(!draft.is_dirty());
    }

    #[test]
    fn discarding_returns_to_what_is_saved() {
        let mut draft = entered("1", "");
        draft.discard();
        assert!(!draft.is_dirty());
        assert_eq!(draft.value().volume, "");
    }

    #[test]
    fn a_second_submit_while_one_is_in_flight_is_ignored() {
        let mut draft = entered("1", "");
        assert!(draft.submit(request).is_some());
        assert!(draft.is_saving());
        assert_eq!(draft.submit(request), None);
    }

    #[test]
    fn a_successful_save_keeps_what_was_typed_meanwhile_as_unsaved() {
        let mut draft = entered("1", "");
        draft.submit(request);
        draft.value_mut().volume.push('2');
        draft.save_succeeded();
        assert!(!draft.is_saving());
        assert!(draft.is_dirty());
        draft.discard();
        assert_eq!(draft.value().volume, "1");
    }

    #[test]
    fn a_failed_save_keeps_every_entry_and_the_dirty_state() {
        let mut draft = entered("1,5", "31/12/2026");
        let before = draft.value().clone();
        draft.submit(request);
        draft.save_failed(BackendError::Conflict);
        assert_eq!(draft.value(), &before);
        assert!(draft.is_dirty());
        assert!(!draft.is_saving());
        assert_eq!(draft.failure(), Some(BackendError::Conflict));
        assert!(draft.submit(request).is_some());
        assert_eq!(draft.failure(), None);
    }

    #[test]
    fn a_refused_field_is_reported_beside_it() {
        let mut draft = entered("1", "");
        draft.submit(request);
        draft.save_failed(BackendError::Validation(FieldError {
            field: FieldId::ClientName,
            reason: FieldReason::Duplicate,
        }));
        assert_eq!(
            draft.error(FieldId::ClientName),
            Some(FieldReason::Duplicate)
        );
        assert_eq!(draft.error(FieldId::ClientNotes), None);
    }

    #[test]
    fn unreadable_input_is_a_field_error_and_nothing_is_sent() {
        let mut draft = entered("1.5", "31/02/2026");
        assert_eq!(draft.submit(request), None);
        assert!(!draft.is_saving());
        assert_eq!(draft.value().volume, "1.5");
        assert_eq!(
            draft.errors(),
            [FieldId::ClientName, FieldId::ClientNotes].map(|field| FieldError {
                field,
                reason: FieldReason::Malformed,
            })
        );
    }

    #[test]
    fn a_reply_without_a_save_in_flight_changes_nothing() {
        let mut draft = entered("1", "");
        draft.save_succeeded();
        draft.save_failed(BackendError::Conflict);
        assert!(draft.is_dirty());
        assert_eq!(draft.failure(), None);
    }
}
