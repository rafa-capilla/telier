//! How floating panes behave in the window: moved by their bar, resized by
//! the grip at their bottom right corner, and, when modal, over a shade
//! that keeps the pointer from the panes under them.

use workbench::geometry::Rect;

/// How much a modal pane shades what is under it, out of 255.
pub const MODAL_SHADE: u32 = 150;

/// The side of the grip and the smallest a floating pane gets, in logical
/// pixels.
const GRIP: f64 = 14.0;
const SMALLEST: (f64, f64) = (160.0, 100.0);

/// The corner that resizes a floating pane; the host keeps the pointer
/// there.
pub fn grip(rect: Rect, scale: f64) -> Rect {
    let side = ((GRIP * scale).round() as u32).min(rect.width).min(rect.height);
    Rect { x: rect.right() - side, y: rect.bottom() - side, width: side, height: side }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum FloatGesture {
    Move,
    Resize,
}

/// Where a floating pane at `start` goes when the pointer, pressed at
/// `from`, is at `to`; within `area`.
pub fn dragged_rect(
    gesture: FloatGesture,
    start: Rect,
    from: (f64, f64),
    to: (f64, f64),
    area: Rect,
    scale: f64,
) -> Rect {
    let (moved_x, moved_y) = (to.0 - from.0, to.1 - from.1);
    let shifted = |origin: u32, delta: f64, low: u32, high: u32| {
        (origin as f64 + delta).round().clamp(low as f64, high.max(low) as f64) as u32
    };
    match gesture {
        FloatGesture::Move => Rect {
            x: shifted(start.x, moved_x, area.x, area.right().saturating_sub(start.width)),
            y: shifted(start.y, moved_y, area.y, area.bottom().saturating_sub(start.height)),
            ..start
        },
        FloatGesture::Resize => {
            let smallest = |length: f64, room: u32| ((length * scale).round() as u32).min(room);
            let width =
                shifted(start.width, moved_x, smallest(SMALLEST.0, area.right() - start.x), area.right() - start.x);
            let height =
                shifted(start.height, moved_y, smallest(SMALLEST.1, area.bottom() - start.y), area.bottom() - start.y);
            Rect { width, height, ..start }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const AREA: Rect = Rect { x: 0, y: 40, width: 1000, height: 600 };
    const START: Rect = Rect { x: 100, y: 100, width: 400, height: 300 };

    #[test]
    fn a_floating_pane_moves_and_resizes_within_its_area() {
        let moved = dragged_rect(FloatGesture::Move, START, (0.0, 0.0), (50.0, -500.0), AREA, 1.0);
        assert_eq!(moved, Rect { x: 150, y: 40, ..START });
        let wider = dragged_rect(FloatGesture::Resize, START, (0.0, 0.0), (900.0, 10.0), AREA, 1.0);
        assert_eq!(wider, Rect { width: 900, height: 310, ..START });
        let smallest = dragged_rect(FloatGesture::Resize, START, (0.0, 0.0), (-900.0, -900.0), AREA, 1.0);
        assert_eq!((smallest.width, smallest.height), (160, 100));
    }

    #[test]
    fn the_grip_is_the_bottom_right_corner() {
        assert_eq!(grip(START, 1.0), Rect { x: 486, y: 386, width: 14, height: 14 });
    }
}
