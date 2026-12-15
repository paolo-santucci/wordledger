use super::path::{MAX_COMPONENT_UNITS, PathRefusal, RelPath, is_forbidden, is_reserved};
use std::fmt;
use unicode_normalization::UnicodeNormalization;

const CODE: &str = "{code}";
const NAME: &str = "{name}";
const REPLACEMENT: char = '-';

/// Why a folder name pattern cannot be saved.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PatternError {
    /// The literal text of the pattern is not a valid folder name.
    Unsafe(PathRefusal),
    /// A brace that is not part of `{code}` or `{name}`.
    Placeholder,
}

impl fmt::Display for PatternError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Unsafe(refusal) => write!(f, "unsafe folder pattern: {refusal}"),
            Self::Placeholder => f.write_str("unknown folder pattern placeholder"),
        }
    }
}

impl std::error::Error for PatternError {}

/// The name of one folder, with `{code}` and `{name}` standing for the record's.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FolderPattern(String);

impl FolderPattern {
    pub fn parse(text: &str) -> Result<Self, PatternError> {
        let literal = substitute(text, "x", "x");
        if literal.contains(['{', '}']) {
            return Err(PatternError::Placeholder);
        }
        // A separator would turn the one component into a path.
        if let Some(separator) = literal.chars().find(|&c| c == '/' || c == '\\') {
            return Err(PatternError::Unsafe(PathRefusal::Character(separator)));
        }
        RelPath::parse(&literal).map_err(PatternError::Unsafe)?;
        Ok(Self(text.nfc().collect()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// Always one valid folder name: forbidden characters of the record's values
    /// become `-`, and a result Windows would refuse is trimmed or prefixed.
    pub fn expand(&self, code: &str, name: &str) -> String {
        let sanitized: String = substitute(&self.0, code, name)
            .nfc()
            .map(|c| if is_forbidden(c) { REPLACEMENT } else { c })
            .collect();
        let folder = fit(&sanitized);
        if folder.is_empty() {
            "_".to_owned()
        } else if is_reserved(folder) {
            fit(&format!("_{folder}")).to_owned()
        } else {
            folder.to_owned()
        }
    }
}

/// One pass, so a placeholder inside a record's value stays literal text.
fn substitute(pattern: &str, code: &str, name: &str) -> String {
    pattern
        .split(CODE)
        .map(|part| part.replace(NAME, name))
        .collect::<Vec<_>>()
        .join(code)
}

/// Cuts to the component limit and drops the edges Windows would not keep.
fn fit(name: &str) -> &str {
    let name = name.trim_start();
    let mut units = 0;
    let end = name
        .char_indices()
        .find(|(_, c)| {
            units += c.len_utf16();
            units > MAX_COMPONENT_UNITS
        })
        .map_or(name.len(), |(index, _)| index);
    name[..end].trim_end_matches(|c: char| c == '.' || c.is_whitespace())
}
