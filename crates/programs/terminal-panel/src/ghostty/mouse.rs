//! libghostty's mouse encoder: every tracking mode and format, following
//! the modes it is given.

use terminal_core::engine::{Geometry, Modes};
use terminal_core::mouse::{Action, Mouse, MouseEvent};

enum MzMouse {}

extern "C" {
    fn mz_mouse_new() -> *mut MzMouse;
    fn mz_mouse_free(encoder: *mut MzMouse);
    #[allow(clippy::too_many_arguments)]
    fn mz_mouse_encode(
        encoder: *mut MzMouse,
        tracking: u8,
        format: u8,
        width: u32,
        height: u32,
        cell_width: u32,
        cell_height: u32,
        padding: u32,
        any_pressed: u8,
        action: u8,
        button: u8,
        modifiers: u16,
        x: f32,
        y: f32,
        out: *mut u8,
        capacity: usize,
        written: *mut usize,
    ) -> i32;
}

struct Ghostty {
    encoder: *mut MzMouse,
}

pub fn open() -> Result<Box<dyn Mouse>, String> {
    // SAFETY: no arguments; it returns an owned encoder or null.
    let encoder = unsafe { mz_mouse_new() };
    if encoder.is_null() {
        return Err("libghostty did not create the mouse encoder".into());
    }
    Ok(Box::new(Ghostty { encoder }))
}

impl Drop for Ghostty {
    fn drop(&mut self) {
        // SAFETY: `encoder` came from mz_mouse_new and is freed only here.
        unsafe { mz_mouse_free(self.encoder) };
    }
}

impl Mouse for Ghostty {
    fn encode(&mut self, event: &MouseEvent, modes: &Modes, geometry: &Geometry) -> Vec<u8> {
        // GhosttyMouseAction and GhosttyMods.
        let action = match event.action {
            Action::Press => 0,
            Action::Release => 1,
            Action::Motion => 2,
        };
        let modifiers = u16::from(event.shift) | u16::from(event.ctrl) << 1 | u16::from(event.alt) << 2;
        let mut out = [0u8; 128];
        let mut written = 0;
        // SAFETY: `encoder` is a live encoder; `out` holds `out.len()` bytes and
        // `written` is valid.
        let status = unsafe {
            mz_mouse_encode(
                self.encoder,
                modes.mouse_tracking as u8,
                modes.mouse_format as u8,
                geometry.width,
                geometry.height,
                geometry.cell_width,
                geometry.cell_height,
                geometry.padding,
                event.any_pressed.into(),
                action,
                event.button.map_or(0, |button| button as u8),
                modifiers,
                event.x as f32,
                event.y as f32,
                out.as_mut_ptr(),
                out.len(),
                &mut written,
            )
        };
        if status == 0 {
            out[..written.min(out.len())].to_vec()
        } else {
            Vec::new()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use terminal_core::engine::{MouseFormat, MouseTracking};
    use terminal_core::mouse::Button;

    #[test]
    fn encodes_like_a_terminal() {
        let geometry =
            Geometry { width: 200, height: 100, cell_width: 10, cell_height: 20, padding: 0, columns: 20, rows: 5 };
        let modes = Modes { mouse_tracking: MouseTracking::Normal, mouse_format: MouseFormat::Sgr, ..Modes::default() };
        let event = MouseEvent {
            action: Action::Press,
            button: Some(Button::Left),
            x: 15.0,
            y: 25.0,
            shift: false,
            ctrl: false,
            alt: false,
            any_pressed: true,
        };
        assert_eq!(open().unwrap().encode(&event, &modes, &geometry), b"\x1b[<0;2;2M");
        assert!(open().unwrap().encode(&event, &Modes::default(), &geometry).is_empty());
    }
}
