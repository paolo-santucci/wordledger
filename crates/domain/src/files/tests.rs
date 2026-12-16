use super::{FolderKind, FolderLanguage, FolderPattern, PathRefusal, PatternError, RelPath};
use super::{default_name_pattern, default_subfolders, fold_key};
use proptest::prelude::*;
use unicode_normalization::UnicodeNormalization;

fn refusal(text: &str) -> PathRefusal {
    RelPath::parse(text).expect_err(text)
}

#[test]
fn fr_file_03_relpath_rejects_each_unsafe_form() {
    let long = "a".repeat(256);
    let cases = [
        ("", PathRefusal::Empty),
        (".", PathRefusal::CurrentDir),
        ("..", PathRefusal::ParentDir),
        ("/a", PathRefusal::Absolute),
        ("C:/a", PathRefusal::Drive),
        ("a:b", PathRefusal::Character(':')),
        ("x.", PathRefusal::TrailingDot),
        ("x ", PathRefusal::TrailingSpace),
        ("CON", PathRefusal::ReservedName),
        ("nul.txt", PathRefusal::ReservedName),
        (long.as_str(), PathRefusal::TooLong),
    ];
    for (text, expected) in cases {
        assert_eq!(refusal(text), expected, "{text:?}");
    }
}

#[test]
fn fr_file_03_relpath_checks_every_component_and_windows_form() {
    assert_eq!(refusal("a/../b"), PathRefusal::ParentDir);
    assert_eq!(refusal("a/./b"), PathRefusal::CurrentDir);
    assert_eq!(refusal("a//b"), PathRefusal::Empty);
    assert_eq!(refusal("a/"), PathRefusal::Empty);
    assert_eq!(refusal(r"\\server\share"), PathRefusal::Absolute);
    assert_eq!(refusal("z:"), PathRefusal::Drive);
    for c in ['\\', '*', '?', '"', '<', '>', '|', '\0', '\n', '\u{7f}'] {
        assert_eq!(refusal(&format!("a{c}b")), PathRefusal::Character(c));
    }
    for name in [
        "con",
        "Aux.tar.gz",
        "COM1",
        "lpt9.pdf",
        "COM¹",
        "NUL .txt",
        "CONIN$",
    ] {
        assert_eq!(refusal(&format!("dir/{name}")), PathRefusal::ReservedName);
    }
}

#[test]
fn fr_file_03_relpath_accepts_unicode_names_up_to_255_utf16_units() {
    assert!(RelPath::parse(&"a".repeat(255)).is_ok());
    // One supplementary-plane character is two UTF-16 units.
    let wide = format!("{}a", "😀".repeat(127));
    assert!(RelPath::parse(&wide).is_ok());
    assert_eq!(refusal(&format!("{wide}a")), PathRefusal::TooLong);
    for name in [
        "Traduzioni/Società Élan",
        ".config",
        "Console",
        "COM10",
        "a.con",
    ] {
        assert_eq!(RelPath::parse(name).unwrap().as_str(), name);
    }
}

#[test]
fn fr_file_03_relpath_is_stored_in_nfc() {
    let path = RelPath::parse("Cafe\u{301}/a").unwrap();
    assert_eq!(path.as_str(), "Caf\u{e9}/a");
    assert_eq!(path.components().collect::<Vec<_>>(), ["Caf\u{e9}", "a"]);
    assert_eq!(
        path.join(&RelPath::parse("b").unwrap()).as_str(),
        "Caf\u{e9}/a/b"
    );
}

#[test]
fn fr_file_03_fold_key_ignores_word_position() {
    assert_eq!(fold_key("ΟΔΟΣ"), fold_key("οδοσ"));
}

proptest! {
    #[test]
    fn fr_file_03_fold_key(name in "(Fattura|fattura|[a-zA-ZàÀéÉöÖçÇñÑ ]){1,24}") {
        let decomposed: String = name.nfd().collect();
        prop_assert_eq!(fold_key(&decomposed), fold_key(&name));
        prop_assert_eq!(fold_key(&name.to_uppercase()), fold_key(&name.to_lowercase()));
    }

    #[test]
    fn fr_file_01_expansion_is_always_one_valid_component(code in ".{0,40}", name in ".{0,300}") {
        for pattern in ["{code} {name}", "{name}", "{name}.x"] {
            let folder = FolderPattern::parse(pattern).unwrap().expand(&code, &name);
            let path = RelPath::parse(&folder);
            prop_assert!(path.is_ok(), "{folder:?}: {path:?}");
            prop_assert_eq!(path.unwrap().components().count(), 1);
        }
    }
}

#[test]
fn fr_file_01_pattern_expansion() {
    let pattern = FolderPattern::parse("{code} {name}").unwrap();
    assert_eq!(pattern.expand("C-0001", "A/B: C"), "C-0001 A-B- C");
    assert_eq!(pattern.expand("C-0001", "{code}"), "C-0001 {code}");
    let name_only = FolderPattern::parse("{name}").unwrap();
    assert_eq!(name_only.expand("C-1", "con.old"), "_con.old");
    assert_eq!(name_only.expand("C-1", " .. "), "_");
    assert_eq!(name_only.expand("C-1", &"é".repeat(300)), "é".repeat(255));
}

#[test]
fn fr_file_01_pattern_refuses_separators_reserved_names_and_unknown_fields() {
    let cases = [
        ("", PatternError::Unsafe(PathRefusal::Empty)),
        (
            "{code}/{name}",
            PatternError::Unsafe(PathRefusal::Character('/')),
        ),
        (
            r"a\{name}",
            PatternError::Unsafe(PathRefusal::Character('\\')),
        ),
        ("CON", PatternError::Unsafe(PathRefusal::ReservedName)),
        (
            "nul.{code}",
            PatternError::Unsafe(PathRefusal::ReservedName),
        ),
        ("..", PatternError::Unsafe(PathRefusal::ParentDir)),
        ("{client}", PatternError::Placeholder),
        ("{code", PatternError::Placeholder),
        ("name}", PatternError::Placeholder),
    ];
    for (text, expected) in cases {
        assert_eq!(FolderPattern::parse(text), Err(expected), "{text:?}");
    }
}

#[test]
fn fr_file_01_default_folders_per_owner_kind_and_language() {
    use FolderKind::{Client, Job, Project, Root};
    use FolderLanguage::{En, It};
    assert_eq!(
        default_subfolders(Client, En),
        [
            "Prices",
            "Quotes",
            "Invoices",
            "Credit notes",
            "Payments",
            "Refunds",
            "Projects",
            "Jobs"
        ]
    );
    for kind in [Project, Job] {
        assert_eq!(
            default_subfolders(kind, En),
            ["Incoming", "Work", "Outgoing"]
        );
    }
    assert_eq!(default_subfolders(Root, En), ["Expenses", "Knowledgebase"]);
    for kind in [Client, Project, Job, Root] {
        assert_eq!(
            default_subfolders(kind, It).len(),
            default_subfolders(kind, En).len()
        );
        for name in default_subfolders(kind, It)
            .iter()
            .chain(default_subfolders(kind, En))
        {
            assert_eq!(RelPath::parse(name).unwrap().as_str(), *name);
        }
        match default_name_pattern(kind) {
            Some(pattern) => assert!(FolderPattern::parse(pattern).is_ok()),
            None => assert_eq!(kind, Root),
        }
    }
}
