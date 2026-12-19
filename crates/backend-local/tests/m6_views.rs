//! Saved views through the composed graphical backend (FR-25, FR-33, FR-60,
//! NFR-M6-09): save, rename, delete and list, the name rule on the folded name,
//! the definition checked against the module's column catalogue, and the views
//! travelling in a backup. The views are the graphical interface's: the
//! command line and MCP are offered none.

#[allow(dead_code)]
#[path = "support/profile.rs"]
mod profile;

use std::{env, fs};

use profile::{Profile, isolated};
use wl_application::views::{NewView, ViewContent, ViewStore};
use wl_application::{
    AuditAction, AuditActor, AuditEntry, AuditSubject, DatasetFiles, DatasetLocation,
    ProfileCatalog,
};
use wl_backend_api::{
    AccessMode, AddDestination, BackendError, BackupAdmin, BackupTrigger, CancelToken, ColumnId,
    ColumnState, DestinationKind, ExternalInterface, ModuleId, OperationId, OperationStage,
    ProgressSink, RestoreAdmin, SaveView, SavedView, StageRestore, UserConfirmed, ViewAdmin,
    ViewDefinition, ViewId, ViewKind, ViewProblem,
};
use wl_backend_local::{GuiBackend, LocalBackend};
use wl_domain::{RecordId, UtcTimestamp};
use wl_persistence::{
    SUPPORTED_SCHEMA, SqliteBusinessStore, SqliteDatasetFiles, SqliteProfileCatalog,
};

struct Quiet;

impl ProgressSink for Quiet {
    fn stage(&self, _: OperationStage) {}
}

fn jobs() -> ModuleId {
    ModuleId::new("jobs").unwrap()
}

fn column(id: &str, order: u16) -> ColumnState {
    ColumnState {
        id: ColumnId::new(id).unwrap(),
        width: 120,
        visible: true,
        order,
    }
}

fn definition(columns: &[&str]) -> ViewDefinition {
    ViewDefinition {
        v: ViewDefinition::VERSION,
        filter: "{}".to_owned(),
        sort: Some(r#"{"key":"deadline_at","direction":"asc"}"#.to_owned()),
        columns: columns
            .iter()
            .zip(0..)
            .map(|(id, order)| column(id, order))
            .collect(),
        group_by: None,
        widgets: Vec::new(),
    }
}

fn new_view(name: &str, kind: ViewKind, definition: ViewDefinition) -> SaveView {
    SaveView {
        id: None,
        expected_revision: None,
        module: jobs(),
        kind,
        name: name.to_owned(),
        definition,
    }
}

fn late(gui: &GuiBackend) -> SavedView {
    gui.save_view(&new_view(
        "Late",
        ViewKind::View,
        definition(&["code", "name", "status"]),
    ))
    .unwrap()
}

fn invalid(result: wl_backend_api::Result<SavedView>) -> ViewProblem {
    match result {
        Err(BackendError::ViewDefinitionInvalid(problem)) => problem,
        other => panic!("expected VIEW_DEFINITION_INVALID, got {other:?}"),
    }
}

fn store(profile: &Profile) -> SqliteBusinessStore {
    SqliteBusinessStore::registered(SqliteProfileCatalog::new(&profile.root))
}

/// FR-25, FR-33: a saved view is listed as saved; a stale revision, a name that
/// folds equal and a column the module does not have are each refused.
#[test]
fn fr_ux_02_view_roundtrip() {
    isolated("fr_ux_02_view_roundtrip", |profile| {
        let gui = &profile.gui;
        let saved = late(gui);
        assert_eq!(saved.name, "Late");
        assert_eq!(saved.dropped_columns, Vec::<String>::new());

        let listed = gui.list_views(jobs(), ViewKind::View).unwrap();
        assert_eq!(listed, vec![saved.clone()]);

        let renamed = gui
            .rename_view(saved.id, "Overdue".to_owned(), saved.revision)
            .unwrap();
        assert_eq!(renamed.name, "Overdue");
        assert_eq!(renamed.revision, saved.revision + 1);
        assert_eq!(renamed.definition, saved.definition);

        // The first revision is stale now.
        let stale = gui.rename_view(saved.id, "Again".to_owned(), saved.revision);
        assert_eq!(stale.unwrap_err().code(), "REVISION_CONFLICT");
        assert_eq!(
            gui.delete_view(saved.id, saved.revision),
            Err(BackendError::Conflict)
        );

        // The folded name is taken: case and accents do not make a new name.
        let taken = gui.save_view(&new_view("OVERDUE", ViewKind::View, definition(&["code"])));
        assert_eq!(taken.unwrap_err().code(), "VIEW_NAME_TAKEN");
        let accented = gui.save_view(&new_view(
            "\u{d3}verdue",
            ViewKind::View,
            definition(&["code"]),
        ));
        assert_eq!(accented, Err(BackendError::ViewNameTaken));
        // The same name is free for another kind or another module.
        let other_kind = new_view("Overdue", ViewKind::Filter, filter_definition());
        gui.save_view(&other_kind).unwrap();

        // Renaming onto an existing name is the same refusal.
        let second = gui
            .save_view(&new_view("Open", ViewKind::View, definition(&["code"])))
            .unwrap();
        assert_eq!(
            gui.rename_view(second.id, "overdue".to_owned(), second.revision),
            Err(BackendError::ViewNameTaken)
        );

        let ghost = gui.save_view(&new_view(
            "Ghost",
            ViewKind::View,
            definition(&["code", "ghost"]),
        ));
        assert_eq!(invalid(ghost), ViewProblem::UnknownColumn);

        gui.delete_view(renamed.id, renamed.revision).unwrap();
        let rest = gui.list_views(jobs(), ViewKind::View).unwrap();
        assert_eq!(rest.len(), 1);
        assert_eq!(rest[0].name, "Open");
        assert_eq!(
            gui.delete_view(renamed.id, renamed.revision),
            Err(BackendError::NotFound)
        );
    });
}

/// FR-33, EC-22: a refused definition names its problem; a replacing save
/// checks the revision; the audit rows record each write.
#[test]
fn fr_ux_02_definitions_are_checked_on_save() {
    isolated("fr_ux_02_definitions_are_checked_on_save", |profile| {
        let gui = &profile.gui;
        let save = |mutate: &dyn Fn(&mut ViewDefinition)| {
            let mut one = definition(&["code", "name"]);
            mutate(&mut one);
            gui.save_view(&new_view("Checked", ViewKind::View, one))
        };

        assert_eq!(invalid(save(&|d| d.v = 2)), ViewProblem::UnsupportedVersion);
        assert_eq!(
            invalid(save(
                &|d| d.sort = Some(r#"{"key":"nope","direction":"asc"}"#.into())
            )),
            ViewProblem::UnknownSortKey
        );
        assert_eq!(
            invalid(save(&|d| d.filter = r#"{"nope":1}"#.into())),
            ViewProblem::UnknownFilter
        );
        assert_eq!(
            invalid(save(&|d| d.columns[0].width = 4)),
            ViewProblem::ColumnWidth
        );
        assert_eq!(
            invalid(save(&|d| d
                .columns
                .iter_mut()
                .for_each(|c| c.visible = false))),
            ViewProblem::NoVisibleColumn
        );
        assert_eq!(
            invalid(save(&|d| d.group_by = Some(ColumnId::new("ghost").unwrap()))),
            ViewProblem::UnknownColumn
        );
        let wide = "x".repeat(64 * 1024);
        assert_eq!(
            invalid(save(&|d| d.filter = format!(r#"{{"search":"{wide}"}}"#))),
            ViewProblem::TooLarge
        );
        let long_name = new_view(
            "n".repeat(81).as_str(),
            ViewKind::View,
            definition(&["code"]),
        );
        assert_eq!(invalid(gui.save_view(&long_name)), ViewProblem::Name);
        assert!(gui.list_views(jobs(), ViewKind::View).unwrap().is_empty());

        // A module that has no catalogue is not a module of the application.
        let mut elsewhere = new_view("Elsewhere", ViewKind::View, definition(&["code"]));
        elsewhere.module = ModuleId::new("nowhere").unwrap();
        assert_eq!(gui.save_view(&elsewhere), Err(BackendError::InvalidValue));

        // Replacing a view: the revision goes with the id.
        let first = late(gui);
        let mut again = new_view("Late", ViewKind::View, definition(&["code", "total"]));
        again.id = Some(first.id);
        assert_eq!(gui.save_view(&again), Err(BackendError::InvalidValue));
        again.expected_revision = Some(first.revision + 5);
        assert_eq!(gui.save_view(&again), Err(BackendError::Conflict));
        again.expected_revision = Some(first.revision);
        let replaced = gui.save_view(&again).unwrap();
        assert_eq!(replaced.revision, first.revision + 1);
        assert_eq!(replaced.definition.columns.len(), 2);
        // A new view that names an id, or a revision without one, is malformed.
        let mut stray = new_view("Stray", ViewKind::View, definition(&["code"]));
        stray.expected_revision = Some(0);
        assert_eq!(gui.save_view(&stray), Err(BackendError::InvalidValue));
    });
}

fn filter_definition() -> ViewDefinition {
    ViewDefinition {
        v: ViewDefinition::VERSION,
        filter: r#"{"status":"open"}"#.to_owned(),
        sort: None,
        columns: Vec::new(),
        group_by: None,
        widgets: Vec::new(),
    }
}

/// FR-60: a filter view holds the compound filter and nothing of a grid.
#[test]
fn fr_other_01_filter_view() {
    isolated("fr_other_01_filter_view", |profile| {
        let gui = &profile.gui;
        let saved = gui
            .save_view(&new_view(
                "Open work",
                ViewKind::Filter,
                filter_definition(),
            ))
            .unwrap();
        assert_eq!(saved.kind, ViewKind::Filter);
        assert_eq!(
            gui.list_views(jobs(), ViewKind::Filter).unwrap(),
            vec![saved.clone()]
        );
        // The filter is not among the views of the same module.
        assert!(gui.list_views(jobs(), ViewKind::View).unwrap().is_empty());

        let mut with_columns = filter_definition();
        with_columns.columns = definition(&["code"]).columns;
        assert_eq!(
            invalid(gui.save_view(&new_view("Grid", ViewKind::Filter, with_columns))),
            ViewProblem::UnknownColumn
        );
        let mut with_sort = filter_definition();
        with_sort.sort = definition(&["code"]).sort;
        assert_eq!(
            invalid(gui.save_view(&new_view("Sorted", ViewKind::Filter, with_sort))),
            ViewProblem::UnknownSortKey
        );
        let mut bad = filter_definition();
        bad.filter = r#"{"status":"nonsense"}"#.to_owned();
        assert_eq!(
            invalid(gui.save_view(&new_view("Bad", ViewKind::Filter, bad))),
            ViewProblem::UnknownFilter
        );
        let renamed = gui
            .rename_view(saved.id, "Open jobs".to_owned(), saved.revision)
            .unwrap();
        gui.delete_view(renamed.id, renamed.revision).unwrap();
        assert!(gui.list_views(jobs(), ViewKind::Filter).unwrap().is_empty());
    });
}

/// EC-22: a view whose column left the catalogue loads without it, says so, and
/// the stored row is untouched.
#[test]
fn fr_ux_02_a_stored_view_loses_a_removed_column_on_load() {
    isolated(
        "fr_ux_02_a_stored_view_loses_a_removed_column_on_load",
        |profile| {
            let stored = definition(&["code", "old", "name"]);
            let text = serde_json::to_string(&serde_json::json!({
                "v": 1, "filter": stored.filter, "sort": stored.sort,
                "columns": stored.columns.iter().map(|c| serde_json::json!({
                    "id": c.id.as_str(), "width": c.width, "visible": c.visible, "order": c.order
                })).collect::<Vec<_>>(),
                "group_by": "old", "widgets": [],
            }))
            .unwrap();
            let id = ViewId(RecordId::from_bytes([7; 16]));
            let now = UtcTimestamp::parse_rfc3339("2026-03-02T09:00:00.000Z").unwrap();
            let audit = AuditEntry {
                subject: Some(AuditSubject {
                    kind: "ui_saved_view",
                    id: id.0,
                }),
                ..AuditEntry::succeeded(
                    now,
                    AuditActor::Gui,
                    AuditAction::Business(OperationId::ViewSave),
                )
            };
            ViewStore::insert(
                &store(profile),
                &NewView {
                    id,
                    module: jobs(),
                    kind: ViewKind::View,
                    created_at: now,
                    content: ViewContent {
                        name: "Legacy".to_owned(),
                        name_fold: "legacy".to_owned(),
                        definition: text.clone(),
                        definition_version: 1,
                    },
                },
                audit,
            )
            .unwrap();

            let gui = &profile.gui;
            let loaded = gui.list_views(jobs(), ViewKind::View).unwrap();
            assert_eq!(loaded.len(), 1);
            assert_eq!(loaded[0].dropped_columns, ["old"]);
            let kept: Vec<_> = loaded[0]
                .definition
                .columns
                .iter()
                .map(|c| c.id.as_str())
                .collect();
            assert_eq!(kept, ["code", "name"]);
            assert_eq!(loaded[0].definition.group_by, None);

            // Saving it back as it was is refused; the row stays as stored.
            let again = SaveView {
                id: Some(id),
                expected_revision: Some(loaded[0].revision),
                module: jobs(),
                kind: ViewKind::View,
                name: "Legacy".to_owned(),
                definition: serde_json::from_str(&text).unwrap(),
            };
            assert_eq!(invalid(gui.save_view(&again)), ViewProblem::UnknownColumn);
            let row = ViewStore::get(&store(profile), id).unwrap();
            assert_eq!(row.content.definition, text);
            assert_eq!(row.revision, loaded[0].revision);
        },
    );
}

/// The audit trail of the three writes, by action and subject.
#[test]
fn fr_ux_02_each_write_leaves_an_audit_row() {
    isolated("fr_ux_02_each_write_leaves_an_audit_row", |profile| {
        let gui = &profile.gui;
        let before = audit_actions(profile);
        let saved = late(gui);
        let renamed = gui
            .rename_view(saved.id, "Overdue".to_owned(), saved.revision)
            .unwrap();
        gui.delete_view(renamed.id, renamed.revision).unwrap();
        // A refused write leaves none.
        let _ = gui.rename_view(renamed.id, "Gone".to_owned(), renamed.revision);
        let after = audit_actions(profile);
        assert_eq!(
            after[before.len()..],
            ["view.save", "view.rename", "view.delete"]
        );
    });
}

/// The view actions of the audit trail, oldest first, read from the export.
fn audit_actions(profile: &Profile) -> Vec<String> {
    let active = SqliteProfileCatalog::new(&profile.root)
        .active()
        .unwrap()
        .unwrap();
    let out = tempfile::tempdir().unwrap();
    let snapshot = out.path().join("snapshot.sqlite");
    let location = DatasetLocation::new(active.location.directory());
    SqliteDatasetFiles.snapshot(&location, &snapshot).unwrap();
    SqliteDatasetFiles
        .export(&snapshot, out.path(), SUPPORTED_SCHEMA)
        .unwrap();
    let text = fs::read_to_string(out.path().join("export/csv/audit_event.csv")).unwrap();
    text.lines()
        .filter_map(|line| {
            ["view.save", "view.rename", "view.delete"]
                .into_iter()
                .find(|code| line.contains(&format!(",{code},")))
                .map(str::to_owned)
        })
        .collect()
}

/// NFR-M6-09: views are in a backup, and a restored dataset has them.
#[test]
fn nfr_m6_09_views_survive_backup_and_restore() {
    isolated("nfr_m6_09_views_survive_backup_and_restore", |profile| {
        let gui = &profile.gui;
        let grid = late(gui);
        let filter = gui
            .save_view(&new_view(
                "Open work",
                ViewKind::Filter,
                filter_definition(),
            ))
            .unwrap();
        let counted = store_counts(profile);
        assert_eq!(counted, 2);

        let work = tempfile::tempdir().unwrap();
        let copies = work.path().join("copies");
        fs::create_dir(&copies).unwrap();
        gui.add_destination(AddDestination {
            label: "copies".into(),
            path: copies.clone(),
            kind: DestinationKind::Local,
            separate_storage: UserConfirmed::by_owner(),
        })
        .unwrap();
        let settings = gui.backup_overview().unwrap().settings.revision;
        gui.set_plaintext(UserConfirmed::by_owner(), settings)
            .unwrap();
        gui.run_backup(BackupTrigger::Manual, &Quiet, &CancelToken::default())
            .unwrap();
        let archive = fs::read_dir(&copies)
            .unwrap()
            .next()
            .unwrap()
            .unwrap()
            .path();

        let base = env::var(wl_platform::DEVELOPMENT_PROFILE_ENV).unwrap();
        let target = GuiBackend::open_profile(&format!("{base}-target")).unwrap();
        let staged = target
            .stage_restore(
                StageRestore {
                    archive,
                    identity: None,
                },
                &Quiet,
                &CancelToken::default(),
            )
            .unwrap();
        target
            .activate_restore(staged.id, UserConfirmed::by_owner(), &Quiet)
            .unwrap();

        assert_eq!(
            target.list_views(jobs(), ViewKind::View).unwrap(),
            vec![grid]
        );
        assert_eq!(
            target.list_views(jobs(), ViewKind::Filter).unwrap(),
            vec![filter]
        );
    });
}

fn store_counts(profile: &Profile) -> u64 {
    use wl_application::{BusinessStore, BusinessTx};
    store(profile)
        .read(|tx| tx.summary())
        .unwrap()
        .counts
        .ui_saved_view
}

/// AD-31: the view operations are the graphical interface's alone.
#[test]
fn fr_ux_02_view_operations_stay_hidden_for_cli_and_mcp() {
    isolated(
        "fr_ux_02_view_operations_stay_hidden_for_cli_and_mcp",
        |profile| {
            let views = [
                OperationId::ViewList,
                OperationId::ViewSave,
                OperationId::ViewRename,
                OperationId::ViewDelete,
            ];
            for interface in [ExternalInterface::Cli, ExternalInterface::Mcp] {
                profile.set_mode(interface, AccessMode::ReadWrite);
                let backend = match interface {
                    ExternalInterface::Cli => LocalBackend::cli(),
                    ExternalInterface::Mcp => LocalBackend::mcp(),
                }
                .unwrap();
                let offered = backend.offered(interface).unwrap();
                for op in views {
                    assert!(!offered.contains(&op), "{interface:?} {op:?}");
                }
            }
        },
    );
}
