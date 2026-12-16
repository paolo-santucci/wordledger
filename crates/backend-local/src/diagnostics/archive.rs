//! Backup and restore for the diagnostics tool: the owner's compositions, run
//! only over synthetic data, and the throwaway profile their benchmarks use.

use std::{
    fs,
    path::{Path, PathBuf},
    sync::Arc,
    time::Instant,
};

use wl_application::{
    ArchiveCodec, ArchiveManifest, ExtractLimits, PlainArchive, ProfileCatalog, SealedArchive,
};
use wl_backend_api::{
    AddDestination, BackendError, BackupAdmin, BackupTrigger, BenchmarkOperation, CancelToken,
    CopyFailure, CopyStatus, DestinationId, DestinationKind, FixtureAdmin, OperationStage,
    PathRejection, ProgressSink, RestoreAdmin, Result, StageRestore, UserConfirmed,
};
use wl_backup::ZipAgeCodec;
use wl_domain::{DatasetSummary, FixtureSize, IdSource};
use wl_platform::RandomIdSource;

use super::{DiagnosticsBackend, rows};
use crate::{Caller, LocalBackend, SharedClock, backups::ProfileWorkspace};

/// How a diagnostics backup protects its archive; there is no default.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ArchiveProtection {
    /// Encrypted to this age recipient.
    Recipient(String),
    Plaintext,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiagnosticsBackup {
    /// The name in the destination; never a path.
    pub file_name: String,
    pub encrypted: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiagnosticsRestore {
    pub schema_version: u32,
    /// What the archive holds; the restored store has one more audit row.
    pub summary: DatasetSummary,
    pub encrypted: bool,
    pub replaced_previous: bool,
}

impl DiagnosticsBackend {
    /// Backs the synthetic dataset up. The protection and the destination
    /// become settings of the profile, and every destination it has gets a
    /// copy; the outcome reported is that of `destination`.
    pub fn backup(
        &self,
        destination: &Path,
        protection: ArchiveProtection,
    ) -> Result<DiagnosticsBackup> {
        // The synthetic guard comes before anything is written.
        self.info()?;
        let encrypted = protection != ArchiveProtection::Plaintext;
        self.protect(protection)?;
        let destination = self.destination(destination)?;
        let file_name = self.publish(destination)?;
        Ok(DiagnosticsBackup {
            file_name,
            encrypted,
        })
    }

    /// Restores a synthetic archive over a synthetic dataset or into a profile
    /// without one. Anything else is `SyntheticRequired` and nothing is kept.
    pub fn restore(
        &self,
        archive: &Path,
        identity: Option<&Path>,
        confirmed: UserConfirmed,
    ) -> Result<DiagnosticsRestore> {
        self.require_restorable_target()?;
        let local = self.local();
        let codec = SyntheticOnly(ZipAgeCodec::new(SharedClock(Arc::clone(&self.clock))));
        let restores = local.restores_from(codec, ProfileWorkspace::new(local.layout()?))?;
        let request = StageRestore {
            archive: archive.to_path_buf(),
            identity: identity.map(Path::to_path_buf),
        };
        let staged = restores.stage_restore(request, &Quiet, &CancelToken::default())?;
        let report = restores
            .activate_restore(staged.id, confirmed, &Quiet)
            .inspect_err(|_| {
                // No one retries in this process, and staging holds plaintext.
                let _ = restores.discard_staged(staged.id);
            })?;
        Ok(DiagnosticsRestore {
            schema_version: staged.schema_version,
            summary: staged.summary,
            encrypted: staged.encrypted,
            replaced_previous: report.retained_previous.is_some(),
        })
    }

    /// Times a backup, or the restore of it over its own dataset (which first
    /// backs that up again), in a throwaway profile beside this one, so that
    /// no setting of this profile changes.
    pub(super) fn measure_archive(
        &self,
        operation: BenchmarkOperation,
        size: FixtureSize,
        seed: u64,
    ) -> Result<(u128, u64)> {
        let scratch = Scratch::beside(&self.root)?;
        let throwaway = Self::at(
            scratch.0.join("profile"),
            self.build.clone(),
            Arc::clone(&self.clock),
        );
        let seeded = throwaway.seed(size, seed)?;
        let identity = scratch.0.join("identity.txt");
        let backups = throwaway.local().backups()?;
        let revision = backups.backup_overview()?.settings.revision;
        backups.generate_identity(identity.clone(), revision)?;
        let folder = scratch.folder("destination")?;
        let destination = throwaway.destination(&folder)?;

        let mut started = Instant::now();
        let file_name = throwaway.publish(destination)?;
        if operation == BenchmarkOperation::Restore {
            let archive = folder.join(file_name);
            started = Instant::now();
            throwaway.restore(&archive, Some(&identity), UserConfirmed::by_owner())?;
        }
        Ok((started.elapsed().as_millis(), rows(&seeded.counts)))
    }

    /// The owner's compositions over this profile, audited as diagnostics.
    fn local(&self) -> LocalBackend {
        LocalBackend {
            root: self.root.clone(),
            caller: Caller::Diagnostics,
            clock: Arc::clone(&self.clock),
            reviews: Arc::default(),
            worker: None,
        }
    }

    /// A profile without a dataset, or with a synthetic one.
    fn require_restorable_target(&self) -> Result<()> {
        match self.info() {
            Ok(_) | Err(BackendError::DatasetNotInitialized) => Ok(()),
            Err(error) => Err(error),
        }
    }

    fn protect(&self, protection: ArchiveProtection) -> Result<()> {
        let backups = self.local().backups()?;
        let revision = backups.backup_overview()?.settings.revision;
        match protection {
            ArchiveProtection::Recipient(recipient) => {
                backups.set_recipient(recipient, revision)?
            }
            // `--plaintext` is the acknowledgement.
            ArchiveProtection::Plaintext => {
                backups.set_plaintext(UserConfirmed::by_owner(), revision)?
            }
        };
        Ok(())
    }

    /// The destination of the profile at `path`, added if there is none.
    fn destination(&self, path: &Path) -> Result<DestinationId> {
        let local = self.local();
        if let Ok(path) = fs::canonicalize(path) {
            let known = local.catalog().destinations()?;
            if let Some(known) = known.into_iter().find(|known| known.path == path) {
                return Ok(known.id);
            }
        }
        let added = local.backups()?.add_destination(AddDestination {
            label: "diagnostics".to_owned(),
            path: path.to_path_buf(),
            kind: DestinationKind::Local,
            separate_storage: UserConfirmed::by_owner(),
        })?;
        Ok(added.id)
    }

    /// Runs one backup and names the verified copy in `destination`.
    fn publish(&self, destination: DestinationId) -> Result<String> {
        let local = self.local();
        let run =
            local
                .backups()?
                .run_backup(BackupTrigger::Manual, &Quiet, &CancelToken::default())?;
        let copy = run.copies.iter().find(|copy| copy.id == destination);
        match copy.map(|copy| copy.copy) {
            Some(CopyStatus::LocallyVerified) => {}
            Some(CopyStatus::Failed(failure)) => return Err(copy_error(failure)),
            _ => return Err(BackendError::Storage),
        }
        let recorded = local.catalog().runs()?.into_iter();
        recorded
            .filter(|record| record.id == run.id)
            .flat_map(|record| record.copies)
            .find(|(id, copy)| *id == destination && copy.run == run.id)
            .map(|(_, copy)| copy.file_name)
            .ok_or(BackendError::Storage)
    }
}

fn copy_error(failure: CopyFailure) -> BackendError {
    match failure {
        CopyFailure::DestinationMissing => {
            BackendError::DestinationRejected(PathRejection::Missing)
        }
        CopyFailure::PermissionDenied => BackendError::PermissionDenied,
        CopyFailure::DiskFull => BackendError::DiskFull,
        CopyFailure::VerificationMismatch
        | CopyFailure::NameCollision
        | CopyFailure::Interrupted
        | CopyFailure::Io => BackendError::Storage,
    }
}

struct Quiet;

impl ProgressSink for Quiet {
    fn stage(&self, _stage: OperationStage) {}
}

/// Refuses an archive that is not marked synthetic as soon as its manifest is
/// read, so that restore records and keeps nothing of it. A manifest that
/// claims the mark falsely fails the check against the staged database.
struct SyntheticOnly<C>(C);

impl<C: ArchiveCodec> ArchiveCodec for SyntheticOnly<C> {
    fn build(&self, staging: &Path, manifest: &ArchiveManifest) -> Result<PlainArchive> {
        self.0.build(staging, manifest)
    }

    fn verify(&self, plain: &PlainArchive) -> Result<ArchiveManifest> {
        self.0.verify(plain)
    }

    fn seal(&self, plain: &PlainArchive, recipients: &[String]) -> Result<SealedArchive> {
        self.0.seal(plain, recipients)
    }

    fn open(
        &self,
        archive: &Path,
        identity: Option<&Path>,
        staging: &Path,
    ) -> Result<PlainArchive> {
        self.0.open(archive, identity, staging)
    }

    fn extract(
        &self,
        plain: &PlainArchive,
        limits: &ExtractLimits,
        dataset_dir: &Path,
    ) -> Result<ArchiveManifest> {
        let manifest = self.0.extract(plain, limits, dataset_dir)?;
        if !manifest.synthetic {
            return Err(BackendError::SyntheticRequired);
        }
        Ok(manifest)
    }

    fn generate_identity(&self, save_to: &Path) -> Result<String> {
        self.0.generate_identity(save_to)
    }
}

/// A new owner-only directory beside a profile, removed with all it holds. No
/// profile name starts like it: those are `dev-…`.
struct Scratch(PathBuf);

impl Scratch {
    fn beside(profile: &Path) -> Result<Self> {
        let name = format!("benchmark-{}", RandomIdSource.next_id());
        let path = profile.with_file_name(name);
        crate::backups::create_directory(&path)?;
        Ok(Self(path))
    }

    fn folder(&self, name: &str) -> Result<PathBuf> {
        let path = self.0.join(name);
        crate::backups::create_directory(&path)?;
        Ok(path)
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        // Best effort: only synthetic data can be left.
        let _ = fs::remove_dir_all(&self.0);
    }
}
