use std::fs;

use crate::legacy::adopt;

fn write(path: &std::path::Path, text: &str) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}

#[test]
fn the_former_folder_moves_whole_and_is_removed() {
    let root = tempfile::tempdir().unwrap();
    let former = root.path().join("WordLegger/WordLeggerDev/data");
    let current = root.path().join("WordLedger/WordLedgerDev/data");
    write(&former.join("profiles/dev-demo/business.sqlite"), "rows");
    write(&former.join("access.sqlite"), "policy");

    assert_eq!(adopt(&former, &current), 2);

    assert_eq!(
        fs::read_to_string(current.join("profiles/dev-demo/business.sqlite")).unwrap(),
        "rows"
    );
    assert_eq!(
        fs::read_to_string(current.join("access.sqlite")).unwrap(),
        "policy"
    );
    assert!(!former.exists());
    assert!(
        !root.path().join("WordLegger").exists(),
        "empty parents go too"
    );
}

#[test]
fn nothing_in_the_current_folder_is_replaced() {
    let root = tempfile::tempdir().unwrap();
    let former = root.path().join("old");
    let current = root.path().join("new");
    write(&former.join("access.sqlite"), "old policy");
    write(&former.join("profiles/dev-demo/business.sqlite"), "rows");
    write(&current.join("access.sqlite"), "new policy");

    assert_eq!(adopt(&former, &current), 1);

    assert_eq!(
        fs::read_to_string(current.join("access.sqlite")).unwrap(),
        "new policy"
    );
    assert!(current.join("profiles/dev-demo/business.sqlite").is_file());
    // What was not moved stays with its owner, and the folder stays too.
    assert_eq!(
        fs::read_to_string(former.join("access.sqlite")).unwrap(),
        "old policy"
    );
}

#[test]
fn no_former_folder_is_nothing_to_do() {
    let root = tempfile::tempdir().unwrap();
    let current = root.path().join("new");
    assert_eq!(adopt(&root.path().join("old"), &current), 0);
    assert!(!current.exists(), "nothing is created for nothing");
}

#[test]
fn a_second_start_finds_nothing_left() {
    let root = tempfile::tempdir().unwrap();
    let former = root.path().join("old");
    let current = root.path().join("new");
    write(&former.join("profiles/p/x"), "x");
    assert_eq!(adopt(&former, &current), 1);
    assert_eq!(adopt(&former, &current), 0);
    assert!(current.join("profiles/p/x").is_file());
}
