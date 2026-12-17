//! FR-MIG-01: bounded decoding of UTF-8, UTF-16LE and CP1252.
use std::io::Read;
use wl_tabular::{Encoding, Limits, TabularError, csv, encoding};

#[test]
fn fr_mig_01_decode_cp1252_euro_and_curly_quotes() {
    let decoded = encoding::decode(&[0x80, 0x93, 0x94], Some(Encoding::Cp1252)).unwrap();
    assert_eq!(decoded.text, "\u{20ac}\u{201c}\u{201d}");
    assert!(decoded.flags.is_empty());
}

#[test]
fn fr_mig_01_decode_utf16le_with_bom() {
    let mut bytes = vec![0xFF, 0xFE];
    for unit in "Cafe".encode_utf16() {
        bytes.extend(unit.to_le_bytes());
    }
    let decoded = encoding::decode(&bytes, None).unwrap();
    assert_eq!(decoded.text, "Cafe");
    assert_eq!(decoded.encoding, Encoding::Utf16Le);
}

#[test]
fn fr_mig_01_decode_utf8_bom_is_stripped_and_plain_utf8_passes() {
    let decoded = encoding::decode(b"\xEF\xBB\xBFcaf\xC3\xA9", None).unwrap();
    assert_eq!(decoded.text, "caf\u{e9}");
    assert_eq!(
        encoding::decode("caf\u{e9}".as_bytes(), None).unwrap().text,
        "caf\u{e9}"
    );
}

#[test]
fn fr_mig_01_decode_undefined_cp1252_bytes_are_flagged_not_dropped() {
    let decoded = encoding::decode(
        &[b'a', 0x81, b'b', 0x8D, 0x8F, 0x90, 0x9D],
        Some(Encoding::Cp1252),
    )
    .unwrap();
    assert_eq!(decoded.text, "a\u{81}b\u{8d}\u{8f}\u{90}\u{9d}");
    let flagged: Vec<(usize, u8)> = decoded.flags.iter().map(|f| (f.offset, f.byte)).collect();
    assert_eq!(
        flagged,
        [(1, 0x81), (3, 0x8D), (4, 0x8F), (5, 0x90), (6, 0x9D)]
    );
}

#[test]
fn fr_mig_01_decode_rejects_invalid_input() {
    assert_eq!(
        encoding::decode(&[0xC3, 0x28], Some(Encoding::Utf8)).unwrap_err(),
        TabularError::Encoding
    );
    assert_eq!(
        encoding::decode(&[0xFF, 0xFE, 0x41], None).unwrap_err(),
        TabularError::Encoding
    );
    assert_eq!(
        encoding::decode(&[0xFF, 0xFE, 0x00, 0xD8], None).unwrap_err(),
        TabularError::Encoding
    );
    assert_eq!(
        encoding::decode(&[0xFE, 0xFF, 0x00, 0x41], None).unwrap_err(),
        TabularError::Encoding
    );
}

#[test]
fn fr_mig_01_decode_a_file_of_256_mib_plus_one_byte_is_import_too_large() {
    let limits = Limits::default();
    assert_eq!(limits.max_bytes, 256 * 1024 * 1024);
    let source = std::io::repeat(b'a').take(limits.max_bytes + 1);
    let error = encoding::read_bounded(source, &limits).unwrap_err();
    assert_eq!(error, TabularError::TooLarge);
    assert_eq!(error.code(), "IMPORT_TOO_LARGE");
}

#[test]
fn fr_mig_01_decode_a_file_at_the_limit_is_read_whole() {
    let limits = Limits {
        max_bytes: 8,
        ..Limits::default()
    };
    assert_eq!(
        encoding::read_bounded(&b"12345678"[..], &limits)
            .unwrap()
            .len(),
        8
    );
    assert_eq!(
        encoding::read_bounded(&b"123456789"[..], &limits).unwrap_err(),
        TabularError::TooLarge
    );
}

#[test]
fn fr_mig_01_csv_read_reports_flagged_bytes_and_honours_limits() {
    let read = csv::read(
        b"a;b\r\n\x81;2\r\n",
        &csv::ReadOptions {
            encoding: Some(Encoding::Cp1252),
            delimiter: b';',
        },
        &Limits::default(),
    )
    .unwrap();
    assert_eq!(read.rows, vec![vec!["a", "b"], vec!["\u{81}", "2"]]);
    assert_eq!(read.flags.len(), 1);

    let rows = Limits {
        max_rows: 1,
        ..Limits::default()
    };
    assert_eq!(
        csv::read(b"a\r\nb\r\n", &csv::ReadOptions::default(), &rows).unwrap_err(),
        TabularError::TooLarge
    );
    let columns = Limits {
        max_columns: 2,
        ..Limits::default()
    };
    assert_eq!(
        csv::read(b"a,b,c\r\n", &csv::ReadOptions::default(), &columns).unwrap_err(),
        TabularError::TooLarge
    );
    let cell = Limits {
        max_cell_bytes: 3,
        ..Limits::default()
    };
    assert_eq!(
        csv::read(b"abcd\r\n", &csv::ReadOptions::default(), &cell).unwrap_err(),
        TabularError::TooLarge
    );
    let bytes = Limits {
        max_bytes: 3,
        ..Limits::default()
    };
    assert_eq!(
        csv::read(b"a,b,c\r\n", &csv::ReadOptions::default(), &bytes).unwrap_err(),
        TabularError::TooLarge
    );
}

#[test]
fn fr_mig_01_csv_read_handles_bom_crlf_quotes_and_utf16() {
    let read = csv::read(
        b"\xEF\xBB\xBFa,b\r\n\"x,\"\"y\"\"\r\nz\",2\r\n",
        &csv::ReadOptions::default(),
        &Limits::default(),
    )
    .unwrap();
    assert_eq!(read.rows, vec![vec!["a", "b"], vec!["x,\"y\"\r\nz", "2"]]);

    let mut utf16 = vec![0xFF, 0xFE];
    for unit in "n,m\r\n1,2\r\n".encode_utf16() {
        utf16.extend(unit.to_le_bytes());
    }
    let read = csv::read(&utf16, &csv::ReadOptions::default(), &Limits::default()).unwrap();
    assert_eq!(read.rows, vec![vec!["n", "m"], vec!["1", "2"]]);
}
