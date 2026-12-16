use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
};
use wl_application::files::{Filesystem, ManagedFs, Placement};
use wl_backend_api::{
    BackendError, ConflictResolution, DesktopOutcome, DesktopUnavailable, UnsafePathReason,
    UserChosenPath,
};
use wl_domain::files::RelPath;

use crate::{Desktop, ManagedRoot, PlatformFilesystem, desktop_tests::FakeShell};

const ABC_SHA256: &str = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";

struct Fixture {
    directory: tempfile::TempDir,
    root: ManagedRoot,
    calls: Arc<Mutex<Vec<(&'static str, PathBuf)>>>,
}

impl Fixture {
    fn new() -> Self {
        Self::with_trash(DesktopOutcome::Done)
    }

    fn with_trash(outcome: DesktopOutcome) -> Self {
        let directory = tempfile::tempdir().unwrap();
        fs::create_dir(directory.path().join("root")).unwrap();
        fs::create_dir(directory.path().join("outside")).unwrap();
        let shell = FakeShell::answering(outcome);
        let calls = shell.calls.clone();
        let desktop = Desktop::with_shell(directory.path().join("outbox"), shell);
        let root = PlatformFilesystem::new(Arc::new(desktop))
            .open_root(&directory.path().join("root"))
            .unwrap();
        Self {
            directory,
            root,
            calls,
        }
    }

    fn inside(&self, path: &str) -> PathBuf {
        self.directory.path().join("root").join(path)
    }

    fn outside(&self, path: &str) -> PathBuf {
        self.directory.path().join("outside").join(path)
    }

    fn seed(&self, path: &str, bytes: &[u8]) {
        let target = self.inside(path);
        fs::create_dir_all(target.parent().unwrap()).unwrap();
        fs::write(target, bytes).unwrap();
    }

    /// Every entry under the fixture, links not followed.
    fn snapshot(&self) -> BTreeMap<PathBuf, Vec<u8>> {
        fn visit(path: &Path, seen: &mut BTreeMap<PathBuf, Vec<u8>>) {
            for entry in fs::read_dir(path).unwrap() {
                let path = entry.unwrap().path();
                let kind = fs::symlink_metadata(&path).unwrap().file_type();
                let content = if kind.is_file() {
                    fs::read(&path).unwrap()
                } else {
                    Vec::new()
                };
                seen.insert(path.clone(), content);
                if kind.is_dir() {
                    visit(&path, seen);
                }
            }
        }
        let mut seen = BTreeMap::new();
        visit(self.directory.path(), &mut seen);
        seen
    }

    /// Every operation on `path` is refused with `error` and changes nothing.
    fn assert_refused(&self, path: &str, error: BackendError) {
        let before = self.snapshot();
        let path = rel(path);
        let other = rel("untouched.txt");
        let source = self.outside("source.txt");
        let source = UserChosenPath::new(source);
        let replace = Some(ConflictResolution::ReplaceMovingExistingToTrash);
        let keep = Some(ConflictResolution::KeepBoth);

        assert_eq!(self.root.resolve(&path).err(), Some(error));
        assert_eq!(self.root.ensure_dir(&path).err(), Some(error));
        assert_eq!(self.root.place(b"new", &path, None).err(), Some(error));
        assert_eq!(self.root.place(b"new", &path, replace).err(), Some(error));
        assert_eq!(self.root.place(b"new", &path, keep).err(), Some(error));
        assert_eq!(self.root.move_in(&source, &path, None).err(), Some(error));
        assert_eq!(self.root.stat(&path).err(), Some(error));
        assert_eq!(self.root.read(&path).err(), Some(error));
        assert_eq!(self.root.hash(&path).err(), Some(error));
        assert_eq!(self.root.list(Some(&path)).err(), Some(error));
        assert_eq!(
            self.root.rename_no_replace(&path, &other).err(),
            Some(error)
        );
        assert_eq!(self.root.trash(&path).err(), Some(error));
        assert_eq!(self.root.delete_permanently(&path).err(), Some(error));
        assert_eq!(
            self.root.remove_created(&path, ABC_SHA256).err(),
            Some(error)
        );
        assert_eq!(self.snapshot(), before);
    }
}

fn rel(path: &str) -> RelPath {
    RelPath::parse(path).unwrap()
}

fn placed(path: &str) -> Placement {
    Placement::Placed(rel(path))
}

#[cfg(unix)]
#[test]
fn fr_file_03_links_refused() {
    use std::os::unix::fs::symlink;

    for (link, path) in [
        ("first", "first/b/c.txt"),
        ("a/middle", "a/middle/c.txt"),
        ("a/b/last", "a/b/last"),
    ] {
        let fixture = Fixture::new();
        fs::create_dir_all(fixture.inside("a/b")).unwrap();
        fs::create_dir_all(fixture.outside("b")).unwrap();
        fs::write(fixture.outside("source.txt"), b"abc").unwrap();
        fs::write(fixture.outside("b/c.txt"), b"abc").unwrap();
        symlink(fixture.outside(""), fixture.inside(link)).unwrap();
        fixture.assert_refused(path, BackendError::PathLinkEscape);
    }
}

#[test]
fn fr_file_03_fold_sibling_is_refused_before_any_change() {
    for (existing, asked) in [
        ("Fatture/a.pdf", "fatture/a.pdf"),
        ("a/Fattura.pdf", "a/fattura.pdf"),
    ] {
        let fixture = Fixture::new();
        fixture.seed(existing, b"abc");
        fs::write(fixture.outside("source.txt"), b"abc").unwrap();
        fixture.assert_refused(asked, BackendError::PathCaseCollision);
    }
}

#[test]
fn fr_file_03_a_decomposed_name_on_disk_is_the_same_entry() {
    let fixture = Fixture::new();
    fixture.seed("Attivite\u{301}/a.txt", b"abc");
    let path = rel("Attivit\u{e9}/a.txt");

    assert_eq!(fixture.root.read(&path).unwrap(), b"abc");
    assert_eq!(
        fixture.root.place(b"new", &path, None),
        Ok(Placement::Conflict)
    );
    assert_eq!(fs::read_dir(fixture.inside("")).unwrap().count(), 1);
}

#[test]
fn fr_file_03_over_long_paths_are_refused() {
    let fixture = Fixture::new();
    let long = vec!["a".repeat(200); 170].join("/");

    assert_eq!(
        fixture.root.ensure_dir(&rel(&long)),
        Err(BackendError::PathTooLong)
    );
    assert_eq!(fs::read_dir(fixture.inside("")).unwrap().count(), 0);
}

#[test]
fn fr_file_03_no_overwrite() {
    let fixture = Fixture::new();
    let path = rel("sub/target.txt");
    fixture.root.resolve(&path).unwrap();
    // Appears after resolution.
    fixture.seed("sub/target.txt", b"kept");
    fixture.seed("sub/other.txt", b"other");
    fs::write(fixture.outside("source.txt"), b"abc").unwrap();
    let source = UserChosenPath::new(fixture.outside("source.txt"));

    assert_eq!(
        fixture.root.place(b"new", &path, None),
        Ok(Placement::Conflict)
    );
    assert_eq!(
        fixture
            .root
            .place(b"new", &path, Some(ConflictResolution::Skip)),
        Ok(Placement::Skipped)
    );
    assert_eq!(
        fixture.root.move_in(&source, &path, None),
        Ok(Placement::Conflict)
    );
    assert_eq!(
        fixture.root.rename_no_replace(&rel("sub/other.txt"), &path),
        Err(BackendError::Conflict)
    );
    assert_eq!(fs::read(fixture.inside("sub/target.txt")).unwrap(), b"kept");
    assert_eq!(fs::read(fixture.inside("sub/other.txt")).unwrap(), b"other");
    assert_eq!(fs::read(fixture.outside("source.txt")).unwrap(), b"abc");
    assert_eq!(fs::read_dir(fixture.inside("sub")).unwrap().count(), 2);
}

#[test]
fn fr_file_03_keep_both_picks_a_free_name() {
    let fixture = Fixture::new();
    let path = rel("a.tar.gz");
    let keep = Some(ConflictResolution::KeepBoth);

    assert_eq!(
        fixture.root.place(b"1", &path, keep),
        Ok(placed("a.tar.gz"))
    );
    assert_eq!(
        fixture.root.place(b"2", &path, keep),
        Ok(placed("a.tar (2).gz"))
    );
    assert_eq!(
        fixture.root.place(b"3", &path, keep),
        Ok(placed("a.tar (3).gz"))
    );
    assert_eq!(fs::read(fixture.inside("a.tar.gz")).unwrap(), b"1");
}

#[test]
fn fr_file_06_replace_trashes_the_existing_file_first() {
    let fixture = Fixture::new();
    fixture.seed("a.txt", b"old");
    let replace = Some(ConflictResolution::ReplaceMovingExistingToTrash);
    // The fake trash keeps the file, so the publication must not overwrite it.
    let outcome = fixture.root.place(b"new", &rel("a.txt"), replace);

    assert_eq!(outcome, Ok(Placement::Conflict));
    // The root is canonical, so the shell gets the canonical path: on Windows
    // the temporary directory is spelled with a short name (`RUNNER~1`) and
    // the canonical form is the verbatim long one, which the native shell
    // strips before it calls the API.
    let canonical = fs::canonicalize(fixture.inside("")).unwrap().join("a.txt");
    assert_eq!(*fixture.calls.lock().unwrap(), [("trash", canonical)]);
    assert_eq!(fs::read(fixture.inside("a.txt")).unwrap(), b"old");
}

#[test]
fn fr_file_06_trash_unavailable_is_reported() {
    let unavailable = DesktopOutcome::Unavailable(DesktopUnavailable::PortalMissing);
    let fixture = Fixture::with_trash(unavailable);
    fixture.seed("a.txt", b"old");
    let path = rel("a.txt");
    let replace = Some(ConflictResolution::ReplaceMovingExistingToTrash);

    assert_eq!(fixture.root.trash(&path), Ok(unavailable));
    assert_eq!(
        fixture.root.place(b"new", &path, replace),
        Err(BackendError::PermanentDeleteNotConfirmed)
    );
    assert_eq!(fs::read(fixture.inside("a.txt")).unwrap(), b"old");
    assert_eq!(fs::read_dir(fixture.inside("")).unwrap().count(), 1);
}

#[test]
fn fr_file_03_move_in_removes_the_source_after_publication() {
    let fixture = Fixture::new();
    fs::write(fixture.outside("source.txt"), b"abc").unwrap();
    let source = UserChosenPath::new(fixture.outside("source.txt"));

    assert_eq!(
        fixture.root.move_in(&source, &rel("in/a.txt"), None),
        Ok(placed("in/a.txt"))
    );
    assert!(!fixture.outside("source.txt").exists());
    assert_eq!(fixture.root.hash(&rel("in/a.txt")).unwrap(), ABC_SHA256);
    assert_eq!(
        fixture.root.move_in(&source, &rel("in/b.txt"), None),
        Err(BackendError::FileMissing)
    );
}

#[test]
fn fr_file_03_moving_a_file_onto_itself_keeps_it() {
    let fixture = Fixture::new();
    fixture.seed("a.txt", b"abc");
    let source = UserChosenPath::new(fixture.inside("a.txt"));
    let replace = Some(ConflictResolution::ReplaceMovingExistingToTrash);

    assert_eq!(
        fixture.root.move_in(&source, &rel("a.txt"), replace),
        Ok(placed("a.txt"))
    );
    assert_eq!(fs::read(fixture.inside("a.txt")).unwrap(), b"abc");
    assert!(fixture.calls.lock().unwrap().is_empty());
}

#[cfg(unix)]
#[test]
fn fr_file_03_listing_does_not_follow_links() {
    let fixture = Fixture::new();
    fixture.seed("d/b.txt", b"abc");
    fixture.seed("d/sub/c.txt", b"abc");
    fixture.seed("d/trailing.", b"abc");
    std::os::unix::fs::symlink(fixture.outside(""), fixture.inside("d/link")).unwrap();

    let listed = fixture.root.list(Some(&rel("d"))).unwrap();

    let names: Vec<_> = listed
        .iter()
        .map(|e| (e.path.as_str(), e.stat.is_dir))
        .collect();
    assert_eq!(names, [("d/b.txt", false), ("d/sub", true)]);
    assert_eq!(fixture.root.list(None).unwrap().len(), 1);
}

#[test]
fn fr_file_06_only_an_unchanged_created_file_is_removed() {
    let fixture = Fixture::new();
    fixture.seed("a.txt", b"abc");
    let path = rel("a.txt");

    assert_eq!(
        fixture.root.remove_created(&path, &"0".repeat(64)),
        Ok(false)
    );
    assert!(fixture.inside("a.txt").exists());
    assert_eq!(fixture.root.remove_created(&path, ABC_SHA256), Ok(true));
    assert_eq!(fixture.root.remove_created(&path, ABC_SHA256), Ok(false));
    assert_eq!(fixture.root.stat(&path), Ok(None));
}

#[test]
fn fr_file_03_absolute_paths_are_made_relative_to_the_root() {
    let fixture = Fixture::new();

    assert_eq!(
        fixture.root.relative(&fixture.inside("a/b.txt")),
        Ok(Some(rel("a/b.txt")))
    );
    assert_eq!(fixture.root.relative(&fixture.outside("x")), Ok(None));
    assert_eq!(fixture.root.relative(&fixture.inside("")), Ok(None));
    assert_eq!(
        fixture.root.relative(&fixture.inside("../outside/x")),
        Err(BackendError::PathUnsafe(UnsafePathReason::Traversal))
    );
}

/// As `/home` is on Fedora Atomic: only what is at or below the root may not be a
/// link.
#[cfg(unix)]
#[test]
fn fr_file_03_a_linked_ancestor_of_the_root_is_followed_once() {
    let fixture = Fixture::new();
    fixture.seed("a.txt", b"abc");
    let alias = fixture.directory.path().join("alias");
    std::os::unix::fs::symlink(fixture.directory.path(), &alias).unwrap();
    std::os::unix::fs::symlink(fixture.outside(""), fixture.inside("link")).unwrap();
    let desktop = Desktop::with_shell("unused".into(), FakeShell::answering(DesktopOutcome::Done));
    let root = PlatformFilesystem::new(Arc::new(desktop))
        .open_root(&alias.join("root"))
        .unwrap();
    let canonical = fs::canonicalize(fixture.inside("")).unwrap();

    assert_eq!(root.read(&rel("a.txt")).unwrap(), b"abc");
    assert_eq!(root.resolve(&rel("a.txt")), Ok(canonical.join("a.txt")));
    for spelling in [canonical, alias.join("root")] {
        assert_eq!(
            root.relative(&spelling.join("a.txt")),
            Ok(Some(rel("a.txt")))
        );
    }
    assert_eq!(
        root.stat(&rel("link/source.txt")),
        Err(BackendError::PathLinkEscape)
    );
}

#[cfg(unix)]
#[test]
fn fr_file_03_a_linked_or_missing_root_is_refused() {
    let fixture = Fixture::new();
    let linked = fixture.directory.path().join("linked");
    std::os::unix::fs::symlink(fixture.inside(""), &linked).unwrap();
    let desktop = Desktop::with_shell("unused".into(), FakeShell::answering(DesktopOutcome::Done));
    let filesystem = PlatformFilesystem::new(Arc::new(desktop));
    let open = |path: &Path| filesystem.open_root(path).err();

    assert_eq!(open(&linked), Some(BackendError::PathLinkEscape));
    assert_eq!(
        open(&fixture.directory.path().join("absent")),
        Some(BackendError::BusinessRootUnavailable)
    );
    assert_eq!(
        open(Path::new("relative")),
        Some(BackendError::BusinessRootUnavailable)
    );
}
