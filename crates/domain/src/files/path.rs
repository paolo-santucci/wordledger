use std::fmt;
use unicode_normalization::UnicodeNormalization;

/// Longest component Windows accepts, in UTF-16 code units.
pub(super) const MAX_COMPONENT_UNITS: usize = 255;

const DEVICE_NAMES: [&str; 6] = ["CON", "PRN", "AUX", "NUL", "CONIN$", "CONOUT$"];
const NUMBERED_DEVICES: [&str; 2] = ["COM", "LPT"];
const DEVICE_NUMBERS: &str = "0123456789¹²³";

/// Why a path is unsafe to create on every supported system.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PathRefusal {
    /// The path or one of its components has no characters.
    Empty,
    CurrentDir,
    ParentDir,
    /// A leading separator, including the UNC form.
    Absolute,
    /// A Windows drive prefix such as `C:`.
    Drive,
    /// A separator, wildcard or control character that no name may contain.
    Character(char),
    TrailingDot,
    TrailingSpace,
    /// A Windows device name, with or without an extension.
    ReservedName,
    /// More than 255 UTF-16 code units in one component.
    TooLong,
}

impl fmt::Display for PathRefusal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Empty => "empty name",
            Self::CurrentDir => "current-directory component",
            Self::ParentDir => "parent-directory component",
            Self::Absolute => "absolute path",
            Self::Drive => "drive prefix",
            Self::Character(_) => "forbidden character",
            Self::TrailingDot => "trailing dot",
            Self::TrailingSpace => "trailing space",
            Self::ReservedName => "reserved device name",
            Self::TooLong => "name too long",
        })
    }
}

impl std::error::Error for PathRefusal {}

/// A relative, `/`-separated path in NFC whose every component is a valid name on
/// Linux and Windows. It says nothing about what exists on disk.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct RelPath(String);

impl RelPath {
    /// Normalizes `text` to NFC, then checks it.
    pub fn parse(text: &str) -> Result<Self, PathRefusal> {
        let path: String = text.nfc().collect();
        check_relative(&path)?;
        path.split('/').try_for_each(check_component)?;
        Ok(Self(path))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    pub fn components(&self) -> impl Iterator<Item = &str> {
        self.0.split('/')
    }

    pub fn join(&self, child: &Self) -> Self {
        Self(format!("{}/{}", self.0, child.0))
    }

    pub fn fold_key(&self) -> String {
        fold_key(&self.0)
    }
}

/// The key under which two names collide on a case-insensitive filesystem:
/// NFC, then the full lower-case mapping of each character (no positional rules,
/// so a final sigma keys like any other).
pub fn fold_key(text: &str) -> String {
    text.nfc().flat_map(char::to_lowercase).nfc().collect()
}

fn check_relative(path: &str) -> Result<(), PathRefusal> {
    match path.as_bytes() {
        [b'/' | b'\\', ..] => Err(PathRefusal::Absolute),
        [letter, b':'] | [letter, b':', b'/' | b'\\', ..] if letter.is_ascii_alphabetic() => {
            Err(PathRefusal::Drive)
        }
        _ => Ok(()),
    }
}

fn check_component(name: &str) -> Result<(), PathRefusal> {
    match name {
        "" => return Err(PathRefusal::Empty),
        "." => return Err(PathRefusal::CurrentDir),
        ".." => return Err(PathRefusal::ParentDir),
        _ => {}
    }
    if let Some(c) = name.chars().find(|&c| is_forbidden(c)) {
        return Err(PathRefusal::Character(c));
    }
    if name.ends_with('.') {
        Err(PathRefusal::TrailingDot)
    } else if name.ends_with(' ') {
        Err(PathRefusal::TrailingSpace)
    } else if is_reserved(name) {
        Err(PathRefusal::ReservedName)
    } else if name.encode_utf16().count() > MAX_COMPONENT_UNITS {
        Err(PathRefusal::TooLong)
    } else {
        Ok(())
    }
}

pub(super) fn is_forbidden(c: char) -> bool {
    matches!(c, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|') || c.is_control()
}

/// Windows reads the part before the first dot, ignoring spaces before that dot.
pub(super) fn is_reserved(name: &str) -> bool {
    let stem = name.split('.').next().unwrap_or(name).trim_end_matches(' ');
    let stem = stem.to_ascii_uppercase();
    DEVICE_NAMES.contains(&stem.as_str())
        || NUMBERED_DEVICES.iter().any(|device| {
            stem.strip_prefix(device).is_some_and(|number| {
                number.chars().count() == 1 && DEVICE_NUMBERS.contains(number)
            })
        })
}
