//! A dialog: a pane of the window, not of a workspace, floating over
//! whatever is shown (the workspace in front, or the workshop), whichever
//! workspace comes to the front. While it is open it keeps the focus, and
//! the host keeps the pointer from what is under it, without dimming it.
//! One at a time; it is not saved.

use crate::floating::FloatFrame;
use crate::open::{PaneKey, Workbench};
use crate::opening::NewPane;
use crate::ports::WorkbenchPorts;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Dialog {
    pub key: PaneKey,
    pub frame: FloatFrame,
}

impl Dialog {
    /// Where a dialog opens: in the middle, smaller than a floating pane.
    pub const FRAME: FloatFrame = FloatFrame { x: 0.19, y: 0.06, width: 0.62, height: 0.88 };
}

impl Workbench {
    pub fn dialog(&self) -> Option<&Dialog> {
        self.dialog.as_ref()
    }

    /// The pane with the focus as the outside sees it: the dialog is none of
    /// the panes, so the one focused under it.
    pub fn focused_pane(&self) -> Option<PaneKey> {
        match self.focused() {
            Some(key) if self.dialog.is_some_and(|dialog| dialog.key == key) => self.front_workspace()?.focus,
            focused => focused,
        }
    }

    /// Opens a dialog, with the focus, instead of the one open if any.
    pub fn open_dialog(&mut self, pane: NewPane<'_>, ports: &mut WorkbenchPorts<'_>) -> Result<PaneKey, String> {
        if let Some(open) = self.dialog.take() {
            self.forget_pane(open.key, ports);
        }
        let key = self.launch_pane(pane, &[], None, ports)?;
        self.dialog = Some(Dialog { key, frame: Dialog::FRAME });
        Ok(key)
    }
}
