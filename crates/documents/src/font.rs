//! What a font file looks like, so that none is ever accepted.
//!
//! Documents use exactly the fonts of the compiler (AD-09). A template package,
//! a bundle and a worker request therefore carry no font, whatever the file is
//! called and whatever the request says it is.

/// Extensions of font files, compared without case.
const EXTENSIONS: [&str; 5] = ["ttf", "otf", "ttc", "woff", "woff2"];

/// Most tables a font header may announce. Real fonts have a few dozen; text
/// that happens to start with a font tag announces thousands.
const MAX_TABLES: usize = 256;

/// Bytes of the SFNT header, before the table records.
const SFNT_HEADER: usize = 12;
/// Bytes of one SFNT table record: tag, checksum, offset and length.
const SFNT_RECORD: usize = 16;
/// Bytes of the smallest WOFF header.
const WOFF_HEADER: usize = 44;
/// Bytes of the collection header before its font offsets.
const COLLECTION_HEADER: usize = 12;

/// Whether the name of `path` is that of a font file.
pub fn has_font_name(path: &str) -> bool {
    let name = path.rsplit('/').next().unwrap_or(path);
    name.rsplit_once('.').is_some_and(|(_, extension)| {
        EXTENSIONS
            .iter()
            .any(|font| extension.eq_ignore_ascii_case(font))
    })
}

/// Whether `bytes` are a font container: one of the tags of TrueType, CFF
/// OpenType, a collection, Apple TrueType, WOFF or WOFF2, followed by a header
/// that is consistent with it. Text that only starts with such a tag, like
/// "true" or "OTTO", is not a font.
pub fn has_font_magic(bytes: &[u8]) -> bool {
    match bytes.get(..4) {
        Some([0, 1, 0, 0] | b"OTTO" | b"true") => has_table_directory(bytes),
        Some(b"ttcf") => has_collection_header(bytes),
        Some(b"wOFF" | b"wOF2") => has_woff_header(bytes),
        _ => false,
    }
}

/// An SFNT header whose table records are all there, named in printable ASCII
/// and placed after the directory.
fn has_table_directory(bytes: &[u8]) -> bool {
    let Some(tables) = big_endian_u16(bytes, 4).map(usize::from) else {
        return false;
    };
    let directory_end = SFNT_HEADER + SFNT_RECORD * tables;
    if !(1..=MAX_TABLES).contains(&tables) {
        return false;
    }
    let Some(records) = bytes.get(SFNT_HEADER..directory_end) else {
        return false;
    };
    records.as_chunks::<SFNT_RECORD>().0.iter().all(|record| {
        let offset = big_endian_u32(record, 8).and_then(|offset| usize::try_from(offset).ok());
        record[..4].iter().all(|byte| (0x20..=0x7e).contains(byte))
            && offset.is_some_and(|offset| offset >= directory_end)
    })
}

/// A collection of version 1 or 2 that lists at least one font.
fn has_collection_header(bytes: &[u8]) -> bool {
    let version = big_endian_u32(bytes, 4);
    let fonts = big_endian_u32(bytes, 8).and_then(|fonts| usize::try_from(fonts).ok());
    matches!(version, Some(0x0001_0000 | 0x0002_0000))
        && fonts.is_some_and(|fonts| {
            (1..=MAX_TABLES).contains(&fonts) && bytes.len() >= COLLECTION_HEADER + 4 * fonts
        })
}

/// A WOFF or WOFF2 header: whole, with a plausible table count and the
/// reserved field at zero.
fn has_woff_header(bytes: &[u8]) -> bool {
    let tables = big_endian_u16(bytes, 12).map(usize::from);
    bytes.len() >= WOFF_HEADER
        && tables.is_some_and(|tables| (1..=MAX_TABLES).contains(&tables))
        && big_endian_u16(bytes, 14) == Some(0)
}

fn big_endian_u16(bytes: &[u8], at: usize) -> Option<u16> {
    let field = bytes.get(at..at + 2)?;
    Some(u16::from_be_bytes(field.try_into().ok()?))
}

fn big_endian_u32(bytes: &[u8], at: usize) -> Option<u32> {
    let field = bytes.get(at..at + 4)?;
    Some(u32::from_be_bytes(field.try_into().ok()?))
}

/// Whether the file is a font by its name or by its content.
pub fn is_font(path: &str, bytes: &[u8]) -> bool {
    has_font_name(path) || has_font_magic(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An SFNT header with one table record, as a real font has.
    fn sfnt(tag: &[u8; 4]) -> Vec<u8> {
        let mut bytes = tag.to_vec();
        bytes.extend_from_slice(&[0, 1, 0, 16, 0, 0, 0, 0]);
        bytes.extend_from_slice(b"OS/2");
        bytes.extend_from_slice(&[0, 0, 0, 0, 0, 0, 0, 28, 0, 0, 0, 4]);
        bytes
    }

    fn collection() -> Vec<u8> {
        let mut bytes = b"ttcf".to_vec();
        bytes.extend_from_slice(&[0, 1, 0, 0, 0, 0, 0, 1, 0, 0, 0, 16]);
        bytes
    }

    fn woff(tag: &[u8; 4]) -> Vec<u8> {
        let mut bytes = tag.to_vec();
        bytes.resize(WOFF_HEADER, 0);
        bytes[13] = 1;
        bytes
    }

    #[test]
    fn a_real_container_of_each_kind_is_a_font() {
        for bytes in [
            sfnt(&[0, 1, 0, 0]),
            sfnt(b"OTTO"),
            sfnt(b"true"),
            collection(),
            woff(b"wOFF"),
            woff(b"wOF2"),
        ] {
            assert!(has_font_magic(&bytes), "{:?}", &bytes[..4]);
        }
    }

    #[test]
    fn text_that_starts_with_a_font_tag_is_not_a_font() {
        for text in [
            &b"true story, told in plain words"[..],
            b"true",
            b"OTTO is a name\n",
            b"ttcf is a tag\n",
            b"wOFF is a format\n",
            b"wOF2 is a format\n",
        ] {
            assert!(!has_font_magic(text), "{}", String::from_utf8_lossy(text));
        }
    }

    #[test]
    fn a_header_that_does_not_hold_together_is_not_a_font() {
        let mut no_tables = sfnt(b"true");
        no_tables[5] = 0;
        let mut too_many = sfnt(b"true");
        too_many[4] = 1;
        let mut cut = sfnt(b"true");
        cut.truncate(20);
        let mut unnamed = sfnt(b"true");
        unnamed[12] = 0;
        let mut inside_directory = sfnt(b"true");
        inside_directory[23] = 12;
        let mut bad_version = collection();
        bad_version[7] = 3;
        let mut reserved = woff(b"wOFF");
        reserved[15] = 1;
        for bytes in [
            no_tables,
            too_many,
            cut,
            unnamed,
            inside_directory,
            bad_version,
            reserved,
            b"wOFF".to_vec(),
        ] {
            assert!(!has_font_magic(&bytes), "{bytes:?}");
        }
    }

    #[test]
    fn a_font_name_refuses_whatever_the_content() {
        for name in ["a.ttf", "fonts/B.OTF", "deep/er/a.ttc", "a.woff", "a.WOFF2"] {
            assert!(is_font(name, b"not a font"), "{name}");
        }
        assert!(!is_font("notes.txt", b"true story"));
    }
}
