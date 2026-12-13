//! The opaque revision clients see: the dataset's activation epoch above the
//! stored counter, so a revision read before a restore no longer matches.

use wl_backend_api::{BackendError, Result};

const STORED_BITS: u32 = 32;
const MAX_STORED: i64 = (1 << STORED_BITS) - 1;
/// Keeps every exposed revision below 2^53, exact for JSON clients.
const MAX_EPOCH: u32 = (1 << 20) - 1;

/// `(epoch << 32) | stored`, refusing parts that do not fit.
pub(crate) fn expose(epoch: u32, stored: i64) -> Result<i64> {
    if epoch > MAX_EPOCH || !(0..=MAX_STORED).contains(&stored) {
        return Err(BackendError::InvalidValue);
    }
    Ok((i64::from(epoch) << STORED_BITS) | stored)
}
