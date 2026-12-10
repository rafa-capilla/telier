//! What is open, as it is saved: each project and loose workspace with a
//! file, and the session, to open it all again next time.

use crate::open::{OpenWorkspace, PaneKey, Workbench, WorkspaceGroup};
use crate::saved::{
    Layout, LooseWorkspace, PaneSpec, Project, SavedTile, Session, SessionGroup, SessionWorkspace, Workspace,
};
use crate::tiling::Bounds;

/// Something to keep in its file.
#[derive(Debug, Clone, PartialEq)]
pub enum ToSave {
    Project(Project),
    /// A loose workspace and the name of its file.
    LooseWorkspace(String, LooseWorkspace),
}

/// A pane's share of its workspace, from 0 to 1 each way.
#[derive(Debug, Clone, PartialEq)]
pub struct PaneShare {
    pub key: PaneKey,
    pub workspace: String,
    pub width: f64,
    pub height: f64,
}

impl Workbench {
    /// The layout of `workspace`: each pane with its sides, a covered one
    /// in the place of what covers it. The sides are rounded, which keeps
    /// equal ones equal.
    fn layout_of(&self, workspace: &OpenWorkspace) -> Option<Layout> {
        let rounded = |place: f64| (place * 1e6).round() / 1e6;
        let tiles: Vec<SavedTile> = workspace
            .tiling
            .tiles()
            .iter()
            .filter_map(|tile| {
                let identity = self.panes.get(&workspace.bottom_of(tile.leaf?))?;
                let Bounds { left, top, right, bottom } = tile.bounds;
                Some(SavedTile {
                    pane: PaneSpec { kind: identity.kind.clone(), name: identity.name.clone() },
                    left: rounded(left),
                    top: rounded(top),
                    right: rounded(right),
                    bottom: rounded(bottom),
                    state: identity.state.clone(),
                    pinned: tile.pinned.map(|(width, height)| [width, height]),
                    focused: workspace.focus.is_some() && workspace.focus == tile.leaf,
                })
            })
            .collect();
        let holes = workspace
            .tiling
            .holes()
            .into_iter()
            .map(|Bounds { left, top, right, bottom }| [left, top, right, bottom].map(rounded))
            .collect();
        (!tiles.is_empty()).then_some(Layout::Tiles { tiles, holes })
    }

    /// A workspace as saved: its panes' kinds and names, and their sizes.
    pub fn saved_workspace(&self, workspace: &OpenWorkspace) -> Workspace {
        let layout = self.layout_of(workspace);
        Workspace { name: workspace.name.clone(), layout }
    }

    /// A loose workspace as saved, with its folder.
    fn saved_loose(&self, workspace: &OpenWorkspace) -> LooseWorkspace {
        LooseWorkspace {
            folder: workspace.folder.clone(),
            named: workspace.named,
            workspace: self.saved_workspace(workspace),
        }
    }

    /// A project as it is now: its workspaces and the one in front.
    pub fn live_project(&self, group: &WorkspaceGroup) -> Option<Project> {
        let project = group.project.as_ref()?;
        Some(Project {
            active: group.front_workspace().map(|workspace| workspace.name.clone()),
            workspaces: group.workspaces.iter().map(|workspace| self.saved_workspace(workspace)).collect(),
            ..project.clone()
        })
    }

    /// What should be in its file now: each project open, and each loose
    /// workspace that has a file.
    pub fn to_save(&self) -> Vec<ToSave> {
        let mut to_save = Vec::new();
        for group in &self.groups {
            if let Some(project) = self.live_project(group) {
                to_save.push(ToSave::Project(project));
                continue;
            }
            for workspace in &group.workspaces {
                if let Some(file) = &workspace.file {
                    to_save.push(ToSave::LooseWorkspace(file.clone(), self.saved_loose(workspace)));
                }
            }
        }
        to_save
    }

    /// What is open, to open it again next time: the projects by name, and
    /// the loose workspaces whole, since most have no file.
    pub fn session(&self) -> Session {
        let groups = self
            .groups
            .iter()
            .map(|group| SessionGroup {
                project: group.project.as_ref().map(|project| project.name.clone()),
                active: group.front,
                workspaces: match group.project {
                    Some(_) => Vec::new(),
                    None => group
                        .workspaces
                        .iter()
                        .map(|workspace| SessionWorkspace {
                            file: workspace.file.clone(),
                            workspace: self.saved_loose(workspace),
                        })
                        .collect(),
                },
            })
            .collect();
        Session { current: self.front_group, groups }
    }

    /// Every pane in a workspace, group by group and workspace by workspace,
    /// each in reading order, with its share of its workspace.
    pub fn pane_shares(&self) -> Vec<PaneShare> {
        self.groups
            .iter()
            .flat_map(|group| &group.workspaces)
            .flat_map(|workspace| {
                let floating = workspace.floats.iter().map(|float| (float.key, float.frame.width, float.frame.height));
                let separate_windows = workspace.separate_windows.iter().map(|separate| (separate.key, 1.0, 1.0));
                workspace
                    .tiling
                    .shares()
                    .into_iter()
                    .chain(floating)
                    .chain(separate_windows)
                    .map(|(key, width, height)| PaneShare { key, workspace: workspace.name.clone(), width, height })
            })
            .collect()
    }
}
