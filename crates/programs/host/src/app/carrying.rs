//! Content that a panel drags from inside it ([`crate::input::carrying`]):
//! who takes it when it starts, and where it ends; the panel delivers it.
//! And a file that a panel opens, delivered here to the pane that shows it.

use super::App;
use crate::input::carrying::{Carried, Landing};
use crate::kinds::Taking;
use crate::panel_process::file_title;
use crate::placement::Placement;
use panel_protocol::ToPanel;
use winit::event_loop::ActiveEventLoop;
use workbench::geometry::Edge;
use workbench::open::PaneKey;
use workbench::opening::{NewPane, PanePlace};

impl App {
    /// The panel of pane `from` drags content of `media_type`.
    pub(super) fn start_carrying(&mut self, from: PaneKey, drag: u64, media_type: &str, event_loop: &ActiveEventLoop) {
        let concreteness = |accepts: &[String]| self.opener.concreteness(accepts, media_type);
        let takes = |key: &PaneKey| {
            let process = self.panels.get(*key).filter(|process| process.connection.is_some());
            *key != from && process.is_some_and(|process| concreteness(&process.accepts).is_some())
        };
        let takers = self.chrome.panes.iter().map(|pane| pane.key).filter(takes).collect();
        let kind = self.panels.kinds().taker(Taking::Content, concreteness);
        if self.pointer.carry(from, Carried { drag, takers, kind }) {
            let (x, y) = self.pointer.position;
            self.pointer_moved(None, x, y, event_loop);
        } else {
            self.end_drag(from, drag, None);
        }
    }

    /// What the panel of `from` dragged was let go. A new pane takes it
    /// once its panel says hello.
    pub(super) fn land(&mut self, from: PaneKey, drag: u64, landing: Option<Landing>) {
        let (kind, target, arrival) = match landing {
            Some(Landing::NewPane(kind, target, arrival)) => (kind, target, arrival),
            Some(Landing::Pane(key)) => return self.end_drag(from, drag, Some(key)),
            None => return self.end_drag(from, drag, None),
        };
        let placement = Placement::Tiled(PanePlace::Arriving(target, arrival));
        match self.open_pane(NewPane::of_kind(&kind), placement) {
            Ok(key) => {
                if let Some(process) = self.panels.get_mut(key) {
                    process.waiting_drags.push((from, drag));
                }
            }
            Err(error) => {
                eprintln!("telier: cannot open a pane of kind '{kind}': {error}");
                self.end_drag(from, drag, None);
            }
        }
    }

    /// Pane `key` is there: what was let go for it can be delivered.
    pub(super) fn end_waiting_drags(&mut self, key: PaneKey) {
        let waiting = self.panels.get_mut(key).map(|process| std::mem::take(&mut process.waiting_drags));
        for (from, drag) in waiting.unwrap_or_default() {
            self.end_drag(from, drag, Some(key));
        }
    }

    fn end_drag(&mut self, from: PaneKey, drag: u64, target: Option<PaneKey>) {
        let target = target.and_then(|key| self.workbench.address_of(key));
        self.panels.send_to(from, &ToPanel::DragEnd { drag, target });
    }

    /// Shows a file or folder that the panel of `from` opens, or the
    /// outside without `from`: in the pane of the workspace of `from` (or
    /// of the pane with the focus) that takes it most concretely and, of
    /// those, had the focus last; or else in a new one at its right, of the
    /// kind that takes it or, if none does, of the kind that opens it as
    /// its argument. Returns the pane that shows it.
    pub(super) fn open_content(
        &mut self,
        from: Option<PaneKey>,
        path: String,
        media_type: &str,
        new_tab: bool,
    ) -> Result<PaneKey, String> {
        let near = from.or_else(|| self.workbench.focused_pane());
        let concreteness = |ranges: &[String]| self.opener.concreteness(ranges, media_type);
        let workspace = near.and_then(|key| self.workbench.locate(key));
        let taker = self
            .workbench
            .panes()
            .map(|(key, _)| key)
            .filter(|&key| Some(key) != from && workspace.is_some() && self.workbench.locate(key) == workspace)
            .filter_map(|key| self.panels.get(key).map(|process| (key, process)))
            .filter_map(|(key, process)| Some((key, (concreteness(&process.accepts)?, process.focused_at))))
            .max_by_key(|(_, rank)| *rank)
            .map(|(key, _)| key);
        if let Some(key) = taker {
            self.deliver(key, path, media_type, new_tab)?;
            return Ok(key);
        }
        let kinds = self.panels.kinds();
        let (delivered, kind) = match kinds.taker(Taking::Content, concreteness) {
            Some(kind) => (true, kind),
            None => (
                false,
                kinds.taker(Taking::Argument, concreteness).ok_or(format!("no kind of pane shows {media_type}"))?,
            ),
        };
        let place = near.map_or(PanePlace::Column(usize::MAX), |key| PanePlace::Beside(key, Edge::Right));
        let arguments = match delivered {
            true => vec![],
            false => vec![path.clone()],
        };
        let new_pane = NewPane { arguments: &arguments, ..NewPane::of_kind(&kind) };
        let key = self
            .open_pane(new_pane, Placement::Tiled(place))
            .map_err(|error| format!("cannot open a pane of kind '{kind}': {error}"))?;
        if delivered {
            self.deliver(key, path, media_type, new_tab)?;
        }
        Ok(key)
    }

    /// Gives pane `key` a file to show, or keeps it for when it says hello.
    pub(super) fn deliver(
        &mut self,
        key: PaneKey,
        path: String,
        media_type: &str,
        new_tab: bool,
    ) -> Result<(), String> {
        let title = file_title(&path);
        let message = ToPanel::Deliver { path, media_type: Some(media_type.to_string()), new_tab };
        let connection = self.panels.get(key).and_then(|process| process.connection);
        let is_taken = connection.is_none_or(|connection| self.panels.connections.send(connection, &message));
        let process = self.panels.get_mut(key).ok_or_else(|| format!("pane {key} is not open"))?;
        if !is_taken {
            return Err(format!("pane {} does not respond", process.name));
        }
        process.title = title;
        // It gets it when it says hello.
        if connection.is_none() {
            process.pending_messages.push(message);
        }
        Ok(())
    }
}
