//! The results of the requests that answer with more than `ok`.

use serde::{Deserialize, Serialize};

/// Reply to [`ToHost::Open`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Opened {
    pub pane: String,
}

/// Reply to [`ToHost::WorkspaceSave`]: the file it went to.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Saved {
    pub path: String,
}

/// Reply to [`ToHost::WorkspaceList`]: the workspaces of the window, and
/// its project.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkspaceList {
    pub project: Option<String>,
    pub workspaces: Vec<WorkspaceInfo>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkspaceInfo {
    pub name: String,
    pub active: bool,
    /// Its panes, in reading order.
    pub panes: Vec<String>,
}

/// Reply to [`ToHost::Kinds`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct KindList {
    pub kinds: Vec<String>,
}

/// Reply to [`ToHost::List`]: the panes of each workspace, in reading
/// order.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PaneList {
    pub panes: Vec<PaneInfo>,
    /// The address of the pane with the focus.
    pub focus: Option<String>,
}

/// A pane as the host shows it to the outside: the one description behind
/// `telier list` and the OPCP targets.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PaneInfo {
    /// Its name in its workspace: given when opened, or `<kind>-<n>`.
    pub pane: String,
    /// Where it is: `project:workspace:pane`, the project empty for a
    /// loose workspace.
    #[serde(default)]
    pub address: String,
    pub kind: String,
    /// What it shows: the file of a text pane, otherwise its kind.
    pub title: String,
    /// Media ranges it accepts as content; empty if none (or not yet known).
    #[serde(default)]
    pub accepts: Vec<String>,
    /// Media types it gives what it shows in (`pane.read`); empty if none.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub gives: Vec<String>,
    /// Its share of the window width, from 0 to 1.
    pub width: f64,
    /// Its share of the window height, from 0 to 1.
    #[serde(default = "one")]
    pub height: f64,
    /// The workspace it is in.
    #[serde(default)]
    pub workspace: String,
}

fn one() -> f64 {
    1.0
}
