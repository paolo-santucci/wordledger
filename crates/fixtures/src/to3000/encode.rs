//! The three text encodings of the source files, written by hand so that no
//! encoding crate is needed. A character a codec cannot hold is an error, never
//! a replacement.

/// How the bytes of one source file are laid out.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Encoding {
    /// Windows-1252 without a byte-order mark; declared by the mapping.
    Cp1252,
    /// Windows-1252 that also lets the five undefined bytes through as C1
    /// controls (U+0081, U+008D, U+008F, U+0090, U+009D), for the edge file.
    Cp1252WithUndefined,
    /// UTF-16 little endian after the BOM `FF FE`.
    Utf16LeBom,
    /// UTF-16 little endian with no BOM: an unsupported layout (EC-52).
    Utf16LeNoBom,
    /// UTF-8 after the BOM `EF BB BF`.
    Utf8Bom,
}

impl Encoding {
    /// The name written in the manifest.
    pub fn label(self) -> &'static str {
        match self {
            Self::Cp1252 => "cp1252",
            Self::Cp1252WithUndefined => "cp1252-with-undefined-bytes",
            Self::Utf16LeBom => "utf-16le-bom",
            Self::Utf16LeNoBom => "utf-16le-no-bom",
            Self::Utf8Bom => "utf-8-bom",
        }
    }

    /// Encodes `text`, or names the first character the encoding cannot hold.
    pub fn encode(self, text: &str) -> Result<Vec<u8>, char> {
        match self {
            Self::Cp1252 | Self::Cp1252WithUndefined => text
                .chars()
                .map(|c| cp1252_byte(c, self == Self::Cp1252WithUndefined).ok_or(c))
                .collect(),
            Self::Utf16LeBom => Ok([0xFF, 0xFE].into_iter().chain(utf16le(text)).collect()),
            Self::Utf16LeNoBom => Ok(utf16le(text).collect()),
            Self::Utf8Bom => Ok([0xEF, 0xBB, 0xBF].into_iter().chain(text.bytes()).collect()),
        }
    }
}

fn utf16le(text: &str) -> impl Iterator<Item = u8> + '_ {
    text.encode_utf16().flat_map(u16::to_le_bytes)
}

/// The characters of 0x80..=0x9F that Windows-1252 defines.
const CP1252_HIGH: [(char, u8); 27] = [
    ('\u{20AC}', 0x80),
    ('\u{201A}', 0x82),
    ('\u{0192}', 0x83),
    ('\u{201E}', 0x84),
    ('\u{2026}', 0x85),
    ('\u{2020}', 0x86),
    ('\u{2021}', 0x87),
    ('\u{02C6}', 0x88),
    ('\u{2030}', 0x89),
    ('\u{0160}', 0x8A),
    ('\u{2039}', 0x8B),
    ('\u{0152}', 0x8C),
    ('\u{017D}', 0x8E),
    ('\u{2018}', 0x91),
    ('\u{2019}', 0x92),
    ('\u{201C}', 0x93),
    ('\u{201D}', 0x94),
    ('\u{2022}', 0x95),
    ('\u{2013}', 0x96),
    ('\u{2014}', 0x97),
    ('\u{02DC}', 0x98),
    ('\u{2122}', 0x99),
    ('\u{0161}', 0x9A),
    ('\u{203A}', 0x9B),
    ('\u{0153}', 0x9C),
    ('\u{017E}', 0x9E),
    ('\u{0178}', 0x9F),
];

const UNDEFINED: [u8; 5] = [0x81, 0x8D, 0x8F, 0x90, 0x9D];

fn cp1252_byte(c: char, allow_undefined: bool) -> Option<u8> {
    let code = u32::from(c);
    if code < 0x80 || (0xA0..=0xFF).contains(&code) {
        return u8::try_from(code).ok();
    }
    if let Some((_, byte)) = CP1252_HIGH.iter().find(|(ch, _)| *ch == c) {
        return Some(*byte);
    }
    let byte = u8::try_from(code).ok().filter(|b| UNDEFINED.contains(b))?;
    allow_undefined.then_some(byte)
}
