//! From the host's keys and pointer to what the engine takes.

use panel_toolkit::{KeyInput, MouseAction, MouseButton, MouseInput, ScrollInput};
use std::time::{Duration, Instant};
use web_engine_protocol::{Action, Button, Key, Modifiers, Mouse, PageId, ToEngine};

pub fn key(input: &KeyInput) -> Key {
    let modifiers = Modifiers { alt: input.alt, ctrl: input.ctrl, meta: input.meta, shift: input.shift };
    Key { name: input.key.clone(), code: input.code.clone(), text: input.text.clone(), modifiers }
}

const DOUBLE_CLICK: Duration = Duration::from_millis(400);
const DOUBLE_CLICK_REACH: f64 = 5.0;
const PIXELS_PER_LINE: f64 = 100.0 / 3.0;

/// The pointer over the page, with how many clicks in a row a press is.
#[derive(Debug, Default)]
pub struct Pointer {
    position: (f64, f64),
    last_press: Option<(Instant, MouseButton, (f64, f64), u32)>,
}

impl Pointer {
    /// The pointer over a page drawn below `top` pixels, at `scale` pixels
    /// per unit.
    pub fn event(&mut self, mouse: &MouseInput, scale: f64, top: f64, now: Instant) -> Mouse {
        self.position = (mouse.x, mouse.y - top);
        let (action, clicks) = match (mouse.action, mouse.button) {
            (MouseAction::Press, Some(button)) => (Action::Press, self.press(button, scale, now)),
            (MouseAction::Release, Some(_)) => (Action::Release, self.last_press.map_or(1, |(_, _, _, clicks)| clicks)),
            _ => (Action::Move, 0),
        };
        let button = mouse.button.map(|button| match button {
            MouseButton::Left => Button::Left,
            MouseButton::Middle => Button::Middle,
            MouseButton::Right => Button::Right,
        });
        let modifiers = Modifiers { alt: mouse.alt, ctrl: mouse.ctrl, meta: false, shift: mouse.shift };
        Mouse { action, button, x: self.position.0 as i32, y: self.position.1 as i32, clicks, modifiers }
    }

    fn press(&mut self, button: MouseButton, scale: f64, now: Instant) -> u32 {
        let (x, y) = self.position;
        let reach = DOUBLE_CLICK_REACH * scale.max(1.0);
        let clicks = match self.last_press {
            Some((when, last_button, (last_x, last_y), clicks))
                if last_button == button
                    && now.duration_since(when) < DOUBLE_CLICK
                    && (x - last_x).abs() < reach
                    && (y - last_y).abs() < reach =>
            {
                clicks % 3 + 1
            }
            _ => 1,
        };
        self.last_press = Some((now, button, (x, y), clicks));
        clicks
    }

    /// The wheel, turned where the pointer is. With Shift, what turns down
    /// goes to the right.
    pub fn wheel(&self, page: PageId, wheel: &ScrollInput) -> ToEngine {
        let (x, y) = (self.position.0 as i32, self.position.1 as i32);
        // Of who only says the lines.
        let down = match wheel.down == 0.0 && wheel.right == 0.0 {
            true => f64::from(wheel.lines) * PIXELS_PER_LINE,
            false => wheel.down,
        };
        let (right, down) = match wheel.shift && wheel.right == 0.0 {
            true => (down, 0.0),
            false => (wheel.right, down),
        };
        let modifiers = Modifiers { alt: wheel.alt, ctrl: wheel.ctrl, meta: false, shift: wheel.shift };
        ToEngine::Wheel { page, x, y, down: down.round() as i32, right: right.round() as i32, modifiers }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mouse(action: MouseAction, x: f64, y: f64) -> MouseInput {
        let button = (action != MouseAction::Move).then_some(MouseButton::Left);
        MouseInput { x, y, action, button, ..MouseInput::default() }
    }

    #[test]
    fn the_pointer_over_the_page() {
        let mut pointer = Pointer::default();
        let event = pointer.event(&mouse(MouseAction::Move, 200.0, 130.0), 2.0, 30.0, Instant::now());
        assert_eq!((event.x, event.y, event.action, event.button), (200, 100, Action::Move, None));
        let turned = |shift: bool| {
            let wheel = ScrollInput { down: -100.4, shift, ..ScrollInput::default() };
            let ToEngine::Wheel { x, down, right, .. } = pointer.wheel(1, &wheel) else { panic!("not a wheel") };
            (x, down, right)
        };
        assert_eq!([turned(false), turned(true)], [(200, -100, 0), (200, 0, -100)]);
    }

    #[test]
    fn clicks_in_a_row() {
        let mut pointer = Pointer::default();
        let start = Instant::now();
        let mut click = |x: f64, after: u64| {
            let when = start + Duration::from_millis(after);
            let press = pointer.event(&mouse(MouseAction::Press, x, 5.0), 1.0, 0.0, when);
            let release = pointer.event(&mouse(MouseAction::Release, x, 5.0), 1.0, 0.0, when);
            assert_eq!(press.clicks, release.clicks);
            press.clicks
        };
        assert_eq!([click(5.0, 0), click(6.0, 100), click(5.0, 200), click(5.0, 300)], [1, 2, 3, 1]);
        assert_eq!([click(50.0, 400), click(50.0, 1000)], [1, 1]);
    }
}
