//! What the host passes on from the keyboard and the mouse, and the
//! clipboards.

use serde::{Deserialize, Serialize};

/// A keypress: a named key ("Enter", "ArrowUp"…, the W3C `key` values) or
/// some text, plus the modifiers.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct KeyInput {
    pub key: Option<String>,
    pub text: Option<String>,
    #[serde(default)]
    pub ctrl: bool,
    #[serde(default)]
    pub alt: bool,
    #[serde(default)]
    pub shift: bool,
    /// The Super (Windows, Command) key.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub meta: bool,
    /// The physical key, as a W3C `code` ("KeyA", "Digit1", "ArrowUp"…),
    /// the same whatever the layout.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub code: Option<String>,
    /// The text of the key without any modifier (`a` for Shift+A).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub base: Option<String>,
    /// The key is held down and repeats.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub repeat: bool,
}

/// The pointer: where it is, in pixels from the top left of the pane's
/// buffer, and what it did there. While a button is held after a press in
/// the pane, the pane keeps getting the pointer, also outside it (negative
/// or past its size).
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub struct MouseInput {
    pub x: f64,
    pub y: f64,
    pub action: MouseAction,
    /// The button that went down or up; for a move, the one held, if any.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub button: Option<MouseButton>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub shift: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub ctrl: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub alt: bool,
}

impl MouseInput {
    /// Whether the left button is down after this step of the pointer.
    pub fn holds_left(&self) -> bool {
        self.button == Some(MouseButton::Left) && self.action != MouseAction::Release
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum MouseAction {
    /// It moved.
    #[default]
    Move,
    /// A button went down.
    Press,
    /// A button went up.
    Release,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum MouseButton {
    Left,
    Middle,
    Right,
}

/// The wheel, or two fingers on a touchpad, over the pane.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub struct ScrollInput {
    /// Whole lines, down when positive: none while what was turned does not
    /// reach one.
    pub lines: i32,
    /// The same in pixels of the pane's buffer, to the right and down, all
    /// that was turned.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub right: f64,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub down: f64,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub shift: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub ctrl: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub alt: bool,
}

fn is_zero(value: &f64) -> bool {
    *value == 0.0
}

/// Where in the pane text is written, in pixels of its buffer: the list of
/// an input method goes next to it.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct TextArea {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
}

/// Which clipboard: the usual one (copy and paste), or the primary
/// selection (what is selected, pasted with the middle button).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Clipboard {
    #[default]
    Clipboard,
    Primary,
}

/// Content as text, or as bytes of a media type: what goes on a clipboard,
/// or what a pane gives of what it shows.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Copied {
    Text {
        text: String,
    },
    /// Bytes of `media_type` (`image/png`…), in base64, as other programs
    /// paste them.
    Bytes {
        #[serde(rename = "type")]
        media_type: String,
        data: String,
    },
}
