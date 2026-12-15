//! Managed paths and folder names. Pure rules: nothing here touches a filesystem.

mod defaults;
mod path;
mod pattern;

pub use defaults::{FolderKind, FolderLanguage, default_name_pattern, default_subfolders};
pub use path::{PathRefusal, RelPath, fold_key};
pub use pattern::{FolderPattern, PatternError};

#[cfg(test)]
mod tests;
