//! Test-only fault points. Outside this crate's tests they do nothing.

/// Environment variable naming the point at which to stop.
#[cfg(test)]
pub(crate) const POINT: &str = "WL_PERSISTENCE_FAULT_POINT";
/// Environment variable naming the store of the process to be killed.
#[cfg(test)]
pub(crate) const DIRECTORY: &str = "WL_PERSISTENCE_FAULT_DIRECTORY";
/// File created in that directory once the point is reached.
#[cfg(test)]
pub(crate) const MARKER: &str = "fault-reached";

/// Stops at an armed point, so that the parent test can kill the process there.
#[cfg(test)]
pub(crate) fn reach(point: &str) {
    if std::env::var(POINT).is_ok_and(|armed| armed == point)
        && let Some(directory) = std::env::var_os(DIRECTORY)
    {
        std::fs::write(std::path::Path::new(&directory).join(MARKER), []).unwrap();
        // Bounded, so that an orphaned child cannot outlive the test run long.
        std::thread::sleep(std::time::Duration::from_secs(60));
        std::process::abort();
    }
}

#[cfg(not(test))]
pub(crate) fn reach(_point: &str) {}
