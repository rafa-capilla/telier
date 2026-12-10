//! Where telier keeps its files on this system, and the only crate that
//! knows: on Linux and macOS, the folders of the XDG Base Directory
//! Specification; on Windows, those of the application data of the user
//! (`%APPDATA%` and `%LOCALAPPDATA%`), unless an XDG variable says another.
//! Another system is another set of rules here, and nothing else changes.

use std::ffi::OsString;
use std::path::{Path, PathBuf};

/// The folder of the configuration: `$XDG_CONFIG_HOME/telier`, or
/// `~/.config/telier`.
pub fn config_folder() -> Option<PathBuf> {
    config_folder_in(&process_variable)
}

/// The folder of the state: `$XDG_STATE_HOME/telier`, or
/// `~/.local/state/telier`.
pub fn state_folder() -> Option<PathBuf> {
    state_folder_in(&process_variable)
}

/// The folder of what is installed for the user: `$XDG_DATA_HOME/telier`,
/// or `~/.local/share/telier`.
pub fn data_folder() -> Option<PathBuf> {
    telier_folder(&process_variable, "XDG_DATA_HOME", ".local/share")
}

/// The folder of what can be had again: `$XDG_CACHE_HOME/telier`, or
/// `~/.cache/telier`.
pub fn cache_folder() -> Option<PathBuf> {
    telier_folder(&process_variable, "XDG_CACHE_HOME", ".cache")
}

/// Where the files of this session go (sockets, locks, buffers):
/// `$XDG_RUNTIME_DIR`, or the temporary folder.
pub fn runtime_folder() -> PathBuf {
    runtime_folder_in(&process_variable)
}

/// Where the user keeps what they download: `XDG_DOWNLOAD_DIR` of
/// `user-dirs.dirs`, or `~/Downloads`.
pub fn downloads_folder() -> Option<PathBuf> {
    let file = config_folder()?.with_file_name("user-dirs.dirs");
    downloads_folder_in(&process_variable, &std::fs::read_to_string(file).unwrap_or_default())
}

fn downloads_folder_in(lookup: Lookup, user_folders: &str) -> Option<PathBuf> {
    let home = home_in(lookup);
    let line = user_folders.lines().find_map(|line| line.trim().strip_prefix("XDG_DOWNLOAD_DIR="));
    let value = line.map(|value| value.trim().trim_matches('"'));
    let folder = match value.map(|value| (value, value.strip_prefix("$HOME/"))) {
        Some((_, Some(rest))) => home.clone().map(|home| home.join(rest)),
        Some((value, None)) if value.starts_with('/') => Some(PathBuf::from(value)),
        _ => None,
    };
    // The home itself is how it is said that there is none.
    folder.filter(|folder| Some(folder) != home.as_ref()).or_else(|| home.map(|home| home.join("Downloads")))
}

/// Makes a folder, with those above it, that only the user can read, where
/// the system has that.
pub fn make_private_folder(folder: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(folder)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(folder, std::fs::Permissions::from_mode(0o700))?;
    }
    Ok(())
}

/// The whole path of what is at `path`, with its links followed, as programs
/// take it: Windows says it in a form (`\\?\C:\…`) that many do not.
pub fn whole_path(path: &Path) -> std::io::Result<PathBuf> {
    let whole = std::fs::canonicalize(path)?;
    if cfg!(windows) {
        if let Some(plain) = whole.to_str().and_then(without_verbatim) {
            return Ok(plain);
        }
    }
    Ok(whole)
}

/// A path that Windows says in its verbatim form, as it is usually written.
fn without_verbatim(path: &str) -> Option<PathBuf> {
    let rest = path.strip_prefix("\\\\?\\")?;
    if let Some(share) = rest.strip_prefix("UNC\\") {
        return Some(PathBuf::from(format!(r"\\{share}")));
    }
    (rest.as_bytes().get(1) == Some(&b':')).then(|| PathBuf::from(rest))
}

/// `~` at the start of a path is the home folder.
pub fn expand_home(path: &str) -> PathBuf {
    expand_home_in(&process_variable, path)
}

/// A variable of the environment, absent when empty.
type Lookup<'lookup> = &'lookup dyn Fn(&str) -> Option<OsString>;

fn process_variable(name: &str) -> Option<OsString> {
    std::env::var_os(name).filter(|value| !value.is_empty())
}

fn telier_folder(lookup: Lookup, variable: &str, fallback: &str) -> Option<PathBuf> {
    if let Some(base) = lookup(variable) {
        return Some(PathBuf::from(base).join("telier"));
    }
    if cfg!(windows) {
        return windows_folder(lookup, variable);
    }
    Some(home_in(lookup)?.join(fallback).join("telier"))
}

/// What `variable` would say on Windows, where everything of a program goes
/// in one folder: the configuration roams with the user and the rest stays.
fn windows_folder(lookup: Lookup, variable: &str) -> Option<PathBuf> {
    let (base, inside) = match variable {
        "XDG_CONFIG_HOME" => ("APPDATA", ""),
        "XDG_STATE_HOME" => ("LOCALAPPDATA", "state"),
        "XDG_DATA_HOME" => ("LOCALAPPDATA", "data"),
        _ => ("LOCALAPPDATA", "cache"),
    };
    let folder = PathBuf::from(lookup(base)?).join("telier");
    Some(if inside.is_empty() { folder } else { folder.join(inside) })
}

/// The home folder of the user.
fn home_in(lookup: Lookup) -> Option<PathBuf> {
    lookup(if cfg!(windows) { "USERPROFILE" } else { "HOME" }).map(PathBuf::from)
}

fn config_folder_in(lookup: Lookup) -> Option<PathBuf> {
    telier_folder(lookup, "XDG_CONFIG_HOME", ".config")
}

fn state_folder_in(lookup: Lookup) -> Option<PathBuf> {
    telier_folder(lookup, "XDG_STATE_HOME", ".local/state")
}

fn runtime_folder_in(lookup: Lookup) -> PathBuf {
    lookup("XDG_RUNTIME_DIR").map(PathBuf::from).unwrap_or_else(std::env::temp_dir)
}

fn expand_home_in(lookup: Lookup, path: &str) -> PathBuf {
    match (path.strip_prefix('~'), home_in(lookup)) {
        (Some(rest), Some(home)) => home.join(rest.trim_start_matches('/')),
        _ => PathBuf::from(path),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn environment(pairs: &'static [(&'static str, &'static str)]) -> impl Fn(&str) -> Option<OsString> {
        move |name| pairs.iter().find(|(key, _)| *key == name).map(|(_, value)| OsString::from(value))
    }

    #[cfg(not(windows))]
    #[test]
    fn xdg_variables_first_then_home() {
        let xdg = environment(&[
            ("XDG_CONFIG_HOME", "/xdg/config"),
            ("XDG_STATE_HOME", "/xdg/state"),
            ("HOME", "/home/user"),
        ]);
        assert_eq!(config_folder_in(&xdg), Some(PathBuf::from("/xdg/config/telier")));
        assert_eq!(state_folder_in(&xdg), Some(PathBuf::from("/xdg/state/telier")));
        let home = environment(&[("HOME", "/home/user")]);
        assert_eq!(config_folder_in(&home), Some(PathBuf::from("/home/user/.config/telier")));
        assert_eq!(state_folder_in(&home), Some(PathBuf::from("/home/user/.local/state/telier")));
        let nothing = environment(&[]);
        assert_eq!(config_folder_in(&nothing), None);
    }

    #[test]
    fn runtime_folder_or_temporary() {
        assert_eq!(
            runtime_folder_in(&environment(&[("XDG_RUNTIME_DIR", "/run/user/1000")])),
            PathBuf::from("/run/user/1000")
        );
        assert_eq!(runtime_folder_in(&environment(&[])), std::env::temp_dir());
    }

    #[cfg(not(windows))]
    #[test]
    fn where_downloads_go() {
        let home = environment(&[("HOME", "/home/user")]);
        let folder = |text: &str| downloads_folder_in(&home, text);
        let default = Some(PathBuf::from("/home/user/Downloads"));
        assert_eq!(folder(""), default);
        assert_eq!(folder("# a comment\nXDG_DOWNLOAD_DIR=\"$HOME/Descargas\"\n"), Some("/home/user/Descargas".into()));
        assert_eq!(folder("XDG_DOWNLOAD_DIR=\"/data/down\""), Some("/data/down".into()));
        assert_eq!(folder("XDG_DOWNLOAD_DIR=\"relative\""), default);
        assert_eq!(folder("XDG_DOWNLOAD_DIR=\"$HOME/\""), default);
        assert_eq!(downloads_folder_in(&environment(&[]), ""), None);
    }

    #[test]
    fn verbatim_paths_as_they_are_written() {
        assert_eq!(without_verbatim(r"\\?\C:\a b"), Some(PathBuf::from(r"C:\a b")));
        assert_eq!(without_verbatim(r"\\?\UNC\host\share"), Some(PathBuf::from(r"\\host\share")));
        assert_eq!(without_verbatim(r"\\?\Volume{1}"), None);
        assert_eq!(without_verbatim("/home/user"), None);
    }

    #[test]
    fn windows_has_its_own_folders() {
        let user = environment(&[("APPDATA", "roaming"), ("LOCALAPPDATA", "local")]);
        assert_eq!(windows_folder(&user, "XDG_CONFIG_HOME"), Some(PathBuf::from("roaming/telier")));
        assert_eq!(windows_folder(&user, "XDG_STATE_HOME"), Some(PathBuf::from("local/telier/state")));
        assert_eq!(windows_folder(&user, "XDG_CACHE_HOME"), Some(PathBuf::from("local/telier/cache")));
        assert_eq!(windows_folder(&environment(&[]), "XDG_STATE_HOME"), None);
    }

    #[cfg(not(windows))]
    #[test]
    fn home_is_expanded() {
        let home = environment(&[("HOME", "/home/user")]);
        assert_eq!(expand_home_in(&home, "~/projects"), PathBuf::from("/home/user/projects"));
        assert_eq!(expand_home_in(&home, "/elsewhere"), PathBuf::from("/elsewhere"));
        assert_eq!(expand_home_in(&environment(&[]), "~/projects"), PathBuf::from("~/projects"));
    }
}
