//! What the workbench needs from outside, as traits: the host implements
//! them with processes and lock files, and the tests with fakes in memory.

use crate::open::PaneKey;

/// What a new pane is launched with.
#[derive(Debug, Clone, Copy)]
pub struct PaneLaunch<'a> {
    pub name: &'a str,
    pub kind: &'a str,
    pub arguments: &'a [String],
    /// The folder it starts in, if it exists.
    pub folder: Option<&'a str>,
}

/// The processes of the panels.
pub trait PanelProcesses {
    /// The kinds of panel there are.
    fn kind_names(&self) -> Vec<String>;
    /// Launches the panel of pane `key`; says why it cannot.
    fn launch(&mut self, key: PaneKey, launch: PaneLaunch<'_>) -> Result<(), String>;
    /// Stops the panel of pane `key` and forgets it.
    fn stop(&mut self, key: PaneKey);
}

/// What only one window may have open at a time.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum ClaimTarget {
    Project(String),
    /// A loose workspace, by the name of its file.
    LooseWorkspace(String),
    /// What a pane had open, by its identifier.
    PaneState(String),
}

/// Who has something open.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ClaimOutcome {
    /// This window, now.
    Claimed,
    /// Another window, reached at `holder`.
    HeldBy(String),
}

/// The claims of this window on projects and loose workspaces, so that each
/// is open in one window only.
pub trait WindowClaims {
    fn claim(&mut self, target: &ClaimTarget) -> Result<ClaimOutcome, String>;
    fn release(&mut self, target: &ClaimTarget);
    /// Whether a loose workspace or a template is saved with this name.
    fn is_saved_workspace(&self, name: &str) -> bool;
    /// Asks the window at `holder` to bring `target` to the front, with its
    /// workspace `workspace` if it is a project.
    fn bring_to_front_there(&mut self, holder: &str, target: &ClaimTarget, workspace: Option<&str>);
}

/// The ports the workbench works through.
pub struct WorkbenchPorts<'a> {
    pub panels: &'a mut dyn PanelProcesses,
    pub claims: &'a mut dyn WindowClaims,
}
