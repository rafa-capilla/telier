//! What each pane had open, to have it again next time. The text is the
//! panel's and only it understands it; here, each pane with one has an
//! identifier, which is saved with the pane and names its file.

use crate::open::{OpenWorkspace, PaneKey, Workbench};
use crate::ports::{ClaimOutcome, ClaimTarget, WorkbenchPorts};
use std::collections::{BTreeSet, HashSet};

/// Whether `id` can be an identifier: 32 hexadecimal digits. It comes from
/// a file that anyone may have written, and becomes the name of another.
pub fn is_state_id(id: &str) -> bool {
    id.len() == 32 && id.bytes().all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f'))
}

impl OpenWorkspace {
    /// The panes that are saved with it: those of the tiling, a covered one
    /// in the place of what covers it.
    pub fn saved_panes(&self) -> Vec<PaneKey> {
        self.tiling.leaves().into_iter().map(|key| self.bottom_of(key)).collect()
    }
}

impl Workbench {
    pub fn state_id(&self, key: PaneKey) -> Option<&str> {
        self.panes.get(&key)?.state.as_deref()
    }

    /// Gives pane `key` the identifier `id`, unless another pane, here or
    /// in another window, has it. Returns whether it did. The workshop and
    /// the dialog, in no workspace, have none.
    pub fn set_state_id(&mut self, key: PaneKey, id: &str, ports: &mut WorkbenchPorts<'_>) -> bool {
        self.locate(key).is_some() && self.adopt_state(key, id, ports)
    }

    /// [`Self::set_state_id`], for a pane not yet in its workspace.
    pub(crate) fn adopt_state(&mut self, key: PaneKey, id: &str, ports: &mut WorkbenchPorts<'_>) -> bool {
        if !is_state_id(id) || self.panes.values().any(|pane| pane.state.as_deref() == Some(id)) {
            return false;
        }
        match ports.claims.claim(&ClaimTarget::PaneState(id.to_string())) {
            Ok(ClaimOutcome::Claimed) => {}
            Ok(ClaimOutcome::HeldBy(_)) => return false,
            Err(error) => {
                eprintln!("telier: {error}");
                return false;
            }
        }
        match self.panes.get_mut(&key) {
            Some(pane) => pane.state = Some(id.to_string()),
            None => return false,
        }
        true
    }

    /// Whether a pane was opened without its state, which another has.
    pub fn refused_states(&self) -> bool {
        self.refused_states
    }

    /// The states of the panes closed for good since this was last asked.
    pub fn take_dropped_states(&mut self) -> Vec<String> {
        std::mem::take(&mut self.dropped_states)
    }

    /// The states of the panes that are not saved: floating, separate or
    /// over another.
    pub fn unsaved_states(&self) -> Vec<String> {
        let saved: BTreeSet<PaneKey> =
            self.groups.iter().flat_map(|group| &group.workspaces).flat_map(OpenWorkspace::saved_panes).collect();
        let unsaved = self.panes.iter().filter(|(key, _)| !saved.contains(key));
        unsaved.filter_map(|(_, pane)| pane.state.clone()).collect()
    }

    /// The states of the panes that only the session has: those of the
    /// loose workspaces without a file.
    pub fn states_of_the_session(&self) -> Vec<String> {
        let loose = self.groups.iter().filter(|group| group.is_loose()).flat_map(|group| &group.workspaces);
        let keys = loose.filter(|workspace| workspace.file.is_none()).flat_map(OpenWorkspace::saved_panes);
        keys.filter_map(|key| self.state_id(key).map(str::to_string)).collect()
    }

    /// At the end, the states that nothing saved leads to: those of the
    /// panes that are not saved, and, unless the session is this window's,
    /// those `made` here that only a session not written had.
    pub fn states_left(&self, session_is_ours: bool, made: &HashSet<String>) -> Vec<String> {
        let mut left = self.unsaved_states();
        if !session_is_ours {
            left.extend(self.states_of_the_session().into_iter().filter(|id| made.contains(id)));
        }
        left
    }

    /// Before closing `workspace`: its panes' states go with it, but for
    /// those of the panes that stay `in_a_file`.
    pub(crate) fn drop_states_of(&mut self, workspace: &OpenWorkspace, in_a_file: bool) {
        let kept = if in_a_file { workspace.saved_panes() } else { Vec::new() };
        for key in workspace.keys().into_iter().filter(|key| !kept.contains(key)) {
            let state = self.state_id(key).map(str::to_string);
            self.dropped_states.extend(state);
        }
    }
}
