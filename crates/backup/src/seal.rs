//! age v1, binary, X25519 recipients only: no armor and no passphrase. Secrets
//! are never formatted into a message.

use std::fs::{self, File};
use std::io::{self, BufReader, ErrorKind, Read, Seek, SeekFrom, Write};
use std::path::Path;

use age::secrecy::ExposeSecret;
use age::x25519;
use age::{DecryptError, Decryptor, Encryptor, IdentityFile};
use wl_application::{PlainArchive, SealedArchive};
use wl_backend_api::{ArchiveRejection, BackendError, PathRejection, Result};
use wl_domain::UtcTimestamp;

use crate::files::{self, CopyError, Hashing, PLAIN_NAME, io_error, rejected};
use crate::pack;

const AGE_MAGIC: &[u8] = b"age-encryption.org/";
const ZIP_MAGIC: &[u8] = b"PK";
/// An identity file holds a few short lines.
const IDENTITY_LIMIT: u64 = 64 * 1024;

// The archive format fixes X25519, which age 0.13 marks as not post-quantum.
#[allow(deprecated)]
pub(crate) fn seal(plain: &PlainArchive, recipients: &[String]) -> Result<SealedArchive> {
    // The parser's message is dropped: it could describe a pasted secret.
    let recipients = recipients
        .iter()
        .map(|text| text.parse::<x25519::Recipient>())
        .collect::<std::result::Result<Vec<_>, _>>()
        .map_err(|_| BackendError::RecipientInvalid)?;
    let encryptor = Encryptor::with_recipients(
        recipients
            .iter()
            .map(|recipient| recipient as &dyn age::Recipient),
    )
    .map_err(|_| BackendError::RecipientInvalid)?;

    let mut path = plain.path.clone().into_os_string();
    path.push(".age");
    let path = std::path::PathBuf::from(path);
    let written = encrypt(plain, encryptor, &path);
    if written.is_err() {
        // The failure to report is the encryption one.
        let _ = fs::remove_file(&path);
    }
    let (bytes, sha256) = written?;
    Ok(SealedArchive {
        path,
        bytes,
        sha256,
        created_at: plain.created_at,
        encrypted: true,
    })
}

/// Size and digest of the ciphertext. The plain archive is hashed on the way
/// and must still be the one that was built and verified.
fn encrypt(plain: &PlainArchive, encryptor: Encryptor, path: &Path) -> Result<(u64, String)> {
    let mut source = File::open(&plain.path).map_err(io_error)?;
    let target = Hashing::new(files::replace_owner_only(path)?);
    let stream = encryptor.wrap_output(target).map_err(io_error)?;
    let mut checked = Hashing::new(stream);
    files::copy(&mut source, &mut checked).map_err(|error| match error {
        CopyError::Read(error) | CopyError::Write(error) => io_error(error),
    })?;
    let (stream, _, plain_sha256) = checked.finish();
    if plain_sha256 != plain.sha256 {
        return Err(rejected(ArchiveRejection::HashMismatch));
    }
    let (file, bytes, sha256) = stream.finish().map_err(io_error)?.finish();
    file.sync_all().map_err(io_error)?;
    Ok((bytes, sha256))
}

pub(crate) fn open(
    archive: &Path,
    identity: Option<&Path>,
    staging: &Path,
) -> Result<PlainArchive> {
    if !fs::metadata(archive).map_err(io_error)?.is_file() {
        return Err(rejected(ArchiveRejection::NotAnArchive));
    }
    let mut source = File::open(archive).map_err(io_error)?;
    let mut head = Vec::new();
    (&source)
        .take(AGE_MAGIC.len() as u64)
        .read_to_end(&mut head)
        .map_err(io_error)?;
    source.seek(SeekFrom::Start(0)).map_err(io_error)?;

    let target = staging.join(PLAIN_NAME);
    if head.starts_with(ZIP_MAGIC) {
        stage(&mut source, &target)
    } else if head == AGE_MAGIC {
        stage(&mut decrypt(source, identity)?, &target)
    } else if !head.is_empty() && AGE_MAGIC.starts_with(&head) {
        Err(rejected(ArchiveRejection::Truncated))
    } else {
        Err(rejected(ArchiveRejection::NotAnArchive))
    }
}

/// Copies the plain archive into staging, leaving nothing there on failure.
fn stage(source: &mut impl Read, target: &Path) -> Result<PlainArchive> {
    let staged = write_plain(source, target);
    if staged.is_err() {
        // The failure to report is the first one.
        let _ = fs::remove_file(target);
    }
    staged
}

fn write_plain(source: &mut impl Read, target: &Path) -> Result<PlainArchive> {
    let mut hashing = Hashing::new(files::replace_owner_only(target)?);
    files::copy(source, &mut hashing).map_err(|error| match error {
        // age reports a cut and an altered chunk alike.
        CopyError::Read(error) => files::read_error(error, ArchiveRejection::Truncated),
        CopyError::Write(error) => io_error(error),
    })?;
    let (_, bytes, sha256) = hashing.finish();
    let manifest = pack::manifest_of(File::open(target).map_err(io_error)?)?;
    Ok(PlainArchive {
        path: target.to_owned(),
        bytes,
        sha256,
        created_at: manifest.created_at,
    })
}

/// A passphrase file is refused before any identity is read, so nothing can
/// ask for the passphrase.
fn decrypt(source: File, identity: Option<&Path>) -> Result<impl Read> {
    let decryptor = Decryptor::new_buffered(BufReader::new(source)).map_err(decrypt_error)?;
    if decryptor.is_scrypt() {
        return Err(rejected(ArchiveRejection::DecryptionFailed));
    }
    let unreadable = || rejected(ArchiveRejection::IdentityUnreadable);
    let identities = read_identities(identity.ok_or_else(unreadable)?).ok_or_else(unreadable)?;
    decryptor
        .decrypt(
            identities
                .iter()
                .map(|identity| identity.as_ref() as &dyn age::Identity),
        )
        .map_err(decrypt_error)
}

fn decrypt_error(error: DecryptError) -> BackendError {
    match error {
        DecryptError::Io(error) => files::read_error(error, ArchiveRejection::Truncated),
        DecryptError::InvalidHeader => rejected(ArchiveRejection::Truncated),
        DecryptError::UnknownFormat => rejected(ArchiveRejection::UnsupportedFormatVersion),
        _ => rejected(ArchiveRejection::DecryptionFailed),
    }
}

/// `None` for a missing, oversized, malformed or empty identity file.
fn read_identities(path: &Path) -> Option<Vec<Box<dyn age::Identity + Send + Sync>>> {
    // Checked first: opening a pipe would block.
    let metadata = fs::metadata(path).ok()?;
    if !metadata.is_file() || metadata.len() > IDENTITY_LIMIT {
        return None;
    }
    let file = BufReader::new(File::open(path).ok()?);
    let identities = IdentityFile::from_buffer(file)
        .ok()?
        .into_identities()
        .ok()?;
    (!identities.is_empty()).then_some(identities)
}

/// The `age-keygen` file format, which `age` and `rage` read.
// The archive format fixes X25519, which age 0.13 marks as not post-quantum.
#[allow(deprecated)]
pub(crate) fn generate_identity(save_to: &Path, created: UtcTimestamp) -> Result<String> {
    let identity = x25519::Identity::generate();
    let recipient = identity.to_public().to_string();
    let mut file = files::create_new_owner_only(save_to).map_err(location_error)?;
    let written = write_identity(&mut file, created, &recipient, &identity)
        .and_then(|()| file.sync_all())
        .and_then(|()| sync_parent(save_to));
    if let Err(error) = written {
        // This call created the file; a partial key must not stay.
        let _ = fs::remove_file(save_to);
        return Err(io_error(error));
    }
    Ok(recipient)
}

fn write_identity(
    file: &mut File,
    created: UtcTimestamp,
    recipient: &str,
    identity: &x25519::Identity,
) -> io::Result<()> {
    writeln!(file, "# created: {}", created.to_rfc3339())?;
    writeln!(file, "# public key: {recipient}")?;
    writeln!(file, "{}", identity.to_string().expose_secret())
}

fn sync_parent(path: &Path) -> io::Result<()> {
    match path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
    {
        Some(parent) => files::sync_directory(parent),
        None => Ok(()),
    }
}

fn location_error(error: io::Error) -> BackendError {
    match error.kind() {
        ErrorKind::AlreadyExists => {
            BackendError::IdentityLocationRejected(PathRejection::AlreadyExists)
        }
        ErrorKind::NotFound => BackendError::IdentityLocationRejected(PathRejection::Missing),
        _ => io_error(error),
    }
}
