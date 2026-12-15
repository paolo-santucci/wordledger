//! Paths inside a render request: virtual, relative and never a host path.

use std::collections::HashSet;
use std::fmt;

use serde::{Deserialize, Serialize};

pub const MAX_PATH_BYTES: usize = 255;
pub const MAX_PATH_DEPTH: usize = 8;
const EXTENSIONS: [&str; 12] = [
    "typ", "json", "csv", "txt", "png", "jpg", "jpeg", "gif", "svg", "otf", "ttf", "ttc",
];

/// A validated `/`-separated path of ASCII components with a listed extension.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct VirtualPath(String);

/// Why a text is not a [`VirtualPath`]. The text itself is never repeated.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InvalidPath(pub &'static str);

impl VirtualPath {
    pub fn new(path: impl Into<String>) -> Result<Self, InvalidPath> {
        let path = path.into();
        if path.len() > MAX_PATH_BYTES {
            return Err(InvalidPath("path is too long"));
        }
        if path.split('/').count() > MAX_PATH_DEPTH {
            return Err(InvalidPath("path is too deep"));
        }
        if !path.split('/').all(is_component) {
            return Err(InvalidPath("path component is not allowed"));
        }
        if !has_listed_extension(&path) {
            return Err(InvalidPath("path extension is not allowed"));
        }
        Ok(Self(path))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

fn is_component(component: &str) -> bool {
    !matches!(component, "" | "." | "..")
        && component
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'_' | b'-'))
}

fn has_listed_extension(path: &str) -> bool {
    let name = path.rsplit('/').next().unwrap_or(path);
    name.rsplit_once('.')
        .is_some_and(|(stem, extension)| !stem.is_empty() && EXTENSIONS.contains(&extension))
}

/// The first path that differs from an earlier one at most in letter case.
pub fn case_fold_duplicate<'a>(
    paths: impl IntoIterator<Item = &'a VirtualPath>,
) -> Option<&'a VirtualPath> {
    let mut seen = HashSet::new();
    paths
        .into_iter()
        .find(|path| !seen.insert(path.0.to_ascii_lowercase()))
}

impl TryFrom<String> for VirtualPath {
    type Error = InvalidPath;

    fn try_from(path: String) -> Result<Self, Self::Error> {
        Self::new(path)
    }
}

impl From<VirtualPath> for String {
    fn from(path: VirtualPath) -> Self {
        path.0
    }
}

impl fmt::Display for VirtualPath {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}

impl fmt::Display for InvalidPath {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.0)
    }
}

impl std::error::Error for InvalidPath {}
