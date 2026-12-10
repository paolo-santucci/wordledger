use std::path::{Path, PathBuf};

/// Cargo embeds the build host's path, which may be a Linux path in a PE test.
/// From inside Wine, `current_exe` supplies the corresponding Windows drive.
pub(crate) fn built_executable(cargo_path: &str) -> PathBuf {
    let path = Path::new(cargo_path);
    if path.is_file() {
        return path.to_owned();
    }

    let executable = path
        .file_name()
        .expect("Cargo provided the executable name");
    let test_binary = std::env::current_exe().expect("locate Cargo test executable");
    test_binary
        .ancestors()
        .skip(1)
        .map(|directory| directory.join(executable))
        .find(|candidate| candidate.is_file())
        .unwrap_or_else(|| {
            panic!(
                "Cannot locate {} from {}",
                path.display(),
                test_binary.display()
            )
        })
}
