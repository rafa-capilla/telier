//! A pane over another: it takes the other's place, in the tiling, floating
//! or in a separate window, and the other waits hidden, still running,
//! until it closes (an editor over the text it edits).

use crate::open::{OpenWorkspace, PaneKey, Workbench};
use crate::opening::NewPane;
use crate::ports::WorkbenchPorts;

impl OpenWorkspace {
    pub fn is_covered(&self, key: PaneKey) -> bool {
        self.covered.iter().any(|&(_, under)| under == key)
    }

    /// The pane at the bottom under `key`, which is saved in its place.
    pub fn bottom_of(&self, key: PaneKey) -> PaneKey {
        let mut bottom = key;
        while let Some(&(_, under)) = self.covered.iter().find(|&&(over, _)| over == bottom) {
            bottom = under;
        }
        bottom
    }

    /// Puts pane `new` where `old` is, wherever that is.
    fn take_place(&mut self, old: PaneKey, new: PaneKey) {
        if self.tiling.contains(old) {
            self.tiling.swap(old, new);
        } else if let Some(float) = self.floats.iter_mut().find(|float| float.key == old) {
            float.key = new;
        } else if let Some(separate) = self.separate_windows.iter_mut().find(|separate| separate.key == old) {
            separate.key = new;
        }
        if self.focus == Some(old) {
            self.focus = Some(new);
        }
    }

    /// If `over` covers a pane, gives it back its place. Returns whether it
    /// did.
    pub(crate) fn uncover(&mut self, over: PaneKey) -> bool {
        let Some(position) = self.covered.iter().position(|&(top, _)| top == over) else { return false };
        let (_, under) = self.covered.remove(position);
        self.take_place(over, under);
        true
    }
}

impl Workbench {
    /// Opens a pane over pane `under`, in its place and with the focus if
    /// it had it; `under` comes back when it closes.
    pub fn open_over(
        &mut self,
        pane: NewPane<'_>,
        under: PaneKey,
        ports: &mut WorkbenchPorts<'_>,
    ) -> Result<PaneKey, String> {
        let place = self.locate(under).ok_or("the pane is in no workspace")?;
        if self.workspace_at(place).is_some_and(|workspace| workspace.is_covered(under)) {
            return Err("the pane is covered by another".into());
        }
        let taken = self.names_in(Some(place), None);
        let key = self.launch_pane(pane, &taken, self.folder_of(place), ports)?;
        let workspace = self.workspace_at_mut(place);
        workspace.take_place(under, key);
        workspace.covered.push((key, under));
        Ok(key)
    }
}
