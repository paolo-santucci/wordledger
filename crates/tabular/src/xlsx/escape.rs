//! The OOXML `_xHHHH_` convention for characters XML 1.0 cannot carry, and
//! element-content escaping.

use std::borrow::Cow;

/// `_x` + four hex digits + `_` at the start of `rest`, as a code unit.
fn escaped_unit(rest: &str) -> Option<u32> {
    let bytes = rest.as_bytes();
    if bytes.len() < 7 || !bytes.starts_with(b"_x") || bytes[6] != b'_' {
        return None;
    }
    let digits = rest.get(2..6)?;
    digits
        .bytes()
        .all(|byte| byte.is_ascii_hexdigit())
        .then(|| u32::from_str_radix(digits, 16).ok())?
}

fn needs_escape(character: char) -> bool {
    matches!(character, '\u{0}'..='\u{8}' | '\u{b}' | '\u{c}' | '\u{e}'..='\u{1f}' | '\u{fffe}' | '\u{ffff}')
        || character == '\r'
}

/// Appends `text` as element content.
pub(super) fn push_content(out: &mut String, text: &str) {
    for (index, character) in text.char_indices() {
        match character {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '_' if escaped_unit(&text[index..]).is_some() => out.push_str("_x005F_"),
            other if needs_escape(other) => {
                out.push_str(&format!("_x{:04X}_", u32::from(other)));
            }
            other => out.push(other),
        }
    }
}

/// Resolves `_xHHHH_` sequences that name a valid character.
pub(super) fn decode(text: &str) -> Cow<'_, str> {
    if !text.contains("_x") {
        return Cow::Borrowed(text);
    }
    let mut out = String::with_capacity(text.len());
    let mut index = 0;
    while index < text.len() {
        let rest = &text[index..];
        if let Some(character) = escaped_unit(rest).and_then(char::from_u32) {
            out.push(character);
            index += 7;
        } else {
            let character = rest.chars().next().unwrap_or_default();
            out.push(character);
            index += character.len_utf8().max(1);
        }
    }
    Cow::Owned(out)
}
