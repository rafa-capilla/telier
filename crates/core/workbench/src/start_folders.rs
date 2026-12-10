//! The folder each pane starts in: the first root of its project, or the
//! folder of its loose workspace.

use crate::open::{Workbench, WorkspacePlace};
use std::path::{Path, PathBuf};

/// The folders that loose workspaces get.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct StartFolders {
    /// The user's: for those that have no other.
    pub home: Option<PathBuf>,
    /// Where the window was launched: for the one it starts with a pane.
    pub launch: Option<PathBuf>,
}

impl Workbench {
    pub fn set_start_folders(&mut self, folders: StartFolders) {
        self.start_folders = folders;
    }

    /// The folder a new pane of the workspace at `place` starts in.
    pub(crate) fn folder_of(&self, place: WorkspacePlace) -> Option<PathBuf> {
        let group = self.groups.get(place.0)?;
        let of_workspace = || self.workspace_at(place)?.folder.as_deref();
        group.first_root().or_else(of_workspace).map(Path::to_path_buf)
    }

    /// The folder a new pane starts in, in front: without a workspace there,
    /// the one that it makes.
    pub(crate) fn folder_in_front(&self) -> Option<PathBuf> {
        match self.front_group() {
            Some(group) if !group.is_loose() || group.front_workspace().is_some() => {
                self.folder_of((self.front_group, group.front))
            }
            _ => self.start_folders.launch.clone(),
        }
    }
}
