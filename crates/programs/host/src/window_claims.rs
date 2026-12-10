//! The workbench's claims, as lock files: a project or a loose workspace is
//! open in one window only, and opening it elsewhere asks that window to
//! bring it to the front.

use local_sockets::Connection;
use panel_protocol::ToHost;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use workbench::ports::{ClaimOutcome, ClaimTarget, WindowClaims};
use workbench_files::{Claim, Claimed, FileKind};

pub struct LockFileClaims {
    /// This window's socket, written in each lock so that others reach it.
    socket_path: PathBuf,
    held: HashMap<ClaimTarget, Claim>,
}

impl LockFileClaims {
    pub fn new(socket_path: PathBuf) -> Self {
        Self { socket_path, held: HashMap::new() }
    }
}

fn claim_file(target: &ClaimTarget, socket: &Path) -> Result<Claimed, String> {
    match target {
        ClaimTarget::Project(name) => workbench_files::claim(FileKind::Project, name, socket),
        ClaimTarget::LooseWorkspace(name) => workbench_files::claim(FileKind::Workspace, name, socket),
        ClaimTarget::PaneState(id) => workbench_files::claim_state(id, socket),
    }
}

impl WindowClaims for LockFileClaims {
    fn claim(&mut self, target: &ClaimTarget) -> Result<ClaimOutcome, String> {
        if self.held.contains_key(target) {
            return Ok(ClaimOutcome::Claimed);
        }
        match claim_file(target, &self.socket_path)? {
            Claimed::Mine(claim) => {
                self.held.insert(target.clone(), claim);
                Ok(ClaimOutcome::Claimed)
            }
            Claimed::Theirs(holder) => Ok(ClaimOutcome::HeldBy(holder)),
        }
    }

    fn release(&mut self, target: &ClaimTarget) {
        self.held.remove(target);
    }

    fn is_saved_workspace(&self, name: &str) -> bool {
        FileKind::Workspace.exists(name) || FileKind::WorkspaceTemplate.exists(name)
    }

    fn bring_to_front_there(&mut self, holder: &str, target: &ClaimTarget, workspace: Option<&str>) {
        let request = match target {
            ClaimTarget::Project(name) => {
                ToHost::ProjectOpen { name: name.clone(), workspace: workspace.map(str::to_string) }
            }
            ClaimTarget::LooseWorkspace(name) => ToHost::WorkspaceOpen { name: name.clone() },
            // Nothing to bring: its pane opens here without it.
            ClaimTarget::PaneState(_) => return,
        };
        send_to_window(holder, &request);
    }
}

/// Sends a request to the window of `socket`, without waiting.
fn send_to_window(socket: &str, request: &ToHost) {
    match Connection::connect(socket) {
        Ok(mut stream) => {
            let _ = panel_protocol::send(&mut stream, request);
        }
        Err(error) => eprintln!("telier: cannot reach the window at {socket}: {error}"),
    }
}
