//! The open job editors as the shell sees them: a strip tab, a guard question
//! and a save for each record, never for the module as a whole (FR-39, FR-41).

use super::Model;
use crate::features::{Context, RecordHost};
use crate::forms::records::{DraftId, RecordSummary};

impl RecordHost for Model {
    fn summaries(&self) -> Vec<RecordSummary> {
        self.editors.summaries()
    }

    fn save_record(&mut self, id: DraftId, cx: &mut Context) {
        self.save_draft(id, cx);
    }

    fn discard_record(&mut self, id: DraftId) {
        self.editors.discard(id);
    }

    fn close_record(&mut self, id: DraftId) {
        self.editors.close(id);
        self.settle_front();
    }

    fn show_record(&mut self, id: DraftId) {
        self.editors.show(id);
        if self.editors.active_id() == Some(id) {
            self.front = super::model::Front::Editor;
        }
    }

    fn dataset_changed(&mut self) {
        Model::dataset_changed(self);
    }
}
