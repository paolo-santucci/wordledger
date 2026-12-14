//! The local calendar of the machine, read through SQLite so that the time zone
//! rules of the operating system apply without another dependency (AD-13).

use rusqlite::Connection;
use wl_application::LocalCalendar;
use wl_backend_api::{BackendError, Result};
use wl_domain::{CivilDate, UtcTimestamp};

use crate::error::sql;

/// The calendar of the operating system's time zone.
#[derive(Debug, Clone, Copy, Default)]
pub struct SqliteLocalCalendar;

impl LocalCalendar for SqliteLocalCalendar {
    fn local_date(&self, at: UtcTimestamp) -> Result<CivilDate> {
        // Floored, so that an instant before 1970 keeps its second.
        let seconds = at.unix_millis().div_euclid(1_000);
        let text: String = Connection::open_in_memory()
            .map_err(sql)?
            .query_row(
                "SELECT date(?1, 'unixepoch', 'localtime')",
                [seconds],
                |row| row.get(0),
            )
            .map_err(sql)?;
        CivilDate::parse(&text).map_err(|_| BackendError::InvalidValue)
    }
}

#[cfg(test)]
mod tests {
    use std::process::Command;

    use wl_application::LocalCalendar;
    use wl_domain::{CivilDate, UtcTimestamp};

    use super::SqliteLocalCalendar;

    const EXPECTED: &str = "WL_TEST_EXPECTED_DATE";

    /// The time zone belongs to the process, so each zone is asked in a child
    /// run of this same test. The zones use the POSIX form because the Windows C
    /// runtime does not read names such as `Europe/Rome`.
    #[test]
    fn the_local_date_follows_the_time_zone_of_the_process() {
        if let Ok(expected) = std::env::var(EXPECTED) {
            let at = UtcTimestamp::parse_rfc3339("2027-01-10T23:30:00.000Z").unwrap();
            let expected = CivilDate::parse(&expected).unwrap();
            assert_eq!(SqliteLocalCalendar.local_date(at), Ok(expected));
            return;
        }
        let (_, module) = module_path!().split_once("::").unwrap();
        let name = format!("{module}::the_local_date_follows_the_time_zone_of_the_process");
        for (zone, expected) in [("CET-1", "2027-01-11"), ("UTC0", "2027-01-10")] {
            let child = Command::new(std::env::current_exe().unwrap())
                .args(["--exact", &name])
                .env("TZ", zone)
                .env(EXPECTED, expected)
                .output()
                .unwrap();
            let report = String::from_utf8_lossy(&child.stdout);
            assert!(child.status.success(), "{zone}: {report}");
            assert!(report.contains("1 passed"), "{zone}: {report}");
        }
    }
}
