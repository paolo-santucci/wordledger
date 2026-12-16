//! Legacy RTF mapping with synthetic input (FR-34, EC-38).

use std::path::Path;

use wl_documents::rtf::{Construct, MAX_RTF_BYTES, RtfError, map_rtf};

fn fixture() -> Vec<u8> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/rtf/letter.rtf");
    std::fs::read(path).expect("fixture")
}

fn offset_of(source: &[u8], needle: &str) -> u64 {
    let found = source
        .windows(needle.len())
        .enumerate()
        .position(|(start, window)| {
            let next = source.get(start + needle.len());
            window == needle.as_bytes() && !next.is_some_and(u8::is_ascii_alphabetic)
        });
    found.expect("needle") as u64
}

/// Whether `name` is listed at its first occurrence in the source.
fn listed(constructs: &[Construct], source: &[u8], name: &str) -> bool {
    let offset = offset_of(source, name);
    constructs
        .iter()
        .any(|item| item.construct == name && item.offset == offset)
}

#[test]
fn fr_tpl_16_rtf() {
    let source = fixture();
    let draft = map_rtf(&source).expect("mapped");

    assert!(
        draft
            .source
            .contains(r#"#align(center)[#strong[#"Synthetic heading"]]"#)
    );
    assert!(
        draft
            .source
            .contains(r#"#"Cafè €100 {braces} #not-markup ""#)
    );
    assert!(draft.source.contains(r#"#emph[#"slanted"]"#));
    assert!(draft.source.contains("#linebreak()"));
    assert!(!draft.source.contains("89504e470d0a"));
    assert!(!typst_syntax::parse(&draft.source).erroneous());
    for mapped in [r"\qc", r"\b", r"\par", r"\i", r"\line"] {
        assert!(listed(&draft.mapped, &source, mapped), "{mapped}");
    }
    for unmapped in [r"\fonttbl", r"\pict", r"\zzsynthetic"] {
        assert!(listed(&draft.unmapped, &source, unmapped), "{unmapped}");
    }
}

#[test]
fn fr_tpl_16_rtf_foreign_code_page_is_reported() {
    let source = br"{\rtf1\ansi\ansicpg1250 a\'e8}";
    let draft = map_rtf(source).expect("mapped");
    assert!(listed(&draft.unmapped, source, r"\ansicpg1250"));
    assert!(listed(&draft.unmapped, source, r"\'e8"));
    assert!(draft.source.contains(char::REPLACEMENT_CHARACTER));
}

#[test]
fn fr_tpl_16_rtf_hostile_input_fails_bounded() {
    let deep = format!(r"{{\rtf1 {}{}}}", "{".repeat(10_000), "}".repeat(10_000));
    assert_eq!(map_rtf(deep.as_bytes()), Err(RtfError::TooDeep));
    assert_eq!(map_rtf(br"{\rtf1 open {group}"), Err(RtfError::Truncated));
    assert_eq!(
        map_rtf(br"{\rtf1 \bin999999999 x}"),
        Err(RtfError::Truncated)
    );
    assert_eq!(map_rtf(b"\x89PNG\r\n\x1a\n\0\0"), Err(RtfError::NotRtf));
    assert_eq!(
        map_rtf(&vec![b'{'; MAX_RTF_BYTES + 1]),
        Err(RtfError::TooLarge)
    );

    let flood = format!(r"{{\rtf1 {}}}", r"\zz ".repeat(100_000));
    let draft = map_rtf(flood.as_bytes()).expect("bounded report");
    assert!(draft.unmapped.len() <= 1001);

    for cut in [br"{\rtf1 \'".as_slice(), br"{\rtf1 \'e", br"{\rtf1 \"] {
        assert_eq!(map_rtf(cut), Err(RtfError::Truncated));
    }
    let binary = b"{\\rtf1 \xff\xfe\x00\x01\\u55296?\\u-1?\\u99999999999?}";
    assert!(map_rtf(binary).is_ok());
}
