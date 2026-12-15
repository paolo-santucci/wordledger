//! Editor highlighting (FR-23).

use wl_documents::highlight::{HighlightError, MAX_HIGHLIGHT_BYTES, highlight};

#[test]
fn fr_tpl_09_highlight() {
    for source in [
        "= Città €\u{a0}\n#let x = \"è\n// ünclosed /* 𝔘",
        "#strong[é",
        "$ α + ```rust 漢",
        "\u{feff}#(\"日本",
    ] {
        let spans = highlight(source).expect("spans");
        assert!(!spans.is_empty(), "{source}");
        for span in spans {
            let (start, end) = (span.start as usize, span.end as usize);
            assert!(start < end && end <= source.len(), "{source}");
            assert!(source.is_char_boundary(start), "{source}");
            assert!(source.is_char_boundary(end), "{source}");
        }
    }
    let tags: Vec<_> = highlight("// note\n#let x = 1")
        .expect("spans")
        .iter()
        .map(|span| span.tag)
        .collect();
    assert!(tags.contains(&"comment") && tags.contains(&"key"));
    let oversize = "a".repeat(MAX_HIGHLIGHT_BYTES + 1);
    assert_eq!(highlight(&oversize), Err(HighlightError::TooLarge));
}

/// Deeply nested source builds a deeply nested syntax tree. It must not
/// overflow the stack of the calling thread.
#[test]
fn fr_tpl_09_highlight_survives_hostile_nesting() {
    let repeat = |prefix: &str, unit: &str| {
        let count = (MAX_HIGHLIGHT_BYTES - prefix.len()) / unit.len();
        format!("{prefix}{}", unit.repeat(count))
    };
    let cases = [
        repeat("#", "("),
        repeat("", "["),
        repeat("", "#["),
        repeat("#(", "-"),
        repeat("#(", "not "),
        repeat("#(1", "+1"),
        repeat("#a", ".a"),
        repeat("#a", "()"),
        repeat("#", "let a="),
        repeat("$", "a^"),
        repeat("$", "("),
        repeat("", "*_"),
        repeat("#(", "x=>"),
    ];
    for source in cases {
        let head: String = source.chars().take(8).collect();
        let result = std::thread::Builder::new()
            .stack_size(256 * 1024)
            .spawn(move || highlight(&source))
            .expect("thread")
            .join()
            .expect("no panic");
        assert!(matches!(result, Err(HighlightError::TooComplex)), "{head}");
    }
}

/// The largest nesting that is still parsed must fit the stack given to it.
#[test]
fn fr_tpl_09_highlight_parses_up_to_its_budget() {
    for (prefix, unit) in [
        ("#", "("),
        ("#{", "{"),
        ("", "#["),
        ("#(", "-"),
        ("#(", "not "),
        ("#(1", "+1"),
        ("#a", ".a"),
        ("#", "context "),
        ("$", "√"),
    ] {
        let source = format!("{prefix}{}", unit.repeat(30_000));
        assert_eq!(
            highlight(&source),
            Err(HighlightError::TooComplex),
            "{prefix}{unit}"
        );
    }
    // Long but flat source is highlighted.
    let flat = "= Titolo\n\nTesto sintetico, *forte*.\n#line()\n".repeat(2_000);
    assert!(!highlight(&flat).expect("flat source").is_empty());
}
