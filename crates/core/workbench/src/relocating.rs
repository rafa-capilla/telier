//! Moving a pane between the places of its workspace: the tiling, floating
//! over it, or a separate window, attached to the main one or not.

use crate::floating::FloatMode;
use crate::open::{OpenWorkspace, PaneKey, Workbench};
use crate::ports::WorkbenchPorts;
use crate::separate_windows::{SeparatePane, WindowTie};

/// Where in its workspace a pane is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PaneLocation {
    Tree,
    Floating,
    Window(WindowTie),
}

impl OpenWorkspace {
    pub fn location(&self, key: PaneKey) -> Option<PaneLocation> {
        if self.tiling.contains(key) {
            Some(PaneLocation::Tree)
        } else if self.floating(key).is_some() {
            Some(PaneLocation::Floating)
        } else {
            self.separate_windows
                .iter()
                .find(|separate| separate.key == key)
                .map(|separate| PaneLocation::Window(separate.tie))
        }
    }
}

impl Workbench {
    pub fn location(&self, key: PaneKey) -> Option<PaneLocation> {
        self.workspace_at(self.locate(key)?)?.location(key)
    }

    /// Moves a pane to `to` in its workspace: into the tiling as its last
    /// column, floating on top (not modal), or into a separate window,
    /// attached to the main one or not.
    /// In the main window, it gets the focus and its workspace comes to the
    /// front. Returns whether it moved.
    pub fn relocate(&mut self, key: PaneKey, to: PaneLocation, ports: &mut WorkbenchPorts<'_>) -> bool {
        let Some(place) = self.locate(key) else { return false };
        let workspace = self.workspace_at_mut(place);
        if workspace.location(key).is_none_or(|from| from == to) {
            return false;
        }
        if !workspace.remove_outside_tree(key) {
            workspace.tiling.remove(key);
        }
        match to {
            PaneLocation::Tree => workspace.tiling.insert_column(key, usize::MAX),
            PaneLocation::Floating => workspace.push_floating(key, FloatMode::Modeless),
            PaneLocation::Window(tie) => workspace.separate_windows.push(SeparatePane { key, tie }),
        }
        if matches!(to, PaneLocation::Window(_)) {
            if workspace.focus == Some(key) {
                let in_tree = workspace.tiling.leaves().first().copied();
                workspace.focus = workspace.floats.last().map(|float| float.key).or(in_tree);
            }
            return true;
        }
        workspace.focus = Some(key);
        self.bring_to_front(place, ports);
        true
    }
}
