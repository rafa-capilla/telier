//! One window per project or loose workspace: a lock file per name, held
//! while open, that says which window's socket has it.

use crate::paths::FileKind;
use std::path::{Path, PathBuf};
use workbench::names::check_file_name as check_name;

/// A window's claim on a project or a loose workspace: a lock on a file in
/// `$XDG_RUNTIME_DIR/telier-locks/`, with that window's socket in the file
/// next to it (Windows does not let others read a locked one), so that
/// opening it elsewhere goes to that window. The system lets go of the lock
/// when the process ends, however it ends.
#[derive(Debug)]
pub struct Claim(#[allow(dead_code)] std::fs::File);

/// Who has something open.
#[derive(Debug)]
pub enum Claimed {
    /// This window, now.
    Mine(Claim),
    /// Another window: its socket.
    Theirs(String),
}

fn locks_folder() -> PathBuf {
    system_folders::runtime_folder().join("telier-locks")
}

fn lock_file(folder: &Path, lock_name: &str) -> Result<std::fs::File, String> {
    std::fs::create_dir_all(folder).map_err(|error| error.to_string())?;
    let path = folder.join(format!("{lock_name}.lock").to_lowercase());
    std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(&path)
        .map_err(|error| format!("{}: {error}", path.display()))
}

fn claim_in(folder: &Path, kind: FileKind, name: &str, socket: &Path) -> Result<Claimed, String> {
    check_name(name)?;
    claim_lock(folder, &format!("{kind:?}-{name}"), socket)
}

fn claim_lock(folder: &Path, lock_name: &str, socket: &Path) -> Result<Claimed, String> {
    let file = lock_file(folder, lock_name)?;
    let holder = folder.join(format!("{lock_name}.holder").to_lowercase());
    match file.try_lock() {
        Ok(()) => {
            std::fs::write(&holder, socket.to_string_lossy().as_bytes()).map_err(|error| error.to_string())?;
            Ok(Claimed::Mine(Claim(file)))
        }
        Err(std::fs::TryLockError::WouldBlock) => {
            Ok(Claimed::Theirs(std::fs::read_to_string(&holder).map_err(|error| error.to_string())?))
        }
        Err(std::fs::TryLockError::Error(error)) => Err(error.to_string()),
    }
}

/// Claims `name` for the window of `socket`, unless another window has it.
pub fn claim(kind: FileKind, name: &str, socket: &Path) -> Result<Claimed, String> {
    claim_in(&locks_folder(), kind, name, socket)
}

/// Claims what a pane had open, by its identifier, for the window of
/// `socket`, unless another window has it.
pub fn claim_state(id: &str, socket: &Path) -> Result<Claimed, String> {
    check_name(id)?;
    claim_lock(&locks_folder(), &format!("pane-{id}"), socket)
}

fn holder_in(folder: &Path, kind: FileKind, name: &str) -> Option<String> {
    match claim_in(folder, kind, name, Path::new("")).ok()? {
        Claimed::Theirs(socket) => Some(socket),
        // Nobody had it: dropping the claim lets go again.
        Claimed::Mine(_) => None,
    }
}

/// The socket of the window that has `name` open, if one has.
pub fn holder(kind: FileKind, name: &str) -> Option<String> {
    holder_in(&locks_folder(), kind, name)
}

/// Claims `name` while its file is changed, unless a window has it open,
/// this one too.
pub(crate) fn claim_unopened(kind: FileKind, name: &str) -> Result<Claim, String> {
    claim_unopened_in(&locks_folder(), kind, name)
}

fn claim_unopened_in(locks: &Path, kind: FileKind, name: &str) -> Result<Claim, String> {
    match claim_in(locks, kind, name, Path::new(""))? {
        Claimed::Mine(claim) => Ok(claim),
        Claimed::Theirs(_) => Err(format!("'{name}' is open: close it first")),
    }
}

/// Deletes the file of `name`, unless a window has it open, this one too.
pub fn delete(kind: FileKind, name: &str) -> Result<(), String> {
    delete_in(&locks_folder(), kind, name, &kind.path(name)?)
}

fn delete_in(locks: &Path, kind: FileKind, name: &str, path: &Path) -> Result<(), String> {
    // Claimed until it is deleted, so that no window opens it meanwhile.
    let _claim = claim_unopened_in(locks, kind, name)?;
    std::fs::remove_file(path).map_err(|error| format!("cannot delete {}: {error}", path.display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_open_is_not_deleted() {
        let folder = std::env::temp_dir().join(format!("telier-test-delete-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let path = folder.join("p.toml");
        std::fs::write(&path, "").unwrap();
        let claim = claim_in(&folder, FileKind::Project, "p", Path::new("/run/a.sock")).unwrap();
        assert!(delete_in(&folder, FileKind::Project, "p", &path).is_err() && path.exists());
        drop(claim);
        delete_in(&folder, FileKind::Project, "p", &path).unwrap();
        assert!(!path.exists() && delete_in(&folder, FileKind::Project, "p", &path).is_err());
        assert_eq!(holder_in(&folder, FileKind::Project, "p"), None);
        let _ = std::fs::remove_dir_all(folder);
    }

    #[test]
    fn one_window_has_it() {
        let folder = std::env::temp_dir().join(format!("telier-test-locks-{}", std::process::id()));
        let first_claim = claim_in(&folder, FileKind::Project, "p", Path::new("/run/a.sock")).unwrap();
        assert!(matches!(first_claim, Claimed::Mine(_)));
        match claim_in(&folder, FileKind::Project, "p", Path::new("/run/b.sock")).unwrap() {
            Claimed::Theirs(socket) => assert_eq!(socket, "/run/a.sock"),
            Claimed::Mine(_) => panic!("taken twice"),
        }
        assert_eq!(holder_in(&folder, FileKind::Project, "p").as_deref(), Some("/run/a.sock"));
        // Another kind, another lock.
        assert!(matches!(claim_in(&folder, FileKind::Workspace, "p", Path::new("/x")).unwrap(), Claimed::Mine(_)));
        drop(first_claim);
        assert_eq!(holder_in(&folder, FileKind::Project, "p"), None);
        let _ = std::fs::remove_dir_all(folder);
    }
}
