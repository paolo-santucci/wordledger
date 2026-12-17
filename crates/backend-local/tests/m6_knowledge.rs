//! The knowledgebase through the composed backends (FR-69, FR-70, FR-71,
//! NFR-M6-09): articles are Markdown files under `Knowledgebase/` of a real
//! temporary Business root, an external edit is reported and never overwritten,
//! resolving it and attaching a file are the graphical interface's, and the
//! articles travel in a backup.

#[allow(dead_code)]
#[path = "support/profile.rs"]
mod profile;

use std::{
    env, fs,
    path::{Path, PathBuf},
};

use profile::{Profile, isolated};
use wl_backend_api::{
    AccessMode, AddDestination, ArticleId, ArticleView, BackendError, BackupAdmin, BackupTrigger,
    CancelToken, DestinationKind, Execution, ExternalInterface, FileAdmin, FileBackend, FileQuery,
    Keep, KnowledgeAdmin, KnowledgeBackend, OperationId, OperationStage, Outcome, PageRequest,
    ProgressSink, RecordKind, RecordRef, RestoreAdmin, SaveArticle, StageRestore, UserChosenPath,
    UserConfirmed,
};
use wl_backend_local::{GuiBackend, LocalBackend};

struct Quiet;

impl ProgressSink for Quiet {
    fn stage(&self, _: OperationStage) {}
}

fn chosen(path: &Path) -> UserChosenPath {
    UserChosenPath::new(path.to_path_buf())
}

/// A Business root of its own under a temporary directory, set for the profile.
fn business(gui: &GuiBackend) -> (tempfile::TempDir, PathBuf) {
    let work = tempfile::tempdir().unwrap();
    let root = work.path().join("business");
    fs::create_dir(&root).unwrap();
    let root = root.canonicalize().unwrap();
    gui.business_root_set(&chosen(&root)).unwrap();
    (work, root)
}

fn new_article(parent: Option<ArticleId>, title: &str, body: &str) -> SaveArticle {
    SaveArticle {
        id: None,
        expected_revision: None,
        parent,
        title: title.to_owned(),
        body: body.to_owned(),
    }
}

fn edit_article(view: &ArticleView, body: &str) -> SaveArticle {
    SaveArticle {
        id: Some(view.id),
        expected_revision: Some(view.revision),
        parent: view.parent,
        title: view.title.clone(),
        body: body.to_owned(),
    }
}

/// Where the article's file is: named by identity, under `Knowledgebase/`.
fn file_of(root: &Path, id: ArticleId) -> PathBuf {
    root.join("Knowledgebase").join(format!("{}.md", id.0))
}

fn article_entries(gui: &GuiBackend, id: ArticleId) -> Vec<wl_backend_api::FileEntryRow> {
    let query = FileQuery {
        record: Some(RecordRef {
            kind: RecordKind::Article,
            id: id.0,
            code: None,
            number: None,
        }),
        mode: None,
        state: None,
        page: PageRequest::default(),
    };
    gui.files_list(&query).unwrap().rows
}

/// FR-69, FR-71: a saved article is a Markdown file with exactly its bytes and a
/// registry entry; a file edited by another program is never overwritten.
#[test]
fn fr_other_03_files_on_disk() {
    isolated("fr_other_03_files_on_disk", |profile| {
        let gui = &profile.gui;
        let (_work, root) = business(gui);
        let guide = gui
            .save_article(&new_article(None, "Guide", "# Guide\n"))
            .unwrap();
        let body = "# Setup\n\nInstall the tool.\n";
        let setup = gui
            .save_article(&new_article(Some(guide.id), "Setup", body))
            .unwrap();

        assert_eq!(setup.parent, Some(guide.id));
        assert_eq!(setup.source, body);
        assert!(!setup.external_edit);
        let path = file_of(&root, setup.id);
        assert_eq!(fs::read(&path).unwrap(), body.as_bytes());
        let entries = article_entries(gui, setup.id);
        assert_eq!(entries.len(), 1);
        assert_eq!(
            entries[0].relative_path.as_deref(),
            Some(format!("Knowledgebase/{}.md", setup.id.0).as_str())
        );
        // The children of the guide are the setup article.
        let children = gui
            .list_articles(Some(guide.id), &PageRequest::default())
            .unwrap();
        assert_eq!(children.rows.len(), 1);
        assert_eq!(children.rows[0].title, "Setup");

        // An ordinary edit replaces the file and leaves nothing beside it.
        let edited = gui
            .save_article(&edit_article(&setup, "# Setup\n\nChanged.\n"))
            .unwrap();
        assert_eq!(edited.revision, setup.revision + 1);
        assert_eq!(fs::read(&path).unwrap(), b"# Setup\n\nChanged.\n");
        let names: Vec<_> = fs::read_dir(root.join("Knowledgebase"))
            .unwrap()
            .map(|entry| entry.unwrap().file_name())
            .collect();
        assert_eq!(names.len(), 2, "{names:?}");

        // Another program rewrites the file; the next save is refused and the
        // external bytes survive.
        fs::write(&path, b"# Setup\n\nWritten elsewhere.\n").unwrap();
        let refused = gui.save_article(&edit_article(&edited, "# Mine\n"));
        assert_eq!(refused, Err(BackendError::KbExternalEdit));
        assert_eq!(refused.unwrap_err().code(), "KB_EXTERNAL_EDIT");
        assert_eq!(fs::read(&path).unwrap(), b"# Setup\n\nWritten elsewhere.\n");
        let seen = gui.get_article(setup.id).unwrap();
        assert!(seen.external_edit);
        assert_eq!(seen.source, "# Setup\n\nWritten elsewhere.\n");
        let listed = gui
            .list_articles(Some(guide.id), &PageRequest::default())
            .unwrap();
        assert!(listed.rows[0].external_edit);

        // Keep::Disk adopts the disk text; the app's text is dropped.
        let adopted = gui
            .resolve_conflict(setup.id, Keep::Disk, edited.revision)
            .unwrap();
        assert!(!adopted.external_edit);
        assert_eq!(adopted.source, "# Setup\n\nWritten elsewhere.\n");
        assert_eq!(adopted.revision, edited.revision + 1);
        assert_eq!(fs::read(&path).unwrap(), b"# Setup\n\nWritten elsewhere.\n");
        // Nothing is left to resolve: the same call changes nothing.
        let again = gui
            .resolve_conflict(setup.id, Keep::Disk, adopted.revision)
            .unwrap();
        assert_eq!(again, adopted);
        // A stale revision is a conflict.
        assert_eq!(
            gui.resolve_conflict(setup.id, Keep::Disk, edited.revision),
            Err(BackendError::Conflict)
        );

        // The next save is an ordinary one again.
        let saved = gui
            .save_article(&edit_article(&adopted, "# Setup\n\nBack in the app.\n"))
            .unwrap();
        assert_eq!(fs::read(&path).unwrap(), b"# Setup\n\nBack in the app.\n");

        // Keep::App writes the last saved text back; what was on disk is kept
        // beside it, not deleted.
        fs::write(&path, b"second outside edit\n").unwrap();
        let restored = gui
            .resolve_conflict(setup.id, Keep::App, saved.revision)
            .unwrap();
        assert!(!restored.external_edit);
        assert_eq!(restored.source, "# Setup\n\nBack in the app.\n");
        assert_eq!(fs::read(&path).unwrap(), b"# Setup\n\nBack in the app.\n");
        let kept: Vec<_> = fs::read_dir(root.join("Knowledgebase"))
            .unwrap()
            .map(|entry| entry.unwrap().path())
            .filter(|found| *found != path && *found != file_of(&root, guide.id))
            .collect();
        assert_eq!(kept.len(), 1, "{kept:?}");
        assert_eq!(fs::read(&kept[0]).unwrap(), b"second outside edit\n");

        // A file that is gone is reported as missing, not as deleted.
        fs::remove_file(&path).unwrap();
        assert_eq!(
            gui.get_article(setup.id).unwrap_err(),
            BackendError::FileMissing
        );
        assert_eq!(
            gui.save_article(&edit_article(&restored, "# Mine\n")),
            Err(BackendError::KbExternalEdit)
        );
        let back = gui
            .resolve_conflict(setup.id, Keep::App, restored.revision)
            .unwrap();
        assert_eq!(back.source, "# Setup\n\nBack in the app.\n");
        assert_eq!(fs::read(&path).unwrap(), b"# Setup\n\nBack in the app.\n");
    });
}

/// FR-70: the rules of the service hold over the real store.
#[test]
fn fr_other_03_titles_hierarchy_and_markdown() {
    isolated("fr_other_03_titles_hierarchy_and_markdown", |profile| {
        let gui = &profile.gui;
        let (_work, _root) = business(gui);
        let guide = gui
            .save_article(&new_article(None, "Guide", "# G\n"))
            .unwrap();
        assert_eq!(
            gui.save_article(&new_article(None, "guide", "x")),
            Err(BackendError::KbTitleTaken)
        );
        // The same title is free under another parent.
        let child = gui
            .save_article(&new_article(Some(guide.id), "Guide", "x"))
            .unwrap();
        // An article cannot move under its own child.
        let mut cycle = edit_article(&guide, "# G\n");
        cycle.parent = Some(child.id);
        assert_eq!(
            gui.save_article(&cycle).unwrap_err().code(),
            "RULE_VIOLATION"
        );

        let page = gui
            .save_article(&new_article(
                None,
                "Inert",
                "# T\n\n<script>x</script> [l](javascript:alert(1))\n",
            ))
            .unwrap();
        assert_eq!(page.blocks.len(), 2);
        let shown = format!("{:?}", page.blocks);
        assert!(shown.contains("<script>x</script>"), "{shown}");
        assert!(shown.contains("javascript:alert(1)"), "{shown}");

        let long = "x".repeat((1 << 20) + 1);
        let too_long = gui.save_article(&new_article(None, "Long", &long));
        assert_eq!(too_long.unwrap_err().code(), "VALIDATION_FAILED");
    });
}

/// FR-69: deleting an article is a plan; the token confirms it; the rows go.
#[test]
fn fr_other_03_delete_is_a_plan() {
    isolated("fr_other_03_delete_is_a_plan", |profile| {
        let gui = &profile.gui;
        let (_work, _root) = business(gui);
        let guide = gui
            .save_article(&new_article(None, "Guide", "# G\n"))
            .unwrap();
        gui.save_article(&new_article(Some(guide.id), "Setup", "# S\n"))
            .unwrap();

        assert_eq!(
            gui.delete_article(guide.id, guide.revision, Execution::Unconfirmed),
            Err(BackendError::ConfirmationRequired)
        );
        let Outcome::Planned(plan) = gui
            .delete_article(guide.id, guide.revision, Execution::DryRun)
            .unwrap()
        else {
            panic!("a dry run plans");
        };
        assert_eq!(plan.affected.len(), 2);
        // Nothing changed yet.
        assert_eq!(
            gui.list_articles(None, &PageRequest::default())
                .unwrap()
                .rows
                .len(),
            1
        );
        let Outcome::Applied(done) = gui
            .delete_article(guide.id, guide.revision, Execution::Confirm(plan.token))
            .unwrap()
        else {
            panic!("a confirmed token applies");
        };
        assert_eq!(done.removed, 2);
        assert!(
            gui.list_articles(None, &PageRequest::default())
                .unwrap()
                .rows
                .is_empty()
        );
        assert_eq!(gui.get_article(guide.id), Err(BackendError::NotFound));
    });
}

/// FR-69: attaching a user-chosen file registers metadata only, and no host path
/// reaches an article view.
#[test]
fn fr_other_03_attachment() {
    isolated("fr_other_03_attachment", |profile| {
        let gui = &profile.gui;
        let (work, _root) = business(gui);
        let article = gui
            .save_article(&new_article(None, "Guide", "# G\n"))
            .unwrap();
        let attachment = work.path().join("synthetic-attachment-name.txt");
        fs::write(&attachment, b"synthetic attachment\n").unwrap();

        let attached = gui
            .attach(article.id, &chosen(&attachment), article.revision)
            .unwrap();
        assert_eq!(attached.attachments.len(), 1);
        assert_eq!(attached.revision, article.revision + 1);
        // The file stays where the owner has it.
        assert_eq!(fs::read(&attachment).unwrap(), b"synthetic attachment\n");
        let host = attachment.to_str().unwrap();
        let shown = format!("{attached:?}");
        assert!(!shown.contains(host) && !shown.contains("synthetic-attachment-name"));
        let fetched = gui.get_article(article.id).unwrap();
        assert_eq!(fetched.attachments, attached.attachments);
        assert!(!format!("{fetched:?}").contains(host));

        // The registry holds the article's own file and, besides it, the
        // attachment as a link without content.
        let links = |gui: &GuiBackend| -> Vec<_> {
            let mut all = article_entries(gui, article.id);
            all.retain(|entry| entry.relative_path.is_none());
            all
        };
        assert_eq!(article_entries(gui, article.id).len(), 2);
        let entries = links(gui);
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].id, attached.attachments[0]);
        let entry = gui.file_get(entries[0].id).unwrap();
        assert!(!entry.include_content);
        assert!(entry.versions.is_empty());

        // A stale revision and a file that is not there change nothing.
        assert_eq!(
            gui.attach(article.id, &chosen(&attachment), article.revision),
            Err(BackendError::Conflict)
        );
        let gone = work.path().join("gone.txt");
        assert_eq!(
            gui.attach(article.id, &chosen(&gone), attached.revision),
            Err(BackendError::FileMissing)
        );
        assert_eq!(links(gui).len(), 1);
        assert_eq!(
            gui.get_article(article.id).unwrap().revision,
            attached.revision
        );
    });
}

/// AD-31: `kb.save` is offered to MCP in Read & write and `kb.delete` is not;
/// resolving and attaching are not offered to any external interface.
#[test]
fn fr_other_03_external_exposure() {
    isolated("fr_other_03_external_exposure", |profile| {
        let (_work, _root) = business(&profile.gui);
        let mcp_mode = |mode| profile.set_mode(ExternalInterface::Mcp, mode);

        mcp_mode(AccessMode::ReadWrite);
        let mcp = LocalBackend::mcp().unwrap();
        let offered = mcp.offered(ExternalInterface::Mcp).unwrap();
        for op in [OperationId::KbList, OperationId::KbGet, OperationId::KbSave] {
            assert!(offered.contains(&op), "{op:?}");
        }
        for op in [
            OperationId::KbDelete,
            OperationId::KbResolveConflict,
            OperationId::KbAttach,
        ] {
            assert!(!offered.contains(&op), "{op:?}");
        }
        let saved = mcp
            .save_article(&new_article(None, "From MCP", "# M\n"))
            .unwrap();
        assert_eq!(mcp.get_article(saved.id).unwrap().source, "# M\n");
        assert_eq!(
            mcp.delete_article(saved.id, saved.revision, Execution::DryRun),
            Err(BackendError::AccessDenied)
        );

        mcp_mode(AccessMode::ReadOnly);
        assert_eq!(
            mcp.save_article(&edit_article(&saved, "# N\n")),
            Err(BackendError::AccessDenied)
        );
        assert!(mcp.get_article(saved.id).is_ok());

        mcp_mode(AccessMode::Disabled);
        assert_eq!(
            mcp.list_articles(None, &PageRequest::default())
                .unwrap_err(),
            BackendError::AccessDenied
        );
    });
}

/// NFR-M6-09: articles are in a backup, and a restored dataset has their rows
/// and, under the same Business root, their files.
#[test]
fn nfr_m6_09_articles_survive_backup_and_restore() {
    isolated("nfr_m6_09_articles_survive_backup_and_restore", |profile| {
        let gui = &profile.gui;
        let (work, root) = business(gui);
        let guide = gui
            .save_article(&new_article(None, "Guide", "# Guide\n"))
            .unwrap();
        let setup = gui
            .save_article(&new_article(Some(guide.id), "Setup", "# Setup\n\nText.\n"))
            .unwrap();
        let before = gui.list_articles(None, &PageRequest::default()).unwrap();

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

        // The rows came back; the Business root is a setting of the profile, not
        // of the archive, so the restored profile is pointed at the same one.
        // Without a root an article cannot be read: the listing checks each file.
        assert_eq!(
            target.list_articles(None, &PageRequest::default()),
            Err(BackendError::BusinessRootUnavailable)
        );
        target.business_root_set(&chosen(&root)).unwrap();
        let after = target.list_articles(None, &PageRequest::default()).unwrap();
        assert_eq!(after, before);
        let restored = target.get_article(setup.id).unwrap();
        assert_eq!(restored, setup);
        assert_eq!(restored.source, "# Setup\n\nText.\n");
        assert!(!restored.external_edit);
        // A save on the restored dataset is an ordinary one.
        let next = target
            .save_article(&edit_article(&restored, "# Setup\n\nMore.\n"))
            .unwrap();
        assert_eq!(
            fs::read(file_of(&root, setup.id)).unwrap(),
            b"# Setup\n\nMore.\n"
        );
        assert_eq!(next.revision, restored.revision + 1);
    });
}

#[allow(dead_code)]
fn unused(_: &Profile) {}
