//! Reading folders.

use files_core::listing::{Entry, EntryKind, Listing};
use std::ffi::OsString;
use std::path::Path;

/// What a folder has. Nothing in it is touched: that may hang ([`look`]).
pub fn list(folder: &Path) -> std::io::Result<Listing> {
    let mut entries = Vec::new();
    for entry in std::fs::read_dir(folder)? {
        let entry = entry?;
        // One that goes meanwhile, or whose kind cannot be known, is a file.
        let kind = match entry.file_type() {
            Ok(kind) if kind.is_dir() => EntryKind::Folder,
            Ok(kind) if kind.is_symlink() => EntryKind::Link,
            _ => EntryKind::File,
        };
        entries.push(Entry::new(entry.file_name(), kind));
    }
    Ok(Listing::new(entries))
}

/// What each of these entries is, by what it seems: where a link goes, and
/// whether a file starts with `#!`.
pub fn look(folder: &Path, entries: Vec<(OsString, EntryKind)>) -> Vec<(OsString, EntryKind)> {
    let kind = |path: &Path, seems: EntryKind| match seems {
        EntryKind::Link | EntryKind::LinkToFolder => match std::fs::metadata(path) {
            Ok(target) if target.is_dir() => EntryKind::LinkToFolder,
            _ => EntryKind::Link,
        },
        EntryKind::File | EntryKind::Script if is_script(path) => EntryKind::Script,
        EntryKind::File | EntryKind::Script => EntryKind::File,
        EntryKind::Folder => EntryKind::Folder,
    };
    entries.into_iter().map(|(name, seems)| (name.clone(), kind(&folder.join(&name), seems))).collect()
}

/// Whether it is a file, not a pipe or a device, which would make opening
/// it hang, and starts with `#!`.
fn is_script(path: &Path) -> bool {
    use std::io::Read;
    let is_file = std::fs::symlink_metadata(path).is_ok_and(|metadata| metadata.is_file());
    let mut start = [0; 2];
    let mut read = || std::fs::File::open(path)?.read_exact(&mut start);
    is_file && read().is_ok() && start == *b"#!"
}
