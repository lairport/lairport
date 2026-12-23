//! Which files are in the app's own folders. The plugins that take a path from a page each have
//! this file, unchanged.

use std::path::{Path, PathBuf};

/// The file at `path`, with `..` and links resolved, when it is in one of `folders`.
pub fn within(path: &Path, folders: &[PathBuf]) -> Option<PathBuf> {
    let file = path.canonicalize().ok().filter(|file| file.is_file())?;

    folders
        .iter()
        .filter_map(|folder| folder.canonicalize().ok())
        .any(|folder| file.starts_with(folder))
        .then_some(file)
}
