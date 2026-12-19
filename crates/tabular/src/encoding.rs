//! UTF-8, UTF-16LE and CP1252 decoding with in-house tables and a bounded reader.

use std::io::Read;

use crate::limits::{Limits, TabularError};

const UTF8_BOM: [u8; 3] = [0xEF, 0xBB, 0xBF];
const UTF16LE_BOM: [u8; 2] = [0xFF, 0xFE];
const UTF16BE_BOM: [u8; 2] = [0xFE, 0xFF];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Encoding {
    Utf8,
    Utf16Le,
    Cp1252,
}

/// A CP1252 byte with no assigned character. It is kept in the text as the
/// matching C1 control and reported here, never dropped.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct UndefinedByte {
    pub offset: usize,
    pub byte: u8,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Decoded {
    pub text: String,
    pub encoding: Encoding,
    pub flags: Vec<UndefinedByte>,
}

/// CP1252 for 0x80..=0x9F; `None` marks the five undefined bytes.
const CP1252_HIGH: [Option<char>; 32] = [
    Some('\u{20AC}'),
    None,
    Some('\u{201A}'),
    Some('\u{0192}'),
    Some('\u{201E}'),
    Some('\u{2026}'),
    Some('\u{2020}'),
    Some('\u{2021}'),
    Some('\u{02C6}'),
    Some('\u{2030}'),
    Some('\u{0160}'),
    Some('\u{2039}'),
    Some('\u{0152}'),
    None,
    Some('\u{017D}'),
    None,
    None,
    Some('\u{2018}'),
    Some('\u{2019}'),
    Some('\u{201C}'),
    Some('\u{201D}'),
    Some('\u{2022}'),
    Some('\u{2013}'),
    Some('\u{2014}'),
    Some('\u{02DC}'),
    Some('\u{2122}'),
    Some('\u{0161}'),
    Some('\u{203A}'),
    Some('\u{0153}'),
    None,
    Some('\u{017E}'),
    Some('\u{0178}'),
];

/// Reads at most `limits.max_bytes`; one byte more is `TooLarge`.
pub fn read_bounded(source: impl Read, limits: &Limits) -> Result<Vec<u8>, TabularError> {
    let mut bytes = Vec::new();
    source
        .take(limits.max_bytes.saturating_add(1))
        .read_to_end(&mut bytes)
        .map_err(|_| TabularError::Malformed)?;
    limits.check_bytes(bytes.len())?;
    Ok(bytes)
}

/// Decodes with the declared encoding, or detects it from a BOM (UTF-8 when
/// there is none). A BOM is stripped. UTF-16BE is refused.
pub fn decode(bytes: &[u8], declared: Option<Encoding>) -> Result<Decoded, TabularError> {
    if bytes.starts_with(&UTF16BE_BOM) {
        return Err(TabularError::Encoding);
    }
    let (encoding, body) = match declared {
        Some(encoding) => (encoding, strip_bom(bytes, encoding)),
        None if bytes.starts_with(&UTF16LE_BOM) => (Encoding::Utf16Le, &bytes[2..]),
        None => (Encoding::Utf8, strip_bom(bytes, Encoding::Utf8)),
    };
    let (text, flags) = match encoding {
        Encoding::Utf8 => (utf8(body)?, Vec::new()),
        Encoding::Utf16Le => (utf16le(body)?, Vec::new()),
        Encoding::Cp1252 => cp1252(body),
    };
    Ok(Decoded {
        text,
        encoding,
        flags,
    })
}

fn strip_bom(bytes: &[u8], encoding: Encoding) -> &[u8] {
    let bom: &[u8] = match encoding {
        Encoding::Utf8 => &UTF8_BOM,
        Encoding::Utf16Le => &UTF16LE_BOM,
        Encoding::Cp1252 => return bytes,
    };
    bytes.strip_prefix(bom).unwrap_or(bytes)
}

fn utf8(bytes: &[u8]) -> Result<String, TabularError> {
    String::from_utf8(bytes.to_vec()).map_err(|_| TabularError::Encoding)
}

fn utf16le(bytes: &[u8]) -> Result<String, TabularError> {
    let (pairs, odd_byte) = bytes.as_chunks::<2>();
    if !odd_byte.is_empty() {
        return Err(TabularError::Encoding);
    }
    let units = pairs.iter().map(|pair| u16::from_le_bytes(*pair));
    char::decode_utf16(units)
        .collect::<Result<String, _>>()
        .map_err(|_| TabularError::Encoding)
}

fn cp1252(bytes: &[u8]) -> (String, Vec<UndefinedByte>) {
    let mut text = String::with_capacity(bytes.len());
    let mut flags = Vec::new();
    for (offset, &byte) in bytes.iter().enumerate() {
        match byte {
            0x80..=0x9F => match CP1252_HIGH[usize::from(byte - 0x80)] {
                Some(mapped) => text.push(mapped),
                None => {
                    flags.push(UndefinedByte { offset, byte });
                    text.push(char::from(byte));
                }
            },
            _ => text.push(char::from(byte)),
        }
    }
    (text, flags)
}
