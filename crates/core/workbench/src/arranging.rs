//! Moving around: what is in front, the focus, moving panes, reordering
//! tabs and renaming workspaces.

use crate::geometry::Edge;
use crate::names::check_file_name;
use crate::open::{PaneKey, Workbench, WorkspacePlace};
use crate::ports::{ClaimOutcome, ClaimTarget, WorkbenchPorts};
use crate::tiling::{Bounds, DividerHandle, LayoutArea};

/// How a pane arrives at another (see [`crate::tiling::Arrival`]).
pub type Arrival = crate::tiling::Arrival<PaneKey>;

/// Where a pane arrives: a pane or a hole (see [`crate::tiling::Target`]).
pub type Target = crate::tiling::Target<PaneKey>;

/// Where a saved workspace went.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SavedIn {
    /// With its project, in the project's file.
    Project(String),
    /// Loose, in its own file, where it keeps being saved.
    LooseWorkspace(String),
}

impl Workbench {
    /// Brings workspace `index` of the group in front to the front, instead
    /// of the workshop if it is shown. Returns whether anything changed.
    pub fn switch_workspace(&mut self, index: usize, ports: &mut WorkbenchPorts<'_>) -> bool {
        let Some(group) = self.front_group() else { return false };
        if index >= group.workspaces.len() || (index == group.front && self.workshop.is_none()) {
            return false;
        }
        self.close_workshop(ports);
        if let Some(group) = self.front_group_mut() {
            group.front = index;
        }
        true
    }

    /// Brings group `index` to the front, instead of the workshop if it is
    /// shown. Returns whether anything changed.
    pub fn switch_group(&mut self, index: usize, ports: &mut WorkbenchPorts<'_>) -> bool {
        if index >= self.groups.len() || (index == self.front_group && self.workshop.is_none()) {
            return false;
        }
        self.close_workshop(ports);
        self.front_group = index;
        true
    }

    /// Brings workspace `workspace_index` of group `group_index` to the
    /// front, with its group.
    pub fn bring_to_front(&mut self, (group_index, workspace_index): WorkspacePlace, ports: &mut WorkbenchPorts<'_>) {
        if let Some(group) = self.groups.get_mut(group_index).filter(|_| group_index != self.front_group) {
            group.front = workspace_index.min(group.workspaces.len().saturating_sub(1));
        }
        self.switch_group(group_index, ports);
        self.switch_workspace(workspace_index, ports);
    }

    /// Gives the focus to a pane of the workspace in front, unless the
    /// dialog keeps it. Returns whether it changed.
    pub fn set_focus(&mut self, key: PaneKey) -> bool {
        if self.dialog.is_some() || self.focused() == Some(key) {
            return false;
        }
        match self.front_workspace_mut() {
            Some(workspace) if workspace.reachable(key) => {
                workspace.raise(key);
                workspace.focus = Some(key);
                true
            }
            _ => false,
        }
    }

    /// Goes from the hole `hole`, or else from the focused pane, to the pane
    /// or hole that touches it on `edge`, in the tiling laid out in `room`;
    /// a pane gets the focus. Returns where it went, if anywhere.
    pub fn focus_towards(&mut self, hole: Option<Bounds>, edge: Edge, room: LayoutArea) -> Option<Target> {
        let from = match hole {
            Some(hole) => Target::Hole(hole),
            None => Target::Pane(self.navigable_pane()?),
        };
        self.navigable_pane()?;
        let found = self.front_workspace()?.tiling.neighbour(from, edge, room)?;
        if let Target::Pane(key) = found {
            self.set_focus(key);
        }
        Some(found)
    }

    /// The pane the keyboard moves from in the tiling: the focused one, if
    /// it is there and nothing blocks it.
    pub fn navigable_pane(&self) -> Option<PaneKey> {
        let workspace = self
            .front_workspace()
            .filter(|workspace| self.workshop.is_none() && self.dialog.is_none() && !workspace.has_modal())?;
        workspace.focus.filter(|&focus| workspace.tiling.contains(focus))
    }

    /// Gives the focus to the first pane of the tiling, if a floating one
    /// has it and is not modal. Returns whether the focus is in the tiling.
    pub fn focus_tiling(&mut self) -> bool {
        if self.navigable_pane().is_none() {
            let first = self.front_workspace().and_then(|workspace| workspace.tiling.leaves().first().copied());
            if let Some(key) = first.filter(|_| self.workshop.is_none()) {
                self.set_focus(key);
            }
        }
        self.navigable_pane().is_some()
    }

    /// Gives the focus to the next pane of the workspace in front, in
    /// reading order, or to the previous one; round at the ends.
    pub fn focus_next(&mut self, backwards: bool) -> bool {
        let order: Vec<PaneKey> = match self.front_workspace() {
            Some(workspace) => workspace.keys().into_iter().filter(|&key| workspace.reachable(key)).collect(),
            None => Vec::new(),
        };
        let count = order.len();
        if count == 0 || self.workshop.is_some() {
            return false;
        }
        let position = self.focused().and_then(|focused| order.iter().position(|&key| key == focused)).unwrap_or(0);
        let next = match backwards {
            true => (position + count - 1) % count,
            false => (position + 1) % count,
        };
        self.set_focus(order[next])
    }

    /// Moves a pane to another, as `arrival` says, in the workspace of the
    /// target, which may be another one.
    pub fn move_pane(
        &mut self,
        key: PaneKey,
        target: Target,
        arrival: Arrival,
        ports: &mut WorkbenchPorts<'_>,
    ) -> Result<(), String> {
        let Some(from) = self.locate(key) else { return Err("the pane is in no workspace".into()) };
        // A hole is in the workspace of the pane, the one in front.
        let to = match target {
            Target::Pane(other) => {
                if key == other {
                    return Ok(());
                }
                if self.is_floating(other) {
                    return Err("a floating pane has no side to put a pane on".into());
                }
                if self.is_separate(other) {
                    return Err("a pane in a separate window has no side to put a pane on".into());
                }
                self.locate(other).ok_or("the pane is in no workspace")?
            }
            Target::Hole(_) => from,
        };
        if self.workspace_at_mut(from).remove_outside_tree(key) {
            // Docked into the tiling, at the target.
            let workspace = self.workspace_at_mut(to);
            if !workspace.tiling.insert_at(key, target, arrival) {
                workspace.tiling.insert_column(key, usize::MAX);
            }
            workspace.focus = Some(key);
            return Ok(());
        }
        match (arrival, target) {
            (Arrival::Swap, Target::Pane(other)) if from != to => {
                // Across workspaces: each takes the other's place.
                self.workspace_at_mut(from).tiling.swap(key, other);
                self.workspace_at_mut(to).tiling.swap(other, key);
                for (place, moved, stays) in [(from, key, other), (to, other, key)] {
                    let workspace = self.workspace_at_mut(place);
                    if workspace.focus == Some(moved) {
                        workspace.focus = Some(stays);
                    }
                }
            }
            _ if from == to => {
                let workspace = self.workspace_at_mut(to);
                if !workspace.tiling.move_to(key, target, arrival) {
                    return Err("the pane does not fit there".into());
                }
                if arrival != Arrival::Swap {
                    workspace.focus = Some(key);
                }
            }
            _ => {
                let mut destination =
                    self.workspace_at(to).map(|workspace| workspace.tiling.clone()).unwrap_or_default();
                if !destination.insert_at(key, target, arrival) {
                    return Err("the pane does not fit there".into());
                }
                let source = self.workspace_at_mut(from);
                source.tiling.remove(key);
                if source.focus == Some(key) {
                    source.focus = source.tiling.leaves().first().copied();
                }
                let workspace = self.workspace_at_mut(to);
                workspace.tiling = destination;
                workspace.focus = Some(key);
            }
        }
        self.rename_if_taken(key);
        self.drop_empty_loose_group(ports);
        Ok(())
    }

    /// Moves a pane to the end of the workspace at `to`.
    pub fn move_to_workspace(&mut self, key: PaneKey, to: WorkspacePlace, ports: &mut WorkbenchPorts<'_>) {
        let Some(from) = self.locate(key) else { return };
        let Some(destination) = self.workspace_at(to) else { return };
        if from == to {
            return;
        }
        match destination.tiling.leaves().last().copied() {
            Some(last) => {
                let _ = self.move_pane(key, Target::Pane(last), Arrival::Beside(Edge::Right), ports);
            }
            None => {
                let source = self.workspace_at_mut(from);
                if !source.remove_outside_tree(key) {
                    source.tiling.remove(key);
                }
                self.workspace_at_mut(to).tiling.insert_column(key, usize::MAX);
                self.rename_if_taken(key);
            }
        }
    }

    /// Moves a divider of the workspace in front, laid out in `room`, to
    /// `position`, keeping both sides at least its minimum (see
    /// [`crate::tiling::Tiling::drag`]).
    pub fn drag_divider(&mut self, handle: &DividerHandle, room: LayoutArea, position: f64, snap_below: f64) {
        if let Some(workspace) = self.front_workspace_mut() {
            workspace.tiling.drag(handle, room, position, snap_below);
        }
    }

    /// Pins pane `key` of the workspace in front, laid out in `room`, at the
    /// width and height it has, or unpins it, without moving anything.
    /// Returns whether it changed.
    pub fn toggle_pinned(&mut self, key: PaneKey, room: LayoutArea) -> bool {
        self.front_workspace_mut().is_some_and(|workspace| workspace.tiling.toggle_pinned(key, room))
    }

    /// The panes on the side `edge` of a hole of the workspace in front,
    /// laid out in `room`, grow over it. Returns whether they did.
    pub fn fill_hole(&mut self, hole: crate::tiling::Bounds, edge: Edge, room: LayoutArea) -> bool {
        self.front_workspace_mut().is_some_and(|workspace| workspace.tiling.fill_hole_from(hole, edge, room))
    }

    /// Makes the panes of the row or column of a divider of the workspace in
    /// front, laid out in `room`, as long as each other along its axis.
    pub fn equalize_divider(&mut self, handle: &DividerHandle, room: LayoutArea) {
        if let Some(workspace) = self.front_workspace_mut() {
            workspace.tiling.equalize(handle, room);
        }
    }

    /// Moves group `from` to position `to`, in front.
    pub fn reorder_group(&mut self, from: usize, to: usize) {
        if from < self.groups.len() && to < self.groups.len() {
            let group = self.groups.remove(from);
            self.groups.insert(to, group);
            self.front_group = to;
        }
    }

    /// Moves workspace `from` of group `group_index` to position `to`, in
    /// front.
    pub fn reorder_workspace(&mut self, group_index: usize, from: usize, to: usize) {
        let Some(group) = self.groups.get_mut(group_index) else { return };
        if from < group.workspaces.len() && to < group.workspaces.len() {
            let workspace = group.workspaces.remove(from);
            group.workspaces.insert(to, workspace);
            group.front = to;
        }
    }

    /// Whether `name` is taken by another workspace of the group of `place`.
    fn workspace_name_is_taken(&self, (group_index, workspace_index): WorkspacePlace, name: &str) -> bool {
        self.groups[group_index]
            .workspaces
            .iter()
            .enumerate()
            .any(|(index, workspace)| index != workspace_index && workspace.name == name)
    }

    /// Renames the workspace in front. A loose one with a file takes its
    /// file along: returns the old file, to remove it.
    pub fn rename_front_workspace(
        &mut self,
        name: &str,
        ports: &mut WorkbenchPorts<'_>,
    ) -> Result<Option<String>, String> {
        let group_index = self.front_group;
        let Some(group) = self.front_group() else { return Err("no workspace".into()) };
        let place = (group_index, group.front);
        let in_project = !group.is_loose();
        let has_file = group.front_workspace().is_some_and(|workspace| workspace.file.is_some());
        if group.front_workspace().is_some_and(|workspace| workspace.name == name) {
            return Ok(None);
        }
        check_file_name(name)?;
        if self.workspace_name_is_taken(place, name) {
            return Err(format!("there is already a workspace '{name}'"));
        }
        // A loose workspace's file goes with its name: it must be free.
        let moves_file = has_file && !in_project;
        if moves_file {
            if ports.claims.is_saved_workspace(name) {
                return Err(format!("there is already a workspace or a template '{name}' saved, out of the projects"));
            }
            if let ClaimOutcome::HeldBy(_) = ports.claims.claim(&ClaimTarget::LooseWorkspace(name.to_string()))? {
                return Err(format!("workspace '{name}' is open in another window"));
            }
        }
        let workspace = self.workspace_at_mut(place);
        workspace.name = name.to_string();
        workspace.named = true;
        if !moves_file {
            return Ok(None);
        }
        let old_file = workspace.file.replace(name.to_string());
        if let Some(old) = &old_file {
            ports.claims.release(&ClaimTarget::LooseWorkspace(old.clone()));
        }
        Ok(old_file)
    }

    /// Saves the workspace at `place`, renamed `name` if given: in a
    /// project, with the project; loose, in its own file, where it keeps
    /// being saved. Says where it goes; writing it is up to the caller.
    pub fn save_workspace(
        &mut self,
        place: WorkspacePlace,
        name: Option<&str>,
        ports: &mut WorkbenchPorts<'_>,
    ) -> Result<SavedIn, String> {
        if self.workspace_at(place).is_none() {
            return Err("no workspace".into());
        }
        if let Some(name) = name {
            check_file_name(name)?;
            if self.workspace_name_is_taken(place, name) {
                return Err(format!("there is already a workspace '{name}' there"));
            }
            let workspace = self.workspace_at_mut(place);
            workspace.name = name.to_string();
            workspace.named = true;
        }
        if let Some(project) = &self.groups[place.0].project {
            return Ok(SavedIn::Project(project.name.clone()));
        }
        let workspace = self.workspace_at(place).expect("checked above");
        let name = workspace.name.clone();
        if workspace.file.as_ref() != Some(&name) {
            if let ClaimOutcome::HeldBy(_) = ports.claims.claim(&ClaimTarget::LooseWorkspace(name.clone()))? {
                return Err(format!("workspace '{name}' is open in another window"));
            }
            if let Some(old) = self.workspace_at_mut(place).file.replace(name.clone()) {
                ports.claims.release(&ClaimTarget::LooseWorkspace(old));
            }
        }
        Ok(SavedIn::LooseWorkspace(name))
    }
}
