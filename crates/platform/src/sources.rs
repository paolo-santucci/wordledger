//! The production clock and record identifiers. This crate is the only one
//! that reads the system time.

use std::{
    fmt,
    time::{SystemTime, UNIX_EPOCH},
};
use wl_domain::{Clock, IdSource, RecordId, UtcTimestamp};

#[derive(Debug, Clone, Copy, Default)]
pub struct SystemClock;

impl Clock for SystemClock {
    /// A system clock set before 1970 reads as 1970.
    ///
    /// # Panics
    ///
    /// Panics if the system clock is past the year 9999.
    fn now(&self) -> UtcTimestamp {
        let since_epoch = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default();
        i64::try_from(since_epoch.as_millis())
            .ok()
            .and_then(UtcTimestamp::from_unix_millis)
            .expect("the system clock is past the year 9999")
    }
}

/// Identifiers made of 16 bytes of operating-system entropy.
#[derive(Debug, Clone, Copy, Default)]
pub struct RandomIdSource;

impl IdSource for RandomIdSource {
    /// # Panics
    ///
    /// Panics if the operating system cannot supply entropy: no identifier is
    /// safer than a predictable one.
    fn next_id(&self) -> RecordId {
        id_from(getrandom::fill)
    }
}

fn id_from<E: fmt::Display>(fill: impl FnOnce(&mut [u8]) -> Result<(), E>) -> RecordId {
    let mut bytes = [0; 16];
    if let Err(error) = fill(&mut bytes) {
        panic!("operating-system entropy is unavailable: {error}");
    }
    RecordId::from_bytes(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[should_panic(expected = "entropy is unavailable")]
    fn an_entropy_failure_never_yields_an_id() {
        id_from(|_| Err("injected"));
    }
}
