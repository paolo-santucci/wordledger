//! The entry names an archive may hold. All are ASCII and none can leave the
//! directory they are extracted into.

pub(crate) const MANIFEST: &str = "manifest.json";
pub(crate) const SUMS: &str = "SHA256SUMS";
pub(crate) const README: &str = "README-RECOVERY.txt";
pub(crate) const DATABASE: &str = "database/business.sqlite";
const FIXTURE_MANIFEST: &str = "fixtures/fixture-manifest.json";

/// Sections that must be declared and hold nothing yet.
pub(crate) const EMPTY_SECTIONS: [&str; 4] = ["documents", "templates", "assets", "legacy"];

/// Whether a name is ASCII, relative and unable to leave its directory. It
/// also refuses drive letters and backslashes, which other systems would read
/// as paths.
pub(crate) fn is_safe(name: &str) -> bool {
    name.is_ascii()
        && !name.contains(['\\', ':', '\0'])
        && name.split('/').all(|part| !matches!(part, "" | "." | ".."))
}

/// Where an entry goes in a dataset directory. Exports, the schema, the
/// settings and the notes are for recovery by hand and are not restored.
pub(crate) fn dataset_path(name: &str) -> Option<&str> {
    match name {
        DATABASE => Some("business.sqlite"),
        FIXTURE_MANIFEST => Some("fixture-manifest.json"),
        _ => content_hash(name).map(|_| name),
    }
}

/// Whether an archive entry, other than the manifest and the sums, may have
/// this name.
pub(crate) fn is_entry(name: &str, synthetic: bool) -> bool {
    name == README || is_staged(name, synthetic)
}

/// Whether a file of the staging tree may be packed under this name.
pub(crate) fn is_staged(name: &str, synthetic: bool) -> bool {
    match name {
        DATABASE
        | "schema/schema.sql"
        | "schema/data-dictionary.json"
        | "settings/profile-settings.json" => true,
        FIXTURE_MANIFEST => synthetic,
        _ => is_export(name) || content_hash(name).is_some(),
    }
}

/// The digest a managed file's name promises: `files/<first two>/<sha256>`.
pub(crate) fn content_hash(name: &str) -> Option<&str> {
    let (prefix, hash) = name.strip_prefix("files/")?.split_once('/')?;
    let lower_hex = |byte: u8| matches!(byte, b'0'..=b'9' | b'a'..=b'f');
    let valid = hash.len() == 64
        && hash.bytes().all(lower_hex)
        && prefix.len() == 2
        && hash.starts_with(prefix);
    valid.then_some(hash)
}

/// `export/json/<table>.json` or `export/csv/<table>.csv`.
fn is_export(name: &str) -> bool {
    let table = ["json", "csv"].iter().find_map(|kind| {
        name.strip_prefix("export/")?
            .strip_prefix(kind)?
            .strip_prefix('/')?
            .strip_suffix(kind)?
            .strip_suffix('.')
    });
    table.is_some_and(|table| {
        !table.is_empty()
            && table
                .bytes()
                .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'_')
    })
}
