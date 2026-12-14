//! The idempotency keys of the forms.

use std::hash::{BuildHasher, RandomState};
use std::sync::atomic::{AtomicU64, Ordering};

use wl_backend_api::IdempotencyKey;

/// A key no other form of this or an earlier run has: it names one commit, so
/// that a retry cannot apply it twice. The standard library seeds its hasher
/// from the system's randomness, and the clock stays with the platform crate.
pub fn new_key() -> IdempotencyKey {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let next = NEXT.fetch_add(1, Ordering::Relaxed);
    let random = [0_u8, 1].map(|half| RandomState::new().hash_one((half, next)));
    IdempotencyKey(format!("gui-{:016x}{:016x}-{next:x}", random[0], random[1]))
}
