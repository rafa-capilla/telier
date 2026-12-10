//! What each panel has open: keeping it as the panel says it, giving it
//! back when the pane opens again, and removing it when the pane closes.

use super::App;
use crate::connections::ConnectionId;
use panel_protocol::{ToPanel, MAX_STATE};
use workbench::open::PaneKey;

fn remove(id: &str) {
    if let Err(error) = workbench_files::remove_state(id) {
        eprintln!("telier: {error}");
    }
}

impl App {
    /// Tells the panel of `key` what it had open.
    pub(super) fn restore_pane(&mut self, key: PaneKey, connection: ConnectionId) {
        let state = self.workbench.state_id(key).and_then(|id| {
            workbench_files::load_state(id).unwrap_or_else(|error| {
                eprintln!("telier: {error}");
                None
            })
        });
        if let Some(process) = self.panels.get_mut(key) {
            process.state = state.clone();
        }
        self.panels.connections.send(connection, &ToPanel::Restore { state });
    }

    /// Keeps what the panel of `key` says that it has open.
    pub(super) fn keep_state(&mut self, key: PaneKey, state: Option<String>) {
        let Some(process) = self.panels.get_mut(key).filter(|process| process.state != state) else { return };
        if let Some(too_long) = state.as_ref().map(String::len).filter(|&length| length > MAX_STATE) {
            eprintln!("telier: not keeping what '{}' has open: {too_long} bytes", process.name);
            return;
        }
        process.state = state.clone();
        let id = match (self.workbench.state_id(key), &state) {
            (Some(id), _) => id.to_string(),
            (None, None) => return,
            (None, Some(_)) => match self.make_state_id(key) {
                Some(id) => id,
                None => return,
            },
        };
        match state {
            Some(state) => {
                if let Err(error) = workbench_files::save_state(&id, &state) {
                    eprintln!("telier: {error}");
                }
            }
            None => remove(&id),
        }
    }

    /// An identifier for what pane `key` has open. Getting one is not a
    /// change of what is open: it does not make the session this window's.
    fn make_state_id(&mut self, key: PaneKey) -> Option<String> {
        let id = workbench_files::new_state_id();
        let session_is_written = self.autosave.session_is_written(&self.workbench);
        if !self.change(|workbench, ports| workbench.set_state_id(key, &id, ports)) {
            return None;
        }
        if session_is_written && !self.autosave.session_is_ours {
            self.autosave.take_session_as_written(&self.workbench);
        }
        self.made_states.insert(id.clone());
        Some(id)
    }

    /// Removes what the panes closed had open.
    pub(super) fn remove_dropped_states(&mut self) {
        self.workbench.take_dropped_states().iter().for_each(|id| remove(id));
    }

    /// At the end, removes what nothing saved leads to: the panes that are
    /// not saved, and those made here that only a session not written had.
    pub(super) fn remove_states_left(&mut self) {
        self.remove_dropped_states();
        let left = self.workbench.states_left(self.autosave.session_is_ours, &self.made_states);
        left.iter().for_each(|id| remove(id));
    }
}
