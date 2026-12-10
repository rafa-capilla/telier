//! What a window has open: groups (each project open, and the loose
//! workspaces together), each with its workspaces, each with a tiling of
//! panes; and, instead of them, the workshop, to choose what to open.

use crate::floating::FloatingPane;
use crate::names::free_name;
use crate::saved::Project;
use crate::separate_windows::SeparatePane;
use crate::tiling::Tiling;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// A pane, by a number that never changes while it is open.
pub type PaneKey = u32;

/// What the workbench knows of a pane.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PaneIdentity {
    pub name: String,
    pub kind: String,
    /// The identifier of what it had open ([`crate::pane_states`]).
    pub state: Option<String>,
}

/// The kind of the workshop's panel.
pub const WORKSHOP_KIND: &str = "workshop";

/// A workspace: its panes and where they go, and the one with the focus.
#[derive(Debug, Clone, PartialEq)]
pub struct OpenWorkspace {
    pub name: String,
    pub tiling: Tiling<PaneKey>,
    pub focus: Option<PaneKey>,
    /// Over the tiling, from the bottom up.
    pub floats: Vec<FloatingPane>,
    /// Shown each in a separate window, whatever workspace is in front.
    pub separate_windows: Vec<SeparatePane>,
    /// Panes covered by another, as `(over, under)`: the one under is
    /// hidden and takes back the place of the one over when it closes.
    pub covered: Vec<(PaneKey, PaneKey)>,
    /// The file of a loose workspace, where it is saved as it changes.
    pub file: Option<String>,
    /// The folder of a loose workspace, where its panes start.
    pub folder: Option<PathBuf>,
    /// Named by the user, or else by telier with a number.
    pub named: bool,
}

impl OpenWorkspace {
    pub fn new(name: &str, tiling: Tiling<PaneKey>) -> Self {
        let focus = tiling.leaves().first().copied();
        Self {
            name: name.to_string(),
            tiling,
            focus,
            floats: Vec::new(),
            separate_windows: Vec::new(),
            covered: Vec::new(),
            file: None,
            folder: None,
            named: false,
        }
    }
}

/// A tab of the top bar: a project and its workspaces, or, without a
/// project, the loose workspaces.
#[derive(Debug, Clone, PartialEq)]
pub struct WorkspaceGroup {
    /// The project as it was opened, without its workspaces.
    pub project: Option<Project>,
    pub workspaces: Vec<OpenWorkspace>,
    /// The workspace in front.
    pub front: usize,
}

/// The label of the group of loose workspaces.
pub const NO_PROJECT: &str = "no project";

impl WorkspaceGroup {
    pub fn label(&self) -> &str {
        self.project.as_ref().map_or(NO_PROJECT, |project| project.name.as_str())
    }

    /// The folder the panes of its project start in.
    pub fn first_root(&self) -> Option<&Path> {
        self.project.as_ref()?.roots.first().map(PathBuf::as_path)
    }

    pub fn is_loose(&self) -> bool {
        self.project.is_none()
    }

    pub fn front_workspace(&self) -> Option<&OpenWorkspace> {
        self.workspaces.get(self.front)
    }

    /// `name`, or `name 2`, `name 3`… if a workspace of this group has it.
    pub fn free_workspace_name(&self, name: &str) -> String {
        free_name(name, |candidate| self.workspaces.iter().any(|workspace| workspace.name == candidate))
    }
}

/// Where a pane is: its group and its workspace in it.
pub type WorkspacePlace = (usize, usize);

/// Everything a window has open.
#[derive(Debug, Default)]
pub struct Workbench {
    pub(crate) groups: Vec<WorkspaceGroup>,
    /// The group in front.
    pub(crate) front_group: usize,
    /// The workshop's pane, while it is shown: it takes the place of the
    /// workspaces, in no workspace.
    pub(crate) workshop: Option<PaneKey>,
    pub(crate) dialog: Option<crate::dialog::Dialog>,
    /// Every pane of every workspace, the workshop's and the dialog's.
    pub(crate) panes: BTreeMap<PaneKey, PaneIdentity>,
    pub(crate) last_key: PaneKey,
    pub(crate) start_folders: crate::start_folders::StartFolders,
    /// The states of the panes closed for good, to remove.
    pub(crate) dropped_states: Vec<String>,
    /// Whether a pane was opened without its state, which another has.
    pub(crate) refused_states: bool,
}

impl Workbench {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn groups(&self) -> &[WorkspaceGroup] {
        &self.groups
    }

    pub fn front_group_index(&self) -> usize {
        self.front_group
    }

    pub fn front_group(&self) -> Option<&WorkspaceGroup> {
        self.groups.get(self.front_group)
    }

    pub(crate) fn front_group_mut(&mut self) -> Option<&mut WorkspaceGroup> {
        self.groups.get_mut(self.front_group)
    }

    pub fn front_workspace(&self) -> Option<&OpenWorkspace> {
        self.front_group()?.front_workspace()
    }

    pub(crate) fn front_workspace_mut(&mut self) -> Option<&mut OpenWorkspace> {
        let group = self.front_group_mut()?;
        group.workspaces.get_mut(group.front)
    }

    pub fn workspace_at(&self, (group, workspace): WorkspacePlace) -> Option<&OpenWorkspace> {
        self.groups.get(group)?.workspaces.get(workspace)
    }

    pub(crate) fn workspace_at_mut(&mut self, (group, workspace): WorkspacePlace) -> &mut OpenWorkspace {
        &mut self.groups[group].workspaces[workspace]
    }

    /// The workshop's pane, while it is shown.
    pub fn workshop(&self) -> Option<PaneKey> {
        self.workshop
    }

    /// The pane with the focus: the dialog, while it is open; the
    /// workshop's; or the focused one of the workspace in front.
    pub fn focused(&self) -> Option<PaneKey> {
        if let Some(dialog) = self.dialog {
            return Some(dialog.key);
        }
        match self.workshop {
            Some(workshop) => Some(workshop),
            None => self.front_workspace()?.focus,
        }
    }

    pub fn pane(&self, key: PaneKey) -> Option<&PaneIdentity> {
        self.panes.get(&key)
    }

    pub fn panes(&self) -> impl Iterator<Item = (PaneKey, &PaneIdentity)> {
        self.panes.iter().map(|(key, identity)| (*key, identity))
    }

    pub fn has_panes(&self) -> bool {
        !self.panes.is_empty()
    }

    /// The group and workspace that hold a pane.
    pub fn locate(&self, key: PaneKey) -> Option<WorkspacePlace> {
        self.groups.iter().enumerate().find_map(|(group_index, group)| {
            group.workspaces.iter().position(|workspace| workspace.contains(key)).map(|found| (group_index, found))
        })
    }

    /// Keeps the pane `key`, in whatever workspace it is tiled, at least
    /// `pixels` wide (see [`Tiling::set_least_width`]).
    pub fn set_least_width(&mut self, key: PaneKey, pixels: u32) {
        if let Some(place) = self.locate(key) {
            self.workspace_at_mut(place).tiling.set_least_width(key, pixels);
        }
    }

    /// Where the loose workspace of `file` is open in this window.
    pub fn find_loose_file(&self, file: &str) -> Option<WorkspacePlace> {
        self.groups.iter().enumerate().find_map(|(group_index, group)| {
            group
                .workspaces
                .iter()
                .position(|workspace| workspace.file.as_deref() == Some(file))
                .map(|found| (group_index, found))
        })
    }

    pub fn find_project(&self, name: &str) -> Option<usize> {
        self.groups.iter().position(|group| group.project.as_ref().is_some_and(|project| project.name == name))
    }

    /// The group a workspace opened from outside goes to: the one in
    /// front, unless the workshop is shown or there is none, and then the
    /// loose workspaces'.
    pub fn group_for_a_workspace(&mut self) -> usize {
        match (self.workshop, self.front_group()) {
            (None, Some(_)) => self.front_group,
            _ => self.loose_group(),
        }
    }

    /// The group of the loose workspaces, made if there is none.
    pub fn loose_group(&mut self) -> usize {
        if let Some(found) = self.groups.iter().position(WorkspaceGroup::is_loose) {
            return found;
        }
        self.groups.push(WorkspaceGroup { project: None, workspaces: Vec::new(), front: 0 });
        self.groups.len() - 1
    }
}
