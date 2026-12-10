//! Closing panes, workspaces, groups and the workshop.

use crate::commands::{Command, TabCommand};
use crate::open::{OpenWorkspace, PaneKey, Workbench, WorkspacePlace};
use crate::ports::{ClaimTarget, WorkbenchPorts};

/// What the program does after something closed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AfterClosing {
    /// Goes on, showing what is left, or the workshop if no tab is.
    GoOn,
    /// Ends: the workshop closed with nothing open, or could not open.
    Exit,
}

impl Workbench {
    /// Stops a pane's panel and forgets it, wherever it is.
    pub(crate) fn forget_pane(&mut self, key: PaneKey, ports: &mut WorkbenchPorts<'_>) -> bool {
        let Some(pane) = self.panes.remove(&key) else { return false };
        if let Some(id) = pane.state {
            ports.claims.release(&ClaimTarget::PaneState(id));
        }
        ports.panels.stop(key);
        true
    }

    /// Stops showing the workshop, if it is shown.
    pub fn close_workshop(&mut self, ports: &mut WorkbenchPorts<'_>) {
        if let Some(workshop) = self.workshop.take() {
            self.forget_pane(workshop, ports);
        }
    }

    /// Removes a pane: its space goes to its neighbours, and the focus to
    /// the one that took its place. A workspace left empty stays, to open
    /// other panes in; it goes with its close button.
    pub fn close_pane(&mut self, key: PaneKey, ports: &mut WorkbenchPorts<'_>) -> AfterClosing {
        let state = self.state_id(key).map(str::to_string);
        if !self.forget_pane(key, ports) {
            return AfterClosing::GoOn;
        }
        self.dropped_states.extend(state);
        if self.dialog.is_some_and(|dialog| dialog.key == key) {
            self.dialog = None;
            return AfterClosing::GoOn;
        }
        if self.workshop == Some(key) {
            self.workshop = None;
            return match self.groups.is_empty() {
                true => AfterClosing::Exit,
                false => AfterClosing::GoOn,
            };
        }
        if let Some(place) = self.locate(key) {
            let workspace = self.workspace_at_mut(place);
            if workspace.uncover(key) {
                return self.after_removal(ports);
            }
            let order = workspace.tiling.leaves();
            let position = order.iter().position(|&leaf| leaf == key).unwrap_or(0);
            if !workspace.remove_outside_tree(key) {
                workspace.tiling.remove(key);
            }
            if workspace.focus == Some(key) {
                // The floating pane on top, or the one that took its place.
                let left = workspace.tiling.leaves();
                let in_tree = left.get(position.min(left.len().saturating_sub(1))).copied();
                workspace.focus = workspace.floats.last().map(|float| float.key).or(in_tree);
            }
        }
        self.after_removal(ports)
    }

    /// Closes workspace `workspace_index` of group `group_index`, with all
    /// its panes. What its panes had open stays only if the workspace does,
    /// in its file.
    pub fn close_workspace(
        &mut self,
        group_index: usize,
        workspace_index: usize,
        ports: &mut WorkbenchPorts<'_>,
    ) -> AfterClosing {
        let Some(workspace) = self.workspace_at((group_index, workspace_index)) else { return AfterClosing::GoOn };
        let workspace = workspace.clone();
        self.drop_states_of(&workspace, workspace.file.is_some());
        for key in workspace.keys() {
            self.forget_pane(key, ports);
        }
        self.remove_workspace(group_index, workspace_index, ports);
        self.after_removal(ports)
    }

    /// Closes group `group_index` with all its panes. Its project stays in
    /// its file as it was last saved.
    pub fn close_group(&mut self, group_index: usize, ports: &mut WorkbenchPorts<'_>) -> AfterClosing {
        let Some(group) = self.groups.get(group_index) else { return AfterClosing::GoOn };
        let group = group.clone();
        for workspace in &group.workspaces {
            self.drop_states_of(workspace, !group.is_loose() || workspace.file.is_some());
        }
        let keys: Vec<PaneKey> = group.workspaces.iter().flat_map(OpenWorkspace::keys).collect();
        for key in keys {
            self.forget_pane(key, ports);
        }
        self.remove_group(group_index, ports);
        self.after_removal(ports)
    }

    /// After something went away: drops an empty group of loose workspaces
    /// and, with no group left, shows the workshop.
    fn after_removal(&mut self, ports: &mut WorkbenchPorts<'_>) -> AfterClosing {
        self.drop_empty_loose_group(ports);
        if self.groups.is_empty() && self.workshop.is_none() {
            if let Err(error) = self.open_workshop(&[], ports) {
                eprintln!("telier: {error}");
                return AfterClosing::Exit;
            }
        }
        AfterClosing::GoOn
    }

    /// The loose workspaces with a file and no name given by the user that
    /// `command` closes: their file is kept or dropped as the user says.
    pub fn unnamed_closed_by(&self, command: &Command) -> Vec<WorkspacePlace> {
        let closed: Vec<WorkspacePlace> = match command {
            Command::Tabs(TabCommand::CloseWorkspace(place)) => vec![*place],
            Command::Tabs(TabCommand::CloseGroup(group_index)) => self
                .groups
                .get(*group_index)
                .map(|group| (0..group.workspaces.len()).map(|index| (*group_index, index)).collect())
                .unwrap_or_default(),
            _ => Vec::new(),
        };
        let is_unnamed = |place: &WorkspacePlace| {
            self.groups[place.0].is_loose()
                && self.workspace_at(*place).is_some_and(|workspace| workspace.file.is_some() && !workspace.named)
        };
        closed.into_iter().filter(is_unnamed).collect()
    }

    /// Takes its file from the workspace at `place`, so that closing it
    /// drops it with what its panes had open: returns the file, to remove it.
    pub fn forget_file(&mut self, place: WorkspacePlace, ports: &mut WorkbenchPorts<'_>) -> Option<String> {
        let file = self.workspace_at_mut(place).file.take()?;
        ports.claims.release(&ClaimTarget::LooseWorkspace(file.clone()));
        Some(file)
    }

    pub(crate) fn drop_empty_loose_group(&mut self, ports: &mut WorkbenchPorts<'_>) {
        if let Some(empty) = self.groups.iter().position(|group| group.is_loose() && group.workspaces.is_empty()) {
            self.remove_group(empty, ports);
        }
    }

    pub(crate) fn remove_workspace(
        &mut self,
        group_index: usize,
        workspace_index: usize,
        ports: &mut WorkbenchPorts<'_>,
    ) {
        let group = &mut self.groups[group_index];
        let workspace = group.workspaces.remove(workspace_index);
        if let Some(file) = workspace.file {
            ports.claims.release(&ClaimTarget::LooseWorkspace(file));
        }
        if group.front > workspace_index || group.front >= group.workspaces.len() {
            group.front = group.front.saturating_sub(1);
        }
    }

    pub(crate) fn remove_group(&mut self, group_index: usize, ports: &mut WorkbenchPorts<'_>) {
        let group = self.groups.remove(group_index);
        if let Some(project) = group.project {
            ports.claims.release(&ClaimTarget::Project(project.name));
        }
        for file in group.workspaces.into_iter().filter_map(|workspace| workspace.file) {
            ports.claims.release(&ClaimTarget::LooseWorkspace(file));
        }
        if self.front_group > group_index || self.front_group >= self.groups.len() {
            self.front_group = self.front_group.saturating_sub(1);
        }
    }
}
