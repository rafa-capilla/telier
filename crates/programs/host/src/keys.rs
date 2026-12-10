//! From winit keys to what panels receive ([`KeyInput`]).

use panel_protocol::KeyInput;
use winit::keyboard::{Key, KeyCode, ModifiersState, NamedKey, PhysicalKey};

/// The name that panels know a key by, for the keys that are not text: its
/// W3C `key` value ("Enter", "F5"…). Space is text, and the modifiers alone
/// send nothing.
pub fn named(key: &Key) -> Option<String> {
    let Key::Named(named) = key else { return None };
    match named {
        NamedKey::Space
        | NamedKey::Shift
        | NamedKey::Control
        | NamedKey::Alt
        | NamedKey::AltGraph
        | NamedKey::Super
        | NamedKey::Meta
        | NamedKey::Hyper
        | NamedKey::CapsLock
        | NamedKey::NumLock
        | NamedKey::ScrollLock
        | NamedKey::Fn
        | NamedKey::FnLock => None,
        other => Some(format!("{other:?}")),
    }
}

/// The physical key as a W3C `code`. winit says Super where W3C says Meta.
pub fn code(key: &PhysicalKey) -> Option<String> {
    let PhysicalKey::Code(code) = key else { return None };
    Some(match code {
        KeyCode::SuperLeft => "MetaLeft".into(),
        KeyCode::SuperRight => "MetaRight".into(),
        other => format!("{other:?}"),
    })
}

/// The text of a key without modifiers, from `key_without_modifiers`.
pub fn base(key: &Key) -> Option<String> {
    match key {
        Key::Character(text) => Some(text.to_string()),
        Key::Named(NamedKey::Space) => Some(" ".into()),
        _ => None,
    }
}

/// What a keypress sends to the focused panel, if anything. `text` is the
/// text that the key produced. With Ctrl or Alt, the key itself is sent, so
/// that panels see Ctrl+C as `c`.
pub fn input(key: &Key, text: Option<&str>, modifiers: ModifiersState) -> Option<KeyInput> {
    let (ctrl, alt, shift) = (modifiers.control_key(), modifiers.alt_key(), modifiers.shift_key());
    let name = named(key);
    let text = if name.is_some() {
        None
    } else if ctrl || alt {
        match key {
            Key::Character(text) => Some(text.to_string()),
            Key::Named(NamedKey::Space) => Some(" ".to_string()),
            _ => None,
        }
    } else {
        text.filter(|typed| !typed.chars().any(char::is_control)).map(str::to_string)
    };
    if name.is_none() && text.is_none() {
        return None;
    }
    Some(KeyInput { key: name, text, ctrl, alt, shift, meta: modifiers.super_key(), ..Default::default() })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn named_keys_carry_no_text() {
        let key_input = input(&Key::Named(NamedKey::Enter), Some("\r"), ModifiersState::empty()).unwrap();
        assert_eq!((key_input.key.as_deref(), key_input.text), (Some("Enter"), None));
    }

    #[test]
    fn ctrl_sends_the_key_itself() {
        let key_input = input(&Key::Character("c".into()), Some("\u{3}"), ModifiersState::CONTROL).unwrap();
        assert_eq!((key_input.text.as_deref(), key_input.ctrl), (Some("c"), true));
    }

    #[test]
    fn plain_text_and_nothing() {
        let key_input = input(&Key::Character("ñ".into()), Some("ñ"), ModifiersState::empty()).unwrap();
        assert_eq!(key_input.text.as_deref(), Some("ñ"));
        assert!(input(&Key::Named(NamedKey::Shift), None, ModifiersState::SHIFT).is_none());
        assert!(input(&Key::Character("x".into()), Some("\u{7}"), ModifiersState::empty()).is_none());
    }

    #[test]
    fn w3c_names() {
        assert_eq!(named(&Key::Named(NamedKey::F5)).as_deref(), Some("F5"));
        assert_eq!(named(&Key::Named(NamedKey::Insert)).as_deref(), Some("Insert"));
        assert_eq!(named(&Key::Named(NamedKey::Space)), None);
        assert_eq!(code(&PhysicalKey::Code(KeyCode::KeyA)).as_deref(), Some("KeyA"));
        assert_eq!(code(&PhysicalKey::Code(KeyCode::SuperLeft)).as_deref(), Some("MetaLeft"));
        assert_eq!(base(&Key::Character("a".into())).as_deref(), Some("a"));
    }
}
