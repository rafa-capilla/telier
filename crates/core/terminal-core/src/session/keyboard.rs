//! Keys and pasting: where each key goes (the search bar, the exit line, a
//! shortcut of the terminal or the program) and what pasted text becomes.

use super::exit_line::ExitKey;
use super::search::{SearchBar, SearchKey};
use super::{Request, Session, TabKey};
use panel_protocol::{Clipboard, KeyInput};
use std::time::Instant;

/// Where a key goes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum KeyRoute {
    Search(SearchKey),
    Exit(ExitKey),
    Shortcut(Shortcut),
    Program,
    /// The program has ended: the key has nowhere to go.
    Nowhere,
}

/// The terminal's own keys: Ctrl+Shift+F, C and V, Shift+Insert, and those
/// of the tabs (Ctrl+Shift+T and W, Ctrl+Tab and Ctrl+PageUp/PageDown).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Shortcut {
    OpenSearch,
    Copy,
    Paste(Clipboard),
    Tab(TabKey),
}

/// Where a key goes, with the search bar open or not, and with the program
/// running or ended (the exit line).
pub fn route_key(key: &KeyInput, search_open: bool, ended: bool) -> KeyRoute {
    if search_open {
        let search_key = match (key.key.as_deref(), key.text.as_deref()) {
            (Some("Escape"), _) => Some(SearchKey::Close),
            (Some("Enter"), _) => Some(SearchKey::Step { older: !key.shift }),
            (Some("ArrowUp"), _) => Some(SearchKey::Step { older: true }),
            (Some("ArrowDown"), _) => Some(SearchKey::Step { older: false }),
            (Some("Backspace"), _) => Some(SearchKey::Erase),
            (None, Some(text)) if !key.ctrl && !key.alt => Some(SearchKey::Type(text.into())),
            _ => None,
        };
        if let Some(search_key) = search_key {
            return KeyRoute::Search(search_key);
        }
    }
    if ended {
        let exit_key = match (key.key.as_deref(), key.text.as_deref()) {
            (Some("Escape"), _) => Some(ExitKey::Close),
            (Some("Enter"), _) => Some(ExitKey::Enter),
            (Some("Backspace"), _) => Some(ExitKey::Erase),
            (None, Some(text)) if !key.ctrl && !key.alt => Some(ExitKey::Type(text.into())),
            _ => None,
        };
        if let Some(exit_key) = exit_key {
            return KeyRoute::Exit(exit_key);
        }
    }
    // By the key's place, so that it works with any layout.
    let letter = key.code.as_deref().and_then(|code| code.strip_prefix("Key")).map(str::to_ascii_lowercase);
    let letter = letter.or_else(|| key.text.as_deref().map(str::to_ascii_lowercase));
    if key.ctrl && key.shift && !key.alt {
        match letter.as_deref() {
            Some("f") => return KeyRoute::Shortcut(Shortcut::OpenSearch),
            Some("c") => return KeyRoute::Shortcut(Shortcut::Copy),
            Some("v") => return KeyRoute::Shortcut(Shortcut::Paste(Clipboard::Clipboard)),
            Some("t") => return KeyRoute::Shortcut(Shortcut::Tab(TabKey::New)),
            Some("w") => return KeyRoute::Shortcut(Shortcut::Tab(TabKey::Close)),
            _ => {}
        }
    }
    if key.ctrl && !key.alt {
        let step = match key.key.as_deref() {
            Some("Tab") => Some(!key.shift),
            Some("PageDown") if !key.shift => Some(true),
            Some("PageUp") if !key.shift => Some(false),
            _ => None,
        };
        if let Some(forward) = step {
            return KeyRoute::Shortcut(Shortcut::Tab(TabKey::Step { forward }));
        }
    }
    if key.shift && !key.ctrl && key.key.as_deref() == Some("Insert") {
        return KeyRoute::Shortcut(Shortcut::Paste(Clipboard::Primary));
    }
    if ended {
        KeyRoute::Nowhere
    } else {
        KeyRoute::Program
    }
}

impl Session {
    /// A key; true if the screen changes.
    pub fn key(&mut self, key: &KeyInput) -> bool {
        self.blink_from = Instant::now();
        match route_key(key, self.search.is_some(), self.exit_line.is_some()) {
            KeyRoute::Search(search_key) => {
                let engine = self.pieces.engine.as_mut();
                if let Some(search) = &mut self.search {
                    if !search.key(search_key, engine) {
                        self.search = None;
                    }
                }
                true
            }
            KeyRoute::Exit(exit_key) => {
                if let Some(exit_line) = &mut self.exit_line {
                    self.after_exit = exit_line.key(exit_key);
                }
                true
            }
            KeyRoute::Shortcut(Shortcut::OpenSearch) => {
                self.search = Some(SearchBar::default());
                true
            }
            KeyRoute::Shortcut(Shortcut::Copy) => {
                self.copy(Clipboard::Clipboard);
                false
            }
            KeyRoute::Shortcut(Shortcut::Paste(which)) => {
                self.requests.push(Request::Paste(which));
                false
            }
            KeyRoute::Shortcut(Shortcut::Tab(tab_key)) => {
                self.requests.push(Request::Tab(tab_key));
                false
            }
            KeyRoute::Program => {
                let bytes = self.pieces.keys.encode(key, &self.pieces.engine.modes());
                self.send_to_program(&bytes)
            }
            KeyRoute::Nowhere => false,
        }
    }

    /// Text from a clipboard, to the program as pasted.
    pub fn paste(&mut self, text: &str) -> bool {
        if text.is_empty() {
            return false;
        }
        if let Some(exit_line) = &mut self.exit_line {
            exit_line.paste(text);
            return true;
        }
        let bytes = self.pieces.keys.paste(text, &self.pieces.engine.modes());
        self.send_to_program(&bytes)
    }

    /// Copies what is selected to a clipboard.
    pub(super) fn copy(&mut self, which: Clipboard) {
        if let Some(text) = self.pieces.engine.selection_text() {
            self.requests.push(Request::Copy { text, which });
        }
    }

    /// Typing goes back to the bottom and drops the selection.
    fn send_to_program(&mut self, bytes: &[u8]) -> bool {
        if bytes.is_empty() {
            return false;
        }
        self.pieces.engine.scroll(0);
        self.pieces.engine.clear_selection();
        self.send(bytes);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn named(name: &str) -> KeyInput {
        KeyInput { key: Some(name.into()), ..Default::default() }
    }

    fn letter(text: &str) -> KeyInput {
        KeyInput { text: Some(text.into()), code: Some(format!("Key{}", text.to_uppercase())), ..Default::default() }
    }

    #[test]
    fn keys_go_to_the_search_bar_then_to_shortcuts_then_to_the_program() {
        let control_shift = |key: KeyInput| KeyInput { ctrl: true, shift: true, ..key };
        let shift_enter = KeyInput { shift: true, ..named("Enter") };
        let shift_insert = KeyInput { shift: true, ..named("Insert") };
        let cases = [
            (named("Escape"), true, KeyRoute::Search(SearchKey::Close)),
            (shift_enter, true, KeyRoute::Search(SearchKey::Step { older: false })),
            (letter("a"), true, KeyRoute::Search(SearchKey::Type("a".into()))),
            (named("Escape"), false, KeyRoute::Program),
            (control_shift(letter("c")), true, KeyRoute::Shortcut(Shortcut::Copy)),
            (control_shift(letter("f")), false, KeyRoute::Shortcut(Shortcut::OpenSearch)),
            (control_shift(letter("v")), false, KeyRoute::Shortcut(Shortcut::Paste(Clipboard::Clipboard))),
            (shift_insert, false, KeyRoute::Shortcut(Shortcut::Paste(Clipboard::Primary))),
            (KeyInput { ctrl: true, ..letter("c") }, false, KeyRoute::Program),
            (KeyInput { ctrl: true, shift: true, alt: true, ..letter("c") }, false, KeyRoute::Program),
            (KeyInput { ctrl: true, ..letter("t") }, false, KeyRoute::Program),
            (control_shift(letter("t")), true, KeyRoute::Shortcut(Shortcut::Tab(TabKey::New))),
            (control_shift(letter("w")), false, KeyRoute::Shortcut(Shortcut::Tab(TabKey::Close))),
            (
                KeyInput { ctrl: true, ..named("Tab") },
                false,
                KeyRoute::Shortcut(Shortcut::Tab(TabKey::Step { forward: true })),
            ),
            (control_shift(named("Tab")), false, KeyRoute::Shortcut(Shortcut::Tab(TabKey::Step { forward: false }))),
            (
                KeyInput { ctrl: true, ..named("PageUp") },
                false,
                KeyRoute::Shortcut(Shortcut::Tab(TabKey::Step { forward: false })),
            ),
            (control_shift(named("PageUp")), false, KeyRoute::Program),
            (named("Tab"), false, KeyRoute::Program),
        ];
        for (key, search_open, route) in cases {
            assert_eq!(route_key(&key, search_open, false), route, "{key:?}, search open: {search_open}");
        }
    }

    #[test]
    fn once_the_program_ends_keys_go_to_the_exit_line_but_the_search_bar_comes_first() {
        let control_shift = |key: KeyInput| KeyInput { ctrl: true, shift: true, ..key };
        let cases = [
            (named("Escape"), true, KeyRoute::Search(SearchKey::Close)),
            (named("Escape"), false, KeyRoute::Exit(ExitKey::Close)),
            (named("Enter"), false, KeyRoute::Exit(ExitKey::Enter)),
            (named("Backspace"), false, KeyRoute::Exit(ExitKey::Erase)),
            (letter("a"), false, KeyRoute::Exit(ExitKey::Type("a".into()))),
            (control_shift(letter("v")), false, KeyRoute::Shortcut(Shortcut::Paste(Clipboard::Clipboard))),
            (KeyInput { ctrl: true, ..letter("c") }, false, KeyRoute::Nowhere),
            (named("ArrowUp"), false, KeyRoute::Nowhere),
        ];
        for (key, search_open, route) in cases {
            assert_eq!(route_key(&key, search_open, true), route, "{key:?}, search open: {search_open}");
        }
    }
}
