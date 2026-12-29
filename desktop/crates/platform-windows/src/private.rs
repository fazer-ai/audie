//! Where the files of a package really are. Windows shows a package its own files as if they were in
//! the folder everybody uses, and to the other programs they are somewhere else.

use std::path::{Path, PathBuf};

/// `folder` as the other programs find what was last written in it, `local` being the folder for the
/// data of the apps of this computer.
pub(crate) fn as_seen_outside(folder: &Path, local: &Path, family: &str) -> PathBuf {
    let private = folder.strip_prefix(local).ok().map(|inside| {
        local
            .join("Packages")
            .join(family)
            .join("LocalCache")
            .join("Local")
            .join(inside)
    });
    match (private, newest(folder)) {
        // Where a folder was there before the package, Windows goes on using it.
        (Some(private), Some(file)) if private.join(&file).exists() => private,
        _ => folder.to_owned(),
    }
}

fn newest(folder: &Path) -> Option<std::ffi::OsString> {
    std::fs::read_dir(folder)
        .ok()?
        .flatten()
        .filter_map(|file| Some((file.metadata().ok()?.modified().ok()?, file.file_name())))
        .max()
        .map(|(_, name)| name)
}
