//! What can be asked of the workbench, by section: its panes, the tiling
//! of the workspace in front, and the tabs of the groups and workspaces.
//! Whatever asks for it (the mouse, a key, a menu row), a command is done
//! by [`Workbench::apply`], which says what the window has to show again.

use crate::arranging::{Arrival, Target};
use crate::closing::AfterClosing;
use crate::floating::FloatFrame;
use crate::geometry::{Edge, Rect};
use crate::open::{PaneKey, Workbench, WorkspacePlace};
use crate::opening::{NewPane, PanePlace};
use crate::ports::WorkbenchPorts;
use crate::relocating::PaneLocation;
use crate::tiling::{Bounds, DividerHandle, LayoutArea};

/// Something to do with what is open.
#[derive(Clone, Debug, PartialEq)]
pub enum Command {
    Pane(PaneCommand),
    Tiling(TilingCommand),
    Tabs(TabCommand),
}

/// Something to do with a pane.
#[derive(Clone, Debug, PartialEq)]
pub enum PaneCommand {
    /// Gives the pane the focus.
    Focus(PaneKey),
    Close(PaneKey),
    /// Moves a pane to another, or to a hole, as `arrival` says.
    Move {
        key: PaneKey,
        target: Target,
        arrival: Arrival,
    },
    /// Moves a pane to the end of a workspace.
    MoveToWorkspace {
        key: PaneKey,
        to: WorkspacePlace,
    },
    /// Pins a pane at its size, or unpins it.
    TogglePinned(PaneKey),
    /// Moves a pane to the tiling, to float, or to a separate window.
    Relocate(PaneKey, PaneLocation),
    /// Opens a pane of `kind` in the workspace in front.
    New {
        kind: String,
        place: NewPanePlace,
    },
}

/// Where a new pane opens.
#[derive(Clone, Debug, PartialEq)]
pub enum NewPanePlace {
    /// At the right of a pane, or after the others.
    Beside(Option<PaneKey>),
    /// At a pane or a hole, as it arrives there.
    Arriving(Target, Arrival),
    /// In the place of a pane, which closes.
    Replacing(PaneKey),
}

/// Something to do with the tiling of the workspace in front, or with its
/// floating panes; places in pixels of the window.
#[derive(Clone, Debug, PartialEq)]
pub enum TilingCommand {
    /// Moves a divider to `position`, onto a line that goes on from it if
    /// one is within `snap_below` pixels of there.
    MoveDivider {
        handle: DividerHandle,
        position: f64,
        snap_below: f64,
    },
    /// Makes the panes of the row or column of a divider as long as each
    /// other along its axis.
    EqualizeDivider(DividerHandle),
    /// The panes on the side `edge` of a hole grow over it.
    FillHole {
        hole: Bounds,
        edge: Edge,
    },
    PlaceFloating {
        key: PaneKey,
        rect: Rect,
    },
}

/// Something to do with the tabs: the groups and their workspaces.
#[derive(Clone, Debug, PartialEq)]
pub enum TabCommand {
    ShowGroup(usize),
    /// Brings a workspace to the front, and its group with it.
    ShowWorkspace(WorkspacePlace),
    /// A workspace with a terminal, at the end of a group.
    NewWorkspace(usize),
    CloseWorkspace(WorkspacePlace),
    /// Closes a group with its panes.
    CloseGroup(usize),
    ReorderGroups {
        from: usize,
        to: usize,
    },
    ReorderWorkspaces {
        group: usize,
        from: usize,
        to: usize,
    },
}

/// What the window has to show again after a command.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Applied {
    Nothing,
    /// Another pane has the focus.
    Focus,
    /// The panes are elsewhere in their workspace, while a drag goes on.
    Places,
    /// What is shown changed.
    Shown,
    /// Only the tabs changed.
    Tabs,
    /// Something closed; then, this.
    Closed(AfterClosing),
}

impl From<PaneCommand> for Command {
    fn from(command: PaneCommand) -> Self {
        Command::Pane(command)
    }
}

impl From<TilingCommand> for Command {
    fn from(command: TilingCommand) -> Self {
        Command::Tiling(command)
    }
}

impl From<TabCommand> for Command {
    fn from(command: TabCommand) -> Self {
        Command::Tabs(command)
    }
}

/// `Shown` if something changed.
fn shown_if(changed: bool) -> Applied {
    if changed {
        Applied::Shown
    } else {
        Applied::Nothing
    }
}

impl Workbench {
    /// Does `command`, with the tiling laid out in `room`.
    pub fn apply(
        &mut self,
        command: Command,
        room: LayoutArea,
        ports: &mut WorkbenchPorts<'_>,
    ) -> Result<Applied, String> {
        match command {
            Command::Pane(command) => self.apply_to_pane(command, room, ports),
            Command::Tiling(command) => Ok(self.apply_to_tiling(command, room)),
            Command::Tabs(command) => self.apply_to_tabs(command, ports),
        }
    }

    fn apply_to_pane(
        &mut self,
        command: PaneCommand,
        room: LayoutArea,
        ports: &mut WorkbenchPorts<'_>,
    ) -> Result<Applied, String> {
        Ok(match command {
            PaneCommand::Focus(key) => match self.set_focus(key) {
                true => Applied::Focus,
                false => Applied::Nothing,
            },
            PaneCommand::Close(key) => Applied::Closed(self.close_pane(key, ports)),
            PaneCommand::Move { key, target, arrival } => {
                self.move_pane(key, target, arrival, ports)?;
                Applied::Shown
            }
            PaneCommand::MoveToWorkspace { key, to } => {
                self.move_to_workspace(key, to, ports);
                Applied::Shown
            }
            PaneCommand::TogglePinned(key) => shown_if(self.toggle_pinned(key, room)),
            PaneCommand::Relocate(key, location) => shown_if(self.relocate(key, location, ports)),
            PaneCommand::New { kind, place } => {
                let pane = NewPane::of_kind(&kind);
                let opened = match place {
                    NewPanePlace::Beside(Some(key)) => self.open_pane(pane, PanePlace::Beside(key, Edge::Right), ports),
                    NewPanePlace::Beside(None) => self.open_pane(pane, PanePlace::Column(usize::MAX), ports),
                    NewPanePlace::Arriving(target, arrival) => {
                        self.open_pane(pane, PanePlace::Arriving(target, arrival), ports)
                    }
                    // Over it first, so that it takes its place, and then it goes.
                    NewPanePlace::Replacing(target) => {
                        let key = self.open_over(pane, target, ports)?;
                        self.close_pane(target, ports);
                        self.set_focus(key);
                        Ok(key)
                    }
                };
                opened.map_err(|error| format!("cannot open a pane of kind '{kind}': {error}"))?;
                Applied::Shown
            }
        })
    }

    fn apply_to_tiling(&mut self, command: TilingCommand, room: LayoutArea) -> Applied {
        match command {
            TilingCommand::MoveDivider { handle, position, snap_below } => {
                self.drag_divider(&handle, room, position, snap_below);
                Applied::Places
            }
            TilingCommand::EqualizeDivider(handle) => {
                self.equalize_divider(&handle, room);
                Applied::Shown
            }
            TilingCommand::FillHole { hole, edge } => shown_if(self.fill_hole(hole, edge, room)),
            TilingCommand::PlaceFloating { key, rect } => {
                match self.place_floating(key, FloatFrame::of_rect(rect, room.area)) {
                    true => Applied::Places,
                    false => Applied::Nothing,
                }
            }
        }
    }

    fn apply_to_tabs(&mut self, command: TabCommand, ports: &mut WorkbenchPorts<'_>) -> Result<Applied, String> {
        Ok(match command {
            TabCommand::ShowGroup(index) => shown_if(self.switch_group(index, ports)),
            TabCommand::ShowWorkspace(place) => {
                self.bring_to_front(place, ports);
                Applied::Shown
            }
            TabCommand::NewWorkspace(group) => {
                self.new_workspace_in(group, ports)?;
                Applied::Shown
            }
            TabCommand::CloseWorkspace((group, index)) => Applied::Closed(self.close_workspace(group, index, ports)),
            TabCommand::CloseGroup(index) => Applied::Closed(self.close_group(index, ports)),
            TabCommand::ReorderGroups { from, to } => {
                self.reorder_group(from, to);
                Applied::Tabs
            }
            TabCommand::ReorderWorkspaces { group, from, to } => {
                self.reorder_workspace(group, from, to);
                Applied::Tabs
            }
        })
    }
}
