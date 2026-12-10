//! Panes in separate windows: they belong to the workspace they were
//! opened from, with their names and what is sent to them, but the host
//! shows them outside its window, whatever workspace is in front.

use crate::open::{PaneKey, Workbench};
use crate::opening::NewPane;
use crate::ports::WorkbenchPorts;

/// How a separate window goes with the main one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WindowTie {
    /// Belongs to the main window: where the system ties windows, it is
    /// minimized and restored with it and stays above it.
    Attached,
    /// On its own.
    Detached,
}

/// A pane in a separate window, and how the window goes with the main one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SeparatePane {
    pub key: PaneKey,
    pub tie: WindowTie,
}

impl Workbench {
    /// Opens a pane in a separate window, of the workspace in front; with
    /// none in front, of a new one. The focus of the workspace stays.
    pub fn open_separate(
        &mut self,
        pane: NewPane<'_>,
        tie: WindowTie,
        ports: &mut WorkbenchPorts<'_>,
    ) -> Result<PaneKey, String> {
        let taken = self.names_in_front();
        let key = self.launch_pane(pane, &taken, self.folder_in_front(), ports)?;
        self.front_workspace_or_new(ports).separate_windows.push(SeparatePane { key, tie });
        Ok(key)
    }

    /// Every pane in a separate window, of any workspace.
    pub fn separate_panes(&self) -> Vec<SeparatePane> {
        self.groups
            .iter()
            .flat_map(|group| &group.workspaces)
            .flat_map(|workspace| workspace.separate_windows.clone())
            .collect()
    }

    pub fn is_separate(&self, key: PaneKey) -> bool {
        self.separate_panes().iter().any(|separate| separate.key == key)
    }
}
