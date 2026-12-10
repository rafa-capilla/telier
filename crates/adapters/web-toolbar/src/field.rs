//! A line of text being edited: its caret and what is selected.

use panel_toolkit::KeyInput;

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Field {
    text: Vec<char>,
    caret: usize,
    /// The other end of what is selected; the caret's place if nothing is.
    anchor: usize,
}

/// What a key asks for that the field cannot do by itself.
#[derive(Debug, PartialEq, Eq)]
pub enum Outcome {
    Edited,
    Accept,
    Leave,
    Copy(String),
    Paste,
}

impl Field {
    /// With `text`, all of it selected.
    pub fn selecting(text: &str) -> Self {
        let text: Vec<char> = text.chars().collect();
        Self { caret: text.len(), anchor: 0, text }
    }

    pub fn text(&self) -> String {
        self.text.iter().collect()
    }

    pub fn caret(&self) -> usize {
        self.caret
    }

    pub fn selection(&self) -> std::ops::Range<usize> {
        self.caret.min(self.anchor)..self.caret.max(self.anchor)
    }

    /// Puts the caret before the character `index`; `extending` keeps the
    /// other end of the selection.
    pub fn place(&mut self, index: usize, extending: bool) {
        self.caret = index.min(self.text.len());
        if !extending {
            self.anchor = self.caret;
        }
    }

    /// Types `text` in place of what is selected, on one line.
    pub fn insert(&mut self, text: &str) {
        let typed: Vec<char> = text.chars().filter(|character| !character.is_control()).collect();
        let selection = self.selection();
        let end = selection.start + typed.len();
        self.text.splice(selection, typed);
        self.place(end, false);
    }

    /// Where a word starts, from the caret back.
    fn word_start(&self) -> usize {
        let before = &self.text[..self.caret];
        let word_end = before.iter().rposition(|character| character.is_alphanumeric()).map_or(0, |index| index + 1);
        before[..word_end].iter().rposition(|character| !character.is_alphanumeric()).map_or(0, |index| index + 1)
    }

    /// Where the word after the caret ends.
    fn word_end(&self) -> usize {
        let is_word = |index: &usize| self.text[*index].is_alphanumeric();
        let start = (self.caret..self.text.len()).find(is_word).unwrap_or(self.text.len());
        (start..self.text.len()).find(|index| !is_word(index)).unwrap_or(self.text.len())
    }

    /// Deletes what is selected, or up to `reach` from the caret.
    fn delete(&mut self, reach: usize) {
        if self.selection().is_empty() {
            self.anchor = reach.min(self.text.len());
        }
        self.insert("");
    }

    pub fn key(&mut self, key: &KeyInput) -> Outcome {
        let letter = key.text.as_deref().map(str::to_lowercase);
        let selection = self.selection();
        match (key.key.as_deref(), letter.as_deref()) {
            (Some("Enter"), _) => return Outcome::Accept,
            (Some("Escape"), _) => return Outcome::Leave,
            (Some("Backspace"), _) if key.ctrl => self.delete(self.word_start()),
            (Some("Backspace"), _) => self.delete(self.caret.saturating_sub(1)),
            (Some("Delete"), _) if key.ctrl => self.delete(self.word_end()),
            (Some("Delete"), _) => self.delete(self.caret + 1),
            (Some("ArrowLeft"), _) if key.ctrl => self.place(self.word_start(), key.shift),
            (Some("ArrowRight"), _) if key.ctrl => self.place(self.word_end(), key.shift),
            // Without Shift, a selection is left by the side of the arrow.
            (Some("ArrowLeft"), _) if !key.shift && !selection.is_empty() => self.place(selection.start, false),
            (Some("ArrowRight"), _) if !key.shift && !selection.is_empty() => self.place(selection.end, false),
            (Some("ArrowLeft"), _) => self.place(self.caret.saturating_sub(1), key.shift),
            (Some("ArrowRight"), _) => self.place(self.caret + 1, key.shift),
            (Some("Home"), _) => self.place(0, key.shift),
            (Some("End"), _) => self.place(self.text.len(), key.shift),
            (Some(_), _) => {}
            (None, Some("a")) if key.ctrl => *self = Self::selecting(&self.text()),
            (None, Some("v")) if key.ctrl => return Outcome::Paste,
            (None, Some("c" | "x")) if key.ctrl => {
                let copied: String = self.text[selection].iter().collect();
                if letter.as_deref() == Some("x") {
                    self.insert("");
                }
                return Outcome::Copy(copied);
            }
            (None, _) if key.ctrl || key.alt || key.meta => {}
            (None, _) => self.insert(key.text.as_deref().unwrap_or_default()),
        }
        Outcome::Edited
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn named(name: &str) -> KeyInput {
        KeyInput { key: Some(name.into()), ..KeyInput::default() }
    }

    fn typed(text: &str) -> KeyInput {
        KeyInput { text: Some(text.into()), ..KeyInput::default() }
    }

    fn ctrl(key: KeyInput) -> KeyInput {
        KeyInput { ctrl: true, ..key }
    }

    fn shift(key: KeyInput) -> KeyInput {
        KeyInput { shift: true, ..key }
    }

    #[test]
    fn typing_replaces_what_is_selected() {
        let mut field = Field::selecting("http://old");
        field.key(&typed("ñ"));
        field.key(&typed("a"));
        assert_eq!((field.text().as_str(), field.caret()), ("ña", 2));
        field.key(&named("ArrowLeft"));
        field.insert("1\n2");
        assert_eq!((field.text().as_str(), field.caret()), ("ñ12a", 3));
    }

    #[test]
    fn deleting() {
        let mut field = Field::selecting("example.com/path");
        field.key(&named("End"));
        field.key(&ctrl(named("Backspace")));
        assert_eq!(field.text(), "example.com/");
        field.key(&named("Backspace"));
        field.key(&named("Home"));
        field.key(&named("Backspace"));
        field.key(&named("Delete"));
        assert_eq!(field.text(), "xample.com");
        field.key(&ctrl(named("Delete")));
        assert_eq!(field.text(), ".com");
        field.key(&named("End"));
        field.key(&named("Delete"));
        assert_eq!(field.text(), ".com");
        field.key(&ctrl(typed("a")));
        field.key(&named("Delete"));
        field.key(&named("Backspace"));
        assert_eq!(field, Field::default());
    }

    #[test]
    fn selecting_and_moving() {
        let mut field = Field::selecting("abcd");
        field.key(&named("ArrowLeft"));
        assert_eq!((field.caret(), field.selection().is_empty()), (0, true));
        field.key(&shift(named("ArrowRight")));
        field.key(&shift(named("ArrowRight")));
        assert_eq!(field.selection(), 0..2);
        assert_eq!(field.key(&ctrl(typed("c"))), Outcome::Copy("ab".into()));
        assert_eq!(field.key(&ctrl(typed("X"))), Outcome::Copy("ab".into()));
        assert_eq!(field.text(), "cd");
        field.key(&named("End"));
        field.key(&named("ArrowRight"));
        field.key(&shift(named("Home")));
        field.key(&named("ArrowRight"));
        assert_eq!((field.caret(), field.selection().is_empty()), (2, true));
        field.place(9, false);
        assert_eq!(field.caret(), 2);
    }

    #[test]
    fn what_it_leaves_to_others() {
        let mut field = Field::selecting("a");
        assert_eq!(field.key(&named("Enter")), Outcome::Accept);
        assert_eq!(field.key(&named("Escape")), Outcome::Leave);
        assert_eq!(field.key(&ctrl(typed("v"))), Outcome::Paste);
        assert_eq!(field.key(&ctrl(typed("k"))), Outcome::Edited);
        assert_eq!(field.key(&named("F2")), Outcome::Edited);
        assert_eq!(field.text(), "a");
    }
}
