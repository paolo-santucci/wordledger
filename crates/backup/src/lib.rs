//! Portable encrypted archives: a deterministic ZIP with a SHA-256 manifest,
//! sealed to age X25519 recipients. Errors are plain codes, so no path, key or
//! content of an archive reaches a caller through them.

mod codec;
mod files;
mod layout;
mod manifest;
mod pack;
mod publish;
mod seal;
mod unpack;

#[cfg(test)]
mod publish_tests;
#[cfg(test)]
mod unpack_tests;

pub use codec::ZipAgeCodec;
pub use publish::{FolderPublisher, remove_unrecorded_copy};
