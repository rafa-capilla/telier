//! The icons of a pack, each painted once for each size and theme.

use crate::{Drawings, Entry, Icons, Names};
use color_theme::Theme;
use pixel_canvas::{Canvas, Picture};
use std::collections::HashMap;

pub struct PackIcons {
    names: Names,
    drawings: Drawings,
    /// What is painted, for the last size and theme; `None`, what cannot be.
    painted: HashMap<String, Option<Picture>>,
    look: (u32, Theme),
}

impl PackIcons {
    pub fn new(names: Names, drawings: Drawings) -> Self {
        Self { names, drawings, painted: HashMap::new(), look: (0, Theme::Dark) }
    }
}

impl Icons for PackIcons {
    fn paint(&mut self, canvas: &mut Canvas, entry: &Entry, (x, y): (i32, i32), side: u32, theme: Theme) {
        if self.look != (side, theme) {
            self.look = (side, theme);
            self.painted.clear();
        }
        let name = self.names.drawing(entry, theme);
        let picture = self.painted.entry(name).or_insert_with_key(|name| self.drawings.picture(name, side, theme));
        if let Some(picture) = picture {
            canvas.picture(picture, x, y);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_is_painted_again_when_the_size_or_the_theme_changes() {
        let drawings = Drawings::read(&crate::drawing::tests::pack()).expect("a pack");
        let mut icons = PackIcons::new(Names { file: "square".into(), ..Names::default() }, drawings);
        let mut painted = |entry: Entry, side, theme| {
            let mut pixels = [0; 4];
            icons.paint(&mut Canvas { pixels: &mut pixels, width: 2, height: 2 }, &entry, (0, 0), side, theme);
            pixels
        };
        assert_eq!(painted(Entry::File("a"), 2, Theme::Dark), [0xff0000; 4]);
        assert_eq!(painted(Entry::File("a"), 2, Theme::Light), [0x0000ff; 4]);
        assert_eq!(painted(Entry::File("a"), 1, Theme::Light), [0x0000ff, 0, 0, 0]);
        // Without a drawing, nothing.
        assert_eq!(painted(Entry::Folder { name: "a", open: false }, 2, Theme::Light), [0; 4]);
    }
}
