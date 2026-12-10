//! What the panel shows of the files: their list, and the diff of the one
//! chosen, side by side when the pane is wide enough, or one at a time.

use pixel_canvas::Area;

/// Columns of the pane from which the list and the diff go side by side.
const WIDE_COLUMNS: f32 = 100.0;
/// The list beside the diff: a third of the pane, within these columns.
const LIST_COLUMNS: (f32, f32) = (28.0, 48.0);

/// Where the list and the diff go in the pane, if they are shown.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Layout {
    pub list: Option<Area>,
    pub diff: Option<Area>,
    /// Whether the diff is shown instead of the list, and goes back to it.
    pub back: bool,
}

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Browse {
    /// The file chosen in the list, whose diff is shown.
    pub selected: usize,
    /// Without room for both, whether the chosen file is open instead of
    /// the list.
    pub opened: bool,
    /// The first file of the list shown.
    pub list_top: usize,
    /// The first row of the diff shown.
    pub diff_top: usize,
}

impl Browse {
    /// Where things go in `area`, with characters `advance` pixels wide. A
    /// single file needs no list when there is no room for both.
    pub fn layout(&self, area: Area, advance: f32, file_count: usize) -> Layout {
        let (x, y, width, height) = area;
        if width as f32 >= WIDE_COLUMNS * advance {
            let list_width =
                (width as f32 / 3.0).clamp(LIST_COLUMNS.0 * advance, LIST_COLUMNS.1 * advance).round() as i32;
            return Layout {
                list: Some((x, y, list_width, height)),
                diff: Some((x + list_width, y, width - list_width, height)),
                back: false,
            };
        }
        if self.opened || file_count == 1 {
            Layout { list: None, diff: Some(area), back: file_count > 1 }
        } else {
            Layout { list: Some(area), diff: None, back: false }
        }
    }

    /// Opens file `index`; another file, from its start.
    pub fn open(&mut self, index: usize) {
        if index != self.selected {
            self.diff_top = 0;
        }
        self.selected = index;
        self.opened = true;
    }

    /// Moves the choice `step` files, keeping it among the `rows` of the
    /// list shown; another file is shown from its start.
    pub fn step(&mut self, step: isize, file_count: usize, rows: usize) {
        let chosen = self.selected.saturating_add_signed(step).min(file_count.saturating_sub(1));
        if chosen != self.selected {
            self.selected = chosen;
            self.diff_top = 0;
        }
        let rows = rows.max(1);
        if self.selected < self.list_top {
            self.list_top = self.selected;
        } else if self.selected >= self.list_top + rows {
            self.list_top = self.selected + 1 - rows;
        }
    }

    /// After the files changed: the same file, by its path `before`, if it
    /// is still there; if not, the list, at the same place.
    pub fn refresh(&mut self, before: Option<&str>, paths: &[&str]) {
        match before.and_then(|before| paths.iter().position(|path| *path == before)) {
            Some(index) => self.selected = index,
            None => {
                self.selected = self.selected.min(paths.len().saturating_sub(1));
                self.diff_top = 0;
                self.opened = false;
            }
        }
        self.list_top = self.list_top.min(paths.len().saturating_sub(1));
    }

    /// The file of the list at height `y`, with rows `row_height` pixels
    /// high, if there is one there.
    pub fn file_at(&self, list: Area, row_height: i32, y: f64, file_count: usize) -> Option<usize> {
        let offset = y - f64::from(list.1);
        if offset < 0.0 || offset >= f64::from(list.3) {
            return None;
        }
        let index = self.list_top + (offset / f64::from(row_height.max(1))) as usize;
        (index < file_count).then_some(index)
    }
}

/// Whether the point `(x, y)` is inside `area`.
pub fn inside((left, top, width, height): Area, x: f64, y: f64) -> bool {
    x >= f64::from(left) && x < f64::from(left + width) && y >= f64::from(top) && y < f64::from(top + height)
}

/// Of `blocks` blocks, how many say added lines, in proportion to the
/// lines changed; the rest say removed ones. Each side that changed gets at
/// least one.
pub fn added_blocks(added: usize, removed: usize, blocks: usize) -> usize {
    let total = added + removed;
    if total == 0 {
        return 0;
    }
    let share = (added * blocks + total / 2) / total;
    let least = usize::from(added > 0);
    let most = blocks - usize::from(removed > 0);
    share.clamp(least, most)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn side_by_side_when_wide() {
        let browse = Browse::default();
        let wide = browse.layout((0, 0, 1200, 600), 8.0, 3);
        assert_eq!(wide.list, Some((0, 0, 384, 600)));
        assert_eq!(wide.diff, Some((384, 0, 816, 600)));
        assert!(!wide.back);
        let narrow = browse.layout((0, 0, 600, 600), 8.0, 3);
        assert_eq!((narrow.list, narrow.diff), (Some((0, 0, 600, 600)), None));
        let single = browse.layout((0, 0, 600, 600), 8.0, 1);
        assert_eq!((single.list, single.diff, single.back), (None, Some((0, 0, 600, 600)), false));
    }

    #[test]
    fn open_and_back() {
        let mut browse = Browse::default();
        browse.open(2);
        let opened = browse.layout((0, 0, 600, 600), 8.0, 3);
        assert_eq!((opened.list, opened.back), (None, true));
        browse.diff_top = 40;
        browse.open(2);
        assert_eq!(browse.diff_top, 40);
        browse.open(1);
        assert_eq!(browse.diff_top, 0);
        browse.opened = false;
        assert!(browse.layout((0, 0, 600, 600), 8.0, 3).list.is_some());
    }

    #[test]
    fn steps_keep_the_choice_in_sight() {
        let mut browse = Browse::default();
        browse.step(5, 10, 3);
        assert_eq!((browse.selected, browse.list_top), (5, 3));
        browse.step(-4, 10, 3);
        assert_eq!((browse.selected, browse.list_top), (1, 1));
        browse.step(100, 10, 3);
        assert_eq!((browse.selected, browse.list_top), (9, 7));
    }

    #[test]
    fn refresh_follows_the_file() {
        let mut browse = Browse { selected: 1, opened: true, list_top: 0, diff_top: 7 };
        browse.refresh(Some("b"), &["new", "a", "b"]);
        assert_eq!((browse.selected, browse.opened, browse.diff_top), (2, true, 7));
        browse.refresh(Some("b"), &["a"]);
        assert_eq!((browse.selected, browse.opened, browse.diff_top), (0, false, 0));
    }

    #[test]
    fn files_under_the_pointer() {
        let browse = Browse { list_top: 2, ..Browse::default() };
        assert_eq!(browse.file_at((0, 10, 100, 100), 20, 35.0, 5), Some(3));
        assert_eq!(browse.file_at((0, 10, 100, 100), 20, 75.0, 5), None);
        assert_eq!(browse.file_at((0, 10, 100, 100), 20, 5.0, 5), None);
        assert!(inside((10, 10, 5, 5), 12.0, 14.9));
        assert!(!inside((10, 10, 5, 5), 15.0, 12.0));
    }

    #[test]
    fn blocks_of_the_counts() {
        assert_eq!(added_blocks(10, 0, 5), 5);
        assert_eq!(added_blocks(0, 3, 5), 0);
        assert_eq!(added_blocks(1, 100, 5), 1);
        assert_eq!(added_blocks(100, 1, 5), 4);
        assert_eq!(added_blocks(5, 5, 5), 3);
        assert_eq!(added_blocks(0, 0, 5), 0);
    }
}
