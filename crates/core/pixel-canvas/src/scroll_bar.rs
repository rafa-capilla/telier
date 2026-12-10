//! A scroll bar: where its thumb is for what is shown of a whole, what is
//! shown with the thumb somewhere else, and what the pointer does on it (the
//! thumb is dragged, and a press on the strip above or below it moves a
//! page that way).

use crate::Canvas;
use color_theme::Palette;

/// A vertical scroll bar in the strip at `(x, y)`, `width` by `height`, for
/// `total` lines of which `visible` fit, shown from `first`. A line is
/// whatever the panel scrolls by: a row, or a pixel.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ScrollBar {
    pub strip: (i32, i32, i32, i32),
    pub total: usize,
    pub visible: usize,
    pub first: usize,
}

/// What a point on a scroll bar is on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScrollBarHit {
    /// The thumb, `grip` pixels below its top.
    Thumb { grip: i32 },
    /// The strip above the thumb.
    Before,
    /// The strip below the thumb.
    After,
}

impl ScrollBar {
    /// The lines that can be scrolled past.
    fn scrollable(&self) -> usize {
        self.total.saturating_sub(self.visible)
    }

    /// The thumb's top and length, or `None` when everything fits. It is as
    /// long as the part shown, but at least three widths of the strip.
    pub fn thumb(&self) -> Option<(i32, i32)> {
        let scrollable = self.scrollable();
        if scrollable == 0 {
            return None;
        }
        let (_, top, width, height) = self.strip;
        let shown = (f64::from(height) * self.visible as f64 / self.total as f64).round() as i32;
        let length = shown.clamp((3 * width).min(height), height);
        let travel = height - length;
        let part = self.first.min(scrollable) as f64 / scrollable as f64;
        Some((top + (f64::from(travel) * part).round() as i32, length))
    }

    /// What the point `(x, y)` is on, if it is on the bar.
    pub fn hit(&self, x: f64, y: f64) -> Option<ScrollBarHit> {
        let (left, top, width, height) = self.strip;
        let (thumb_top, length) = self.thumb()?;
        let inside = |start: i32, size: i32, at: f64| at >= f64::from(start) && at < f64::from(start + size);
        if !inside(left, width, x) || !inside(top, height, y) {
            return None;
        }
        let row = y.floor() as i32;
        Some(if row < thumb_top {
            ScrollBarHit::Before
        } else if row >= thumb_top + length {
            ScrollBarHit::After
        } else {
            ScrollBarHit::Thumb { grip: row - thumb_top }
        })
    }

    /// The first line shown with the thumb's top at `thumb_top`.
    pub fn first_at(&self, thumb_top: i32) -> usize {
        let Some((_, length)) = self.thumb() else {
            return 0;
        };
        let travel = (self.strip.3 - length).max(1);
        let part = (f64::from(thumb_top - self.strip.1) / f64::from(travel)).clamp(0.0, 1.0);
        (part * self.scrollable() as f64).round() as usize
    }
}

impl Canvas<'_> {
    /// The thumb of `bar`, half as thick as its strip and in its middle, with
    /// round ends; nothing when everything fits.
    pub fn scroll_bar(&mut self, bar: &ScrollBar, color: u32) {
        let Some((top, length)) = bar.thumb() else {
            return;
        };
        let (x, _, width, _) = bar.strip;
        let thickness = (width as f32 / 2.0).max(1.0);
        let middle = x as f32 + width as f32 / 2.0;
        let half = thickness / 2.0;
        let ends = [(middle, top as f32 + half), (middle, (top + length) as f32 - half)];
        self.stroke(&ends, thickness, color);
    }
}

/// A panel's scroll bar as last painted, and what the pointer does on it.
#[derive(Debug, Default)]
pub struct ScrollBarPointer {
    bar: Option<ScrollBar>,
    /// Pixels below the thumb's top where it is held, while dragged.
    grip: Option<i32>,
    /// Whether the left button was held at the last step of the pointer.
    holding: bool,
    over: bool,
}

impl ScrollBarPointer {
    /// Paints `bar` and keeps it for the pointer; the thumb a step brighter
    /// under the pointer or held.
    pub fn paint(&mut self, canvas: &mut Canvas, bar: ScrollBar, palette: &Palette) {
        let color = if self.over || self.grip.is_some() { palette.dim } else { palette.line };
        canvas.scroll_bar(&bar, color);
        self.bar = Some(bar);
    }

    /// The bar is not painted any more: the pointer is the panel's.
    pub fn hide(&mut self) {
        *self = Self { holding: self.holding, ..Self::default() };
    }

    /// The pointer at `(x, y)`, with the left button held or not: `Some`
    /// with the first line to show if the bar takes it (the panel redraws),
    /// `None` if it is the panel's. A press is the button held after it was
    /// not; held from somewhere else, the pointer stays the panel's.
    pub fn pointer(&mut self, x: f64, y: f64, holding: bool) -> Option<usize> {
        let was_holding = std::mem::replace(&mut self.holding, holding);
        let bar = self.bar?;
        if let Some(grip) = self.grip {
            if !holding {
                self.grip = None;
            }
            // Where the drag ends, so that leaving the bar afterwards
            // redraws only if the pointer is still over it.
            self.over = bar.hit(x, y).is_some();
            return Some(bar.first_at(y.floor() as i32 - grip));
        }
        let pressed = holding && !was_holding;
        let hit = bar.hit(x, y).filter(|_| pressed || !holding);
        let was_over = std::mem::replace(&mut self.over, hit.is_some());
        match hit {
            Some(ScrollBarHit::Thumb { grip }) if pressed => {
                self.grip = Some(grip);
                Some(bar.first)
            }
            Some(ScrollBarHit::Before) if pressed => Some(bar.first.saturating_sub(bar.visible)),
            Some(ScrollBarHit::After) if pressed => Some(bar.first + bar.visible),
            Some(_) => Some(bar.first),
            None => (was_over && !pressed).then_some(bar.first),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bar(first: usize) -> ScrollBar {
        ScrollBar { strip: (92, 0, 8, 100), total: 400, visible: 100, first }
    }

    #[test]
    fn no_thumb_when_everything_fits() {
        let fits = ScrollBar { total: 100, ..bar(0) };
        assert_eq!(fits.thumb(), None);
        assert_eq!(fits.hit(95.0, 50.0), None);
    }

    #[test]
    fn the_thumb_is_as_long_as_the_part_shown_and_travels_with_it() {
        assert_eq!(bar(0).thumb(), Some((0, 25)));
        assert_eq!(bar(300).thumb(), Some((75, 25)));
        assert_eq!(bar(150).thumb(), Some((38, 25)));
        assert_eq!(bar(1000).thumb(), Some((75, 25)));
    }

    #[test]
    fn a_short_thumb_is_three_widths_long() {
        let long = ScrollBar { total: 100_000, ..bar(0) };
        assert_eq!(long.thumb(), Some((0, 24)));
    }

    #[test]
    fn a_point_is_before_on_or_after_the_thumb() {
        let middle = bar(150);
        assert_eq!(middle.hit(95.0, 10.0), Some(ScrollBarHit::Before));
        assert_eq!(middle.hit(95.0, 40.0), Some(ScrollBarHit::Thumb { grip: 2 }));
        assert_eq!(middle.hit(95.0, 90.0), Some(ScrollBarHit::After));
        assert_eq!(middle.hit(80.0, 40.0), None);
    }

    #[test]
    fn the_thumb_somewhere_shows_from_its_line() {
        assert_eq!(bar(0).first_at(0), 0);
        assert_eq!(bar(0).first_at(75), 300);
        assert_eq!(bar(0).first_at(200), 300);
        assert_eq!(bar(0).first_at(-5), 0);
        assert_eq!(bar(0).first_at(25), 100);
    }

    fn placed() -> ScrollBarPointer {
        ScrollBarPointer { bar: Some(bar(0)), ..ScrollBarPointer::default() }
    }

    #[test]
    fn dragging_the_thumb_follows_the_pointer_until_released() {
        let mut pointer = placed();
        assert_eq!(pointer.pointer(95.0, 10.0, true), Some(0));
        assert_eq!(pointer.pointer(20.0, 85.0, true), Some(300));
        assert_eq!(pointer.pointer(20.0, 35.0, false), Some(100));
        assert_eq!(pointer.pointer(20.0, 85.0, false), None);
    }

    #[test]
    fn a_press_on_the_strip_moves_a_page() {
        let mut pointer = placed();
        assert_eq!(pointer.pointer(95.0, 60.0, true), Some(100));
    }

    #[test]
    fn the_pointer_leaving_the_bar_redraws_once() {
        let mut pointer = placed();
        assert_eq!(pointer.pointer(95.0, 60.0, false), Some(0));
        assert_eq!(pointer.pointer(20.0, 60.0, false), Some(0));
        assert_eq!(pointer.pointer(20.0, 60.0, false), None);
    }

    #[test]
    fn held_from_somewhere_else_the_pointer_stays_the_panels() {
        let mut pointer = placed();
        assert_eq!(pointer.pointer(20.0, 60.0, true), None);
        assert_eq!(pointer.pointer(95.0, 60.0, true), None);
    }

    #[test]
    fn nothing_is_taken_before_the_bar_is_painted() {
        assert_eq!(ScrollBarPointer::default().pointer(95.0, 10.0, true), None);
    }
}
