//! The document and file settings of the profile registry. They live outside
//! the dataset, so no archive carries them.

use std::path::{Path, PathBuf};

use wl_application::ProfileCatalog;
use wl_application::files::ProfileSettings;
use wl_backend_api::{BackendError, Language};
use wl_persistence::SqliteProfileCatalog;

#[test]
fn fr_file_01_profile_settings_default_then_persist() {
    let root = tempfile::tempdir().unwrap();
    let settings = SqliteProfileCatalog::new(root.path());
    assert_eq!(settings.business_root().unwrap(), None);
    assert_eq!(settings.validator_path().unwrap(), None);
    assert!(!settings.create_folders_on_record_creation().unwrap());
    // Reading creates nothing.
    assert!(!root.path().join("profile.sqlite").exists());

    let business = Path::new("/srv/Business");
    settings.set_business_root(business).unwrap();
    settings
        .set_validator_path(Some(Path::new("/opt/verapdf")))
        .unwrap();
    settings
        .set_create_folders_on_record_creation(true)
        .unwrap();
    let reopened = SqliteProfileCatalog::new(root.path());
    assert_eq!(
        reopened.business_root().unwrap(),
        Some(PathBuf::from(business))
    );
    assert_eq!(
        reopened.validator_path().unwrap(),
        Some(PathBuf::from("/opt/verapdf"))
    );
    assert!(reopened.create_folders_on_record_creation().unwrap());

    reopened.set_validator_path(None).unwrap();
    assert_eq!(reopened.validator_path().unwrap(), None);
    assert_eq!(
        reopened.business_root().unwrap(),
        Some(PathBuf::from(business))
    );
}

#[test]
fn a_registry_without_the_settings_table_gains_it_on_first_write() {
    let root = tempfile::tempdir().unwrap();
    let catalog = SqliteProfileCatalog::new(root.path());
    catalog.set_language(Language::En).unwrap();
    assert_eq!(catalog.business_root().unwrap(), None);
    catalog.set_business_root(Path::new("/srv/b")).unwrap();
    assert_eq!(catalog.language().unwrap(), Language::En);
    assert_eq!(catalog.business_root().unwrap(), Some("/srv/b".into()));
}

#[test]
fn a_relative_path_is_refused() {
    let root = tempfile::tempdir().unwrap();
    let settings = SqliteProfileCatalog::new(root.path());
    assert_eq!(
        settings.set_business_root(Path::new("relative")),
        Err(BackendError::InvalidValue)
    );
    assert_eq!(
        settings.set_validator_path(Some(Path::new("verapdf"))),
        Err(BackendError::InvalidValue)
    );
}
