//! libghostty's key encoder: the legacy encoding and the Kitty keyboard
//! protocol, following the modes it is given.

use super::MzModes;
use panel_protocol::KeyInput;
use terminal_core::engine::Modes;
use terminal_core::keys::Keys;

enum MzKeys {}

extern "C" {
    fn mz_keys_new() -> *mut MzKeys;
    fn mz_keys_free(encoder: *mut MzKeys);
    #[allow(clippy::too_many_arguments)]
    fn mz_keys_encode(
        encoder: *mut MzKeys,
        modes: *const MzModes,
        key: u16,
        modifiers: u16,
        consumed: u16,
        action: u8,
        utf8: *const u8,
        length: usize,
        unshifted: u32,
        out: *mut u8,
        capacity: usize,
        written: *mut usize,
    ) -> i32;
    fn mz_paste_encode(
        data: *mut u8,
        length: usize,
        bracketed: u8,
        out: *mut u8,
        capacity: usize,
        written: *mut usize,
    ) -> i32;
}

// GHOSTTY_MODS_*
const SHIFT: u16 = 1 << 0;
const CTRL: u16 = 1 << 1;
const ALT: u16 = 1 << 2;
const SUPER: u16 = 1 << 3;
// GhosttyKeyAction
const PRESS: u8 = 1;
const REPEAT: u8 = 2;
// GhosttyResult
const OUT_OF_SPACE: i32 = -3;

/// The physical keys libghostty knows, by their W3C `code`, in the order of
/// `GhosttyKey` (from 1; 0 is unidentified).
const CODES: &[&str] = &[
    "Backquote",
    "Backslash",
    "BracketLeft",
    "BracketRight",
    "Comma",
    "Digit0",
    "Digit1",
    "Digit2",
    "Digit3",
    "Digit4",
    "Digit5",
    "Digit6",
    "Digit7",
    "Digit8",
    "Digit9",
    "Equal",
    "IntlBackslash",
    "IntlRo",
    "IntlYen",
    "KeyA",
    "KeyB",
    "KeyC",
    "KeyD",
    "KeyE",
    "KeyF",
    "KeyG",
    "KeyH",
    "KeyI",
    "KeyJ",
    "KeyK",
    "KeyL",
    "KeyM",
    "KeyN",
    "KeyO",
    "KeyP",
    "KeyQ",
    "KeyR",
    "KeyS",
    "KeyT",
    "KeyU",
    "KeyV",
    "KeyW",
    "KeyX",
    "KeyY",
    "KeyZ",
    "Minus",
    "Period",
    "Quote",
    "Semicolon",
    "Slash",
    "AltLeft",
    "AltRight",
    "Backspace",
    "CapsLock",
    "ContextMenu",
    "ControlLeft",
    "ControlRight",
    "Enter",
    "MetaLeft",
    "MetaRight",
    "ShiftLeft",
    "ShiftRight",
    "Space",
    "Tab",
    "Convert",
    "KanaMode",
    "NonConvert",
    "Delete",
    "End",
    "Help",
    "Home",
    "Insert",
    "PageDown",
    "PageUp",
    "ArrowDown",
    "ArrowLeft",
    "ArrowRight",
    "ArrowUp",
    "NumLock",
    "Numpad0",
    "Numpad1",
    "Numpad2",
    "Numpad3",
    "Numpad4",
    "Numpad5",
    "Numpad6",
    "Numpad7",
    "Numpad8",
    "Numpad9",
    "NumpadAdd",
    "NumpadBackspace",
    "NumpadClear",
    "NumpadClearEntry",
    "NumpadComma",
    "NumpadDecimal",
    "NumpadDivide",
    "NumpadEnter",
    "NumpadEqual",
    "NumpadMemoryAdd",
    "NumpadMemoryClear",
    "NumpadMemoryRecall",
    "NumpadMemoryStore",
    "NumpadMemorySubtract",
    "NumpadMultiply",
    "NumpadParenLeft",
    "NumpadParenRight",
    "NumpadSubtract",
    "NumpadSeparator",
    "NumpadUp",
    "NumpadDown",
    "NumpadRight",
    "NumpadLeft",
    "NumpadBegin",
    "NumpadHome",
    "NumpadEnd",
    "NumpadInsert",
    "NumpadDelete",
    "NumpadPageUp",
    "NumpadPageDown",
    "Escape",
    "F1",
    "F2",
    "F3",
    "F4",
    "F5",
    "F6",
    "F7",
    "F8",
    "F9",
    "F10",
    "F11",
    "F12",
    "F13",
    "F14",
    "F15",
    "F16",
    "F17",
    "F18",
    "F19",
    "F20",
    "F21",
    "F22",
    "F23",
    "F24",
    "F25",
    "Fn",
    "FnLock",
    "PrintScreen",
    "ScrollLock",
    "Pause",
    "BrowserBack",
    "BrowserFavorites",
    "BrowserForward",
    "BrowserHome",
    "BrowserRefresh",
    "BrowserSearch",
    "BrowserStop",
    "Eject",
    "LaunchApp1",
    "LaunchApp2",
    "LaunchMail",
    "MediaPlayPause",
    "MediaSelect",
    "MediaStop",
    "MediaTrackNext",
    "MediaTrackPrevious",
    "Power",
    "Sleep",
    "AudioVolumeDown",
    "AudioVolumeMute",
    "AudioVolumeUp",
    "WakeUp",
    "Copy",
    "Cut",
    "Paste",
];

/// The `GhosttyKey` for a W3C key code.
fn ghostty_key(code: &str) -> u16 {
    CODES.iter().position(|candidate| *candidate == code).map_or(0, |index| index as u16 + 1)
}

struct Ghostty {
    encoder: *mut MzKeys,
}

pub fn open() -> Result<Box<dyn Keys>, String> {
    // SAFETY: no arguments; it returns an owned encoder or null.
    let encoder = unsafe { mz_keys_new() };
    if encoder.is_null() {
        return Err("libghostty did not create the key encoder".into());
    }
    Ok(Box::new(Ghostty { encoder }))
}

impl Drop for Ghostty {
    fn drop(&mut self) {
        // SAFETY: `encoder` came from mz_keys_new and is freed only here.
        unsafe { mz_keys_free(self.encoder) };
    }
}

impl Keys for Ghostty {
    fn paste(&mut self, text: &str, modes: &Modes) -> Vec<u8> {
        let mut data = text.as_bytes().to_vec();
        let mut out = vec![0u8; data.len() + 16];
        let mut written = 0;
        // SAFETY: `data` and `out` are valid for their lengths, and `written`
        // for one usize; libghostty changes `data` in place.
        let status = unsafe {
            mz_paste_encode(
                data.as_mut_ptr(),
                data.len(),
                modes.bracketed_paste.into(),
                out.as_mut_ptr(),
                out.len(),
                &mut written,
            )
        };
        if status != 0 {
            return Vec::new();
        }
        out.truncate(written);
        out
    }

    fn encode(&mut self, key: &KeyInput, modes: &Modes) -> Vec<u8> {
        // The physical key; without one, the named key often has the same
        // name (Enter, ArrowUp, F1…).
        let code = key.code.as_deref().or(key.key.as_deref()).map_or(0, ghostty_key);
        let mut modifiers = 0;
        for (on, bit) in [(key.shift, SHIFT), (key.ctrl, CTRL), (key.alt, ALT), (key.meta, SUPER)] {
            if on {
                modifiers |= bit;
            }
        }
        // The text the layout produced; Shift went into it, if any.
        let text = key.text.as_deref().filter(|_| key.key.is_none()).unwrap_or("");
        let consumed = if !text.is_empty() && key.shift { SHIFT } else { 0 };
        let unshifted =
            key.base.as_deref().or(key.text.as_deref()).and_then(|text| text.chars().next()).map_or(0, u32::from);
        let action = if key.repeat { REPEAT } else { PRESS };
        let shim_modes = MzModes::from(modes);
        let mut out = vec![0u8; 128];
        loop {
            let mut written = 0;
            // SAFETY: `encoder` is a live encoder; `text` and `out` are valid for
            // their lengths, and `written` for one usize.
            let status = unsafe {
                mz_keys_encode(
                    self.encoder,
                    &shim_modes,
                    code,
                    modifiers,
                    consumed,
                    action,
                    text.as_ptr(),
                    text.len(),
                    unshifted,
                    out.as_mut_ptr(),
                    out.len(),
                    &mut written,
                )
            };
            match status {
                0 => {
                    out.truncate(written);
                    return out;
                }
                OUT_OF_SPACE if written > out.len() => out.resize(written, 0),
                _ => return Vec::new(),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn codes_match_ghostty() {
        assert_eq!(ghostty_key("Backquote"), 1);
        assert_eq!(ghostty_key("KeyA"), 20);
        assert_eq!(ghostty_key("Enter"), 58);
        assert_eq!(ghostty_key("ArrowUp"), 78);
        assert_eq!(ghostty_key("F1"), 121);
        assert_eq!(ghostty_key("Paste"), 175);
        assert_eq!(ghostty_key("Nope"), 0);
    }

    fn enc(key: KeyInput, modes: &Modes) -> Vec<u8> {
        open().unwrap().encode(&key, modes)
    }

    #[test]
    fn encodes_like_a_terminal() {
        let modes = Modes::default();
        let up = KeyInput { key: Some("ArrowUp".into()), code: Some("ArrowUp".into()), ..Default::default() };
        assert_eq!(enc(up.clone(), &modes), b"\x1b[A");
        assert_eq!(enc(up, &Modes { cursor_keys: true, ..modes }), b"\x1bOA");
        let interrupt =
            KeyInput { text: Some("c".into()), code: Some("KeyC".into()), ctrl: true, ..Default::default() };
        assert_eq!(enc(interrupt.clone(), &modes), [3]);
        assert_eq!(enc(interrupt, &Modes { kitty_flags: 1, ..modes }), b"\x1b[99;5u");
        let plain_a = KeyInput { text: Some("a".into()), code: Some("KeyA".into()), ..Default::default() };
        assert_eq!(enc(plain_a, &modes), b"a");
    }

    #[test]
    fn pastes() {
        let mut keys = open().unwrap();
        let modes = Modes::default();
        assert_eq!(keys.paste("a\nb\x1b", &modes), b"a\rb ");
        let bracketed = Modes { bracketed_paste: true, ..modes };
        assert_eq!(keys.paste("a\nb", &bracketed), b"\x1b[200~a\nb\x1b[201~");
    }
}
