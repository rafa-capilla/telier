//! The pieces that come from libghostty-vt, through the C bridge in
//! `vt/shim.c`: the engine, the keyboard and the mouse. Each can be used
//! without the others.

mod bridge;
mod engine;
mod keys;
mod mouse;
mod png;

pub use engine::open;
pub use keys::open as open_keys;
pub use mouse::open as open_mouse;

use terminal_core::engine::Modes;

/// [`Modes`] as the bridge passes them (`MzModes` in `vt/shim.c`).
#[repr(C)]
#[derive(Default, Clone, Copy)]
struct MzModes {
    cursor_keys: u8,
    keypad_keys: u8,
    backarrow: u8,
    ignore_keypad_with_numlock: u8,
    alt_esc_prefix: u8,
    focus_events: u8,
    bracketed_paste: u8,
    kitty_flags: u8,
}

impl From<MzModes> for Modes {
    fn from(modes: MzModes) -> Modes {
        Modes {
            cursor_keys: modes.cursor_keys != 0,
            keypad_keys: modes.keypad_keys != 0,
            backarrow: modes.backarrow != 0,
            ignore_keypad_with_numlock: modes.ignore_keypad_with_numlock != 0,
            alt_esc_prefix: modes.alt_esc_prefix != 0,
            focus_events: modes.focus_events != 0,
            bracketed_paste: modes.bracketed_paste != 0,
            kitty_flags: modes.kitty_flags,
            ..Modes::default()
        }
    }
}

impl From<&Modes> for MzModes {
    fn from(modes: &Modes) -> MzModes {
        MzModes {
            cursor_keys: modes.cursor_keys.into(),
            keypad_keys: modes.keypad_keys.into(),
            backarrow: modes.backarrow.into(),
            ignore_keypad_with_numlock: modes.ignore_keypad_with_numlock.into(),
            alt_esc_prefix: modes.alt_esc_prefix.into(),
            focus_events: modes.focus_events.into(),
            bracketed_paste: modes.bracketed_paste.into(),
            kitty_flags: modes.kitty_flags,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn modes_through_the_bridge() {
        let modes = Modes { cursor_keys: true, bracketed_paste: true, kitty_flags: 5, ..Modes::default() };
        assert_eq!(Modes::from(MzModes::from(&modes)), modes);
    }

    #[test]
    fn osc_sequences_it_does_not_know_are_given_once() {
        let mut terminal = engine::open(10, 2, 0xffffff, 0, Box::new(|_| {})).unwrap();
        terminal.write(b"\x1b]0;a title\x07\x1b]7577;pid=1:mac=x\x1b\\\x1b]9999;\x07");
        assert_eq!(terminal.take_unknown_sequences(), [b"7577;pid=1:mac=x".to_vec(), b"9999;".to_vec()]);
        assert!(terminal.take_unknown_sequences().is_empty());
    }
}
