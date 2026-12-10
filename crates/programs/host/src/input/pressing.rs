//! Pressing and letting go of a button: the action bound to the gesture
//! where it happens, or, on a pane's content, the panel gets it.

use super::bindings::{Action, Trigger};
use super::zones::{zone_at, FocusMeans, Zone};
use super::{Effect, MenuButton, Pointer, Press, Scene, DOUBLE_CLICK};
use crate::commands::{Command, HostCommand, WindowCommand};
use crate::window_chrome::TabLevel;
use crate::window_layout::BarButton;
use panel_protocol::{MouseAction, MouseButton};
use std::time::Instant;
use workbench::commands::{NewPanePlace, PaneCommand, TabCommand, TilingCommand};
use workbench::open::WorkspacePlace;

impl Pointer {
    pub fn pressed(&mut self, button: MouseButton, scene: &Scene, now: Instant) -> Vec<Effect> {
        let (x, y) = self.position;
        // Another button, in the middle of a drag, does nothing.
        if self.carried.is_some() {
            return Vec::new();
        }
        let Some(zone) = zone_at(scene.chrome, scene.border, x, y) else { return Vec::new() };
        let contexts = zone.contexts();
        let find = |trigger| scene.bindings.find(&contexts, trigger, scene.modifiers);
        let double = self.last_press.take().filter(|(last, at)| *last == zone && now - *at < DOUBLE_CLICK).is_some();
        if let Some(action) = find(Trigger::DoubleClick(button)).filter(|_| double) {
            self.press = None;
            return self.act(action, &zone, scene.front, scene);
        }
        self.last_press = Some((zone.clone(), now));
        let on_press = find(Trigger::Press(button));
        let drag = find(Trigger::Drag(button));
        self.press = Some(Press { button, zone: zone.clone(), from: (x, y), front: scene.front, drag });
        if let (Zone::PaneContent(key), None) = (&zone, on_press) {
            // The panel gets it, and the pointer until the button goes up.
            let focuses = scene.focused != Some(*key) && zone.focused_by().contains(&FocusMeans::Click);
            let mut effects: Vec<Effect> = match focuses {
                true => vec![PaneCommand::Focus(*key).into()],
                false => Vec::new(),
            };
            effects.extend(self.for_panel(scene, MouseAction::Press, Some(button)));
            self.captured = Some((*key, button));
            return effects;
        }
        if let Zone::PaneBarButton(..) = zone {
            self.hovered.bar_button = None;
        }
        on_press.map(|action| self.act(action, &zone, scene.front, scene)).unwrap_or_default()
    }

    pub fn released(&mut self, button: MouseButton, scene: &Scene) -> Vec<Effect> {
        if self.drag_button == Some(button) {
            self.drag_button = None;
            if let Some(drag) = self.drag.take() {
                return self.drop(drag, scene);
            }
        }
        if let Some((key, captured)) = self.captured.filter(|(_, captured)| *captured == button) {
            let mut effects = Vec::from_iter(self.for_panel(scene, MouseAction::Release, Some(captured)));
            self.captured = None;
            effects.extend(self.drop_carried(key, scene.chrome));
            return effects;
        }
        let (x, y) = self.position;
        match self.press.take().filter(|press| press.button == button) {
            // A click: let go on the zone it was pressed on.
            Some(press) if zone_at(scene.chrome, scene.border, x, y).as_ref() == Some(&press.zone) => {
                let contexts = press.zone.contexts();
                match scene.bindings.find(&contexts, Trigger::Click(button), scene.modifiers) {
                    Some(action) => self.act(action, &press.zone, press.front, scene),
                    None => Vec::new(),
                }
            }
            Some(_) => Vec::new(),
            None if button == MouseButton::Left => {
                self.for_panel(scene, MouseAction::Release, Some(button)).into_iter().collect()
            }
            None => Vec::new(),
        }
    }

    /// What `action` does on `zone`, with `front` in front when it was
    /// pressed; a drag starts elsewhere ([`Self::start_drag`]).
    pub fn act(&mut self, action: Action, zone: &Zone, front: Option<WorkspacePlace>, scene: &Scene) -> Vec<Effect> {
        let chrome = scene.chrome;
        let pane = match zone {
            Zone::PaneBar(pane) | Zone::FloatGrip(pane) => Some(pane.key),
            Zone::PaneBarButton(key, _) | Zone::PaneContent(key) => Some(*key),
            _ => None,
        };
        let command: Command = match (action, zone) {
            (Action::ResizeWindow, Zone::WindowBorder(border)) => return vec![Effect::ResizeWindow(*border)],
            (Action::MoveWindow, _) => return vec![Effect::MoveWindow],
            (Action::WindowMenu, _) => return vec![Effect::WindowMenu(self.position.0, self.position.1)],
            (Action::ProgramMenu, _) => return vec![Effect::OpenMenu(MenuButton::Program)],
            (Action::ProjectsMenu, _) => return vec![Effect::OpenMenu(MenuButton::Projects)],
            (Action::PaneMenu, _) => {
                return pane.map(|key| Effect::OpenMenu(MenuButton::Pane(key))).into_iter().collect()
            }
            (Action::NextTheme, _) => WindowCommand::NextTheme.into(),
            (Action::OpenSettings, _) => HostCommand::OpenSettings.into(),
            (Action::MinimizeWindow, _) => WindowCommand::Minimize.into(),
            (Action::MaximizeWindow, _) => WindowCommand::Maximize.into(),
            (Action::Quit, _) => WindowCommand::Quit.into(),
            (Action::ShowTab, Zone::Tab(TabLevel::Project, index)) => TabCommand::ShowGroup(*index).into(),
            (Action::ShowTab, Zone::Tab(TabLevel::Workspace(group), index)) => {
                TabCommand::ShowWorkspace((*group, *index)).into()
            }
            (Action::RenameTab, Zone::Tab(TabLevel::Workspace(group), index)) if front == Some((*group, *index)) => {
                HostCommand::Rename.into()
            }
            (Action::CloseTab, Zone::Tab(level, index) | Zone::TabClose(level, index)) => match level {
                TabLevel::Project => TabCommand::CloseGroup(*index).into(),
                TabLevel::Workspace(group) => TabCommand::CloseWorkspace((*group, *index)).into(),
            },
            (Action::NewWorkspace, Zone::TabPlus(TabLevel::Workspace(group))) => {
                TabCommand::NewWorkspace(*group).into()
            }
            (Action::NewPane | Action::NewPaneAfterAll, Zone::NewPane(index)) => {
                let Some(kind) = chrome.kinds.get(*index).cloned() else { return Vec::new() };
                let beside = scene.focused.filter(|_| action == Action::NewPane);
                PaneCommand::New { kind, place: NewPanePlace::Beside(beside) }.into()
            }
            (Action::EqualizeDivider, Zone::Divider(handle)) => TilingCommand::EqualizeDivider(handle.clone()).into(),
            (Action::PickInHole, Zone::Hole(index)) => match chrome.holes.get(*index) {
                Some(&(hole, _)) => HostCommand::PickNewPane(Some(hole)).into(),
                None => return Vec::new(),
            },
            (Action::FillHole, Zone::HoleSide(index, edge)) => match chrome.holes.get(*index) {
                Some(&(hole, _)) => TilingCommand::FillHole { hole, edge: *edge }.into(),
                None => return Vec::new(),
            },
            (Action::FocusPane, _) => match pane {
                Some(key) => PaneCommand::Focus(key).into(),
                None => return Vec::new(),
            },
            (Action::PressControl, Zone::PaneBarButton(key, BarButton::Control(index))) => {
                HostCommand::PressControl(*key, *index).into()
            }
            (Action::TogglePin, _) => match pane {
                Some(key) => PaneCommand::TogglePinned(key).into(),
                None => return Vec::new(),
            },
            (Action::ClosePane, _) => match pane {
                Some(key) => PaneCommand::Close(key).into(),
                None => return Vec::new(),
            },
            _ => return Vec::new(),
        };
        vec![Effect::Run(command)]
    }
}
