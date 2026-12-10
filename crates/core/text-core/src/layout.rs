//! The lines of a text as rows on screen: tabs as spaces to the next stop,
//! wide characters (Chinese, Japanese, emoji) in two columns, and long
//! lines cut into rows of a width, so that a place in the text is a
//! row and a column on screen and back.

use crate::editing::Position;
use unicode_width::UnicodeWidthChar;

/// The columns between tab stops.
pub const TAB_WIDTH: usize = 4;

/// The second column of a wide character, after it: it shows nothing.
pub const SECOND_HALF: char = '\0';

/// A line as shown: its characters with tabs as spaces and each wide one
/// followed by [`SECOND_HALF`], and the column
/// where each character of the line starts, and one more for its end.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShownLine {
    pub text: Vec<char>,
    pub starts: Vec<usize>,
}

pub fn shown_line(line: &str) -> ShownLine {
    let mut shown = ShownLine { text: Vec::with_capacity(line.len()), starts: Vec::with_capacity(line.len() + 1) };
    for character in line.chars() {
        shown.starts.push(shown.text.len());
        if character == '\t' {
            let spaces = TAB_WIDTH - shown.text.len() % TAB_WIDTH;
            shown.text.extend(std::iter::repeat_n(' ', spaces));
        } else {
            shown.text.push(character);
            if character.width() == Some(2) {
                shown.text.push(SECOND_HALF);
            }
        }
    }
    shown.starts.push(shown.text.len());
    shown
}

impl ShownLine {
    /// Its rows at `columns` wide, as the columns of each: cut after the
    /// last space that fits, or where it does not fit if there is none. A
    /// space where it is cut goes at the end of its row, past the width.
    pub fn rows(&self, columns: usize) -> Vec<std::ops::Range<usize>> {
        let columns = columns.max(1);
        let mut rows = Vec::new();
        let mut start = 0;
        while self.text.len() - start > columns {
            let fitting = &self.text[start..=start + columns];
            let end = match fitting.iter().rposition(|character| *character == ' ') {
                Some(space) if space > 0 => start + space + 1,
                // A wide character goes whole to the next row.
                _ if self.text[start + columns] == SECOND_HALF && columns > 1 => start + columns - 1,
                _ => start + columns,
            };
            rows.push(start..end);
            start = end;
        }
        rows.push(start..self.text.len());
        rows
    }

    /// The character at `column` of the line as shown, or the nearest edge
    /// between two.
    pub fn column_at(&self, shown_column: usize) -> usize {
        let after = self.starts.partition_point(|start| *start <= shown_column);
        let before = after.saturating_sub(1);
        match self.starts.get(after) {
            Some(next) if next - shown_column < shown_column - self.starts[before] => after,
            _ => before,
        }
    }
}

/// The rows of a text at a width.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Layout {
    columns: usize,
    /// The first row of each line, and the number of rows after the last.
    first_rows: Vec<usize>,
}

impl Layout {
    pub fn new(lines: &[String], columns: usize) -> Self {
        let columns = columns.max(1);
        let mut first_rows = Vec::with_capacity(lines.len() + 1);
        let mut row = 0;
        for line in lines {
            first_rows.push(row);
            row += shown_line(line).rows(columns).len();
        }
        first_rows.push(row);
        Layout { columns, first_rows }
    }

    pub fn columns(&self) -> usize {
        self.columns
    }

    pub fn rows(&self) -> usize {
        *self.first_rows.last().unwrap_or(&0)
    }

    /// The line on `row` and which of its rows it is.
    pub fn line_at(&self, row: usize) -> (usize, usize) {
        let row = row.min(self.rows().saturating_sub(1));
        let lines = self.first_rows.len() - 1;
        let line =
            self.first_rows.partition_point(|first| *first <= row).saturating_sub(1).min(lines.saturating_sub(1));
        (line, row - self.first_rows[line].min(row))
    }

    /// The first row of `line`.
    pub fn first_row(&self, line: usize) -> usize {
        self.first_rows[line.min(self.first_rows.len() - 1)]
    }

    /// The row and the column on screen of `position`.
    pub fn place_of(&self, lines: &[String], position: Position) -> (usize, usize) {
        let shown = shown_line(&lines[position.line]);
        let column = shown.starts[position.column.min(shown.starts.len() - 1)];
        let rows = shown.rows(self.columns);
        let row = rows.iter().rposition(|range| range.start <= column).unwrap_or(0);
        (self.first_row(position.line) + row, (column - rows[row].start).min(self.columns))
    }

    /// The place in the text at `row` and `column` on screen: past the end
    /// of a row that goes on in the next, its last character.
    pub fn position_at(&self, lines: &[String], row: usize, column: usize) -> Position {
        let (line, row_in_line) = self.line_at(row);
        let shown = shown_line(&lines[line]);
        let rows = shown.rows(self.columns);
        let range = &rows[row_in_line.min(rows.len() - 1)];
        let last = if range.end == shown.text.len() { range.end } else { range.end - 1 };
        Position { line, column: shown.column_at((range.start + column).min(last)) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lines(text: &[&str]) -> Vec<String> {
        text.iter().map(|line| line.to_string()).collect()
    }

    #[test]
    fn tabs_go_to_the_next_stop() {
        let shown = shown_line("a\tb\t\tc");
        assert_eq!(shown.text.iter().collect::<String>(), "a   b       c");
        assert_eq!(shown.starts, [0, 1, 4, 5, 8, 12, 13]);
    }

    #[test]
    fn a_column_on_screen_is_the_nearest_edge_between_characters() {
        let shown = shown_line("\tb");
        assert_eq!(shown.column_at(1), 0);
        assert_eq!(shown.column_at(3), 1);
        assert_eq!(shown.column_at(4), 1);
        assert_eq!(shown.column_at(9), 2);
    }

    #[test]
    fn rows_are_cut_after_the_last_space_that_fits() {
        let rows = |text: &str, columns| shown_line(text).rows(columns);
        assert_eq!(rows("one two three", 8), [0..8, 8..13]);
        assert_eq!(rows("one two three", 7), [0..8, 8..13]);
        assert_eq!(rows("one two three", 6), [0..4, 4..8, 8..13]);
        assert_eq!(rows("abcdefghij", 4), [0..4, 4..8, 8..10]);
        assert_eq!((rows("", 4).len(), rows("", 4)[0].clone()), (1, 0..0));
    }

    #[test]
    fn long_lines_take_several_rows() {
        let text = lines(&["abcdefghij", "", "abcd"]);
        let layout = Layout::new(&text, 4);
        assert_eq!(layout.rows(), 5);
        assert_eq!(layout.line_at(2), (0, 2));
        assert_eq!(layout.line_at(3), (1, 0));
        assert_eq!(layout.line_at(4), (2, 0));
        assert_eq!(layout.line_at(99), (2, 0));
    }

    #[test]
    fn a_place_in_the_text_is_a_row_and_column_and_back() {
        let text = lines(&["abcdefghij", "", "abcd"]);
        let layout = Layout::new(&text, 4);
        assert_eq!(layout.place_of(&text, Position { line: 0, column: 9 }), (2, 1));
        assert_eq!(layout.position_at(&text, 2, 1), Position { line: 0, column: 9 });
        assert_eq!(layout.place_of(&text, Position { line: 2, column: 4 }), (4, 4));
        assert_eq!(layout.position_at(&text, 4, 40), Position { line: 2, column: 4 });
        assert_eq!(layout.position_at(&text, 1, 2), Position { line: 0, column: 6 });
    }

    #[test]
    fn a_wide_character_takes_two_columns_and_is_not_split() {
        let shown = shown_line("a日b");
        assert_eq!(shown.text, ['a', '日', SECOND_HALF, 'b']);
        assert_eq!(shown.starts, [0, 1, 3, 4]);
        assert_eq!(shown.column_at(2), 1);
        assert_eq!(shown_line("ab日").rows(3), [0..2, 2..4]);
    }
}
