//! What the OPCP receiver asks of the host, which runs the window loop.
//! Without OPCP on a system, nothing makes one.

use crate::panel_process::Operated;
use panel_protocol::{Copied, PaneList};
use serde_json::Value;
use std::path::PathBuf;
use tokio::sync::oneshot;

/// What the receiver asks of the host.
#[allow(dead_code)]
pub enum Request {
    /// Show these files: each in a new text pane, or, with `pane`, the only
    /// one in that pane instead of what it shows.
    Show { pane: Option<String>, files: Vec<Delivered>, reply: oneshot::Sender<Result<(), String>> },
    /// The panes and the one with the focus, as `telier list` shows them.
    Panes { reply: oneshot::Sender<PaneList> },
    /// Shows a file or folder where it shows, as opening it from Files
    /// does, and gives the focus to that pane. Answers its address.
    Open { path: PathBuf, media_type: String, reply: oneshot::Sender<Result<String, String>> },
    /// Gives text to a pane, or the one with the focus, as if it were
    /// pasted. Answers its address.
    Insert { text: String, pane: Option<String>, reply: oneshot::Sender<Result<String, String>> },
    /// What a pane, or the one with the focus, shows, in the first type
    /// it gives that `types` take, or else a PNG of it (as `telier pane read`).
    /// Answers its address and what it gave.
    Read { pane: Option<String>, types: Vec<String>, reply: oneshot::Sender<Result<(String, Copied), String>> },
    /// Asks a pane to do an operation that its kind declares: the one
    /// named, or else the one of its kind in the workspace with the focus
    /// that had the focus last. Answers its address and the result.
    Operate { operation: String, pane: Option<String>, input: Value, reply: oneshot::Sender<Operated> },
    /// Asks the user whether `sender` may do `operation`: true if so.
    Permit { sender: String, operation: String, reply: oneshot::Sender<bool> },
}

/// An item delivered, as a file.
#[allow(dead_code)]
pub struct Delivered {
    pub path: PathBuf,
    pub media_type: String,
}
