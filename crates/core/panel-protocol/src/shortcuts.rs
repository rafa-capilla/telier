//! The shortcuts of the keyboard, as the settings show and change them:
//! what each does, where, and the keys that do it.

use crate::input::KeyInput;
use serde::{Deserialize, Serialize};

/// A key with the modifiers held: the key by its place, as a W3C `code`
/// ("KeyN", "ArrowUp", "Comma"…), the same whatever the layout.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct KeyChord {
    pub code: String,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub ctrl: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub alt: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub shift: bool,
}

impl KeyChord {
    /// How the user reads it, a part for each key: the modifiers first, and
    /// the key as on the keyboard ("Ctrl", "Shift", "N").
    pub fn parts(&self) -> Vec<String> {
        let modifiers = [(self.ctrl, "Ctrl"), (self.alt, "Alt"), (self.shift, "Shift")];
        let held = modifiers.into_iter().filter(|(held, _)| *held).map(|(_, name)| name.to_string());
        held.chain([key_label(&self.code)]).collect()
    }
}

/// How the key with W3C `code` is read on the keyboard.
fn key_label(code: &str) -> String {
    let symbol = match code {
        "ArrowUp" => "↑",
        "ArrowDown" => "↓",
        "ArrowLeft" => "←",
        "ArrowRight" => "→",
        "Comma" => ",",
        "Period" => ".",
        "Slash" => "/",
        "Backslash" => "\\",
        "Semicolon" => ";",
        "Quote" => "'",
        "BracketLeft" => "[",
        "BracketRight" => "]",
        "Minus" => "-",
        "Equal" => "=",
        "Backquote" => "`",
        "Escape" => "Esc",
        "PageUp" => "Page Up",
        "PageDown" => "Page Down",
        _ => "",
    };
    if !symbol.is_empty() {
        return symbol.to_string();
    }
    for (prefix, shown) in [("Key", ""), ("Digit", ""), ("Numpad", "Num ")] {
        if let Some(rest) = code.strip_prefix(prefix).filter(|rest| !rest.is_empty()) {
            return format!("{shown}{rest}");
        }
    }
    code.to_string()
}

impl KeyInput {
    /// The key pressed with the modifiers held, if the host said its place;
    /// none with Super, which no shortcut has.
    pub fn chord(&self) -> Option<KeyChord> {
        let code = self.code.clone().filter(|_| !self.meta)?;
        Some(KeyChord { code, ctrl: self.ctrl, alt: self.alt, shift: self.shift })
    }
}

/// A shortcut: what it does where, and the keys that do it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Shortcut {
    /// Where it works, by name ("navigation").
    pub context: String,
    /// Where it works, as the user reads it.
    pub context_label: String,
    /// What it does, by name ("pane.close").
    pub action: String,
    /// What it does, as the user reads it.
    pub label: String,
    #[serde(default)]
    pub keys: Vec<KeyChord>,
    /// Whether its keys are not the ones it has by default.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub changed: bool,
}

/// A change to the shortcuts.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "change", rename_all = "lowercase")]
pub enum ShortcutChange {
    /// The keys of what `action` does in `context`; none, no keys.
    Set { context: String, action: String, keys: Vec<KeyChord> },
    /// Its keys back to the default ones.
    Reset { context: String, action: String },
    /// All of them back to the default ones.
    ResetAll,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chords_are_read_as_on_the_keyboard() {
        let chord = |code: &str, ctrl, shift| KeyChord { code: code.into(), ctrl, alt: false, shift };
        assert_eq!(chord("KeyN", true, true).parts(), ["Ctrl", "Shift", "N"]);
        assert_eq!(chord("ArrowUp", false, false).parts(), ["↑"]);
        assert_eq!(chord("Comma", true, false).parts(), ["Ctrl", ","]);
        assert_eq!(chord("Digit1", false, false).parts(), ["1"]);
        assert_eq!(chord("Numpad1", false, false).parts(), ["Num 1"]);
        assert_eq!(chord("Backspace", false, false).parts(), ["Backspace"]);
    }

    #[test]
    fn a_key_pressed_is_a_chord_unless_with_super() {
        let mut key = KeyInput { code: Some("KeyQ".into()), ctrl: true, ..KeyInput::default() };
        assert_eq!(key.chord(), Some(KeyChord { code: "KeyQ".into(), ctrl: true, alt: false, shift: false }));
        key.meta = true;
        assert_eq!(key.chord(), None);
        assert_eq!(KeyInput::default().chord(), None);
    }
}
