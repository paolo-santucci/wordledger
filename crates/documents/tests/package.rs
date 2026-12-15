//! Template packages and source bundles (FR-16, FR-35, NFR-M5-04).

#[path = "support/zips.rs"]
mod zips;

use std::io::{Cursor, Read};
use std::sync::Arc;

use wl_documents::VirtualPath;
use wl_documents::framing::sha256_hex;
use wl_documents::package::{
    BundleInput, ImportLimits, PackageError, PackageFile, bundle, pack, unpack,
};
use zips::{MANIFEST, valid_entries, zip_from, zip_with, zip_with_symlink};

const MIB: usize = 1024 * 1024;

/// Bytes that deflate to about half their size, so only size limits apply.
fn noise(len: usize, seed: u32) -> Vec<u8> {
    let mut state = seed | 1;
    (0..len)
        .map(|_| {
            state ^= state << 13;
            state ^= state >> 17;
            state ^= state << 5;
            (state & 0x0F) as u8
        })
        .collect()
}

fn refused(zip: &[u8]) -> PackageError {
    unpack(zip, &ImportLimits::default()).expect_err("hostile package accepted")
}

fn file(path: &str, bytes: &[u8]) -> PackageFile {
    PackageFile {
        path: VirtualPath::new(path).expect("path"),
        bytes: Arc::from(bytes),
    }
}

#[test]
fn fr_tpl_03_package_round_trip_is_byte_identical() {
    let imported = unpack(&zip_with(&[]), &ImportLimits::default()).expect("valid package");
    assert_eq!(imported.manifest.code, "synthetic-invoice");
    assert_eq!(imported.files.len(), 3);

    let exported = pack(&imported.files).expect("export");
    let again = unpack(&exported, &ImportLimits::default()).expect("re-import");
    assert_eq!(again, imported);
    assert_eq!(pack(&again.files).expect("export"), exported);

    let mut reversed = again.files;
    reversed.reverse();
    assert_eq!(pack(&reversed).expect("export"), exported);
}

#[test]
fn fr_tpl_03_hostile_zips() {
    let many: Vec<String> = (0..498).map(|index| format!("f{index}.txt")).collect();
    let many: Vec<(&str, Vec<u8>)> = many.iter().map(|name| (name.as_str(), vec![])).collect();
    let too_large = [
        ("501 entries", zip_with(&many)),
        (
            "20 MiB + 1",
            zip_with(&[("big.txt", noise(20 * MIB + 1, 1))]),
        ),
        (
            "51 MiB expanded",
            zip_with(&[
                ("a.txt", noise(17 * MIB, 2)),
                ("b.txt", noise(17 * MIB, 3)),
                ("c.txt", noise(17 * MIB, 4)),
            ]),
        ),
        ("high ratio", zip_with(&[("bomb.txt", vec![0; 10 * MIB])])),
    ];
    for (case, zip) in too_large {
        assert!(matches!(refused(&zip), PackageError::TooLarge(_)), "{case}");
    }

    let unsafe_names = [
        "../escape.typ",
        "/absolute.typ",
        "a\\b.typ",
        "Main.TYP",
        "MAIN.typ",
        "data.json",
        "nested/Data.json",
        "manifest.json",
        "module.wasm",
        "main.typ/inside.typ",
    ];
    for name in unsafe_names {
        let zip = zip_with(&[(name, b"{}".to_vec())]);
        assert!(
            matches!(refused(&zip), PackageError::UnsafeEntry(_)),
            "{name}"
        );
    }
    let disguised = zip_with(&[("image.png", b"\0asm\x01\0\0\0".to_vec())]);
    assert!(matches!(refused(&disguised), PackageError::UnsafeEntry(_)));
    assert!(matches!(
        refused(&zip_with_symlink()),
        PackageError::UnsafeEntry(_)
    ));

    let mut duplicated = zip_with(&[("d1.typ", vec![1]), ("d2.typ", vec![2])]);
    for start in 0..duplicated.len() - 6 {
        if &duplicated[start..start + 6] == b"d2.typ" {
            duplicated[start + 1] = b'1';
        }
    }
    assert!(matches!(refused(&duplicated), PackageError::UnsafeEntry(_)));
}

#[test]
fn fr_tpl_03_invalid_packages() {
    let entries = valid_entries();
    let without_manifest = zip_from(&entries[1..]);
    let without_main = zip_from([&entries[0], &entries[2]]);
    let bad_params = zip_with(&[("params.json", br#"{"margin_mm":"99"}"#.to_vec())]);
    let bad_sample = zip_with(&[("sample.json", b"not json".to_vec())]);
    for zip in [
        b"not a zip".to_vec(),
        without_manifest,
        without_main,
        bad_params,
        bad_sample,
    ] {
        assert!(matches!(refused(&zip), PackageError::Invalid(_)));
    }
}

/// An SFNT file holding only an `OS/2` table with the given embedding bits.
fn font(fs_type: u16) -> Vec<u8> {
    let mut bytes = vec![0, 1, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0];
    bytes.extend_from_slice(b"OS/2");
    for word in [0_u32, 28, 10] {
        bytes.extend_from_slice(&word.to_be_bytes());
    }
    for half in [4_u16, 0, 400, 5, fs_type] {
        bytes.extend_from_slice(&half.to_be_bytes());
    }
    bytes
}

fn bundle_input(extra: &[PackageFile]) -> BundleInput {
    let mut files = vec![
        file("template.json", MANIFEST.as_bytes()),
        file("main.typ", b"= Synthetic\n"),
    ];
    files.extend_from_slice(extra);
    BundleInput {
        files,
        main: VirtualPath::new("main.typ").expect("path"),
        data_json: Arc::from(&br#"{"b":1,  "a":"2"}"#[..]),
        original_pdf: Some(Arc::from(&b"%PDF-1.7 synthetic"[..])),
        compiler: "typst 0.14.2".to_owned(),
        fonts_sha256: "0".repeat(64),
        pdf_a: true,
        timestamp_unix: 1_796_000_000,
    }
}

fn entries(zip: &[u8]) -> Vec<(String, Vec<u8>)> {
    let mut archive = zip::ZipArchive::new(Cursor::new(zip)).expect("bundle");
    (0..archive.len())
        .map(|index| {
            let mut entry = archive.by_index(index).expect("entry");
            let mut bytes = Vec::new();
            entry.read_to_end(&mut bytes).expect("content");
            (entry.name().expect("name").into_owned(), bytes)
        })
        .collect()
}

fn content<'a>(entries: &'a [(String, Vec<u8>)], name: &str) -> &'a [u8] {
    let found = entries.iter().find(|(path, _)| path == name);
    &found.unwrap_or_else(|| panic!("{name} is missing")).1
}

#[test]
fn fr_tpl_17_source_bundle_is_complete_and_deterministic() {
    let input = bundle_input(&[file("fonts/free.ttf", &font(0))]);
    let built = bundle(&input).expect("bundle");
    assert_eq!(built.omitted, Vec::<String>::new());
    assert_eq!(bundle(&input).expect("bundle"), built);

    let all = entries(&built.bytes);
    assert_eq!(content(&all, "data.json"), &*input.data_json);
    assert_eq!(content(&all, "original.pdf"), b"%PDF-1.7 synthetic");
    assert!(content(&all, "params.json").starts_with(b"{"));
    let sums = String::from_utf8(content(&all, "SHA256SUMS").to_vec()).expect("text");
    let expected: String = all
        .iter()
        .filter(|(name, _)| name != "SHA256SUMS")
        .map(|(name, bytes)| format!("{}  {name}\n", sha256_hex(bytes)))
        .collect();
    assert_eq!(sums, expected);
    let readme = String::from_utf8(content(&all, "README.txt").to_vec()).expect("text");
    assert!(readme.contains(
        "typst compile --root . --ignore-system-fonts --font-path fonts \
         --pdf-standard a-2u --creation-timestamp 1796000000 main.typ out.pdf"
    ));
    let manifest: serde_json::Value =
        serde_json::from_slice(content(&all, "manifest.json")).expect("manifest");
    assert_eq!(manifest["complete"], true);
    assert_eq!(manifest["compiler"], "typst 0.14.2");
}

#[test]
fn fr_tpl_17_bundle_omits_fonts_that_may_not_be_redistributed() {
    let built = bundle(&bundle_input(&[
        file("fonts/locked.ttf", &font(0x0002)),
        file("assets/unreadable.otf", b"not a font"),
        file("assets/free.ttf", &font(0x0008)),
    ]))
    .expect("bundle");
    assert_eq!(built.omitted, ["assets/unreadable.otf", "fonts/locked.ttf"]);
    let all = entries(&built.bytes);
    assert!(!all.iter().any(|(name, _)| name.ends_with("locked.ttf")));
    let readme = String::from_utf8(content(&all, "README.txt").to_vec()).expect("text");
    assert!(readme.contains("--font-path fonts --font-path assets "));
    assert!(readme.contains("fonts/locked.ttf"));
    let manifest: serde_json::Value =
        serde_json::from_slice(content(&all, "manifest.json")).expect("manifest");
    assert_eq!(manifest["complete"], false);
}

#[test]
fn fr_tpl_17_bundle_refuses_reserved_names() {
    for name in ["data.json", "README.txt"] {
        let input = bundle_input(&[file(name, b"{}")]);
        assert!(matches!(bundle(&input), Err(PackageError::UnsafeEntry(_))));
    }
}
