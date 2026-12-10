//! What projects, workspaces and templates hold, as they are saved: a
//! workspace is a tiling of panes, each with its kind and its name; a project
//! has a name, its root folders and its workspaces; a session is what a
//! window had open. Where and how they are stored is up to the adapters
//! (`workbench-files`).

use serde::{Deserialize, Serialize};
use std::path::PathBuf;

/// A pane as saved: its kind and its name.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PaneSpec {
    #[serde(rename = "type")]
    pub kind: String,
    pub name: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Split {
    Columns,
    Rows,
}

/// A pane as saved in a tiling: its kind and name, its sides as fractions
/// of the workspace (from 0 to 1 each way), the identifier of what it had
/// open if it had something, its width and height in pixels if pinned, and
/// whether it has the focus of its workspace.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SavedTile {
    #[serde(flatten)]
    pub pane: PaneSpec,
    pub left: f64,
    pub top: f64,
    pub right: f64,
    pub bottom: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub state: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pinned: Option<[u32; 2]>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub focused: bool,
}

/// Where the panes of a workspace go: each with its sides (`tiles`), as it
/// is saved; or, easier to write by hand, a pane, or a split with its
/// children and their relative sizes.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Layout {
    Pane {
        pane: PaneSpec,
    },
    Split {
        split: Split,
        /// One weight per child; missing ones count as 1.
        #[serde(default)]
        sizes: Vec<f64>,
        children: Vec<Layout>,
    },
    Tiles {
        tiles: Vec<SavedTile>,
        /// The holes, as `[left, top, right, bottom]`.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        holes: Vec<[f64; 4]>,
    },
}

impl Layout {
    /// The panes, in order.
    pub fn panes(&self) -> Vec<&PaneSpec> {
        match self {
            Layout::Pane { pane } => vec![pane],
            Layout::Split { children, .. } => children.iter().flat_map(Layout::panes).collect(),
            Layout::Tiles { tiles, .. } => tiles.iter().map(|tile| &tile.pane).collect(),
        }
    }

    /// The panes with their sides, a split laid out by its sizes.
    pub fn tiles(&self) -> Vec<SavedTile> {
        let mut tiles = Vec::new();
        self.collect_tiles([0.0, 0.0, 1.0, 1.0], &mut tiles);
        tiles
    }

    /// The holes, as `[left, top, right, bottom]`.
    pub fn holes(&self) -> &[[f64; 4]] {
        match self {
            Layout::Tiles { holes, .. } => holes,
            _ => &[],
        }
    }

    /// The tiles of this layout in `[left, top, right, bottom]`.
    fn collect_tiles(&self, [left, top, right, bottom]: [f64; 4], tiles: &mut Vec<SavedTile>) {
        match self {
            Layout::Pane { pane } => tiles.push(SavedTile {
                pane: pane.clone(),
                left,
                top,
                right,
                bottom,
                state: None,
                pinned: None,
                focused: false,
            }),
            Layout::Tiles { tiles: saved, .. } => tiles.extend(saved.iter().cloned()),
            Layout::Split { split, sizes, children } => {
                let weight = |index: usize| sizes.get(index).copied().filter(|weight| *weight > 0.0).unwrap_or(1.0);
                let total: f64 = (0..children.len()).map(weight).sum();
                let (start, end) = match split {
                    Split::Columns => (left, right),
                    Split::Rows => (top, bottom),
                };
                let mut so_far = 0.0;
                for (index, child) in children.iter().enumerate() {
                    // The ends exactly, so that they meet their neighbours.
                    let child_start = if index == 0 { start } else { start + (end - start) * so_far / total };
                    so_far += weight(index);
                    let child_end =
                        if index + 1 == children.len() { end } else { start + (end - start) * so_far / total };
                    let place = match split {
                        Split::Columns => [child_start, top, child_end, bottom],
                        Split::Rows => [left, child_start, right, child_end],
                    };
                    child.collect_tiles(place, tiles);
                }
            }
        }
    }
}

/// A workspace, or a workspace template.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Workspace {
    pub name: String,
    /// `None` for a workspace with no panes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub layout: Option<Layout>,
}

impl Workspace {
    /// The same, whichever pane had the focus.
    pub fn without_focus(mut self) -> Self {
        if let Some(Layout::Tiles { tiles, .. }) = &mut self.layout {
            tiles.iter_mut().for_each(|tile| tile.focused = false);
        }
        self
    }

    /// The same, with nothing open in its panes: a template.
    pub fn without_states(mut self) -> Self {
        if let Some(Layout::Tiles { tiles, .. }) = &mut self.layout {
            tiles.iter_mut().for_each(|tile| tile.state = None);
        }
        self
    }
}

/// A workspace of no project, with the folder its panes start in: without
/// one, the user's.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LooseWorkspace {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub folder: Option<PathBuf>,
    /// Named by the user: closing it keeps its file without asking.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub named: bool,
    #[serde(flatten)]
    pub workspace: Workspace,
}

impl From<Workspace> for LooseWorkspace {
    fn from(workspace: Workspace) -> Self {
        Self { folder: None, named: false, workspace }
    }
}

/// A project: a name, its root folders and its workspaces.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Project {
    pub name: String,
    #[serde(default)]
    pub roots: Vec<PathBuf>,
    /// The workspace in front, by name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub active: Option<String>,
    #[serde(default)]
    pub workspaces: Vec<Workspace>,
}

/// A project template: the workspace templates a new project starts with.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct ProjectTemplate {
    #[serde(default)]
    pub workspaces: Vec<String>,
}

/// The recent projects, the most recent first.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Recent {
    #[serde(default)]
    pub projects: Vec<String>,
}

/// What a window had open: its tabs, in order, and the one in front.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Session {
    #[serde(default)]
    pub current: usize,
    #[serde(default)]
    pub groups: Vec<SessionGroup>,
}

impl Session {
    /// The same, whichever panes had the focus.
    pub fn without_focus(mut self) -> Self {
        for saved in self.groups.iter_mut().flat_map(|group| &mut group.workspaces) {
            let workspace = saved.workspace.workspace.clone().without_focus();
            saved.workspace.workspace = workspace;
        }
        self
    }
}

/// A tab: a project, by name (its file has the rest), or the loose
/// workspaces, whole.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct SessionGroup {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub project: Option<String>,
    /// The workspace in front.
    #[serde(default)]
    pub active: usize,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub workspaces: Vec<SessionWorkspace>,
}

/// A loose workspace, and the name of its file if it has one.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SessionWorkspace {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub file: Option<String>,
    pub workspace: LooseWorkspace,
}

/// How many recent projects are kept.
const RECENT: usize = 20;

impl Recent {
    /// Puts `name` first.
    pub fn touch(&mut self, name: &str) {
        self.projects.retain(|project| project != name);
        self.projects.insert(0, name.to_string());
        self.projects.truncate(RECENT);
    }
}

/// The workspace a new one starts as: one terminal, named as any new
/// pane with no name given (`ter-1`).
pub fn single_terminal(name: &str) -> Workspace {
    Workspace {
        name: name.to_string(),
        layout: Some(Layout::Pane { pane: PaneSpec { kind: "terminal".into(), name: String::new() } }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recent_projects() {
        let mut recent = Recent::default();
        recent.touch("a");
        recent.touch("b");
        recent.touch("a");
        assert_eq!(recent.projects, ["a", "b"]);
        for number in 0..30 {
            recent.touch(&format!("p{number}"));
        }
        assert_eq!(recent.projects.len(), RECENT);
        assert_eq!(recent.projects[0], "p29");
    }
}
