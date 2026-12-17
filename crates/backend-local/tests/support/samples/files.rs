//! Files, folders and relocation.

use super::*;

pub(super) fn files(op: OperationId, world: &World) -> Sample {
    use OperationId as Op;
    let cancel = CancelToken::default;
    match op {
        Op::FilesList => owner_paged(|b, p| {
            let query = FileQuery {
                page: p.clone(),
                ..FileQuery::default()
            };
            b.files_list(&query).map(drop)
        }),
        Op::FileIncidentList => owner_paged(|b, p| {
            let query = IncidentQuery {
                page: p.clone(),
                ..IncidentQuery::default()
            };
            b.file_incidents(&query).map(drop)
        }),
        Op::FileGet => owner_found(world.filed().1.row.id, |b, id| b.file_get(id).map(drop)),
        Op::FoldersGet => {
            let record = world.filed().0;
            both(
                owner(move |b| b.folders_get(record).map(drop)),
                owner(|b| b.folders_get(unknown_record()).map(drop)),
                BackendError::NotFound,
            )
        }
        Op::FolderTemplateList => Sample {
            success: owner(|b| b.folder_templates().map(drop)),
            refusal: Refusal::AccessOnly,
        },
        Op::BusinessRootSet => {
            // Setting the root in use again is allowed; another one is a relocation.
            let (root, other) = (world.business_root(), world.scratch("other"));
            both(
                owner(move |b| b.business_root_set(&chosen(root)).map(drop)),
                owner(move |b| b.business_root_set(&chosen(other)).map(drop)),
                BackendError::Conflict,
            )
        }
        Op::FolderTemplateSave => {
            world.business_root();
            let shown = world.gui.folder_templates().unwrap();
            let revision = shown
                .iter()
                .find(|template| template.kind == FolderKind::Client)
                .and_then(|template| template.revision);
            let input = FolderTemplateInput {
                name_pattern: "{code} {name}".into(),
                subfolders: Vec::new(),
            };
            let stale = input.clone();
            both(
                owner(move |b| {
                    let saved = b.folder_template_save(FolderKind::Client, revision, &input);
                    saved.map(drop)
                }),
                owner(move |b| {
                    let seen = Some(revision.unwrap_or(0) + NEVER_READ);
                    let saved = b.folder_template_save(FolderKind::Client, seen, &stale);
                    saved.map(drop)
                }),
                BackendError::Conflict,
            )
        }
        Op::FoldersEnsure => {
            world.business_root();
            let record = world.client_record();
            both(
                owner(move |b| b.folders_ensure(record).map(drop)),
                owner(|b| b.folders_ensure(unknown_record()).map(drop)),
                BackendError::NotFound,
            )
        }
        Op::FolderAdopt => {
            let record = world.client_record();
            let existing = world.business_root().join("Synthetic adopted");
            fs::create_dir_all(&existing).unwrap();
            let absent = world.scratch("elsewhere").join("absent");
            let other = world.client_record();
            both(
                owner(move |b| b.folder_adopt(record, &chosen(existing)).map(drop)),
                owner(move |b| b.folder_adopt(other, &chosen(absent)).map(drop)),
                BackendError::FileMissing,
            )
        }
        Op::FilesAssociate => {
            let record = world.foldered();
            let (source, absent) = (world.source_file(), chosen("absent.txt"));
            let associate = move |record: RecordRef, source: UserChosenPath| Associate {
                record,
                sources: vec![source],
                mode: AssociateMode::Copy,
                include_content: false,
                subfolder: None,
                on_conflict: None,
            };
            let other = record.clone();
            both(
                owner(move |b| b.files_associate(&associate(record, source)).map(drop)),
                owner(move |b| b.files_associate(&associate(other, absent)).map(drop)),
                BackendError::FileMissing,
            )
        }
        Op::FilesRescan => both(
            owner(move |b| b.files_rescan(RescanScope::All, &cancel()).map(drop)),
            owner(move |b| {
                let stopped = cancel();
                stopped.cancel();
                b.files_rescan(RescanScope::All, &stopped).map(drop)
            }),
            BackendError::Cancelled,
        ),
        // A resolution it cannot apply is listed in the report, not refused.
        Op::FilesReconcile => Sample {
            success: owner(|b| {
                let lost = FileResolution::KeepMissing(unknown());
                let report = b.files_reconcile(&[lost])?;
                assert_eq!(report.refused.len(), 1);
                Ok(())
            }),
            refusal: Refusal::AccessOnly,
        },
        Op::FileRemoveReference => {
            let (gone, kept) = (world.filed().1, world.filed().1);
            both(
                owner(move |b| b.file_remove_reference(gone.row.id, gone.row.revision)),
                owner(move |b| {
                    b.file_remove_reference(kept.row.id, kept.row.revision + NEVER_READ)
                }),
                BackendError::Conflict,
            )
        }
        Op::FileSetBackupInclusion => {
            let (included, kept) = (world.linked(), world.linked());
            both(
                owner(move |b| {
                    let (id, revision) = (included.row.id, included.row.revision);
                    b.file_set_backup_inclusion(id, revision, true).map(drop)
                }),
                owner(move |b| {
                    let (id, revision) = (kept.row.id, kept.row.revision + NEVER_READ);
                    b.file_set_backup_inclusion(id, revision, true).map(drop)
                }),
                BackendError::Conflict,
            )
        }
        Op::FileRestoreWorkingCopy => {
            let (lost, kept) = (world.lost(), world.filed().1);
            both(
                owner(move |b| {
                    let (id, revision) = (lost.row.id, lost.row.revision);
                    b.file_restore_working_copy(id, revision).map(drop)
                }),
                owner(move |b| {
                    let (id, revision) = (kept.row.id, kept.row.revision + NEVER_READ);
                    b.file_restore_working_copy(id, revision).map(drop)
                }),
                BackendError::Conflict,
            )
        }
        Op::FileDelete => {
            let (lost, kept) = (world.lost(), world.filed().1);
            both(
                owner(move |b| {
                    let (id, revision) = (lost.row.id, lost.row.revision);
                    b.file_delete(id, revision, None, by_owner()).map(drop)
                }),
                owner(move |b| {
                    let (id, revision) = (kept.row.id, kept.row.revision + NEVER_READ);
                    b.file_delete(id, revision, None, by_owner()).map(drop)
                }),
                BackendError::Conflict,
            )
        }
        Op::RelocationRun => {
            let target = world.scratch("moved");
            both(
                owner(move |b| relocate(b, target).map(drop)),
                owner(|b| relocate(b, PathBuf::from("moved")).map(drop)),
                BackendError::DestinationRejected(PathRejection::NotAbsolute),
            )
        }
        Op::RelocationCleanup => {
            let target = world.scratch("moved");
            both(
                owner(move |b| {
                    let moved = relocate(b, target)?;
                    b.relocation_cleanup(moved.id, by_owner()).map(drop)
                }),
                owner(|b| b.relocation_cleanup(unknown(), by_owner()).map(drop)),
                BackendError::NotFound,
            )
        }
        Op::FoldersBulkRename => {
            world.filed();
            let rename = |pattern: &str| BulkRename {
                kind: FolderKind::Client,
                name_pattern: pattern.into(),
            };
            let (valid, empty) = (rename("{name} {code}"), rename(""));
            let run = move |request: BulkRename| {
                move |b: &GuiBackend| {
                    let key = key("rename").unwrap();
                    b.folders_bulk_rename(&request, by_owner(), &key, &cancel())
                        .map(drop)
                }
            };
            both(
                owner(run(valid)),
                owner(run(empty)),
                BackendError::InvalidValue,
            )
        }
        Op::FilesRecover => Sample {
            success: owner(|b| b.files_recover().map(drop)),
            refusal: Refusal::AccessOnly,
        },
        Op::FilesSweepOrphans => Sample {
            success: owner(|b| b.files_sweep_orphans().map(drop)),
            refusal: Refusal::AccessOnly,
        },
        _ => unreachable!("{op:?} is not a files operation"),
    }
}

/// Moves the Business root to the folder `target`, applied by the owner.
fn relocate(b: &GuiBackend, target: PathBuf) -> Result<wl_backend_api::FsOperationReport> {
    let key = key("relocation").unwrap();
    let outcome = b.relocation_run(&chosen(target), by_owner(), &key, &CancelToken::default());
    match outcome? {
        Outcome::Applied(report) => Ok(report),
        Outcome::Planned(plan) => panic!("not applied: {plan:?}"),
    }
}
