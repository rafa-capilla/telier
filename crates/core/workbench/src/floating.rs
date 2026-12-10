//! Panes that float over their workspace, outside its tiling. A modal one
//! keeps the pointer and the keys from the panes under it.

use crate::geometry::Rect;
use crate::open::{OpenWorkspace, PaneKey, Workbench};
use crate::opening::NewPane;
use crate::ports::WorkbenchPorts;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FloatMode {
    /// Blocks the panes under it until it closes.
    Modal,
    Modeless,
}

/// Where a floating pane is, in fractions of its workspace's area, so that
/// it keeps its place as the window changes size.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FloatFrame {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

impl FloatFrame {
    pub const CENTRED: FloatFrame = FloatFrame { x: 0.15, y: 0.1, width: 0.7, height: 0.8 };

    pub fn rect_in(&self, area: Rect) -> Rect {
        let scale = |fraction: f64, length: u32| (fraction.clamp(0.0, 1.0) * length as f64).round() as u32;
        let width = scale(self.width, area.width).max(1).min(area.width);
        let height = scale(self.height, area.height).max(1).min(area.height);
        Rect {
            x: area.x + scale(self.x, area.width).min(area.width - width),
            y: area.y + scale(self.y, area.height).min(area.height - height),
            width,
            height,
        }
    }

    /// The frame of `rect` in `area`, kept inside it.
    pub fn of_rect(rect: Rect, area: Rect) -> FloatFrame {
        let fraction = |value: f64, length: u32| (value / length.max(1) as f64).clamp(0.0, 1.0);
        let width = fraction(rect.width as f64, area.width);
        let height = fraction(rect.height as f64, area.height);
        FloatFrame {
            x: fraction(rect.x as f64 - area.x as f64, area.width).min(1.0 - width),
            y: fraction(rect.y as f64 - area.y as f64, area.height).min(1.0 - height),
            width,
            height,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FloatingPane {
    pub key: PaneKey,
    pub mode: FloatMode,
    pub frame: FloatFrame,
}

impl OpenWorkspace {
    pub fn contains(&self, key: PaneKey) -> bool {
        self.in_window(key) || self.separate_windows.iter().any(|separate| separate.key == key) || self.is_covered(key)
    }

    /// Whether pane `key` is in the window, in the tiling or floating.
    fn in_window(&self, key: PaneKey) -> bool {
        self.tiling.contains(key) || self.floating(key).is_some()
    }

    /// Its panes: the tiling's in reading order, the floating ones from the
    /// bottom up, those in separate windows, then the covered ones.
    pub fn keys(&self) -> Vec<PaneKey> {
        let mut keys = self.tiling.leaves();
        keys.extend(self.floats.iter().map(|float| float.key));
        keys.extend(self.separate_windows.iter().map(|separate| separate.key));
        keys.extend(self.covered.iter().map(|&(_, under)| under));
        keys
    }

    pub fn is_empty(&self) -> bool {
        self.tiling.is_empty() && self.floats.is_empty() && self.separate_windows.is_empty()
    }

    pub fn floating(&self, key: PaneKey) -> Option<&FloatingPane> {
        self.floats.iter().find(|float| float.key == key)
    }

    /// Whether the pointer and the keys of the window can reach pane
    /// `key`: with a modal pane, only it and the floating ones above it;
    /// never one in a separate window.
    pub fn reachable(&self, key: PaneKey) -> bool {
        match self.floats.iter().rposition(|float| float.mode == FloatMode::Modal) {
            None => self.in_window(key),
            Some(modal) => self.floats[modal..].iter().any(|float| float.key == key),
        }
    }

    /// Whether a modal pane blocks the tiling.
    pub fn has_modal(&self) -> bool {
        self.floats.iter().any(|float| float.mode == FloatMode::Modal)
    }

    /// Takes pane `key` out of the floating ones, the separate windows
    /// or the covered ones; false if it is in none, in the tiling.
    pub(crate) fn remove_outside_tree(&mut self, key: PaneKey) -> bool {
        let before = self.floats.len() + self.separate_windows.len() + self.covered.len();
        self.floats.retain(|float| float.key != key);
        self.separate_windows.retain(|separate| separate.key != key);
        self.covered.retain(|&(_, under)| under != key);
        self.floats.len() + self.separate_windows.len() + self.covered.len() != before
    }

    /// Floats `key` on top of the others, each a step down and to the
    /// right of the one before, to see both.
    pub(crate) fn push_floating(&mut self, key: PaneKey, mode: FloatMode) {
        let step = 0.03 * (self.floats.len() % 5) as f64;
        let frame =
            FloatFrame { x: FloatFrame::CENTRED.x + step, y: FloatFrame::CENTRED.y + step, ..FloatFrame::CENTRED };
        self.floats.push(FloatingPane { key, mode, frame });
    }

    /// Puts a floating pane on top of the others.
    pub(crate) fn raise(&mut self, key: PaneKey) {
        if let Some(position) = self.floats.iter().position(|float| float.key == key) {
            let float = self.floats.remove(position);
            self.floats.push(float);
        }
    }
}

impl Workbench {
    /// Opens a pane floating over the workspace in front, on top and with
    /// the focus; with none in front, in a new one.
    pub fn open_floating(
        &mut self,
        pane: NewPane<'_>,
        mode: FloatMode,
        ports: &mut WorkbenchPorts<'_>,
    ) -> Result<PaneKey, String> {
        let taken = self.names_in_front();
        let key = self.launch_pane(pane, &taken, self.folder_in_front(), ports)?;
        let workspace = self.front_workspace_or_new(ports);
        workspace.push_floating(key, mode);
        workspace.focus = Some(key);
        Ok(key)
    }

    /// Moves or resizes the dialog, or a floating pane of the workspace in
    /// front.
    pub fn place_floating(&mut self, key: PaneKey, frame: FloatFrame) -> bool {
        if let Some(dialog) = self.dialog.as_mut().filter(|dialog| dialog.key == key) {
            let was = std::mem::replace(&mut dialog.frame, frame);
            return was != frame;
        }
        let Some(workspace) = self.front_workspace_mut() else { return false };
        match workspace.floats.iter_mut().find(|float| float.key == key) {
            Some(float) if float.frame != frame => {
                float.frame = frame;
                true
            }
            _ => false,
        }
    }

    /// Whether pane `key` floats.
    pub fn is_floating(&self, key: PaneKey) -> bool {
        let place = self.locate(key);
        place.and_then(|place| self.workspace_at(place)).is_some_and(|workspace| workspace.floating(key).is_some())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_frame_goes_to_a_rect_and_back_inside_its_area() {
        let area = Rect { x: 10, y: 20, width: 1000, height: 500 };
        let rect = FloatFrame::CENTRED.rect_in(area);
        assert_eq!(rect, Rect { x: 160, y: 70, width: 700, height: 400 });
        assert_eq!(FloatFrame::of_rect(rect, area), FloatFrame::CENTRED);
        let dragged_out = Rect { x: 900, ..rect };
        assert_eq!(FloatFrame::of_rect(dragged_out, area).rect_in(area).right(), area.right());
    }
}
