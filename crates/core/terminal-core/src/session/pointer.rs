//! The pointer and the wheel: what goes to the program (when it takes the
//! mouse), what selects, and dragging a selection past the edge.

use super::{ExitKey, Request, Session};
use crate::engine::{Autoscroll, MouseTracking, Select};
use crate::mouse::{Action, Button, MouseEvent};
use crate::paint::ExitButton;
use panel_protocol::{Clipboard, MouseAction, MouseButton, MouseInput};
use pixel_canvas::ScrollBarPointer;
use std::time::Instant;

pub struct Pointer {
    /// In pixels of the panel.
    position: (f64, f64),
    held: Option<Button>,
    /// A press went to the selection, not to the program.
    selecting: bool,
    /// The pointer shape asked of the host.
    shape: &'static str,
    /// A drag past the edge scrolls while this is on.
    autoscroll: Autoscroll,
    /// When the session started, to time double and triple clicks.
    started: Instant,
    pub(super) scroll_bar: ScrollBarPointer,
}

impl Default for Pointer {
    fn default() -> Pointer {
        Pointer {
            position: (0.0, 0.0),
            held: None,
            selecting: false,
            shape: "",
            autoscroll: Autoscroll::None,
            started: Instant::now(),
            scroll_bar: ScrollBarPointer::default(),
        }
    }
}

/// What a press does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PressRoute {
    Program,
    Select,
    PastePrimary,
    Nothing,
}

/// What the wheel does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WheelRoute {
    /// To the program that takes the mouse, as buttons 4 and 5.
    ProgramButtons,
    /// A full-screen program without the mouse has no scrollback: it gets
    /// arrows, as in other terminals (alternate scroll).
    Arrows,
    Scrollback,
}

/// What a press does; with the program's mouse on, Shift keeps the pointer
/// for the terminal.
pub fn route_press(button: Option<Button>, program_tracks: bool, shift: bool) -> PressRoute {
    if program_tracks && !shift {
        return PressRoute::Program;
    }
    match button {
        Some(Button::Left) => PressRoute::Select,
        Some(Button::Middle) => PressRoute::PastePrimary,
        _ => PressRoute::Nothing,
    }
}

pub fn route_wheel(program_tracks: bool, alt_screen: bool) -> WheelRoute {
    match (program_tracks, alt_screen) {
        (true, _) => WheelRoute::ProgramButtons,
        (false, true) => WheelRoute::Arrows,
        (false, false) => WheelRoute::Scrollback,
    }
}

impl Session {
    /// The wheel, in lines (up is negative); true if the screen changes.
    pub fn scroll(&mut self, lines: i32) -> bool {
        match route_wheel(self.program_tracks(), self.pieces.engine.alt_screen()) {
            WheelRoute::ProgramButtons => {
                let button = if lines < 0 { Button::WheelUp } else { Button::WheelDown };
                let (x, y) = self.pointer.position;
                let mouse = MouseInput { x, y, ..Default::default() };
                for _ in 0..lines.unsigned_abs() {
                    self.report(Action::Press, Some(button), &mouse);
                }
                false
            }
            WheelRoute::Arrows => {
                let arrow: &[u8] = if lines < 0 { b"\x1b[A" } else { b"\x1b[B" };
                self.send(&arrow.repeat(lines.unsigned_abs() as usize));
                false
            }
            WheelRoute::Scrollback => {
                self.pieces.engine.scroll(lines);
                true
            }
        }
    }

    /// A pointer event; true if the screen changes.
    pub fn mouse(&mut self, mouse: &MouseInput) -> bool {
        self.pointer.position = (mouse.x, mouse.y);
        self.update_shape();
        if let Some(first) = self.pointer.scroll_bar.pointer(mouse.x, mouse.y, mouse.holds_left()) {
            self.scroll_to(first);
            return true;
        }
        let button = mouse.button.map(|pressed| match pressed {
            MouseButton::Left => Button::Left,
            MouseButton::Middle => Button::Middle,
            MouseButton::Right => Button::Right,
        });
        let to_program = self.program_tracks() && !mouse.shift;
        if mouse.action == MouseAction::Press && button == Some(Button::Left) && self.press_exit_button(mouse) {
            return true;
        }
        match mouse.action {
            MouseAction::Press => {
                self.pointer.held = button;
                self.pointer.selecting = false;
                match route_press(button, self.program_tracks(), mouse.shift) {
                    PressRoute::Program => {
                        self.report(Action::Press, button, mouse);
                        false
                    }
                    PressRoute::Select => {
                        self.pointer.selecting = true;
                        let time_in_nanoseconds = self.pointer.started.elapsed().as_nanos() as u64;
                        self.select(Select::Press { time_in_nanoseconds }, mouse.x, mouse.y);
                        // A double or triple click selects at once.
                        self.copy(Clipboard::Primary);
                        true
                    }
                    PressRoute::PastePrimary => {
                        self.requests.push(Request::Paste(Clipboard::Primary));
                        false
                    }
                    PressRoute::Nothing => false,
                }
            }
            MouseAction::Move if self.pointer.held == Some(Button::Left) && self.pointer.selecting => {
                self.select(Select::Drag, mouse.x, mouse.y);
                true
            }
            MouseAction::Move => {
                if to_program {
                    self.report(Action::Motion, self.pointer.held, mouse);
                }
                false
            }
            MouseAction::Release => {
                self.pointer.held = None;
                self.set_autoscroll(Autoscroll::None);
                if self.pointer.selecting && button == Some(Button::Left) {
                    self.pointer.selecting = false;
                    self.select(Select::Release, mouse.x, mouse.y);
                    self.copy(Clipboard::Primary);
                    return true;
                }
                if to_program {
                    self.report(Action::Release, button, mouse);
                }
                false
            }
        }
    }

    /// Shows the scrollback from row `first`.
    fn scroll_to(&mut self, first: usize) {
        let Some(now) = self.pieces.engine.scrollback() else { return };
        let rows = first as i64 - now.first as i64;
        // 0 would go to the bottom.
        if rows != 0 {
            self.pieces.engine.scroll(rows.clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32);
        }
    }

    /// A press on a button of the exit line, if there is one under it.
    fn press_exit_button(&mut self, mouse: &MouseInput) -> bool {
        let Some(exit_line) = self.exit_line.as_mut().filter(|_| self.search.is_none()) else { return false };
        let key = match self.exit_buttons.at(mouse.x, mouse.y) {
            Some(ExitButton::Enter) => ExitKey::Enter,
            Some(ExitButton::Close) => ExitKey::Close,
            None => return false,
        };
        self.after_exit = exit_line.key(key);
        true
    }

    /// On the clock's tick: a selection dragged past the edge scrolls.
    pub(super) fn autoscroll_tick(&mut self) {
        if self.pointer.autoscroll == Autoscroll::None || self.pointer.held != Some(Button::Left) {
            return;
        }
        let geometry = self.geometry();
        let (x, y) = self.pointer.position;
        let selection = self.pieces.engine.select_tick(x, y, &geometry);
        self.set_autoscroll(if selection.selected { selection.autoscroll } else { Autoscroll::None });
    }

    fn program_tracks(&self) -> bool {
        self.pieces.engine.modes().mouse_tracking != MouseTracking::None
    }

    /// Sends a pointer event to the program, if it takes the mouse.
    fn report(&mut self, action: Action, button: Option<Button>, mouse: &MouseInput) {
        let modes = self.pieces.engine.modes();
        if modes.mouse_tracking == MouseTracking::None {
            return;
        }
        let event = MouseEvent {
            action,
            button,
            x: mouse.x,
            y: mouse.y,
            shift: mouse.shift,
            ctrl: mouse.ctrl,
            alt: mouse.alt,
            any_pressed: self.pointer.held.is_some(),
        };
        let bytes = self.pieces.mouse.encode(&event, &modes, &self.geometry());
        self.send(&bytes);
    }

    fn select(&mut self, step: Select, x: f64, y: f64) {
        let geometry = self.geometry();
        let selection = self.pieces.engine.select(step, x, y, &geometry);
        self.set_autoscroll(if step == Select::Drag { selection.autoscroll } else { Autoscroll::None });
    }

    fn set_autoscroll(&mut self, autoscroll: Autoscroll) {
        self.pointer.autoscroll = autoscroll;
        self.timer.autoscroll(autoscroll != Autoscroll::None);
    }

    /// Tells the host which pointer to show: the program's if it takes the
    /// mouse, otherwise the text one.
    fn update_shape(&mut self) {
        let shape = if self.program_tracks() { "default" } else { "text" };
        if shape != self.pointer.shape {
            self.pointer.shape = shape;
            self.requests.push(Request::Pointer(shape));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn presses_go_to_the_program_unless_shift_keeps_them() {
        let cases = [
            (Some(Button::Left), true, false, PressRoute::Program),
            (Some(Button::Middle), true, false, PressRoute::Program),
            (Some(Button::Left), true, true, PressRoute::Select),
            (Some(Button::Left), false, false, PressRoute::Select),
            (Some(Button::Middle), false, false, PressRoute::PastePrimary),
            (Some(Button::Right), false, false, PressRoute::Nothing),
        ];
        for (button, program_tracks, shift, route) in cases {
            assert_eq!(route_press(button, program_tracks, shift), route, "{button:?} {program_tracks} {shift}");
        }
    }

    #[test]
    fn the_wheel_goes_to_the_program_then_to_arrows_then_to_the_scrollback() {
        assert_eq!(route_wheel(true, true), WheelRoute::ProgramButtons);
        assert_eq!(route_wheel(true, false), WheelRoute::ProgramButtons);
        assert_eq!(route_wheel(false, true), WheelRoute::Arrows);
        assert_eq!(route_wheel(false, false), WheelRoute::Scrollback);
    }
}
