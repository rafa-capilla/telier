//! The keyboard: what turns a keypress into the bytes the program reads. It
//! follows the [`Modes`] the engine reports, so any keyboard works with any
//! engine. Each one is listed in the terminal panel; the user picks one in
//! the configuration.

use crate::engine::Modes;
use panel_protocol::KeyInput;

pub trait Keys {
    /// The bytes for this keypress; empty if it sends nothing.
    fn encode(&mut self, key: &KeyInput, modes: &Modes) -> Vec<u8>;
    /// The bytes for pasted text: without control characters that could
    /// act on their own, and between brackets if the program asked.
    fn paste(&mut self, text: &str, modes: &Modes) -> Vec<u8>;
}

pub type Open = fn() -> Result<Box<dyn Keys>, String>;

/// Opens [`Basic`].
pub fn open_basic() -> Result<Box<dyn Keys>, String> {
    Ok(Box::new(Basic))
}

/// A small xterm-style encoder, with no dependencies: the named keys with
/// their modifiers, Ctrl and Alt with text, and cursor key application mode.
/// No Kitty keyboard protocol.
pub struct Basic;

impl Keys for Basic {
    fn paste(&mut self, text: &str, modes: &Modes) -> Vec<u8> {
        // Like libghostty: unsafe control characters become spaces; without
        // brackets, newlines are carriage returns.
        let clean: String = text
            .chars()
            .map(|character| match character {
                '\n' if !modes.bracketed_paste => '\r',
                '\n' | '\r' | '\t' => character,
                control if control.is_control() => ' ',
                other => other,
            })
            .collect();
        if modes.bracketed_paste {
            format!("\x1b[200~{clean}\x1b[201~").into_bytes()
        } else {
            clean.into_bytes()
        }
    }

    fn encode(&mut self, key: &KeyInput, modes: &Modes) -> Vec<u8> {
        // xterm's modifier parameter: 1 + Shift + 2·Alt + 4·Ctrl.
        let modifier_code = 1 + u8::from(key.shift) + 2 * u8::from(key.alt) + 4 * u8::from(key.ctrl);
        let csi = |parameter: &str, end: char| match (modifier_code, parameter) {
            (1, _) => format!("\x1b[{parameter}{end}"),
            (_, "") => format!("\x1b[1;{modifier_code}{end}"),
            _ => format!("\x1b[{parameter};{modifier_code}{end}"),
        };
        // Arrows, Home, End and F1–F4: SS3 when unmodified (and, for arrows
        // and Home/End, only in application mode).
        let ss3 = |end: char, app: bool| if modifier_code == 1 && app { format!("\x1bO{end}") } else { csi("", end) };
        let mut out = Vec::new();
        let named = match key.key.as_deref() {
            Some("ArrowUp") => ss3('A', modes.cursor_keys),
            Some("ArrowDown") => ss3('B', modes.cursor_keys),
            Some("ArrowRight") => ss3('C', modes.cursor_keys),
            Some("ArrowLeft") => ss3('D', modes.cursor_keys),
            Some("Home") => ss3('H', modes.cursor_keys),
            Some("End") => ss3('F', modes.cursor_keys),
            Some("F1") => ss3('P', true),
            Some("F2") => ss3('Q', true),
            Some("F3") => ss3('R', true),
            Some("F4") => ss3('S', true),
            Some(function_key) if function_key.starts_with('F') && function_key.len() > 1 => {
                let number = match &function_key[1..] {
                    "5" => "15",
                    "6" => "17",
                    "7" => "18",
                    "8" => "19",
                    "9" => "20",
                    "10" => "21",
                    "11" => "23",
                    "12" => "24",
                    _ => return out,
                };
                csi(number, '~')
            }
            Some("Insert") => csi("2", '~'),
            Some("Delete") => csi("3", '~'),
            Some("PageUp") => csi("5", '~'),
            Some("PageDown") => csi("6", '~'),
            Some("Tab") if key.shift => "\x1b[Z".into(),
            Some(name) => {
                let byte = match name {
                    "Enter" => b'\r',
                    "Tab" => b'\t',
                    "Escape" => 0x1b,
                    "Backspace" if key.ctrl || modes.backarrow => 0x08,
                    "Backspace" => 0x7f,
                    _ => return out,
                };
                if key.alt {
                    out.push(0x1b);
                }
                out.push(byte);
                return out;
            }
            None => String::new(),
        };
        if !named.is_empty() {
            return named.into_bytes();
        }
        let Some(text) = key.text.as_deref() else { return out };
        if key.alt {
            out.push(0x1b);
        }
        if key.ctrl {
            match text.chars().next().unwrap_or('\0') {
                letter @ ('a'..='z' | 'A'..='Z') => out.push((letter.to_ascii_lowercase() as u8) & 0x1f),
                ' ' | '@' | '2' => out.push(0),
                '[' | '3' => out.push(0x1b),
                '\\' | '4' => out.push(0x1c),
                ']' | '5' => out.push(0x1d),
                '^' | '6' => out.push(0x1e),
                '_' | '-' | '7' => out.push(0x1f),
                '?' | '8' => out.push(0x7f),
                _ => return Vec::new(),
            }
        } else {
            out.extend_from_slice(text.as_bytes());
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn named(name: &str) -> KeyInput {
        KeyInput { key: Some(name.into()), ..Default::default() }
    }

    fn text(text: &str) -> KeyInput {
        KeyInput { text: Some(text.into()), ..Default::default() }
    }

    fn enc(key: &KeyInput, modes: &Modes) -> Vec<u8> {
        Basic.encode(key, modes)
    }

    #[test]
    fn arrows_follow_cursor_key_mode() {
        let normal = Modes::default();
        let app = Modes { cursor_keys: true, ..Modes::default() };
        assert_eq!(enc(&named("ArrowUp"), &normal), b"\x1b[A");
        assert_eq!(enc(&named("ArrowUp"), &app), b"\x1bOA");
        let ctrl_left = KeyInput { ctrl: true, ..named("ArrowLeft") };
        assert_eq!(enc(&ctrl_left, &app), b"\x1b[1;5D");
    }

    #[test]
    fn function_and_editing_keys() {
        let modes = Modes::default();
        assert_eq!(enc(&named("F1"), &modes), b"\x1bOP");
        assert_eq!(enc(&named("F5"), &modes), b"\x1b[15~");
        assert_eq!(enc(&KeyInput { shift: true, ..named("F12") }, &modes), b"\x1b[24;2~");
        assert_eq!(enc(&named("Delete"), &modes), b"\x1b[3~");
        assert_eq!(enc(&KeyInput { shift: true, ..named("Tab") }, &modes), b"\x1b[Z");
        assert!(enc(&named("F30"), &modes).is_empty());
    }

    #[test]
    fn backspace_enter_and_alt() {
        let modes = Modes::default();
        assert_eq!(enc(&named("Backspace"), &modes), b"\x7f");
        assert_eq!(enc(&named("Backspace"), &Modes { backarrow: true, ..modes }), b"\x08");
        assert_eq!(enc(&KeyInput { alt: true, ..named("Enter") }, &modes), b"\x1b\r");
        assert_eq!(enc(&KeyInput { alt: true, ..text("b") }, &modes), b"\x1bb");
    }

    #[test]
    fn pastes() {
        let modes = Modes::default();
        assert_eq!(Basic.paste("a\nb\x1b[201~", &modes), b"a\rb [201~");
        let bracketed = Modes { bracketed_paste: true, ..modes };
        assert_eq!(Basic.paste("a\nb", &bracketed), b"\x1b[200~a\nb\x1b[201~");
    }

    #[test]
    fn ctrl_with_text() {
        let modes = Modes::default();
        assert_eq!(enc(&KeyInput { ctrl: true, ..text("c") }, &modes), [3]);
        assert_eq!(enc(&KeyInput { ctrl: true, ..text(" ") }, &modes), [0]);
        assert!(enc(&KeyInput { ctrl: true, ..text("ñ") }, &modes).is_empty());
        assert_eq!(enc(&text("ñ"), &modes), "ñ".as_bytes());
    }
}
