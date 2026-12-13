//! SplitMix64 and the identifiers and timestamps drawn from it. Wrapping
//! integer arithmetic only, so every platform draws the same values.

use wl_domain::{Clock, DomainError, FixedClock, FixtureSize, RecordId, UtcTimestamp};

/// 2025-01-01T00:00:00.000Z.
const EPOCH_MILLIS: i64 = 1_735_689_600_000;
/// Longest gap between two generated rows: ten minutes.
const MAX_STEP_MILLIS: u64 = 600_000;

pub struct SplitMix64(u64);

impl SplitMix64 {
    pub fn new(seed: u64) -> Self {
        Self(seed)
    }

    /// An independent stream per tag, so adding a kind never shifts another.
    pub fn stream(seed: u64, tag: &str) -> Self {
        Self::new(seed ^ fnv1a64(tag.as_bytes()))
    }

    pub fn next_u64(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut mixed = self.0;
        mixed = (mixed ^ (mixed >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        mixed = (mixed ^ (mixed >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        mixed ^ (mixed >> 31)
    }

    /// Uniform in `0..bound` by rejection sampling; `bound` must not be zero.
    pub fn below(&mut self, bound: u64) -> u64 {
        // Draws above `limit` belong to the incomplete last block of `bound`.
        let limit = u64::MAX - (u64::MAX % bound + 1) % bound;
        loop {
            let drawn = self.next_u64();
            if drawn <= limit {
                return drawn % bound;
            }
        }
    }

    /// Uniform in `1..=max`.
    pub fn up_to(&mut self, max: u64) -> i64 {
        // Every caller passes a small constant, far inside `i64`.
        self.below(max) as i64 + 1
    }

    /// An index into a list of `len` items; `len` must not be zero.
    pub fn index(&mut self, len: usize) -> usize {
        self.below(len as u64) as usize
    }

    pub fn pick<T: Copy>(&mut self, items: &[T]) -> T {
        items[self.index(items.len())]
    }

    /// Picks by integer weight; the weights must not all be zero.
    pub fn weighted<T: Copy>(&mut self, choices: &[(T, u64)]) -> T {
        let mut ticket = self.below(choices.iter().map(|(_, weight)| weight).sum());
        for (value, weight) in choices {
            match ticket.checked_sub(*weight) {
                Some(rest) => ticket = rest,
                None => return *value,
            }
        }
        choices[0].0
    }

    fn record_id(&mut self) -> RecordId {
        let wide = u128::from(self.next_u64()) << 64 | u128::from(self.next_u64());
        RecordId::from_bytes(wide.to_be_bytes())
    }
}

/// FNV-1a, 64-bit.
pub fn fnv1a64(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xCBF2_9CE4_8422_2325, |hash, byte| {
        (hash ^ u64::from(*byte)).wrapping_mul(0x0000_0100_0000_01B3)
    })
}

pub fn lineage_id(seed: u64, size: FixtureSize) -> RecordId {
    let tag = match size {
        FixtureSize::Small => "lineage:small",
        FixtureSize::Medium => "lineage:medium",
        FixtureSize::Large => "lineage:large",
    };
    SplitMix64::stream(seed, tag).record_id()
}

/// Identity and creation time of each new row, in generation order.
pub struct Stamps {
    ids: SplitMix64,
    steps: SplitMix64,
    clock: FixedClock,
}

impl Stamps {
    pub fn new(seed: u64) -> Result<Self, DomainError> {
        let epoch = UtcTimestamp::from_unix_millis(EPOCH_MILLIS);
        Ok(Self {
            ids: SplitMix64::stream(seed, "id"),
            steps: SplitMix64::stream(seed, "clock"),
            clock: FixedClock::new(epoch.ok_or(DomainError::InvalidValue)?),
        })
    }

    pub fn next(&mut self) -> Result<(RecordId, UtcTimestamp), DomainError> {
        let created_at = self.clock.now();
        let step = self.steps.up_to(MAX_STEP_MILLIS);
        self.clock.advance(step).ok_or(DomainError::InvalidValue)?;
        Ok((self.ids.record_id(), created_at))
    }
}
