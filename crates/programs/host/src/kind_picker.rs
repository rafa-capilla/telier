//! The picker of a new pane, from the keyboard: the kinds in a row, those
//! whose name has what is typed, one of them chosen with the arrows.
//! Pure: what is open and chosen, the keys that change it, and where it goes.

use workbench::geometry::Rect;

/// What is typed, and the one chosen among the kinds that match it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct KindPicker {
    pub query: String,
    chosen: usize,
}

/// A key the picker takes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PickerKey<'a> {
    Previous,
    Next,
    /// Deletes the last of what is typed.
    Erase,
    Type(&'a str),
}

impl KindPicker {
    /// The indexes of `kinds` whose name has what is typed, as written or
    /// not, in their order.
    pub fn matching(&self, kinds: &[String]) -> Vec<usize> {
        let query = self.query.to_lowercase();
        (0..kinds.len()).filter(|&index| kinds[index].to_lowercase().contains(&query)).collect()
    }

    /// The place of the chosen one among those that match, if any does.
    pub fn chosen(&self, kinds: &[String]) -> Option<usize> {
        let count = self.matching(kinds).len();
        (count > 0).then(|| self.chosen.min(count - 1))
    }

    /// The kind chosen, by its index in `kinds`.
    pub fn chosen_kind(&self, kinds: &[String]) -> Option<usize> {
        Some(self.matching(kinds)[self.chosen(kinds)?])
    }

    /// Takes `key`: the arrows go round the ones that match, and what is
    /// typed starts again from the first.
    pub fn press(&mut self, key: PickerKey, kinds: &[String]) {
        let count = self.matching(kinds).len().max(1);
        let chosen = self.chosen(kinds).unwrap_or(0);
        match key {
            PickerKey::Previous => self.chosen = (chosen + count - 1) % count,
            PickerKey::Next => self.chosen = (chosen + 1) % count,
            PickerKey::Erase => {
                self.query.pop();
                self.chosen = 0;
            }
            PickerKey::Type(text) => {
                self.query.extend(text.chars().filter(|character| !character.is_control()));
                self.chosen = 0;
            }
        }
    }
}

/// Where the picker goes: its box, the row of what is typed above, and
/// the row of tiles under it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PickerPlace {
    pub rect: Rect,
    pub query: Rect,
    pub tiles: Rect,
}

/// The picker of `count` tiles of `tile` pixels in the middle of `area`,
/// at least `width` wide, with a row `row_height` high for what is typed;
/// as much as fits.
pub fn place(
    area: Rect,
    count: usize,
    (tile_width, tile_height): (u32, u32),
    row_height: u32,
    width: u32,
) -> PickerPlace {
    let padding = row_height / 4;
    let tiles_width = count.max(1) as u32 * tile_width;
    let width = (tiles_width.max(width) + 2 * padding).min(area.width);
    let height = (row_height + tile_height + 2 * padding).min(area.height);
    let rect = Rect { x: area.x + (area.width - width) / 2, y: area.y + (area.height - height) / 2, width, height };
    let inner = width.saturating_sub(2 * padding);
    let query = Rect { x: rect.x + padding, y: rect.y + padding, width: inner, height: row_height };
    let tiles_width = tiles_width.min(inner);
    let tiles = Rect {
        x: rect.x + padding + (inner - tiles_width) / 2,
        y: query.bottom(),
        width: tiles_width,
        height: tile_height.min(rect.bottom().saturating_sub(query.bottom())),
    };
    PickerPlace { rect, query, tiles }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kinds() -> Vec<String> {
        ["terminal", "text", "diff", "git"].map(String::from).to_vec()
    }

    #[test]
    fn the_arrows_go_round_and_typing_filters_from_the_first() {
        let kinds = kinds();
        let mut picker = KindPicker::default();
        assert_eq!(picker.chosen_kind(&kinds), Some(0));
        picker.press(PickerKey::Previous, &kinds);
        assert_eq!(picker.chosen_kind(&kinds), Some(3));
        picker.press(PickerKey::Next, &kinds);
        picker.press(PickerKey::Next, &kinds);
        assert_eq!(picker.chosen_kind(&kinds), Some(1));
        picker.press(PickerKey::Type("T"), &kinds);
        assert_eq!(picker.matching(&kinds), [0, 1, 3]);
        assert_eq!(picker.chosen_kind(&kinds), Some(0));
        picker.press(PickerKey::Type("e"), &kinds);
        picker.press(PickerKey::Next, &kinds);
        assert_eq!((picker.matching(&kinds), picker.chosen_kind(&kinds)), (vec![0, 1], Some(1)));
        picker.press(PickerKey::Type("z"), &kinds);
        assert_eq!(picker.chosen_kind(&kinds), None);
        picker.press(PickerKey::Erase, &kinds);
        assert_eq!((picker.query.as_str(), picker.chosen_kind(&kinds)), ("Te", Some(0)));
    }

    #[test]
    fn it_goes_in_the_middle_with_the_tiles_under_what_is_typed() {
        let area = Rect { x: 0, y: 40, width: 1000, height: 600 };
        let place = place(area, 3, (60, 60), 32, 260);
        assert_eq!(place.rect, Rect { x: 362, y: 286, width: 276, height: 108 });
        assert_eq!(place.query, Rect { x: 370, y: 294, width: 260, height: 32 });
        assert_eq!(place.tiles, Rect { x: 410, y: 326, width: 180, height: 60 });
    }
}
