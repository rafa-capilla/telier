//! From the keys and the pointer of a pane to what CEF takes.

use cef::sys::cef_event_flags_t as Flags;
use cef::{KeyEvent, KeyEventType};
use web_engine_protocol::{Button, Key, Modifiers};

/// The virtual code of Windows, which is how browsers tell keys apart.
fn virtual_code(key: &Key) -> i32 {
    let name = key.name.as_deref().or(key.text.as_deref()).unwrap_or_default();
    let named = match name {
        "Backspace" => 8,
        "Tab" => 9,
        "Enter" => 13,
        "Escape" => 27,
        " " => 32,
        "PageUp" => 33,
        "PageDown" => 34,
        "End" => 35,
        "Home" => 36,
        "ArrowLeft" => 37,
        "ArrowUp" => 38,
        "ArrowRight" => 39,
        "ArrowDown" => 40,
        "Insert" => 45,
        "Delete" => 46,
        _ => 0,
    };
    if named != 0 {
        return named;
    }
    if let Some(number) = name.strip_prefix('F').and_then(|number| number.parse::<i32>().ok()) {
        return 111 + number;
    }
    let code = key.code.as_deref().unwrap_or_default();
    match code.strip_prefix("Key").or_else(|| code.strip_prefix("Digit")).map(str::as_bytes) {
        Some([byte]) => i32::from(*byte),
        // By what they write, if it is not known which key it was.
        _ => match name.as_bytes() {
            [byte] if byte.is_ascii_alphanumeric() => i32::from(byte.to_ascii_uppercase()),
            _ => 0,
        },
    }
}

/// Its number has a sign on Windows and not elsewhere.
fn bits(flag: Flags) -> u32 {
    i64::from(flag.0) as u32
}

pub fn flags(modifiers: Modifiers) -> u32 {
    let flag = |is_on: bool, flag: Flags| if is_on { bits(flag) } else { 0 };
    flag(modifiers.alt, Flags::EVENTFLAG_ALT_DOWN)
        | flag(modifiers.ctrl, Flags::EVENTFLAG_CONTROL_DOWN)
        | flag(modifiers.meta, Flags::EVENTFLAG_COMMAND_DOWN)
        | flag(modifiers.shift, Flags::EVENTFLAG_SHIFT_DOWN)
}

pub fn button_flag(button: Option<Button>) -> u32 {
    match button {
        None => 0,
        Some(Button::Left) => bits(Flags::EVENTFLAG_LEFT_MOUSE_BUTTON),
        Some(Button::Middle) => bits(Flags::EVENTFLAG_MIDDLE_MOUSE_BUTTON),
        Some(Button::Right) => bits(Flags::EVENTFLAG_RIGHT_MOUSE_BUTTON),
    }
}

/// The text that a key writes: none with the modifiers of a command.
fn written(key: &Key) -> Vec<u16> {
    let modifiers = key.modifiers;
    match (key.name.as_deref(), key.text.as_deref()) {
        (Some("Enter"), _) => vec![13],
        (None, Some(text)) if !modifiers.ctrl && !modifiers.alt && !modifiers.meta => text.encode_utf16().collect(),
        _ => Vec::new(),
    }
}

/// The events of a keypress: down, what it writes, and up.
pub fn key_events(key: &Key) -> Vec<KeyEvent> {
    let base = KeyEvent { modifiers: flags(key.modifiers), windows_key_code: virtual_code(key), ..KeyEvent::default() };
    let mut events = vec![KeyEvent { type_: KeyEventType::RAWKEYDOWN, ..base.clone() }];
    for unit in written(key) {
        events.push(KeyEvent {
            type_: KeyEventType::CHAR,
            windows_key_code: i32::from(unit),
            character: unit,
            unmodified_character: unit,
            ..base.clone()
        });
    }
    events.push(KeyEvent { type_: KeyEventType::KEYUP, ..base });
    events
}

#[cfg(test)]
mod tests {
    use super::*;

    fn named(name: &str) -> Key {
        Key { name: Some(name.into()), ..Key::default() }
    }

    fn writing(text: &str) -> Key {
        Key { text: Some(text.into()), ..Key::default() }
    }

    #[test]
    fn keys_by_their_code() {
        assert_eq!(virtual_code(&named("F5")), 116);
        assert_eq!(virtual_code(&named("ArrowDown")), 40);
        assert_eq!(virtual_code(&writing("a")), 65);
        assert_eq!(virtual_code(&Key { code: Some("KeyQ".into()), ..writing("a") }), 81);
        assert_eq!(virtual_code(&writing("ñ")), 0);
        assert_eq!(virtual_code(&writing(" ")), 32);
    }

    #[test]
    fn what_is_written() {
        assert_eq!(written(&writing("ñ")), [0xf1]);
        assert_eq!(written(&writing("😀")).len(), 2);
        assert_eq!(written(&named("Enter")), [13]);
        assert!(written(&named("Tab")).is_empty());
        let ctrl = Modifiers { ctrl: true, ..Modifiers::default() };
        assert!(written(&Key { modifiers: ctrl, ..writing("a") }).is_empty());
        assert_eq!((key_events(&writing("a")).len(), key_events(&named("Tab")).len()), (3, 2));
    }
}
