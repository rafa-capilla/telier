//! The keyboard: renaming the workspace in front, moving among the panes
//! (the navigation), and the rest for the pane with the focus. What a key
//! does is in the table of [`crate::input::bindings`].

use super::pointer::modifiers_of;
use super::App;
use crate::input::bindings::{Action, Context, Trigger};
use crate::input::zones::Zone;
use crate::keys;
use crate::kind_picker::{KindPicker, PickerKey};
use crate::notice::Notice;
use crate::window_chrome::Stop;
use panel_protocol::ToPanel;
use std::time::Instant;
use winit::event::{ElementState, KeyEvent};
use winit::event_loop::ActiveEventLoop;
use winit::keyboard::{Key, KeyCode, NamedKey, PhysicalKey};
use winit::platform::modifier_supplement::KeyEventExtModifierSupplement;
use workbench::arranging::{Arrival, Target};
use workbench::commands::{NewPanePlace, PaneCommand, TilingCommand};
use workbench::geometry::Edge;
use workbench::open::PaneKey;
use workbench::tiling::Bounds;
use workbench_files::FileKind;

/// How far a key moves a divider, in logical pixels.
const DIVIDER_STEP: f64 = 20.0;

impl App {
    /// Tells the user something that went wrong.
    pub(super) fn tell(&mut self, error: &str) {
        eprintln!("telier: {error}");
        self.notice = Some(Notice::new(error, Instant::now()));
        self.redraw();
    }

    /// The user did something else.
    pub(super) fn forget_notice(&mut self) {
        if self.notice.take().is_some() {
            self.redraw();
        }
    }

    /// Gives the workspace in front the name typed.
    fn rename_front(&mut self, name: &str) -> Result<(), String> {
        let name = name.trim();
        if self.workbench.front_workspace().is_some_and(|workspace| workspace.name == name) {
            return Ok(());
        }
        // A loose workspace's file goes with its name.
        let old_file = self.change(|workbench, ports| workbench.rename_front_workspace(name, ports))?;
        if let Some(path) = old_file.and_then(|old| FileKind::Workspace.path(&old).ok()) {
            let _ = std::fs::remove_file(path);
        }
        Ok(())
    }

    /// Ends renaming the workspace in front: keeps the new name if `keep`
    /// and it is valid and free, otherwise the old one, and says why.
    pub(super) fn finish_renaming(&mut self, keep: bool) {
        let Some(name) = self.renaming.take() else { return };
        if keep {
            if let Err(error) = self.rename_front(&name) {
                self.tell(&error);
            }
        }
        self.refresh_tabs();
    }

    /// Keeps the new name; one that cannot be is left to be corrected.
    fn accept_name(&mut self) {
        let Some(name) = self.renaming.clone() else { return };
        match self.rename_front(&name) {
            Ok(()) => self.finish_renaming(false),
            Err(error) => self.tell(&error),
        }
    }

    /// A key while renaming: Enter keeps the name, Escape drops it.
    fn renaming_key(&mut self, key: &Key, text: Option<&str>) {
        match key {
            Key::Named(NamedKey::Enter) => self.accept_name(),
            Key::Named(NamedKey::Escape) => self.finish_renaming(false),
            Key::Named(NamedKey::Backspace) => {
                if let Some(name) = &mut self.renaming {
                    name.pop();
                }
            }
            _ => {
                if let (Some(name), Some(text)) = (&mut self.renaming, text) {
                    name.extend(text.chars().filter(|character| !character.is_control()));
                }
            }
        }
        self.redraw();
    }

    pub(super) fn key_event(&mut self, event: &KeyEvent, event_loop: &ActiveEventLoop) {
        if event.state != ElementState::Pressed {
            return;
        }
        self.forget_notice();
        if self.alert.is_some() {
            return self.alert_key(&event.logical_key, event_loop);
        }
        if self.renaming.is_some() {
            return self.renaming_key(&event.logical_key, event.text.as_deref());
        }
        if self.kind_picker.is_some() {
            return self.kind_picker_key(event, event_loop);
        }
        // Recording a shortcut, the pane gets them all.
        if let Some(grabbing) = self.pane_with_the_keys().filter(|&pane| self.grabbing_keys == Some(pane)) {
            return self.send_key(event, grabbing);
        }
        if self.shortcut_key(event, event_loop) {
            return;
        }
        if let Some(focused) = self.pane_with_the_keys() {
            self.send_key(event, focused);
        }
    }

    /// The pane that gets the keys: the one with the focus, unless the
    /// keys move among the panes or a part around them has the focus.
    pub(super) fn pane_with_the_keys(&self) -> Option<PaneKey> {
        self.workbench.focused().filter(|_| self.navigation.is_none() && self.focused_part.is_none())
    }

    /// The action of a key of the keyboard in the window, if it has one.
    /// The contexts of the part around the panes with the focus, if one
    /// has it, are the most concrete.
    fn key_action(&self, code: KeyCode) -> Option<Action> {
        let mut contexts = vec![Context::Window];
        if self.navigation.is_some() {
            contexts.push(Context::Navigation);
        }
        let focused = self.focused_part.map(|part| Zone::from(part).contexts()).unwrap_or_default();
        contexts.extend(focused.into_iter().filter(|&context| context != Context::Window));
        // No binding has Super.
        let modifiers = Some(self.modifiers).filter(|modifiers| !modifiers.super_key()).map(modifiers_of)?;
        self.bindings.find(&contexts, Trigger::Key(code), modifiers)
    }

    /// A key that is a shortcut, or any while navigating or with a part
    /// around the panes with the focus. Returns whether it was, and then it
    /// is not for the pane.
    fn shortcut_key(&mut self, event: &KeyEvent, event_loop: &ActiveEventLoop) -> bool {
        let keys_taken = self.navigation.is_some() || self.focused_part.is_some();
        let PhysicalKey::Code(code) = event.physical_key else { return keys_taken };
        let action = self.key_action(code);
        // Held down, a key that gave the keys to a pane does not write in it.
        if event.repeat
            && self.held_key == Some(code)
            && !matches!(
                action,
                Some(Action::FocusTowards(_) | Action::MoveDividerTowards(_) | Action::MoveDividerPieceTowards(_))
            )
        {
            return true;
        }
        self.held_key = None;
        let done = match action {
            Some(Action::Navigate) => self.start_navigation(),
            Some(Action::FocusTowards(edge)) => {
                self.move_towards(edge);
                true
            }
            Some(Action::FillHoleTowards(edge)) => {
                let room = self.chrome.layout_area();
                let beside = self.chosen_pane().and_then(|from| {
                    self.workbench.front_workspace()?.tiling.neighbour(Target::Pane(from), edge, room)
                });
                if let Some(Target::Hole(hole)) = beside {
                    self.run(TilingCommand::FillHole { hole, edge: edge.opposite() }, event_loop);
                }
                true
            }
            Some(Action::MoveDividerTowards(edge)) => {
                self.move_divider_towards(edge, false, event_loop);
                true
            }
            Some(Action::MoveDividerPieceTowards(edge)) => {
                self.move_divider_towards(edge, true, event_loop);
                true
            }
            Some(Action::ClosePane) => {
                if let Some(key) = self.chosen_pane() {
                    self.run(PaneCommand::Close(key), event_loop);
                }
                true
            }
            Some(Action::PickNewPane) => {
                self.pick_new_pane(None);
                true
            }
            Some(Action::OpenSettings) => {
                self.end_navigation();
                self.open_settings();
                true
            }
            Some(Action::EnterPane) => {
                match self.chosen_hole {
                    Some(hole) => self.pick_new_pane(Some(hole)),
                    None => self.end_navigation(),
                }
                true
            }
            Some(Action::PassKey) => {
                if let Some(key) = self.return_from_navigation() {
                    self.send_key(event, key);
                }
                true
            }
            Some(action) => self.act_on_focused_part(action, event_loop),
            None => false,
        };
        if done || keys_taken {
            self.held_key = Some(code);
        }
        done || keys_taken
    }

    /// Goes to what is towards `edge` of what is chosen: in the tiling, the
    /// pane or hole there; past its edge, the nearest part around the panes
    /// that the keys give the focus to, and from it on to the next or back
    /// to the tiling.
    fn move_towards(&mut self, edge: Edge) {
        if let Some(part) = self.focused_part {
            let Some(from) = self.chrome.focusable_rect(part) else { return };
            match self.chrome.stop_towards((from, Some(part)), edge, true) {
                Some(Stop::Part(next)) => self.focused_part = Some(next),
                Some(Stop::Pane(key)) => {
                    self.focused_part = None;
                    self.workbench.set_focus(key);
                }
                // A hole is chosen navigating.
                Some(Stop::Hole(hole)) if self.navigation.is_some() || self.start_navigation() => {
                    self.focused_part = None;
                    self.chosen_hole = Some(hole);
                }
                Some(Stop::Hole(_)) => {}
                None => {}
            }
        } else {
            let room = self.chrome.layout_area();
            match self.workbench.focus_towards(self.chosen_hole, edge, room) {
                // From a pane with the keys, a hole is chosen navigating.
                Some(Target::Hole(hole)) => {
                    if self.navigation.is_some() || self.start_navigation() {
                        self.chosen_hole = Some(hole);
                    }
                }
                Some(Target::Pane(_)) => self.chosen_hole = None,
                None => self.leave_tiling_towards(edge),
            }
        }
        self.send_focus();
        self.redraw();
    }

    /// From the pane or hole chosen at the edge of the tiling, to the
    /// nearest part around the panes towards `edge`.
    fn leave_tiling_towards(&mut self, edge: Edge) {
        let from = match self.chosen_hole {
            Some(chosen) => self.chrome.holes.iter().find(|(hole, _)| *hole == chosen).map(|&(_, rect)| rect),
            None => {
                let key = self.workbench.navigable_pane();
                self.chrome.panes.iter().find(|pane| Some(pane.key) == key).map(|pane| pane.rect)
            }
        };
        let Some(Stop::Part(part)) = from.and_then(|from| self.chrome.stop_towards((from, None), edge, false)) else {
            return;
        };
        self.chosen_hole = None;
        self.focused_part = Some(part);
    }

    /// Does `action` on the part around the panes with the focus, as the
    /// mouse does on it, giving the keys back to the pane first unless it
    /// only closes a tab. Whether a part had the focus.
    fn act_on_focused_part(&mut self, action: Action, event_loop: &ActiveEventLoop) -> bool {
        let Some(part) = self.focused_part else { return false };
        if action != Action::CloseTab {
            self.end_navigation();
        }
        let position = self.pointer.position;
        let effects = self
            .with_scene(None, position, |pointer, scene| pointer.act(action, &Zone::from(part), scene.front, scene));
        self.carry_out(None, effects.unwrap_or_default(), event_loop);
        true
    }

    /// Moves the divider at side `edge` of the chosen pane a step towards
    /// it, onto a line that goes on from it if one is within a step.
    fn move_divider_towards(&mut self, edge: Edge, alone: bool, event_loop: &ActiveEventLoop) {
        let room = self.chrome.layout_area();
        let Some(from) = self.chosen_pane() else { return };
        let Some(workspace) = self.workbench.front_workspace() else { return };
        let Some((handle, at)) = workspace.tiling.divider_beside(from, edge, alone, room) else { return };
        let step = DIVIDER_STEP * self.chrome.scale;
        let position = if edge.goes_after() { at + step } else { at - step };
        self.run(TilingCommand::MoveDivider { handle, position, snap_below: step }, event_loop);
    }

    /// The pane chosen while navigating, if a hole is not.
    fn chosen_pane(&self) -> Option<PaneKey> {
        self.workbench.navigable_pane().filter(|_| self.chosen_hole.is_none() && self.focused_part.is_none())
    }

    /// Opens the picker of a new pane, navigating if it was not: for
    /// `hole`, which is chosen, or else for what is chosen.
    pub(super) fn pick_new_pane(&mut self, hole: Option<Bounds>) {
        if self.navigation.is_none() && !self.start_navigation() {
            return;
        }
        if hole.is_some() {
            self.chosen_hole = hole;
        }
        self.kind_picker = Some(KindPicker::default());
        self.redraw();
    }

    /// Takes the keys from the pane with the focus. Returns false where
    /// there is no tiling to move in, or something blocks it.
    fn start_navigation(&mut self) -> bool {
        let Some(before) = self.workbench.focused() else { return false };
        if !self.workbench.focus_tiling() {
            return false;
        }
        self.navigation = Some(before);
        self.send_focus();
        self.redraw();
        true
    }

    /// A key with the picker of a new pane open: the arrows choose, what
    /// is typed filters, Enter opens the chosen kind as a click on its tile
    /// does, and Escape closes it.
    fn kind_picker_key(&mut self, event: &KeyEvent, event_loop: &ActiveEventLoop) {
        let Some(picker) = &mut self.kind_picker else { return };
        let kinds = &self.chrome.kinds;
        let key = match &event.logical_key {
            Key::Named(NamedKey::Escape) => {
                self.kind_picker = None;
                return self.redraw();
            }
            Key::Named(NamedKey::Enter) => {
                let Some(index) = picker.chosen_kind(kinds) else { return };
                let kind = kinds[index].clone();
                if let PhysicalKey::Code(code) = event.physical_key {
                    self.held_key = Some(code);
                }
                let place = match self.chosen_hole {
                    Some(hole) => NewPanePlace::Arriving(Target::Hole(hole), Arrival::Swap),
                    None => NewPanePlace::Beside(self.workbench.focused()),
                };
                self.end_navigation();
                return self.run(PaneCommand::New { kind, place }, event_loop);
            }
            Key::Named(NamedKey::ArrowLeft | NamedKey::ArrowUp) => PickerKey::Previous,
            Key::Named(NamedKey::ArrowRight | NamedKey::ArrowDown) => PickerKey::Next,
            Key::Named(NamedKey::Backspace) => PickerKey::Erase,
            _ => match event.text.as_deref() {
                Some(text) => PickerKey::Type(text),
                None => return,
            },
        };
        picker.press(key, kinds);
        self.redraw();
    }

    /// Gives the keys to the pane with the focus.
    pub(super) fn end_navigation(&mut self) {
        self.kind_picker = None;
        self.navigation = None;
        self.chosen_hole = None;
        self.focused_part = None;
        self.send_focus();
        self.redraw();
    }

    /// Gives the keys back to the pane that had them, if it is still in the
    /// workspace in front, and returns the one that gets them.
    fn return_from_navigation(&mut self) -> Option<PaneKey> {
        if let Some(before) = self.navigation {
            self.workbench.set_focus(before);
        }
        self.end_navigation();
        self.workbench.focused()
    }

    /// Gives a key to pane `key`.
    pub(super) fn send_key(&mut self, event: &KeyEvent, key: PaneKey) {
        let Some(mut input) = keys::input(&event.logical_key, event.text.as_deref(), self.modifiers) else { return };
        input.code = keys::code(&event.physical_key);
        input.base = keys::base(&event.key_without_modifiers());
        input.repeat = event.repeat;
        self.panels.send_to(key, &ToPanel::Key(input));
    }
}
