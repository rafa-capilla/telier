//! What the host can be asked to do, whatever asks it (the mouse, a key,
//! a menu row): what is open changes through the workbench's commands, by
//! section; the rest is the host's or the window's.

use crate::window_layout::BarPlace;
use color_theme::{LookChange, Theme};
use workbench::choices::Choice;
use workbench::commands::{Command as WorkbenchCommand, PaneCommand, TabCommand, TilingCommand};
use workbench::open::PaneKey;
use workbench::tiling::Bounds;

#[derive(Clone, Debug, PartialEq)]
pub enum Command {
    /// Changes what is open.
    Workbench(WorkbenchCommand),
    Host(HostCommand),
    Window(WindowCommand),
}

/// What only the host does: it types, loads files or launches other
/// programs.
#[derive(Clone, Debug, PartialEq)]
pub enum HostCommand {
    /// Starts typing a new name for the workspace in front.
    Rename,
    /// Opens what was chosen among the projects and workspaces.
    Open(Choice),
    /// Opens the file of a pane with the program at this index of the
    /// offers.
    OpenWith(PaneKey, usize),
    /// Brings the settings to the front, or opens them.
    OpenSettings,
    /// Opens the picker of a new pane, for this hole or for what is chosen.
    PickNewPane(Option<Bounds>),
    /// The control at this index of a pane's bar was pressed.
    PressControl(PaneKey, usize),
    /// Closes with what was answered to what closing asks.
    Answered(Closing, Answers),
    /// Tells the panel of a pane that the user closes anyway what it asked
    /// about with this tag.
    AnswerPanel(PaneKey, String),
    /// Allows what the alert asks about an OPCP operation.
    Permit,
}

/// What closing asks about first: a command on what is open, or ending
/// telier.
#[derive(Clone, Debug, PartialEq)]
pub enum Closing {
    Workbench(WorkbenchCommand),
    Quit,
}

/// What was answered before a command that closes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Answers {
    /// Whether the loose workspaces without a name it closes go with their
    /// files; `None` until it is asked.
    pub discard_unnamed: Option<bool>,
    /// Whether what the panes it closes would lose (changes not written,
    /// programs running) may be lost.
    pub lose: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub enum WindowCommand {
    /// The width of the side bar, in logical pixels.
    SideBarWidth(u32),
    /// This theme, no longer the desktop's.
    Theme(Theme),
    /// The theme the desktop asks for, as it changes.
    SystemTheme,
    /// The next of the desktop's theme, the light one and the dark one,
    /// round.
    NextTheme,
    /// Shows the cells over the window, or no longer.
    ShowCells(bool),
    Look(LookChange),
    Tabs(BarPlace),
    /// Round corners on the panes and the tab in front, or square ones.
    Rounded(bool),
    NewPanesAt(BarPlace),
    Minimize,
    /// Maximizes the window, or restores it.
    Maximize,
    Quit,
}

impl From<WorkbenchCommand> for Command {
    fn from(command: WorkbenchCommand) -> Self {
        Command::Workbench(command)
    }
}

impl From<PaneCommand> for Command {
    fn from(command: PaneCommand) -> Self {
        Command::Workbench(command.into())
    }
}

impl From<TilingCommand> for Command {
    fn from(command: TilingCommand) -> Self {
        Command::Workbench(command.into())
    }
}

impl From<TabCommand> for Command {
    fn from(command: TabCommand) -> Self {
        Command::Workbench(command.into())
    }
}

impl From<HostCommand> for Command {
    fn from(command: HostCommand) -> Self {
        Command::Host(command)
    }
}

impl From<WindowCommand> for Command {
    fn from(command: WindowCommand) -> Self {
        Command::Window(command)
    }
}
