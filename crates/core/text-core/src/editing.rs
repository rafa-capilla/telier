//! Editing a text: its lines, the cursor and the selection, undoing, and the
//! text as last read from its file or written to it, so that a change on
//! disk never takes what is not written.

use crate::following::line_after_change;

/// A place in the text: a line and a character in it, from 0.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct Position {
    pub line: usize,
    pub column: usize,
}

/// Where the cursor goes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Motion {
    Left,
    Right,
    WordLeft,
    WordRight,
    /// The first character that is not a space, or the start if it is there.
    LineStart,
    LineEnd,
    TextStart,
    TextEnd,
    /// Lines up (negative) or down, keeping to the column it had.
    Lines(isize),
}

/// What an edit was, to undo a run of the same at once.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum EditKind {
    Typing,
    Erasing,
    Other,
}

#[derive(Debug, Clone)]
struct Snapshot {
    lines: Vec<String>,
    cursor: Position,
}

#[derive(Debug, Clone)]
pub struct Editor {
    /// At least one.
    lines: Vec<String>,
    cursor: Position,
    /// The other end of the selection, if there is one.
    anchor: Option<Position>,
    /// The column that moving up and down keeps to.
    goal: Option<usize>,
    undo: Vec<Snapshot>,
    redo: Vec<Snapshot>,
    last_edit: Option<EditKind>,
    /// The lines as last read from the file or written to it.
    saved: Vec<String>,
    /// What the file has, when it changed on disk with changes here not
    /// written: until it is chosen which stays.
    disk: Option<Vec<String>>,
    line_ending: &'static str,
    final_newline: bool,
}

/// The lines of the text of a file, at least one, without their endings.
pub fn split_lines(text: &str) -> Vec<String> {
    let mut lines = split_pieces(text);
    if lines.len() > 1 && lines.last().is_some_and(String::is_empty) {
        lines.pop();
    }
    lines
}

/// `text` cut at each line ending, keeping an empty piece after the last.
fn split_pieces(text: &str) -> Vec<String> {
    text.split('\n').map(|line| line.strip_suffix('\r').unwrap_or(line).to_string()).collect()
}

fn char_count(line: &str) -> usize {
    line.chars().count()
}

/// What a character is, for moving by words.
#[derive(PartialEq, Eq)]
enum CharClass {
    Space,
    Word,
    Mark,
}

fn class(character: char) -> CharClass {
    if character.is_whitespace() {
        CharClass::Space
    } else if character.is_alphanumeric() || character == '_' {
        CharClass::Word
    } else {
        CharClass::Mark
    }
}

impl Editor {
    pub fn new(text: &str) -> Self {
        let lines = split_lines(text);
        Self {
            saved: lines.clone(),
            lines,
            cursor: Position::default(),
            anchor: None,
            goal: None,
            undo: Vec::new(),
            redo: Vec::new(),
            last_edit: None,
            disk: None,
            line_ending: if text.contains("\r\n") { "\r\n" } else { "\n" },
            final_newline: text.ends_with('\n'),
        }
    }

    pub fn lines(&self) -> &[String] {
        &self.lines
    }

    pub fn cursor(&self) -> Position {
        self.cursor
    }

    /// The selection, from its start to its end, if something is selected.
    pub fn selection(&self) -> Option<(Position, Position)> {
        let anchor = self.anchor.filter(|anchor| *anchor != self.cursor)?;
        Some((anchor.min(self.cursor), anchor.max(self.cursor)))
    }

    pub fn selected_text(&self) -> Option<String> {
        let (start, end) = self.selection()?;
        Some(self.text_between(start, end))
    }

    /// The whole text, with the line endings and the final one it had.
    pub fn text(&self) -> String {
        let mut text = self.lines.join(self.line_ending);
        if self.final_newline {
            text.push_str(self.line_ending);
        }
        text
    }

    /// Whether there are changes not written to the file.
    pub fn modified(&self) -> bool {
        self.lines != self.saved
    }

    /// Whether the file changed on disk with changes here not written.
    pub fn disk_changed(&self) -> bool {
        self.disk.is_some()
    }

    /// The tab or spaces that indent a level in this text: a tab if a line
    /// starts with one, four spaces if not.
    pub fn indent_unit(&self) -> &'static str {
        if self.lines.iter().any(|line| line.starts_with('\t')) {
            "\t"
        } else {
            "    "
        }
    }

    fn text_between(&self, start: Position, end: Position) -> String {
        if start.line == end.line {
            return self.lines[start.line].chars().skip(start.column).take(end.column - start.column).collect();
        }
        let mut text: String = self.lines[start.line].chars().skip(start.column).collect();
        for line in &self.lines[start.line + 1..end.line] {
            text.push('\n');
            text.push_str(line);
        }
        text.push('\n');
        text.extend(self.lines[end.line].chars().take(end.column));
        text
    }

    fn clamped(&self, position: Position) -> Position {
        let line = position.line.min(self.lines.len() - 1);
        Position { line, column: position.column.min(char_count(&self.lines[line])) }
    }

    /// Puts `text` in place of what is from `start` to `end`. Returns where
    /// it ends.
    fn replace(&mut self, start: Position, end: Position, text: &str) -> Position {
        let head: String = self.lines[start.line].chars().take(start.column).collect();
        let tail: String = self.lines[end.line].chars().skip(end.column).collect();
        let mut pieces = split_pieces(text);
        let last = pieces.len() - 1;
        let end_column = char_count(&pieces[last]) + if last == 0 { start.column } else { 0 };
        pieces[0].insert_str(0, &head);
        pieces[last].push_str(&tail);
        self.lines.splice(start.line..=end.line, pieces);
        Position { line: start.line + last, column: end_column }
    }

    /// An edit that can be undone: a run of typing or of erasing is undone
    /// at once.
    fn edit(&mut self, kind: EditKind, start: Position, end: Position, text: &str) {
        if kind == EditKind::Other || self.last_edit != Some(kind) {
            self.undo.push(Snapshot { lines: self.lines.clone(), cursor: self.cursor });
        }
        self.redo.clear();
        self.cursor = self.replace(start, end, text);
        self.anchor = None;
        self.goal = None;
        self.last_edit = Some(kind);
    }

    /// What is selected, or nothing at the cursor.
    fn selected_or_cursor(&self) -> (Position, Position) {
        self.selection().unwrap_or((self.cursor, self.cursor))
    }

    /// Writes `text` at the cursor, in place of what is selected.
    pub fn type_text(&mut self, text: &str) {
        let (start, end) = self.selected_or_cursor();
        let kind = if text.contains('\n') || self.selection().is_some() { EditKind::Other } else { EditKind::Typing };
        self.edit(kind, start, end, text);
    }

    /// Breaks the line at the cursor, the new one indented as this one.
    pub fn new_line(&mut self) {
        let line = &self.lines[self.cursor.line];
        let indent: String = line
            .chars()
            .take(self.cursor.column)
            .take_while(|character| *character == ' ' || *character == '\t')
            .collect();
        let (start, end) = self.selected_or_cursor();
        self.edit(EditKind::Other, start, end, &format!("\n{indent}"));
    }

    /// Puts `text`, as the text of a file, in place of all, as an edit that
    /// can be undone: with its line endings and its final one.
    pub fn replace_all(&mut self, text: &str) {
        self.undo.push(Snapshot { lines: self.lines.clone(), cursor: self.cursor });
        self.redo.clear();
        self.lines = split_lines(text);
        self.line_ending = if text.contains("\r\n") { "\r\n" } else { "\n" };
        self.final_newline = text.ends_with('\n');
        self.cursor = self.clamped(self.cursor);
        self.anchor = None;
        self.goal = None;
        self.last_edit = Some(EditKind::Other);
    }

    /// Erases what is selected or, if nothing is, from the cursor to where
    /// `motion` takes it.
    pub fn erase(&mut self, motion: Motion) {
        let (start, end) = match self.selection() {
            Some(selection) => selection,
            None => {
                let target = self.target(motion);
                (target.min(self.cursor), target.max(self.cursor))
            }
        };
        if start != end {
            self.edit(EditKind::Erasing, start, end, "");
        }
    }

    /// Moves the cursor, selecting from where it was with `extend`. Without
    /// it, left or right of a selection goes to its start or end.
    pub fn move_cursor(&mut self, motion: Motion, extend: bool) {
        let target = match (self.selection(), motion, extend) {
            (Some((start, _)), Motion::Left, false) => start,
            (Some((_, end)), Motion::Right, false) => end,
            _ => self.target(motion),
        };
        if let Motion::Lines(_) = motion {
            self.goal.get_or_insert(self.cursor.column);
        } else {
            self.goal = None;
        }
        self.reach(target, extend);
    }

    /// Puts the cursor at `position`, selecting from where it was with
    /// `extend`.
    pub fn place(&mut self, position: Position, extend: bool) {
        self.goal = None;
        self.reach(self.clamped(position), extend);
    }

    fn reach(&mut self, target: Position, extend: bool) {
        if extend {
            self.anchor.get_or_insert(self.cursor);
        } else {
            self.anchor = None;
        }
        self.cursor = target;
        self.last_edit = None;
    }

    pub fn select_all(&mut self) {
        self.anchor = Some(Position::default());
        let line = self.lines.len() - 1;
        self.cursor = Position { line, column: char_count(&self.lines[line]) };
        self.last_edit = None;
    }

    /// Selects the word, or the run of spaces or marks, at `position`.
    pub fn select_word(&mut self, position: Position) {
        let position = self.clamped(position);
        let characters: Vec<char> = self.lines[position.line].chars().collect();
        let Some(here) = characters.get(position.column).or(characters.get(position.column.wrapping_sub(1))) else {
            return;
        };
        let same = |character: &char| class(*character) == class(*here);
        let start = position.column
            - characters[..position.column].iter().rev().take_while(|character| same(character)).count();
        let end =
            position.column + characters[position.column..].iter().take_while(|character| same(character)).count();
        self.anchor = Some(Position { line: position.line, column: start });
        self.cursor = Position { line: position.line, column: end };
        self.last_edit = None;
    }

    /// Where `motion` takes the cursor.
    fn target(&self, motion: Motion) -> Position {
        let Position { line, column } = self.cursor;
        let characters: Vec<char> = self.lines[line].chars().collect();
        let last_line = self.lines.len() - 1;
        match motion {
            Motion::Left if column > 0 => Position { line, column: column - 1 },
            Motion::Left if line > 0 => Position { line: line - 1, column: char_count(&self.lines[line - 1]) },
            Motion::Right if column < characters.len() => Position { line, column: column + 1 },
            Motion::Right if line < last_line => Position { line: line + 1, column: 0 },
            Motion::Left | Motion::Right => self.cursor,
            Motion::WordLeft if column == 0 => self.target(Motion::Left),
            Motion::WordLeft => {
                let before = &characters[..column];
                let spaces = before.iter().rev().take_while(|character| class(**character) == CharClass::Space).count();
                let rest = &before[..column - spaces];
                let word = rest.last().map_or(0, |last| {
                    rest.iter().rev().take_while(|character| class(**character) == class(*last)).count()
                });
                Position { line, column: column - spaces - word }
            }
            Motion::WordRight if column == characters.len() => self.target(Motion::Right),
            Motion::WordRight => {
                let after = &characters[column..];
                let spaces = after.iter().take_while(|character| class(**character) == CharClass::Space).count();
                let rest = &after[spaces..];
                let word = rest
                    .first()
                    .map_or(0, |first| rest.iter().take_while(|character| class(**character) == class(*first)).count());
                Position { line, column: column + spaces + word }
            }
            Motion::LineStart => {
                let indent = characters.iter().take_while(|character| class(**character) == CharClass::Space).count();
                Position { line, column: if column == indent { 0 } else { indent } }
            }
            Motion::LineEnd => Position { line, column: characters.len() },
            Motion::TextStart => Position::default(),
            Motion::TextEnd => Position { line: last_line, column: char_count(&self.lines[last_line]) },
            Motion::Lines(lines) => {
                let line = line.saturating_add_signed(lines).min(last_line);
                let column = self.goal.unwrap_or(column).min(char_count(&self.lines[line]));
                Position { line, column }
            }
        }
    }

    pub fn undo(&mut self) {
        self.step_back(true);
    }

    pub fn redo(&mut self) {
        self.step_back(false);
    }

    /// Undoes (or redoes) the last edit, keeping what there is to redo it
    /// (or undo it again).
    fn step_back(&mut self, undoing: bool) {
        let (from, to) = if undoing { (&mut self.undo, &mut self.redo) } else { (&mut self.redo, &mut self.undo) };
        let Some(snapshot) = from.pop() else { return };
        to.push(Snapshot { lines: std::mem::replace(&mut self.lines, snapshot.lines), cursor: self.cursor });
        self.cursor = snapshot.cursor;
        self.anchor = None;
        self.goal = None;
        self.last_edit = None;
    }

    /// The file was read again with `text`. With no changes here, it is
    /// shown, the cursor with its line, and the lines it replaced come back
    /// so that the view can follow them too; with changes, it waits as
    /// [`Editor::disk_changed`] until [`Editor::keep_mine`] or
    /// [`Editor::take_disk`].
    pub fn read_again(&mut self, text: &str) -> Option<Vec<String>> {
        let lines = split_lines(text);
        if lines == self.lines {
            self.saved = lines;
            self.disk = None;
            return None;
        }
        if lines == self.saved {
            return None;
        }
        if self.modified() {
            self.disk = Some(lines);
            return None;
        }
        self.line_ending = if text.contains("\r\n") { "\r\n" } else { "\n" };
        self.final_newline = text.ends_with('\n');
        Some(self.show(lines))
    }

    /// Shows `lines` as they are on disk, the cursor with its line.
    fn show(&mut self, lines: Vec<String>) -> Vec<String> {
        let line = line_after_change(&self.lines, &lines, self.cursor.line);
        let old = std::mem::replace(&mut self.lines, lines);
        self.saved = self.lines.clone();
        self.cursor = self.clamped(Position { line, column: self.cursor.column });
        self.anchor = None;
        self.undo.clear();
        self.redo.clear();
        self.last_edit = None;
        self.disk = None;
        old
    }

    /// Keeps the changes here over the file's: writing it will replace it.
    pub fn keep_mine(&mut self) {
        if let Some(disk) = self.disk.take() {
            self.saved = disk;
        }
    }

    /// Takes the file as it is on disk, dropping the changes here. Returns
    /// the lines it replaced, like [`Editor::read_again`].
    pub fn take_disk(&mut self) -> Option<Vec<String>> {
        let disk = self.disk.take()?;
        Some(self.show(disk))
    }

    /// Whether the file can be written, now that it has `on_disk`: only if
    /// it is as it was last read or written; if not, it waits as
    /// [`Editor::disk_changed`].
    pub fn may_write_over(&mut self, on_disk: &str) -> bool {
        let lines = split_lines(on_disk);
        if lines == self.saved || lines == self.lines {
            return true;
        }
        self.disk = Some(lines);
        false
    }

    /// The text was written to its file.
    pub fn written(&mut self) {
        self.saved = self.lines.clone();
        self.disk = None;
    }
}

#[cfg(test)]
mod tests;
