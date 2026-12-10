//! Where each kind of file lives, in the folders of `system_folders`, and
//! listing, loading and saving by name.

use crate::toml_files::{parse, to_toml, write_file};
use serde::Serialize;
use std::path::PathBuf;
use workbench::names::check_file_name as check_name;

/// The kinds of file, each in its folder.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FileKind {
    Project,
    Workspace,
    WorkspaceTemplate,
    ProjectTemplate,
}

impl FileKind {
    pub fn folder(self) -> Option<PathBuf> {
        Some(match self {
            FileKind::Project => system_folders::config_folder()?.join("projects"),
            FileKind::Workspace => system_folders::config_folder()?.join("workspaces"),
            FileKind::WorkspaceTemplate => system_folders::config_folder()?.join("templates/workspaces"),
            FileKind::ProjectTemplate => system_folders::config_folder()?.join("templates/projects"),
        })
    }

    pub fn path(self, name: &str) -> Result<PathBuf, String> {
        check_name(name)?;
        Ok(self.folder().ok_or("no home folder")?.join(format!("{name}.toml")))
    }

    /// The names of the files of this kind, sorted.
    pub fn list(self) -> Vec<String> {
        let Some(folder) = self.folder() else { return Vec::new() };
        let Ok(entries) = std::fs::read_dir(folder) else { return Vec::new() };
        let mut names: Vec<String> = entries
            .filter_map(|entry| {
                let path = entry.ok()?.path();
                if path.extension()? != "toml" {
                    return None;
                }
                Some(path.file_stem()?.to_string_lossy().into_owned())
            })
            .collect();
        names.sort();
        names
    }

    pub fn load<T: serde::de::DeserializeOwned>(self, name: &str) -> Result<T, String> {
        let path = self.path(name)?;
        let text =
            std::fs::read_to_string(&path).map_err(|error| format!("cannot read {}: {error}", path.display()))?;
        parse(&text).map_err(|error| format!("{}: {error}", path.display()))
    }

    pub fn exists(self, name: &str) -> bool {
        self.path(name).is_ok_and(|path| path.is_file())
    }

    pub fn save<T: Serialize>(self, name: &str, value: &T) -> Result<PathBuf, String> {
        self.write(name, &to_toml(value)?)
    }

    /// Writes `text` as the file of `name`.
    pub fn write(self, name: &str, text: &str) -> Result<PathBuf, String> {
        let path = self.path(name)?;
        write_file(&path, text)?;
        Ok(path)
    }
}

pub fn session_path() -> Option<PathBuf> {
    Some(system_folders::state_folder()?.join("session.toml"))
}

/// Where a session that could not be read is kept.
pub(crate) fn unreadable_session_path() -> Option<PathBuf> {
    Some(system_folders::state_folder()?.join("session.unreadable.toml"))
}

pub(crate) fn recent_path() -> Option<PathBuf> {
    Some(system_folders::state_folder()?.join("recent.toml"))
}

/// `~` at the start of a path is the home folder.
pub fn expand(path: &str) -> PathBuf {
    system_folders::expand_home(path)
}
