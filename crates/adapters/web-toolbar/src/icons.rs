//! The icons of the bar: strokes in a square of side 1, so that they look
//! the same whatever the fonts of the system.

use pixel_canvas::{blend, Canvas};

type Point = (f32, f32);
pub type Icon = &'static [(Point, Point)];

pub const BACK: Icon = &[((0.62, 0.15), (0.28, 0.5)), ((0.28, 0.5), (0.62, 0.85))];
pub const FORWARD: Icon = &[((0.38, 0.15), (0.72, 0.5)), ((0.72, 0.5), (0.38, 0.85))];
pub const NEW: Icon = &[((0.5, 0.1), (0.5, 0.9)), ((0.1, 0.5), (0.9, 0.5))];
pub const STOP: Icon = &[((0.2, 0.2), (0.8, 0.8)), ((0.8, 0.2), (0.2, 0.8))];
/// Most of a circle, and the head of its arrow.
pub const RELOAD: Icon = &[
    ((0.82, 0.5), (0.77, 0.67)),
    ((0.77, 0.67), (0.66, 0.78)),
    ((0.66, 0.78), (0.5, 0.82)),
    ((0.5, 0.82), (0.34, 0.78)),
    ((0.34, 0.78), (0.22, 0.66)),
    ((0.22, 0.66), (0.18, 0.5)),
    ((0.18, 0.5), (0.22, 0.34)),
    ((0.22, 0.34), (0.34, 0.22)),
    ((0.34, 0.22), (0.5, 0.18)),
    ((0.5, 0.18), (0.66, 0.22)),
    ((0.66, 0.22), (0.8, 0.36)),
    ((0.8, 0.36), (0.82, 0.12)),
    ((0.8, 0.36), (0.57, 0.36)),
];
pub const OUTSIDE: Icon = &[
    ((0.45, 0.55), (0.85, 0.15)),
    ((0.85, 0.15), (0.58, 0.15)),
    ((0.85, 0.15), (0.85, 0.42)),
    ((0.42, 0.25), (0.15, 0.25)),
    ((0.15, 0.25), (0.15, 0.85)),
    ((0.15, 0.85), (0.75, 0.85)),
    ((0.75, 0.85), (0.75, 0.58)),
];

const STROKE: f32 = 0.1;

fn distance(point: Point, (start, end): (Point, Point)) -> f32 {
    let (along_x, along_y) = (end.0 - start.0, end.1 - start.1);
    let (from_x, from_y) = (point.0 - start.0, point.1 - start.1);
    let length = along_x * along_x + along_y * along_y;
    let share = if length > 0.0 { ((from_x * along_x + from_y * along_y) / length).clamp(0.0, 1.0) } else { 0.0 };
    (from_x - share * along_x).hypot(from_y - share * along_y)
}

/// Draws `icon` in the square of `side` pixels whose top left is `corner`.
pub fn draw(canvas: &mut Canvas, icon: Icon, corner: (i32, i32), side: i32, color: u32) {
    for row in 0..side {
        for column in 0..side {
            let (x, y) = (corner.0 + column, corner.1 + row);
            if x < 0 || y < 0 || x >= canvas.width as i32 || y >= canvas.height as i32 {
                continue;
            }
            let point = ((column as f32 + 0.5) / side as f32, (row as f32 + 0.5) / side as f32);
            let nearest = icon.iter().map(|stroke| distance(point, *stroke)).fold(f32::MAX, f32::min);
            let coverage = ((STROKE / 2.0 - nearest) * side as f32 + 0.5).clamp(0.0, 1.0);
            let index = (y as u32 * canvas.width + x as u32) as usize;
            canvas.pixels[index] = blend(canvas.pixels[index], color, (coverage * 255.0) as u32);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strokes_are_where_they_should() {
        let mut pixels = vec![0; 20 * 20];
        let mut canvas = Canvas { pixels: &mut pixels, width: 20, height: 20 };
        draw(&mut canvas, STOP, (0, 0), 20, 0xffffff);
        assert_eq!((pixels[10 * 20 + 10], pixels[0], pixels[10 * 20 + 2]), (0xffffff, 0, 0));
        // Partly outside the canvas.
        let mut canvas = Canvas { pixels: &mut pixels, width: 20, height: 20 };
        for icon in [BACK, FORWARD, RELOAD, OUTSIDE] {
            draw(&mut canvas, icon, (-8, 15), 20, 0xffffff);
        }
    }
}
