//! A process killed on either side of the registry commit of an activation
//! leaves exactly one complete dataset in use.

use super::backup_tests::{Profile, quiet};
use super::backups::ProfileWorkspace;
use super::process_tests::{TestChild, acknowledge_and_wait};
use super::*;
use std::{fs, path::Path};
use wl_application::{BackupWorkspace, DatasetLocation, PathPolicy, RestoreWorkspace, RunRecord};
use wl_backend_api::{BackupAdmin, BackupRunId, RestoreAdmin, StageRestore};
use wl_domain::RecordId;

pub(crate) const ARCHIVE: &str = "restore.zip";

/// Where the child stops.
#[derive(Clone, Copy, PartialEq)]
enum Point {
    /// The staged directory is renamed; the registry is not yet committed.
    Promoted,
    /// The registry is committed; the staging is about to be removed.
    Committed,
}

struct HangingWorkspace {
    real: ProfileWorkspace,
    point: Point,
}

impl BackupWorkspace for HangingWorkspace {
    fn create_staging(&self, id: RecordId) -> Result<PathBuf> {
        self.real.create_staging(id)
    }
    fn remove_staging(&self, id: RecordId) -> Result<()> {
        if self.point == Point::Committed {
            acknowledge_and_wait("committed");
        }
        self.real.remove_staging(id)
    }
    fn database_target(&self, staging: &Path) -> Result<PathBuf> {
        self.real.database_target(staging)
    }
    fn stage_files(&self, d: &DatasetLocation, s: &Path, synthetic: bool) -> Result<()> {
        self.real.stage_files(d, s, synthetic)
    }
    fn stage_settings(&self, s: &Path, v: &BackupSettingsView, l: Language) -> Result<()> {
        self.real.stage_settings(s, v, l)
    }
    fn empty_file(&self, staging: &Path) -> Result<PathBuf> {
        self.real.empty_file(staging)
    }
    fn remove_partial_copy(&self, destination: &Path, run: BackupRunId) -> Result<()> {
        self.real.remove_partial_copy(destination, run)
    }
    fn remove_unrecorded_copy(&self, destination: &Path, run: &RunRecord) -> Result<()> {
        self.real.remove_unrecorded_copy(destination, run)
    }
    fn path_policy(&self, destinations: &[PathBuf]) -> Result<Box<dyn PathPolicy>> {
        self.real.path_policy(destinations)
    }
}

impl RestoreWorkspace for HangingWorkspace {
    fn promote(&self, staged: &DatasetLocation, instance: RecordId) -> Result<DatasetLocation> {
        let promoted = self.real.promote(staged, instance)?;
        if self.point == Point::Promoted {
            acknowledge_and_wait("promoted");
        }
        Ok(promoted)
    }
    fn is_encrypted(&self, archive: &Path) -> Result<bool> {
        self.real.is_encrypted(archive)
    }
}

/// The child: stages, then activates until the chosen point.
pub(crate) fn hang_activation(root: &Path, committed: bool) {
    let point = if committed {
        Point::Committed
    } else {
        Point::Promoted
    };
    let gui = GuiBackend::initialize(root, Arc::new(SystemClock)).unwrap();
    let real = ProfileWorkspace::new(gui.0.layout().unwrap());
    let restores = gui
        .0
        .restores_with(HangingWorkspace { real, point })
        .unwrap();
    let request = StageRestore {
        archive: root.join(ARCHIVE),
        identity: None,
    };
    let staged = restores
        .stage_restore(request, &quiet(), &CancelToken::default())
        .unwrap();
    let _ = restores.activate_restore(staged.id, UserConfirmed::by_owner(), &quiet());
}

/// A profile at value 2 with an archive of value 1.
pub(crate) fn profile_with_archive() -> Profile {
    let profile = Profile::new();
    profile.add("first");
    let gui = profile.gui();
    gui.set_plaintext(UserConfirmed::by_owner(), profile.revision())
        .unwrap();
    gui.increment_demo(0).unwrap();
    profile.run().unwrap();
    gui.increment_demo(1).unwrap();
    fs::copy(&profile.files("first")[0], profile.root().join(ARCHIVE)).unwrap();
    profile
}

fn entries(directory: &Path) -> Vec<String> {
    fs::read_dir(directory).map_or_else(
        |_| Vec::new(),
        |found| {
            found
                .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
                .collect()
        },
    )
}

#[test]
fn a_kill_before_the_registry_commit_keeps_the_old_dataset() {
    let profile = profile_with_archive();

    TestChild::kill_after_acknowledgement(&profile.root(), "restore-hang-promoted");

    let gui = profile.gui();
    assert_eq!(
        gui.read_demo(),
        Ok(DemoRecord {
            value: 2,
            revision: 2
        })
    );
    assert_eq!(entries(&profile.root().join("datasets")).len(), 1);
    let quarantined = entries(&profile.root().join("quarantine"));
    assert!(quarantined.iter().any(|name| name.starts_with("orphan-")));
    assert!(profile.staging_is_empty());
}

#[test]
fn a_kill_after_the_registry_commit_keeps_the_restored_dataset() {
    let profile = profile_with_archive();

    TestChild::kill_after_acknowledgement(&profile.root(), "restore-hang-committed");

    let gui = profile.gui();
    assert_eq!(
        gui.read_demo(),
        Ok(DemoRecord {
            value: 1,
            revision: (1 << 32) + 1
        })
    );
    assert_eq!(entries(&profile.root().join("datasets")).len(), 2);
    assert!(entries(&profile.root().join("quarantine")).is_empty());
    assert!(profile.staging_is_empty());
}
