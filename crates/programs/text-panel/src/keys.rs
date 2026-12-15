//! The keys of the text panel: those of an editor.

use crate::Text;
use panel_protocol::ToHost;
use panel_toolkit::{Bus, Clipboard, KeyInput};
use text_core::editing::Motion;

impl Text {
    /// Does what `key` does. Returns true if a redraw is needed.
    pub fn press(&mut self, key: &KeyInput, bus: &mut Bus) -> bool {
        if self.formatted {
            return self.scroll_formatted(key);
        }
        let editable = self.editable();
        let letter = key.base.as_deref().or(key.text.as_deref()).map(str::to_lowercase);
        if key.ctrl && !key.alt {
            let done = match (letter.as_deref(), key.shift) {
                (Some("s"), false) => {
                    self.save();
                    true
                }
                (Some("z"), false) if editable => {
                    self.editor.undo();
                    true
                }
                (Some("z"), true) | (Some("y"), false) if editable => {
                    self.editor.redo();
                    true
                }
                (Some("a"), false) => {
                    self.editor.select_all();
                    true
                }
                (Some("c"), false) => {
                    self.copy(Clipboard::Clipboard, bus);
                    true
                }
                (Some("x"), false) if editable => {
                    self.copy(Clipboard::Clipboard, bus);
                    if self.editor.selection().is_some() {
                        self.editor.erase(Motion::Left);
                    }
                    true
                }
                (Some("v"), false) if editable => {
                    bus.ask(&ToHost::ClipboardGet { which: Clipboard::Clipboard, types: vec![] });
                    true
                }
                _ => false,
            };
            if done {
                self.follow_cursor = true;
                return true;
            }
        }
        let (word, extend) = (key.ctrl, key.shift);
        let page = self.view.rows.max(1) as isize;
        let motion = match key.key.as_deref() {
            Some("ArrowLeft") => Some(if word { Motion::WordLeft } else { Motion::Left }),
            Some("ArrowRight") => Some(if word { Motion::WordRight } else { Motion::Right }),
            Some("ArrowUp") => Some(Motion::Lines(-1)),
            Some("ArrowDown") => Some(Motion::Lines(1)),
            Some("Home") => Some(if word { Motion::TextStart } else { Motion::LineStart }),
            Some("End") => Some(if word { Motion::TextEnd } else { Motion::LineEnd }),
            Some("PageUp") => Some(Motion::Lines(-page)),
            Some("PageDown") => Some(Motion::Lines(page)),
            _ => None,
        };
        if let Some(motion) = motion {
            self.editor.move_cursor(motion, extend);
        } else if key.key.as_deref() == Some("Escape") {
            self.editor.place(self.editor.cursor(), false);
        } else if !editable {
            return false;
        } else {
            match key.key.as_deref() {
                Some("Backspace") => self.editor.erase(if word { Motion::WordLeft } else { Motion::Left }),
                Some("Delete") => self.editor.erase(if word { Motion::WordRight } else { Motion::Right }),
                Some("Enter") => self.editor.new_line(),
                Some("Tab") if !key.ctrl && !key.alt && !key.shift => {
                    let unit = self.editor.indent_unit();
                    self.editor.type_text(unit);
                }
                _ => match key.text.as_deref() {
                    Some(text) if !key.ctrl && !key.alt && !text.chars().any(char::is_control) => {
                        self.editor.type_text(text);
                    }
                    _ => return false,
                },
            }
        }
        self.follow_cursor = true;
        self.notice = None;
        true
    }

    /// The keys that move the formatted view, read only.
    fn scroll_formatted(&mut self, key: &KeyInput) -> bool {
        let view = &mut self.formatted_view;
        let page = view.shown.max(1);
        view.top = match key.key.as_deref() {
            Some("ArrowUp") => view.top.saturating_sub(1),
            Some("ArrowDown") => view.top + 1,
            Some("PageUp") => view.top.saturating_sub(page),
            Some("PageDown") => view.top + page,
            Some("Home") => 0,
            Some("End") => usize::MAX,
            _ => return false,
        };
        true
    }
}
