//! The text of the screen, for whoever reads the pane.

use crate::engine::{Cell, Width};

/// The text of `cells`, rows of `columns`: each row without the spaces at
/// its end, and without the empty rows at the end.
pub(super) fn screen_text(cells: &[Cell], columns: u16) -> String {
    let rows = cells.chunks(usize::from(columns).max(1)).map(|row| {
        let text: String = row
            .iter()
            .filter(|cell| cell.wide != Width::Spacer)
            .map(|cell| if cell.text.chars().is_empty() { " ".to_string() } else { cell.text.string() })
            .collect();
        text.trim_end().to_string()
    });
    let mut text = rows.collect::<Vec<_>>().join("\n");
    text.truncate(text.trim_end().len());
    text
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::Grapheme;

    #[test]
    fn the_text_of_a_screen() {
        let cell = |character: char, wide| Cell { text: Grapheme::new([character]), wide, ..Cell::default() };
        let row = [cell('a', Width::Narrow), Cell::default(), cell('b', Width::Narrow), cell(' ', Width::Narrow)];
        let wide = [cell('漢', Width::Wide), cell(' ', Width::Spacer), cell('c', Width::Narrow), Cell::default()];
        let cells: Vec<Cell> = [row, wide, [Cell::default(); 4], [cell(' ', Width::Narrow); 4]].concat();
        assert_eq!(screen_text(&cells, 4), "a b\n漢c");
        assert_eq!(screen_text(&[], 4), "");
    }
}
