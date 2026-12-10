//! The mouse, for programs that ask for it (vim, htop…): what turns a
//! pointer event into the bytes they read. It follows the [`Modes`] the
//! engine reports, so any mouse works with any engine. Each one is listed
//! in the terminal panel; the user picks one in the configuration.

use crate::engine::{Geometry, Modes, MouseFormat, MouseTracking};

/// A pointer event, in pixels of the surface.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MouseEvent {
    pub action: Action,
    pub button: Option<Button>,
    pub x: f64,
    pub y: f64,
    pub shift: bool,
    pub ctrl: bool,
    pub alt: bool,
    /// Whether some button is held (for moves).
    pub any_pressed: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    Press,
    Release,
    Motion,
}

/// The buttons, numbered as libghostty does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum Button {
    Left = 1,
    Right = 2,
    Middle = 3,
    WheelUp = 4,
    WheelDown = 5,
}

pub trait Mouse {
    /// The bytes for this event; empty if the program does not want it.
    fn encode(&mut self, event: &MouseEvent, modes: &Modes, geometry: &Geometry) -> Vec<u8>;
}

pub type Open = fn() -> Result<Box<dyn Mouse>, String>;

/// Opens [`Basic`].
pub fn open_basic() -> Result<Box<dyn Mouse>, String> {
    Ok(Box::new(Basic { last: None }))
}

/// A small encoder with no dependencies: the SGR format, and the X10 one
/// for the rest.
pub struct Basic {
    /// The cell of the last move sent, not to repeat it.
    last: Option<(u16, u16)>,
}

impl Mouse for Basic {
    fn encode(&mut self, event: &MouseEvent, modes: &Modes, geometry: &Geometry) -> Vec<u8> {
        let wanted = match (modes.mouse_tracking, event.action) {
            (MouseTracking::None, _) => false,
            (MouseTracking::X10, action) => action == Action::Press,
            (MouseTracking::Normal, action) => action != Action::Motion,
            (MouseTracking::Button, Action::Motion) => event.any_pressed,
            _ => true,
        };
        if !wanted {
            return Vec::new();
        }
        let (column, row) = geometry.cell_at(event.x, event.y);
        if event.action == Action::Motion {
            if self.last == Some((column, row)) {
                return Vec::new();
            }
            self.last = Some((column, row));
        }
        let sgr = modes.mouse_format == MouseFormat::Sgr;
        let mut code: u32 = match event.button {
            Some(Button::Left) => 0,
            Some(Button::Middle) => 1,
            Some(Button::Right) => 2,
            Some(Button::WheelUp) => 64,
            Some(Button::WheelDown) => 65,
            None => 3,
        };
        // X10 has no release of a given button: it says "released" (3).
        if event.action == Action::Release && !sgr {
            code = 3;
        }
        if event.action == Action::Motion {
            code += 32;
        }
        if modes.mouse_tracking != MouseTracking::X10 {
            code += 4 * u32::from(event.shift) + 8 * u32::from(event.alt) + 16 * u32::from(event.ctrl);
        }
        let (x, y) = (column as u32 + 1, row as u32 + 1);
        if sgr {
            let end = if event.action == Action::Release { 'm' } else { 'M' };
            format!("\x1b[<{code};{x};{y}{end}").into_bytes()
        } else if x > 223 || y > 223 {
            // Out of what X10 can say.
            Vec::new()
        } else {
            vec![0x1b, b'[', b'M', 32 + code as u8, 32 + x as u8, 32 + y as u8]
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const GEOMETRY: Geometry =
        Geometry { width: 200, height: 100, cell_width: 10, cell_height: 20, padding: 0, columns: 20, rows: 5 };

    fn event(action: Action, button: Option<Button>, x: f64, y: f64) -> MouseEvent {
        MouseEvent { action, button, x, y, shift: false, ctrl: false, alt: false, any_pressed: button.is_some() }
    }

    fn modes(tracking: MouseTracking, format: MouseFormat) -> Modes {
        Modes { mouse_tracking: tracking, mouse_format: format, ..Modes::default() }
    }

    #[test]
    fn nothing_without_tracking() {
        let modes = Modes::default();
        assert!(Basic { last: None }
            .encode(&event(Action::Press, Some(Button::Left), 5.0, 5.0), &modes, &GEOMETRY)
            .is_empty());
    }

    #[test]
    fn sgr_and_x10() {
        let sgr = modes(MouseTracking::Normal, MouseFormat::Sgr);
        let mut basic = Basic { last: None };
        assert_eq!(
            basic.encode(&event(Action::Press, Some(Button::Left), 15.0, 25.0), &sgr, &GEOMETRY),
            b"\x1b[<0;2;2M"
        );
        assert_eq!(
            basic.encode(&event(Action::Release, Some(Button::Left), 15.0, 25.0), &sgr, &GEOMETRY),
            b"\x1b[<0;2;2m"
        );
        assert_eq!(
            basic.encode(&event(Action::Press, Some(Button::WheelUp), 0.0, 0.0), &sgr, &GEOMETRY),
            b"\x1b[<64;1;1M"
        );
        assert!(basic.encode(&event(Action::Motion, Some(Button::Left), 15.0, 25.0), &sgr, &GEOMETRY).is_empty());
        let x10 = modes(MouseTracking::Normal, MouseFormat::X10);
        assert_eq!(
            basic.encode(&event(Action::Press, Some(Button::Right), 0.0, 0.0), &x10, &GEOMETRY),
            [0x1b, b'[', b'M', 34, 33, 33]
        );
    }

    #[test]
    fn moves_once_per_cell() {
        let any = modes(MouseTracking::Any, MouseFormat::Sgr);
        let mut basic = Basic { last: None };
        assert_eq!(basic.encode(&event(Action::Motion, None, 5.0, 5.0), &any, &GEOMETRY), b"\x1b[<35;1;1M");
        assert!(basic.encode(&event(Action::Motion, None, 6.0, 6.0), &any, &GEOMETRY).is_empty());
    }
}
