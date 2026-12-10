//! Opening the file of a pane with another program, for the systems without
//! OPCP: there are none to offer.

use std::path::PathBuf;
use tokio::runtime::Handle;
use workbench::open::PaneKey;

/// Where OPCP would send a file: nowhere here.
#[derive(Debug, Clone)]
pub enum Destination {}

#[allow(dead_code)]
#[derive(Debug, Clone)]
pub enum OpenWith {
    Program { name: String, destination: Destination },
    InTerminal { name: String, command: Vec<String> },
}

impl OpenWith {
    pub fn name(&self) -> &str {
        match self {
            OpenWith::Program { name, .. } | OpenWith::InTerminal { name, .. } => name,
        }
    }
}

/// The programs to open the file of a pane with.
pub struct Offers {
    pub pane: PaneKey,
    pub path: PathBuf,
    pub choices: Vec<OpenWith>,
}

pub struct Opener;

impl Opener {
    pub fn new(_runtime: Handle, _tell: impl Fn(Offers) + Send + Sync + 'static) -> Self {
        Self
    }

    pub fn list(&self, _pane: PaneKey, _path: PathBuf, _media_type: Option<String>) {}

    /// What takes content is known by OPCP: nothing does.
    pub fn concreteness(&self, _accepts: &[String], _media_type: &str) -> Option<u8> {
        None
    }

    pub fn send(&self, destination: Destination, _path: PathBuf) {
        match destination {}
    }
}
