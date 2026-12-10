//! The mouse of each window, the main one or a separate one: winit's
//! events to [`crate::input`], and
//! what it gives back carried out. What a gesture does is decided there;
//! here, only the window, the panels and the menus are reached.

use super::window::resize_direction;
use super::App;
use crate::input::bindings::Modifiers;
use crate::input::{Effect, MenuButton, Pointer, Scene};
use crate::window_layout::BarButton;
use panel_protocol::{MouseButton as PointerButton, ScrollInput};
use std::time::Instant;
use winit::dpi::PhysicalPosition;
use winit::event::{ElementState, MouseButton, MouseScrollDelta};
use winit::event_loop::ActiveEventLoop;
use winit::keyboard::ModifiersState;
use winit::window::CursorIcon;
use workbench::open::PaneKey;

/// Mouse wheel units per line, for wheels that report pixels.
const PIXELS_PER_LINE: f64 = 16.0;
/// Lines per wheel notch.
const LINES_PER_NOTCH: f64 = 3.0;
/// Pixels per notch, before the scale.
const PIXELS_PER_NOTCH: f64 = 100.0;

pub(super) fn modifiers_of(state: ModifiersState) -> Modifiers {
    Modifiers { shift: state.shift_key(), ctrl: state.control_key(), alt: state.alt_key() }
}

impl App {
    /// The pointer of `window`: the main one, or the separate window of a
    /// pane.
    pub(super) fn pointer_of(&mut self, window: Option<PaneKey>) -> Option<&mut Pointer> {
        match window {
            None => Some(&mut self.pointer),
            Some(key) => self
                .separate_windows
                .iter_mut()
                .find(|separate| separate.key == key)
                .map(|separate| &mut separate.pointer),
        }
    }

    /// `window` as the input sees it, with the pointer at `(x, y)`.
    pub(super) fn with_scene<Output>(
        &mut self,
        window: Option<PaneKey>,
        (x, y): (f64, f64),
        input: impl FnOnce(&mut Pointer, &Scene) -> Output,
    ) -> Option<Output> {
        let border = self.border_at(window, x, y);
        let separate_chrome = match window {
            Some(key) => Some(self.separate_window(key)?.chrome(self.chrome.own_frame)),
            None => None,
        };
        let (front, focused) = match window {
            Some(key) => (None, Some(key)),
            None => match self.workbench.workshop() {
                Some(_) => (None, self.workbench.focused()),
                None => (
                    self.workbench.front_group().map(|group| (self.workbench.front_group_index(), group.front)),
                    self.workbench.focused(),
                ),
            },
        };
        let panels = &self.panels;
        let panel_cursor = |key| panels.get(key).and_then(|process| process.pointer);
        let scene = Scene {
            bindings: &self.bindings,
            chrome: separate_chrome.as_ref().unwrap_or(&self.chrome),
            front,
            focused,
            border,
            tabs: self.window_state.tabs,
            modifiers: modifiers_of(self.modifiers),
            panel_cursor: &panel_cursor,
        };
        let pointer = match window {
            None => &mut self.pointer,
            Some(key) => &mut self.separate_windows.iter_mut().find(|separate| separate.key == key)?.pointer,
        };
        Some(input(pointer, &scene))
    }

    pub(super) fn pointer_moved(&mut self, window: Option<PaneKey>, x: f64, y: f64, event_loop: &ActiveEventLoop) {
        if self.alert.is_some() || self.menu.is_some() {
            // Under an alert or a menu nothing else is lit, like the button
            // that opened it.
            if let Some(pointer) = self.pointer_of(window) {
                pointer.position = (x, y);
                if pointer.leave_window() {
                    self.redraw_pane(window);
                }
            }
            match self.alert {
                Some(_) if window.is_none() => self.hover_alert(x, y),
                Some(_) => {}
                None => self.hover_menu(window, x, y),
            }
            return self.set_cursor(window, CursorIcon::Default);
        }
        let effects = self.with_scene(window, (x, y), |pointer, scene| pointer.moved((x, y), scene));
        self.carry_out(window, effects.unwrap_or_default(), event_loop);
    }

    /// The pointer left `window`: nothing in it is lit.
    pub(super) fn pointer_left(&mut self, window: Option<PaneKey>) {
        if self.pointer_of(window).is_some_and(|pointer| pointer.leave_window()) {
            self.redraw_pane(window);
        }
    }

    pub(super) fn button_changed(
        &mut self,
        window: Option<PaneKey>,
        state: ElementState,
        button: MouseButton,
        event_loop: &ActiveEventLoop,
    ) {
        let button = match button {
            MouseButton::Left => PointerButton::Left,
            MouseButton::Middle => PointerButton::Middle,
            MouseButton::Right => PointerButton::Right,
            _ => return,
        };
        let Some(position) = self.pointer_of(window).map(|pointer| pointer.position) else { return };
        if self.alert.is_some() {
            // Only its buttons take the pointer, and only in the main window.
            if (window, button, state) == (None, PointerButton::Left, ElementState::Pressed) {
                self.click_alert(position.0, position.1, event_loop);
            }
            return;
        }
        if state == ElementState::Pressed {
            // The mouse gives the keys back to a pane.
            if self.navigation.is_some() || self.focused_part.is_some() {
                self.end_navigation();
            }
            self.forget_notice();
        }
        if (button, state) == (PointerButton::Left, ElementState::Pressed) {
            self.finish_renaming(true);
            if self.menu.is_some() {
                return self.click_menu(window, position.0, position.1, event_loop);
            }
        }
        let effects = self.with_scene(window, position, |pointer, scene| match state {
            ElementState::Pressed => pointer.pressed(button, scene, Instant::now()),
            ElementState::Released => pointer.released(button, scene),
        });
        self.carry_out(window, effects.unwrap_or_default(), event_loop);
    }

    /// What the wheel turned, in `window`.
    pub(super) fn wheel_input(&mut self, window: Option<PaneKey>, delta: MouseScrollDelta) -> Option<ScrollInput> {
        let scale = match window {
            Some(key) => self.separate_window(key)?.scale,
            None => self.chrome.scale,
        };
        let (lines, right, down) = match delta {
            MouseScrollDelta::LineDelta(right, up) => {
                let pixels = |notches: f32| -f64::from(notches) * PIXELS_PER_NOTCH * scale;
                (-f64::from(up) * LINES_PER_NOTCH, pixels(right), pixels(up))
            }
            MouseScrollDelta::PixelDelta(position) => {
                (-position.y / (PIXELS_PER_LINE * scale), -position.x, -position.y)
            }
        };
        let Modifiers { shift, ctrl, alt } = modifiers_of(self.modifiers);
        let lines = self.pointer_of(window)?.turn_wheel(lines);
        Some(ScrollInput { lines, right, down, shift, ctrl, alt })
    }

    pub(super) fn wheel_turned(
        &mut self,
        window: Option<PaneKey>,
        delta: MouseScrollDelta,
        event_loop: &ActiveEventLoop,
    ) {
        if self.alert.is_some() {
            return;
        }
        let Some(wheel) = self.wheel_input(window, delta) else { return };
        let Some(position) = self.pointer_of(window).map(|pointer| pointer.position) else { return };
        let effects = self.with_scene(window, position, |pointer, scene| pointer.scroll(wheel, scene.chrome));
        self.carry_out(window, effects.unwrap_or_default(), event_loop);
    }

    /// Does what the input of `window` gave back.
    pub(super) fn carry_out(&mut self, window: Option<PaneKey>, effects: Vec<Effect>, event_loop: &ActiveEventLoop) {
        for effect in effects {
            match effect {
                Effect::Run(command) => self.run(command, event_loop),
                Effect::Mouse(key, input) => self.panels.send_to(key, &panel_protocol::ToPanel::Mouse(input)),
                Effect::Scroll(key, wheel) => self.panels.send_to(key, &panel_protocol::ToPanel::Scroll(wheel)),
                Effect::ContentDropped { from, drag, landing } => self.land(from, drag, landing),
                Effect::Cursor(cursor) => self.set_cursor(window, cursor),
                Effect::Redraw => self.redraw_pane(window),
                Effect::Refresh => self.refresh(),
                Effect::SaveWindowState => self.window_state.save(),
                Effect::OpenMenu(button) => self.open_menu(window, button),
                // Moving and resizing the window is the compositor's.
                Effect::MoveWindow => {
                    if let Some(Err(error)) = self.winit_window(window).map(|shown| shown.drag_window()) {
                        eprintln!("telier: cannot move the window: {error}");
                    }
                }
                Effect::ResizeWindow(border) => {
                    let resized =
                        self.winit_window(window).map(|shown| shown.drag_resize_window(resize_direction(border)));
                    if let Some(Err(error)) = resized {
                        eprintln!("telier: cannot resize the window: {error}");
                    }
                }
                Effect::WindowMenu(x, y) => {
                    if let Some(shown) = self.winit_window(window) {
                        shown.show_window_menu(PhysicalPosition::new(x, y));
                    }
                }
            }
        }
    }

    fn open_menu(&mut self, window: Option<PaneKey>, button: MenuButton) {
        match button {
            MenuButton::Program => self.open_program_menu(),
            MenuButton::Projects => self.open_menu_of_choices(),
            MenuButton::Pane(key) => {
                let anchor = match window {
                    Some(separate) => {
                        self.separate_window(separate).map(|shown| shown.slot().bar_button(BarButton::Menu))
                    }
                    None => self.chrome.pane(key).map(|pane| pane.bar_button(BarButton::Menu)),
                };
                self.open_pane_menu(key, window, anchor.unwrap_or_default())
            }
        }
    }
}
