//! What a font file looks like, so that none is ever accepted.
//!
//! Documents use exactly the fonts of the compiler (AD-09). A template package,
//! a bundle and a worker request therefore carry no font, whatever the file is
//! called and whatever the request says it is.

/// Extensions of font files, compared without case.
const EXTENSIONS: [&str; 5] = ["ttf", "otf", "ttc", "woff", "woff2"];

/// How a font container starts: TrueType, CFF OpenType, a collection, Apple
/// TrueType, WOFF and WOFF2.
const MAGICS: [&[u8]; 6] = [&[0, 1, 0, 0], b"OTTO", b"ttcf", b"true", b"wOFF", b"wOF2"];

/// Whether the name of `path` is that of a font file.
pub fn has_font_name(path: &str) -> bool {
    let name = path.rsplit('/').next().unwrap_or(path);
    name.rsplit_once('.').is_some_and(|(_, extension)| {
        EXTENSIONS
            .iter()
            .any(|font| extension.eq_ignore_ascii_case(font))
    })
}

/// Whether `bytes` start like a font container.
pub fn has_font_magic(bytes: &[u8]) -> bool {
    MAGICS.iter().any(|magic| bytes.starts_with(magic))
}

/// Whether the file is a font by its name or by its content.
pub fn is_font(path: &str, bytes: &[u8]) -> bool {
    has_font_name(path) || has_font_magic(bytes)
}
