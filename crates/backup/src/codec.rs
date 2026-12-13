use std::path::Path;

use wl_application::{ArchiveCodec, ArchiveManifest, ExtractLimits, PlainArchive, SealedArchive};
use wl_backend_api::Result;
use wl_domain::Clock;

use crate::{pack, seal, unpack};

/// The archive format. The clock only dates the identity files it writes.
#[derive(Debug)]
pub struct ZipAgeCodec<C> {
    clock: C,
}

impl<C: Clock> ZipAgeCodec<C> {
    pub fn new(clock: C) -> Self {
        Self { clock }
    }
}

impl<C: Clock> ArchiveCodec for ZipAgeCodec<C> {
    /// Writes `plain.zip` in the staging directory, which is not packed.
    fn build(&self, staging: &Path, manifest: &ArchiveManifest) -> Result<PlainArchive> {
        pack::build(staging, manifest)
    }

    fn verify(&self, plain: &PlainArchive) -> Result<ArchiveManifest> {
        pack::verify(plain)
    }

    /// Writes the ciphertext beside the plain archive.
    fn seal(&self, plain: &PlainArchive, recipients: &[String]) -> Result<SealedArchive> {
        seal::seal(plain, recipients)
    }

    /// Does not check the entries: call [`ArchiveCodec::verify`] or
    /// [`ArchiveCodec::extract`] on the result.
    fn open(
        &self,
        archive: &Path,
        identity: Option<&Path>,
        staging: &Path,
    ) -> Result<PlainArchive> {
        seal::open(archive, identity, staging)
    }

    fn extract(
        &self,
        plain: &PlainArchive,
        limits: &ExtractLimits,
        dataset_dir: &Path,
    ) -> Result<ArchiveManifest> {
        unpack::extract(plain, limits, dataset_dir)
    }

    fn generate_identity(&self, save_to: &Path) -> Result<String> {
        seal::generate_identity(save_to, self.clock.now())
    }
}
