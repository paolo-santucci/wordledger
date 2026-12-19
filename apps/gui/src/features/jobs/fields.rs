//! The job editor as a model (V03, V04): which controls the editor offers, in
//! the canon order, and the catalog text that names each of them. The view
//! draws from it, and a test reads the accessible tree against it.

use wl_backend_api::{FieldError, FieldId};

/// A control of the job editor.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[allow(
    dead_code,
    reason = "the view constructs the controls it draws; the others complete the V03/V04 list that the accessible-tree test walks"
)]
pub enum EditorField {
    Client,
    Project,
    Contact,
    ClientReference,
    PoNumber,
    Name,
    ServiceGroup,
    Service,
    AssignedAt,
    DeadlineAt,
    /// The work status: shown, never typed; the lifecycle actions change it.
    WorkStatus,
    WorkNotes,
    Instructions,
    SpecialStatuses,
    /// The way from the job to its files (V02 folder action).
    FolderAccess,
}

/// The canon order of V03 and V04: context, work, timeline, notes, then the
/// statuses and the folder. The price is drawn by the pricing editor between
/// the service and the dates; its controls are named by the pricing editor.
#[cfg(test)]
const FORM: [EditorField; 15] = [
    EditorField::Client,
    EditorField::Project,
    EditorField::Contact,
    EditorField::ClientReference,
    EditorField::PoNumber,
    EditorField::Name,
    EditorField::ServiceGroup,
    EditorField::Service,
    EditorField::AssignedAt,
    EditorField::DeadlineAt,
    EditorField::WorkStatus,
    EditorField::WorkNotes,
    EditorField::Instructions,
    EditorField::SpecialStatuses,
    EditorField::FolderAccess,
];

impl EditorField {
    /// The catalog context of the name of this control.
    pub fn label(self) -> &'static str {
        match self {
            Self::Client => "field.job.client",
            Self::Project => "field.job.project",
            Self::Contact => "field.job.contact",
            Self::ClientReference => "field.job.client_reference",
            Self::PoNumber => "field.job.po_number",
            Self::Name => "field.job.name",
            Self::ServiceGroup => "field.job.service_group",
            Self::Service => "field.job.service",
            Self::AssignedAt => "field.job.assigned_at",
            Self::DeadlineAt => "field.job.deadline_at",
            Self::WorkStatus => "jobs.column.status",
            Self::WorkNotes => "field.job.work_notes",
            Self::Instructions => "field.job.instructions",
            Self::SpecialStatuses => "field.job.special_statuses",
            Self::FolderAccess => "jobs.folder.label",
        }
    }

    /// Whether the label carries the required mark (C26).
    #[cfg(test)]
    pub fn required(self) -> bool {
        matches!(self, Self::Client | Self::Name)
    }
}

/// The controls of the editor of a new job, or of a saved one. Both offer the
/// same set; a saved job shows its client and project as read-only values.
#[cfg(test)]
pub fn editor_fields(_saved: bool) -> &'static [EditorField] {
    &FORM
}

/// The fields in the order of the form, the price after the service: the one
/// refused field that comes first takes the focus, whatever the order the
/// refusals were found in.
const REFUSAL_ORDER: [FieldId; 14] = [
    FieldId::JobClient,
    FieldId::JobProject,
    FieldId::JobContact,
    FieldId::JobClientReference,
    FieldId::JobPoNumber,
    FieldId::JobName,
    FieldId::JobServiceGroup,
    FieldId::JobService,
    FieldId::JobPricing,
    FieldId::JobAssignedAt,
    FieldId::JobDeadlineAt,
    FieldId::JobWorkNotes,
    FieldId::JobInstructions,
    FieldId::JobSpecialStatuses,
];

/// The refused field that is first in the form.
pub fn first_refused(errors: &[FieldError]) -> Option<FieldId> {
    let refused = |field: &&FieldId| errors.iter().any(|error| error.field == **field);
    REFUSAL_ORDER.iter().find(refused).copied()
}

#[cfg(test)]
mod tests {
    use wl_backend_api::FieldReason;

    use super::*;

    fn refused(field: FieldId) -> FieldError {
        FieldError {
            field,
            reason: FieldReason::Required,
        }
    }

    #[test]
    fn the_first_refused_control_in_the_form_takes_the_focus() {
        let found = [FieldId::JobDeadlineAt, FieldId::JobClient].map(refused);
        assert_eq!(first_refused(&found), Some(FieldId::JobClient));
        let found = [FieldId::JobDeadlineAt, FieldId::JobPricing].map(refused);
        assert_eq!(first_refused(&found), Some(FieldId::JobPricing));
        assert_eq!(first_refused(&[]), None);
    }
}
