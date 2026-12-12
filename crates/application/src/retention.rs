//! Which copies of one destination retention keeps.

use std::cmp::Reverse;

use wl_backend_api::RetentionPolicy;
use wl_domain::{CivilDate, UtcTimestamp};

use crate::{CopyId, CopyRecord, CopyState};

/// The locally verified copies of one destination that must not be deleted:
/// the newest of each of the most recent `daily` UTC days, `weekly` ISO weeks
/// and `monthly` months that hold a copy, and always the newest of all. Periods
/// without a copy do not count, so a pause in backups never shortens the history.
///
/// A copy dated after `now`, or not dated, is kept and takes no period: a wrong
/// clock never costs a copy. Copies in any other state are never returned and
/// take no period, so only locally verified ones may be deletion candidates.
pub fn keep_set(copies: &[CopyRecord], now: UtcTimestamp, policy: RetentionPolicy) -> Vec<CopyId> {
    let mut keep = Vec::new();
    let mut past = Vec::new();
    let verified = |copy: &&CopyRecord| copy.state == CopyState::LocallyVerified;
    for copy in copies.iter().filter(verified) {
        match copy.verified_at {
            Some(at) if at <= now => past.push((at, copy.run)),
            _ => keep.push(copy.run),
        }
    }
    past.sort_by_key(|&(at, _)| Reverse(at));
    let daily = newest_per_period(&past, policy.daily, |date| date);
    let weekly = newest_per_period(&past, policy.weekly, CivilDate::iso_week);
    let monthly = newest_per_period(&past, policy.monthly, CivilDate::month_key);
    let selected = |index: usize, id: &CopyId| {
        index == 0 || daily.contains(id) || weekly.contains(id) || monthly.contains(id)
    };
    keep.extend(
        past.iter()
            .enumerate()
            .filter(|&(index, (_, id))| selected(index, id))
            .map(|(_, &(_, id))| id),
    );
    keep
}

/// The newest copy of each of the `limit` most recent periods.
fn newest_per_period<P: PartialEq>(
    newest_first: &[(UtcTimestamp, CopyId)],
    limit: u16,
    period: impl Fn(CivilDate) -> P,
) -> Vec<CopyId> {
    let mut firsts = newest_first.to_vec();
    firsts.dedup_by_key(|&mut (at, _)| period(at.date()));
    firsts
        .into_iter()
        .take(usize::from(limit))
        .map(|(_, id)| id)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use wl_backend_api::{BackupRunId, CopyFailure};
    use wl_domain::{Clock, FixedClock, RecordId};

    const DAY: i64 = 86_400_000;

    fn at(text: &str) -> UtcTimestamp {
        UtcTimestamp::parse_rfc3339(text).unwrap()
    }

    fn plus(time: UtcTimestamp, millis: i64) -> UtcTimestamp {
        time.checked_add_millis(millis).unwrap()
    }

    fn id(number: u128) -> BackupRunId {
        BackupRunId(RecordId::from_bytes(number.to_be_bytes()))
    }

    fn copy(number: u128, state: CopyState, verified_at: Option<UtcTimestamp>) -> CopyRecord {
        CopyRecord {
            run: id(number),
            file_name: format!("{number}.age"),
            state,
            bytes: None,
            sha256: None,
            verified_at,
        }
    }

    fn verified(number: u128, time: UtcTimestamp) -> CopyRecord {
        copy(number, CopyState::LocallyVerified, Some(time))
    }

    fn kept_numbers(copies: &[CopyRecord], now: UtcTimestamp) -> Vec<u128> {
        let kept = keep_set(copies, now, RetentionPolicy::default());
        let mut numbers: Vec<u128> = copies
            .iter()
            .enumerate()
            .filter(|(_, copy)| kept.contains(&copy.run))
            .map(|(index, _)| index as u128)
            .collect();
        numbers.sort_unstable();
        numbers
    }

    /// One copy a day at 03:00; copy `n` is `n` days before 2027-01-20.
    #[test]
    fn four_hundred_daily_copies_keep_the_14_8_12_union() {
        let newest = at("2027-01-20T03:00:00.000Z");
        let copies: Vec<_> = (0..400)
            .map(|age| verified(age, plus(newest, -(age as i64) * DAY)))
            .collect();
        let clock = FixedClock::new(at("2027-01-20T12:00:00.000Z"));

        let dates: Vec<String> = kept_numbers(&copies, clock.now())
            .into_iter()
            .map(|number| {
                copies[number as usize]
                    .verified_at
                    .unwrap()
                    .date()
                    .to_string()
            })
            .collect();

        let expected = [
            // 14 daily.
            "2027-01-20",
            "2027-01-19",
            "2027-01-18",
            "2027-01-17",
            "2027-01-16",
            "2027-01-15",
            "2027-01-14",
            "2027-01-13",
            "2027-01-12",
            "2027-01-11",
            "2027-01-10",
            "2027-01-09",
            "2027-01-08",
            "2027-01-07",
            // Weekly beyond the daily ones; 2027-01-03 ends ISO week 2026-W53.
            "2027-01-03",
            // 2026-12-31 closes December.
            "2026-12-31",
            "2026-12-27",
            "2026-12-20",
            "2026-12-13",
            "2026-12-06",
            // Month ends.
            "2026-11-30",
            "2026-10-31",
            "2026-09-30",
            "2026-08-31",
            "2026-07-31",
            "2026-06-30",
            "2026-05-31",
            "2026-04-30",
            "2026-03-31",
            "2026-02-28",
        ];
        assert_eq!(dates, expected);
    }

    #[test]
    fn newest_copy_of_a_day_takes_the_slot() {
        let now = at("2027-01-20T12:00:00.000Z");
        let copies = [
            verified(0, at("2027-01-19T01:00:00.000Z")),
            verified(1, at("2027-01-19T02:00:00.000Z")),
        ];

        assert_eq!(kept_numbers(&copies, now), [1]);
    }

    #[test]
    fn no_copy_or_one_copy_prunes_nothing() {
        let now = at("2027-01-20T12:00:00.000Z");

        assert!(keep_set(&[], now, RetentionPolicy::default()).is_empty());
        assert_eq!(
            kept_numbers(&[verified(0, at("2001-01-01T00:00:00.000Z"))], now),
            [0]
        );
    }

    #[test]
    fn copies_dated_after_now_are_all_kept() {
        let now = at("2027-01-20T12:00:00.000Z");
        let copies: Vec<_> = (0..40)
            .map(|age| verified(age, plus(now, (40 - age as i64) * DAY)))
            .collect();

        assert_eq!(kept_numbers(&copies, now).len(), 40);
    }

    #[test]
    fn future_copies_take_no_slot_from_past_ones() {
        let now = at("2027-01-20T12:00:00.000Z");
        let mut copies: Vec<_> = (0..14)
            .map(|age| verified(age, plus(now, -(age as i64) * DAY)))
            .collect();
        copies.extend((14..34).map(|n| verified(n, plus(now, n as i64 * DAY))));

        assert_eq!(kept_numbers(&copies, now).len(), 34);
    }

    #[test]
    fn newest_verified_copy_is_kept_whatever_the_policy() {
        let now = at("2027-01-20T12:00:00.000Z");
        let nothing = RetentionPolicy {
            daily: 0,
            weekly: 0,
            monthly: 0,
        };
        let copies = [
            verified(0, at("2027-01-18T00:00:00.000Z")),
            verified(1, at("2027-01-19T00:00:00.000Z")),
        ];

        assert_eq!(keep_set(&copies, now, nothing), [id(1)]);
    }

    #[test]
    fn only_verified_copies_are_selected_or_take_slots() {
        let now = at("2027-01-20T12:00:00.000Z");
        let newer = Some(at("2027-01-19T00:00:00.000Z"));
        let copies = [
            verified(0, at("2027-01-18T00:00:00.000Z")),
            copy(1, CopyState::Failed(CopyFailure::Io), newer),
            copy(2, CopyState::Pending, newer),
            copy(3, CopyState::Pruned, newer),
            copy(4, CopyState::MissingOrChanged, newer),
        ];
        let one_day = RetentionPolicy {
            daily: 1,
            weekly: 0,
            monthly: 0,
        };

        assert_eq!(keep_set(&copies, now, one_day), [id(0)]);
    }

    #[test]
    fn verified_copy_without_a_date_is_kept() {
        let now = at("2027-01-20T12:00:00.000Z");
        let copies = [copy(0, CopyState::LocallyVerified, None)];

        assert_eq!(kept_numbers(&copies, now), [0]);
    }
}
