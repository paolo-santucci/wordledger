//! The saved-view operations of the mock. Views are the graphical interface's
//! and the mock keeps none: a method answers what a test queued, else
//! `UNSUPPORTED`.

use super::*;

impl ViewAdmin for MockBackend {
    scripted! {
        fn list_views(module: ModuleId, kind: ViewKind) -> Vec<SavedView>;
        fn save_view(request: &SaveView) -> SavedView;
        fn rename_view(id: ViewId, name: String, expected_revision: i64) -> SavedView;
        fn delete_view(id: ViewId, expected_revision: i64) -> ();
    }
}
