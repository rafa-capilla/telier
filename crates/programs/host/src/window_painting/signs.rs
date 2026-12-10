//! Small signs painted over the panes: the pushpin of a pinned pane, the
//! two turning arrows of a swap, the bin of a pane that closes, and the
//! arrows into a hole.

use super::pixels::Pixels;
use workbench::geometry::{Edge, Rect};

/// Two arrows turning in a square, each like `¬`: one goes right along the
/// top and down, the other left along the bottom and up.
pub(super) fn paint_swap_sign(window: &mut Pixels, square: Rect, thickness: u32, color: u32) {
    let thickness = (thickness * 2).min(square.width / 8).max(1);
    let head = (square.width / 5).max(2);
    let (left, top, right, bottom) = (square.x, square.y, square.right(), square.bottom());
    if right <= left + 2 * head || bottom <= top + 3 * head {
        return;
    }
    // Right along the top, then down, ending in a head.
    window.fill(Rect { x: left + head, y: top, width: right - left - head, height: thickness }, color);
    window.fill(Rect { x: right - thickness, y: top, width: thickness, height: bottom - 2 * head - top }, color);
    // Left along the bottom, then up, ending in a head.
    window.fill(Rect { x: left, y: bottom - thickness, width: right - head - left, height: thickness }, color);
    window.fill(Rect { x: left, y: top + 2 * head, width: thickness, height: bottom - top - 2 * head }, color);
    // The heads: rows narrowing to the tip.
    let tip_x_down = right - thickness / 2 - thickness % 2;
    let tip_x_up = left + thickness / 2;
    for row in 0..head {
        let half = head - row;
        let down = Rect {
            x: (tip_x_down + 1).saturating_sub(half),
            y: bottom - 2 * head + row,
            width: 2 * half - 1,
            height: 1,
        };
        let up =
            Rect { x: (tip_x_up + 1).saturating_sub(half), y: top + 2 * head - row, width: 2 * half - 1, height: 1 };
        window.fill(down, color);
        window.fill(up, color);
    }
}

/// A pushpin in the middle of `square`: a cap, a body, a collar and the
/// needle under it.
pub(super) fn paint_pushpin(window: &mut Pixels, square: Rect, color: u32) {
    let unit = (square.height / 13).max(1);
    let middle = square.x + square.width / 2;
    let top = square.y + (square.height - 8 * unit) / 2;
    let bar = |half_width: u32, from: u32, to: u32| Rect {
        x: middle.saturating_sub(half_width),
        y: top + from,
        width: (2 * half_width).max(1),
        height: to.saturating_sub(from).max(1),
    };
    let needle = (unit / 2).max(1);
    for part in [
        bar(unit * 3 / 2, 0, unit),
        bar(unit, unit, 3 * unit),
        bar(unit * 2, 3 * unit, 4 * unit),
        Rect { x: middle - needle / 2, y: top + 4 * unit, width: needle, height: 4 * unit },
    ] {
        window.fill(part, color);
    }
}

/// A bin in `square`: a handle on its lid, and its body with two grooves.
pub(super) fn paint_trash_sign(window: &mut Pixels, square: Rect, thickness: u32, color: u32) {
    let thickness = (thickness * 2).min(square.width / 8).max(1);
    let unit = (square.width / 8).max(2);
    let (left, top, right, bottom) = (square.x, square.y, square.right(), square.bottom());
    if right <= left + 4 * unit || bottom <= top + 4 * unit {
        return;
    }
    let middle = left + square.width / 2;
    // The handle and the lid.
    window.fill(Rect { x: middle - unit, y: top, width: 2 * unit, height: thickness }, color);
    window.fill(Rect { x: middle - unit, y: top, width: thickness, height: unit }, color);
    window.fill(Rect { x: middle + unit - thickness, y: top, width: thickness, height: unit }, color);
    window.fill(Rect { x: left, y: top + unit, width: square.width, height: thickness }, color);
    // The body: its sides, its bottom and two grooves.
    let (body_left, body_right, body_top) = (left + unit, right - unit, top + unit + 2 * thickness);
    let body_height = bottom - body_top;
    window.fill(Rect { x: body_left, y: body_top, width: thickness, height: body_height }, color);
    window.fill(Rect { x: body_right - thickness, y: body_top, width: thickness, height: body_height }, color);
    window.fill(Rect { x: body_left, y: bottom - thickness, width: body_right - body_left, height: thickness }, color);
    let groove_top = body_top + unit;
    let groove_height = bottom.saturating_sub(groove_top + unit);
    let third = (body_right - body_left) / 3;
    for groove in [body_left + third, body_right - third] {
        window.fill(Rect { x: groove - thickness / 2, y: groove_top, width: thickness, height: groove_height }, color);
    }
}

/// An arrow in `square` from its side `edge`, pointing away from it: a
/// shaft, and a head at the far end.
pub(super) fn paint_arrow_in(window: &mut Pixels, square: Rect, edge: Edge, thickness: u32, color: u32) {
    let side = square.width.min(square.height);
    let thickness = (thickness * 2).min(side / 6).max(1);
    if side < 6 {
        return;
    }
    // Drawn pointing down from the top, then turned to its side: `across`
    // and `down` within the square.
    let point = |across: u32, down: u32| match edge {
        Edge::Top => (square.x + across, square.y + down),
        Edge::Bottom => (square.x + across, square.bottom() - 1 - down),
        Edge::Left => (square.x + down, square.y + across),
        Edge::Right => (square.right() - 1 - down, square.y + across),
    };
    let middle = side / 2;
    let head_start = side / 2;
    for down in 0..side {
        let half = match down < head_start {
            true => thickness / 2 + thickness % 2,
            false => (side - down) * middle / (side - head_start).max(1),
        };
        for across in middle.saturating_sub(half)..(middle + half).min(side) {
            let (x, y) = point(across, down);
            window.fill(Rect { x, y, width: 1, height: 1 }, color);
        }
    }
}
