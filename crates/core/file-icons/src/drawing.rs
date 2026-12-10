//! Reading the drawings of a pack (`drawings.bin`).

use color_theme::Theme;
use pixel_canvas::{FillRule, Picture, Point};
use std::collections::HashMap;

/// What a whole side is in the file.
const SIDE: f32 = 16384.0;
const CURVE_STEPS: usize = 8;

/// The drawings of a pack, each read when it is painted.
#[derive(Debug, Default)]
pub struct Drawings(HashMap<String, Vec<u8>>);

/// Reads from the start of some bytes, if there are enough.
struct Reader<'a>(&'a [u8]);

impl<'a> Reader<'a> {
    fn take(&mut self, count: usize) -> Option<&'a [u8]> {
        let (taken, rest) = self.0.split_at_checked(count)?;
        self.0 = rest;
        Some(taken)
    }

    fn array<const COUNT: usize>(&mut self) -> Option<[u8; COUNT]> {
        self.take(COUNT)?.try_into().ok()
    }

    fn byte(&mut self) -> Option<u8> {
        self.array().map(|[byte]| byte)
    }

    fn point(&mut self, side: f32) -> Option<Point> {
        let mut value = || Some(f32::from(i16::from_le_bytes(self.array()?)) / SIDE * side);
        Some((value()?, value()?))
    }
}

impl Drawings {
    /// `None` if it is not what it should be.
    pub fn read(bytes: &[u8]) -> Option<Self> {
        let mut reader = Reader(bytes.strip_prefix(b"MVI1")?);
        let count = u32::from_le_bytes(reader.array()?);
        let mut drawings = HashMap::new();
        for _ in 0..count {
            let name_length = reader.byte()?.into();
            let name = std::str::from_utf8(reader.take(name_length)?).ok()?;
            let length = u32::from_le_bytes(reader.array()?) as usize;
            drawings.insert(name.to_string(), reader.take(length)?.to_vec());
        }
        reader.0.is_empty().then_some(Self(drawings))
    }

    pub fn has(&self, name: &str) -> bool {
        self.0.contains_key(name)
    }

    /// The drawing, in a square of `side` pixels; `None` if there is none by
    /// that name, or it cannot be read.
    pub fn picture(&self, name: &str, side: u32, theme: Theme) -> Option<Picture> {
        let mut reader = Reader(self.0.get(name)?);
        let mut picture = Picture::new(side as usize, side as usize);
        for _ in 0..reader.byte()? {
            let [red, green, blue, alpha] = reader.array()?;
            let [light_red, light_green, light_blue, rule] = reader.array()?;
            let color = match theme {
                Theme::Dark => [red, green, blue, alpha],
                Theme::Light => [light_red, light_green, light_blue, alpha],
            };
            let rule = if rule == 1 { FillRule::EvenOdd } else { FillRule::NonZero };
            picture.fill(&outlines(&mut reader, side as f32)?, rule, color);
        }
        Some(picture)
    }
}

fn outlines(reader: &mut Reader, side: f32) -> Option<Vec<Vec<Point>>> {
    let count = u16::from_le_bytes(reader.array()?);
    let mut outlines: Vec<Vec<Point>> = Vec::new();
    for _ in 0..count {
        match reader.byte()? {
            0 => outlines.push(vec![reader.point(side)?]),
            1 => outlines.last_mut()?.push(reader.point(side)?),
            2 => {
                let outline = outlines.last_mut()?;
                let (from, handle, to) = (*outline.last()?, reader.point(side)?, reader.point(side)?);
                // The same curve with two handles.
                let near =
                    |end: Point| (end.0 + (handle.0 - end.0) * 2.0 / 3.0, end.1 + (handle.1 - end.1) * 2.0 / 3.0);
                curve(outline, [from, near(from), near(to), to]);
            }
            3 => {
                let outline = outlines.last_mut()?;
                let points = [*outline.last()?, reader.point(side)?, reader.point(side)?, reader.point(side)?];
                curve(outline, points);
            }
            // After closing, it goes on from where it started.
            4 => {
                let start = *outlines.last()?.first()?;
                outlines.push(vec![start]);
            }
            _ => return None,
        }
    }
    Some(outlines)
}

fn curve(outline: &mut Vec<Point>, [from, first, second, to]: [Point; 4]) {
    for step in 1..=CURVE_STEPS {
        let part = step as f32 / CURVE_STEPS as f32;
        let rest = 1.0 - part;
        let weights = [rest.powi(3), 3.0 * rest * rest * part, 3.0 * rest * part * part, part.powi(3)];
        let mix = |values: [f32; 4]| values.iter().zip(weights).map(|(value, weight)| value * weight).sum();
        outline.push((mix([from.0, first.0, second.0, to.0]), mix([from.1, first.1, second.1, to.1])));
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use pixel_canvas::Canvas;

    /// A pack with a drawing `square`, all of it red in dark and blue in light.
    pub(crate) fn pack() -> Vec<u8> {
        let mut drawing = vec![1, 255, 0, 0, 255, 0, 0, 255, 0, 5, 0];
        for (kind, x, y) in [(0, 0, 0), (1, 16384, 0), (1, 16384, 16384), (1, 0, 16384)] {
            drawing.push(kind);
            drawing.extend([x, y].iter().flat_map(|value: &i16| value.to_le_bytes()));
        }
        drawing.push(4);
        let mut bytes = b"MVI1\x01\0\0\0\x06square".to_vec();
        bytes.extend((drawing.len() as u32).to_le_bytes());
        bytes.extend(drawing);
        bytes
    }

    #[test]
    fn a_drawing_has_a_colour_for_each_theme() {
        let drawings = Drawings::read(&pack()).expect("a pack");
        for (theme, color) in [(Theme::Dark, 0xff0000), (Theme::Light, 0x0000ff)] {
            let mut pixels = [0; 4];
            let picture = drawings.picture("square", 2, theme).expect("the drawing");
            Canvas { pixels: &mut pixels, width: 2, height: 2 }.picture(&picture, 0, 0);
            assert_eq!(pixels, [color; 4]);
        }
        assert!(drawings.picture("other", 2, Theme::Dark).is_none());
    }

    #[test]
    fn what_is_cut_short_or_goes_on_is_not_a_pack() {
        let whole = pack();
        for end in 0..whole.len() {
            assert!(Drawings::read(&whole[..end]).is_none());
        }
        assert!(Drawings::read(&[whole, vec![0]].concat()).is_none());
    }

    #[test]
    fn a_broken_drawing_is_not_painted() {
        let mut broken = pack();
        let last = broken.len() - 1;
        broken[last] = 9;
        let drawings = Drawings::read(&broken).expect("a pack");
        assert!(drawings.picture("square", 2, Theme::Dark).is_none());
    }

    #[test]
    fn a_curve_ends_where_it_should() {
        let mut outline = vec![(0.0, 0.0)];
        curve(&mut outline, [(0.0, 0.0), (0.0, 1.0), (1.0, 1.0), (1.0, 0.0)]);
        assert_eq!((outline[4], outline[8]), ((0.5, 0.75), (1.0, 0.0)));
    }
}
