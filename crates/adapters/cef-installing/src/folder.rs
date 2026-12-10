//! Where CEF is installed: a folder for each version, which is there whole or
//! is not.

use crate::release::{pinned, version_of, Version};
use std::fs::{File, TryLockError};
use std::path::{Path, PathBuf};
use std::time::Duration;

/// The library itself, as each system calls it.
pub const LIBRARY: &str = if cfg!(windows) { "libcef.dll" } else { "libcef.so" };
/// In the folder of one the engine does not start with.
const FAILED: &str = "telier-failed";
/// When it was last looked whether there is a newer one.
const LOOKED: &str = "looked";

/// One that the engine can run on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Installed {
    pub version: Version,
    pub folder: PathBuf,
    /// It was said in the environment (`TELIER_CEF`): it is not looked after
    /// here.
    pub is_given: bool,
}

/// Where they all are.
pub fn root() -> Option<PathBuf> {
    Some(system_folders::data_folder()?.join("cef"))
}

/// The one to run on, if there is.
pub fn usable() -> Option<Installed> {
    if let Some(folder) = std::env::var_os("TELIER_CEF").filter(|folder| !folder.is_empty()) {
        return Some(Installed { version: pinned().version, folder: PathBuf::from(folder), is_given: true });
    }
    newest_in(&root()?, &pinned().version)
}

/// The newest one that is not older than `oldest`, and starts.
fn newest_in(root: &Path, oldest: &Version) -> Option<Installed> {
    let all = installed_in(root).into_iter().filter(|installed| installed.version >= *oldest);
    all.filter(|installed| !installed.folder.join(FAILED).exists()).max_by(|one, other| one.version.cmp(&other.version))
}

fn installed_in(root: &Path) -> Vec<Installed> {
    let entries = std::fs::read_dir(root).into_iter().flatten().flatten();
    let all = entries.filter_map(|entry| {
        let version = version_of(entry.file_name().to_str()?)?;
        let folder = entry.path();
        folder.join(LIBRARY).is_file().then_some(Installed { version, folder, is_given: false })
    });
    all.collect()
}

/// The engine does not start with it. Returns whether there is another one to
/// try; if not, it is kept for the next time.
pub fn mark_failed(installed: &Installed) -> bool {
    let Some(root) = root().filter(|_| !installed.is_given) else { return false };
    let others = installed_in(&root).into_iter().filter(|other| other.version != installed.version);
    let has_other =
        others.filter(|other| other.version >= pinned().version).any(|other| !other.folder.join(FAILED).exists());
    has_other && std::fs::write(installed.folder.join(FAILED), "").is_ok()
}

pub fn has_failed(build: &str) -> bool {
    root().is_some_and(|root| root.join(build).join(FAILED).exists())
}

/// The engine runs with it: those before it are not needed any more.
pub fn forget_older(installed: &Installed) {
    let Some(root) = root().filter(|_| !installed.is_given) else { return };
    // Not while one is being put there.
    let Some(_lock) = lock() else { return };
    forget_older_in(&root, &installed.version);
}

fn forget_older_in(root: &Path, version: &Version) {
    for older in installed_in(root).into_iter().filter(|other| other.version < *version) {
        if let Err(error) = std::fs::remove_dir_all(&older.folder) {
            eprintln!("telier-web: cannot remove an older CEF: {error}");
        }
    }
}

/// Whoever has it is the one that installs.
pub struct Lock(#[allow(dead_code)] File);

/// Nothing if another one has it.
pub fn lock() -> Option<Lock> {
    let root = root()?;
    std::fs::create_dir_all(&root).ok()?;
    let file = File::create(root.join("lock")).ok()?;
    match file.try_lock() {
        Ok(()) => Some(Lock(file)),
        Err(TryLockError::WouldBlock | TryLockError::Error(_)) => None,
    }
}

pub fn is_time_to_look(between: Duration) -> bool {
    let looked = root().and_then(|root| std::fs::metadata(root.join(LOOKED)).ok()?.modified().ok());
    // In the future, the clock changed.
    looked.is_none_or(|looked| looked.elapsed().map_or(true, |elapsed| elapsed >= between))
}

pub fn looked() {
    if let Some(root) = root() {
        let _ = std::fs::write(root.join(LOOKED), "");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn root_with(name: &str, builds: &[&str]) -> PathBuf {
        let root = std::env::temp_dir().join(format!("telier-test-cef-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        for build in builds {
            std::fs::create_dir_all(root.join(build)).unwrap();
            std::fs::write(root.join(build).join(LIBRARY), "").unwrap();
        }
        root
    }

    #[test]
    fn the_newest_that_starts() {
        let root = root_with("newest", &["158.0.6+a", "158.0.10+b", "157.0.1+c"]);
        std::fs::create_dir_all(root.join("160.0.1+d")).unwrap();
        std::fs::create_dir_all(root.join("download.1")).unwrap();
        let newest = |oldest: [u64; 3]| newest_in(&root, &oldest.to_vec()).map(|installed| installed.version);
        assert_eq!(newest([158, 0, 6]), Some(vec![158, 0, 10]));
        std::fs::write(root.join("158.0.10+b").join(FAILED), "").unwrap();
        assert_eq!(newest([158, 0, 6]), Some(vec![158, 0, 6]));
        assert_eq!(newest([158, 0, 7]), None);
        assert_eq!(newest_in(Path::new("/nowhere/at/all"), &vec![1, 0, 0]), None);
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn only_the_older_ones_go() {
        let root = root_with("older", &["158.0.6+a", "158.0.10+b", "159.0.1+c"]);
        forget_older_in(&root, &vec![158, 0, 10]);
        let mut left: Vec<_> = installed_in(&root).into_iter().map(|installed| installed.version).collect();
        left.sort();
        assert_eq!(left, [vec![158, 0, 10], vec![159, 0, 1]]);
        std::fs::remove_dir_all(root).unwrap();
    }
}
