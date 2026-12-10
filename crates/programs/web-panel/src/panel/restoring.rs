//! Opening again what the pane had open.

use super::Web;
use web_core::state::State;

impl Web {
    /// Takes back the tabs the pane had, unless it was launched with an
    /// address. The one in front is opened when the pane has a size.
    pub(super) fn restore_tabs(&mut self, state: &str) {
        if !self.sessions || self.argument.is_some() {
            return;
        }
        let restored = State::parse(state).is_some_and(|state| self.view().restore(state));
        if !restored {
            eprintln!("telier-web: ignoring what the pane had open");
        }
    }

    /// What to keep.
    pub(super) fn state_now(&self) -> Option<String> {
        // Launched with an address, it has it from its first size.
        if !self.sessions || self.argument.is_some() {
            return None;
        }
        self.view().kept()
    }
}
