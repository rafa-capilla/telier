//! Drawings made of tiles, read from the little of SVG they have: each tile
//! is a `path` of absolute points, closed (`M0 1 2 1 2 3z`), and its colour.
//! Other paths and shapes are left out.

use crate::{Canvas, FillRule, Picture, Point};

pub struct Tile {
    pub outline: Vec<Point>,
    pub color: [u8; 4],
}

fn attribute<'a>(tag: &'a str, name: &str) -> Option<&'a str> {
    let start = tag.find(&format!(" {name}=\""))? + name.len() + 3;
    tag[start..].split('"').next()
}

fn tile(tag: &str) -> Option<Tile> {
    let numbers: Vec<f32> = attribute(tag, "d")?
        .strip_prefix('M')?
        .strip_suffix('z')?
        .split_whitespace()
        .map(|number| number.parse().ok())
        .collect::<Option<_>>()?;
    let outline = numbers.as_chunks().0.iter().map(|&[x, y]| (x, y)).collect();
    let [_, red, green, blue] = u32::from_str_radix(attribute(tag, "fill")?.strip_prefix('#')?, 16).ok()?.to_be_bytes();
    Some(Tile { outline, color: [red, green, blue, 255] })
}

/// The same tiles, with their colours (`0xrrggbb`) changed by `change`.
pub fn recolored(mut tiles: Vec<Tile>, change: impl Fn(u32) -> u32) -> Vec<Tile> {
    for tile in &mut tiles {
        let [red, green, blue, alpha] = tile.color;
        let [_, red, green, blue] = change(u32::from_be_bytes([0, red, green, blue])).to_be_bytes();
        tile.color = [red, green, blue, alpha];
    }
    tiles
}

/// The tiles of a drawing.
pub fn read_tiles(svg: &str) -> Vec<Tile> {
    svg.split('<').filter(|tag| tag.starts_with("path ")).filter_map(tile).collect()
}

impl Canvas<'_> {
    /// Paints, in `width` by `height` pixels from (`x`, `y`), what the tiles
    /// have from `origin` on, `scale` times larger.
    pub fn mosaic(
        &mut self,
        tiles: &[Tile],
        (origin, scale): (Point, f32),
        (x, y): (i32, i32),
        (width, height): (usize, usize),
    ) {
        let mut picture = Picture::new(width, height);
        for tile in tiles {
            let placed = |point: &Point| ((point.0 - origin.0) * scale, (point.1 - origin.1) * scale);
            picture.fill(&[tile.outline.iter().map(placed).collect()], FillRule::NonZero, tile.color);
        }
        self.picture(&picture, x, y);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_tiles_are_read() {
        let svg = "<svg><rect fill=\"#000000\"/><path d=\"M0 1 2.5 1 2 3z\" fill=\"#5aa0ff\"/><path d=\"M0 1h9z\" fill=\"#000000\"/></svg>";
        let read = read_tiles(svg);
        assert_eq!(read.len(), 1);
        assert_eq!(read[0].outline, [(0.0, 1.0), (2.5, 1.0), (2.0, 3.0)]);
        assert_eq!(read[0].color, [0x5a, 0xa0, 0xff, 255]);
    }

    #[test]
    fn their_colours_change() {
        let tiles = read_tiles("<path d=\"M0 0 1 0 1 1z\" fill=\"#102030\"/>");
        assert_eq!(recolored(tiles, |color| color + 1)[0].color, [0x10, 0x20, 0x31, 255]);
    }

    #[test]
    fn they_are_painted_from_the_origin() {
        let tiles = read_tiles("<path d=\"M10 10 11 10 11 11 10 11z\" fill=\"#ff0000\"/>");
        let mut pixels = [0; 9];
        let mut canvas = Canvas { pixels: &mut pixels, width: 3, height: 3 };
        canvas.mosaic(&tiles, ((10.0, 10.0), 1.0), (1, 1), (2, 2));
        assert_eq!(pixels, [0, 0, 0, 0, 0xff0000, 0, 0, 0, 0]);
    }
}
