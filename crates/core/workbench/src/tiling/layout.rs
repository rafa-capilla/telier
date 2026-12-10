//! Laying a tiling out in pixels. Along each axis, each place where sides
//! are is a point, and each pane or hole a spring between its two sides:
//! one not pinned rests at its fraction of the length and gives easily, a
//! pinned one rests at its pixels and hardly gives. The points go where the
//! springs pull least, with the ends of the area held: with no pins, in
//! proportion; with pins, those along a line of panes take up the change
//! in proportion to their lengths. A pane that would go under a minimum
//! (or its own length, if shorter), pinned or not, is held there, harder
//! than a pin, and let go again if the others pull it longer; if even so
//! they do not fit, the held ones give in proportion. Places at the same
//! spot are the same point, so panes that meet still meet; and as each pane
//! keeps some length, the panes along any line keep their order, so the
//! tiling stays whole, whatever the order of places in other columns.

use super::{Bounds, Tile, Tiling};
use crate::geometry::{Direction, Rect};

/// Where a tiling is laid out: the area, the pixels of the dividers between
/// panes, the fewest pixels a pane keeps along an axis when the pinned
/// ones leave too little, and how near, in pixels, a divider let go joins
/// the line that goes on from it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LayoutArea {
    pub area: Rect,
    pub divider: u32,
    pub minimum: u32,
    pub snap: u32,
}

/// How hard a spring is, for each pixel it rests at: one not pinned gives
/// easily, a pinned one hardly, and one held at its minimum hardly at all.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Hold {
    Free,
    Pinned,
    Held,
}

impl Hold {
    fn stiffness(self) -> f64 {
        match self {
            Hold::Free => 1.0,
            Hold::Pinned => 1e6,
            Hold::Held => 1e9,
        }
    }
}

/// How far from its floor a length can be before it is held or let go, in
/// pixels.
const TOLERANCE: f64 = 1e-6;

/// Where each place along an axis goes: the places of the sides, in order,
/// and their pixels from the start.
pub(super) struct AxisLayout {
    places: Vec<f64>,
    pixels: Vec<f64>,
}

/// A pane or hole between two points, by their place in the order: the
/// pixels it rests at and how hard it is to stretch or squeeze, the fewest
/// it keeps, and how it rests when not held there.
struct Spring {
    from: usize,
    to: usize,
    rest: f64,
    hold: Hold,
    floor: f64,
    natural: (f64, Hold),
}

impl Spring {
    fn stiffness(&self) -> f64 {
        self.hold.stiffness() / self.rest.max(1.0)
    }
}

impl AxisLayout {
    pub(super) fn new<Leaf>(tiles: &[Tile<Leaf>], axis: Direction, length: u32, floors: &[u32]) -> Self {
        let mut places: Vec<f64> = tiles
            .iter()
            .flat_map(|tile| {
                let (start, end) = tile.bounds.along(axis);
                [start, end]
            })
            .chain([0.0, 1.0])
            .collect();
        places.sort_by(f64::total_cmp);
        places.dedup();
        let length = length as f64;
        let point = |place: f64| places.binary_search_by(|probe| probe.total_cmp(&place)).unwrap_or(0);
        let mut springs: Vec<Spring> = tiles
            .iter()
            .zip(floors)
            .map(|(tile, &minimum)| {
                let (start, end) = tile.bounds.along(axis);
                // A pane pinned across the whole axis cannot keep it.
                let pinned = tile.pinned_along(axis).filter(|_| start > 0.0 || end < 1.0);
                let rest = pinned.map_or((end - start) * length, |pixels| pixels as f64);
                let hold = if pinned.is_some() { Hold::Pinned } else { Hold::Free };
                let floor = (minimum as f64).min(rest);
                Spring { from: point(start), to: point(end), rest, hold, floor, natural: (rest, hold) }
            })
            .collect();
        // A round at a time, the springs under their floor are held there;
        // when none is, the held ones pulled longer are let go.
        let lengths = |pixels: &[f64], springs: &[Spring]| -> Vec<f64> {
            springs.iter().map(|spring| pixels[spring.to] - pixels[spring.from]).collect()
        };
        let mut pixels = solve(&springs, places.len(), length);
        for _ in 0..2 * springs.len() + 1 {
            let now = lengths(&pixels, &springs);
            let mut changed = false;
            for (spring, length) in springs.iter_mut().zip(&now) {
                if spring.hold != Hold::Held && *length < spring.floor - TOLERANCE {
                    (spring.rest, spring.hold, changed) = (spring.floor, Hold::Held, true);
                }
            }
            if !changed {
                for (spring, length) in springs.iter_mut().zip(&now) {
                    if spring.hold == Hold::Held && *length > spring.floor + TOLERANCE {
                        ((spring.rest, spring.hold), changed) = (spring.natural, true);
                    }
                }
            }
            if !changed {
                break;
            }
            pixels = solve(&springs, places.len(), length);
        }
        // If the held ones could not keep every pane some length, which
        // only crowded layouts may do, in proportion.
        if lengths(&pixels, &springs).iter().any(|length| *length <= 0.0) {
            pixels = places.iter().map(|place| place * length).collect();
        }
        Self { places, pixels }
    }

    /// The pixels of `place`, from the start of the axis.
    pub(super) fn pixel(&self, place: f64) -> f64 {
        match self.places.binary_search_by(|probe| probe.total_cmp(&place)) {
            Ok(index) => self.pixels[index],
            Err(0) => 0.0,
            Err(index) if index >= self.places.len() => *self.pixels.last().unwrap_or(&0.0),
            Err(index) => {
                let (start, end) = (self.places[index - 1], self.places[index]);
                let (start_pixel, end_pixel) = (self.pixels[index - 1], self.pixels[index]);
                start_pixel + (end_pixel - start_pixel) * (place - start) / (end - start)
            }
        }
    }

    /// Where a pane from `start` to `end` goes, with `divider` pixels
    /// between it and the next ones: its first pixel and its length.
    fn span(&self, (start, end): (f64, f64), divider: u32) -> (u32, u32) {
        let (before, after) = (divider / 2, divider - divider / 2);
        let first = self.pixel(start).round() as u32 + if start > 0.0 { after } else { 0 };
        let last = (self.pixel(end).round() as u32).saturating_sub(if end < 1.0 { before } else { 0 });
        (first, last.saturating_sub(first))
    }
}

/// The pixels of each of `count` points, the first at 0 and the last at
/// `length`, where `springs` pull least: the sum of each one's stiffness by
/// the square of how far it is from resting.
fn solve(springs: &[Spring], count: usize, length: f64) -> Vec<f64> {
    let mut pixels = vec![0.0; count];
    pixels[count - 1] = length;
    if count <= 2 {
        return pixels;
    }
    // One equation for each point between the ends: the pulls on it add up
    // to nothing.
    let unknowns = count - 2;
    let mut matrix = vec![vec![0.0; unknowns + 1]; unknowns];
    let unknown = |point: usize| (point > 0 && point < count - 1).then(|| point - 1);
    for spring in springs {
        let ends = [(spring.from, -1.0), (spring.to, 1.0)];
        for (point, sign) in ends {
            let Some(row) = unknown(point) else { continue };
            // stiffness × (to − from − rest), pulled from this side.
            let stiffness = spring.stiffness();
            for (other, other_sign) in ends {
                let factor = sign * other_sign * stiffness;
                match unknown(other) {
                    Some(column) => matrix[row][column] += factor,
                    None => matrix[row][unknowns] -= factor * pixels[other],
                }
            }
            matrix[row][unknowns] += sign * stiffness * spring.rest;
        }
    }
    for (index, value) in eliminate(matrix).into_iter().enumerate() {
        pixels[index + 1] = value;
    }
    pixels
}

/// The solution of the equations in `matrix`, each a row with its right
/// side last, by elimination with the largest pivot.
fn eliminate(mut matrix: Vec<Vec<f64>>) -> Vec<f64> {
    let size = matrix.len();
    for column in 0..size {
        let pivot = (column..size)
            .max_by(|&first, &second| matrix[first][column].abs().total_cmp(&matrix[second][column].abs()))
            .unwrap_or(column);
        matrix.swap(column, pivot);
        let lead = matrix[column][column];
        if lead.abs() < f64::MIN_POSITIVE {
            continue;
        }
        let (above, below) = matrix.split_at_mut(column + 1);
        let pivot_row = &above[column];
        for row in below {
            let factor = row[column] / lead;
            if factor != 0.0 {
                for (entry, pivot_entry) in row.iter_mut().zip(pivot_row).skip(column) {
                    *entry -= factor * pivot_entry;
                }
            }
        }
    }
    let mut solution = vec![0.0; size];
    for row in (0..size).rev() {
        let known: f64 = (row + 1..size).map(|column| matrix[row][column] * solution[column]).sum();
        let lead = matrix[row][row];
        solution[row] = if lead.abs() < f64::MIN_POSITIVE { 0.0 } else { (matrix[row][size] - known) / lead };
    }
    solution
}

impl<Leaf: Copy + PartialEq> Tiling<Leaf> {
    pub(super) fn axis_layouts(&self, room: LayoutArea) -> (AxisLayout, AxisLayout) {
        (
            AxisLayout::new(
                &self.tiles,
                Direction::Columns,
                room.area.width,
                &self.floors(Direction::Columns, room.minimum),
            ),
            AxisLayout::new(
                &self.tiles,
                Direction::Rows,
                room.area.height,
                &self.floors(Direction::Rows, room.minimum),
            ),
        )
    }

    /// Where each pane goes in `room`, in reading order.
    pub fn rects(&self, room: LayoutArea) -> Vec<(Leaf, Rect)> {
        let (columns, rows) = self.axis_layouts(room);
        let (area, divider) = (room.area, room.divider);
        self.in_reading_order()
            .into_iter()
            .filter_map(|tile| {
                let (x, width) = columns.span(tile.bounds.along(Direction::Columns), divider);
                let (y, height) = rows.span(tile.bounds.along(Direction::Rows), divider);
                Some((tile.leaf?, Rect { x: area.x + x, y: area.y + y, width, height }))
            })
            .collect()
    }

    /// Where each hole goes in `room`, as [`Tiling::rects`] does panes.
    pub fn hole_rects(&self, room: LayoutArea) -> Vec<(Bounds, Rect)> {
        let rects = self.tile_rects(room);
        self.tiles
            .iter()
            .zip(rects)
            .filter(|(tile, _)| tile.leaf.is_none())
            .map(|(tile, rect)| (tile.bounds, rect))
            .collect()
    }

    /// Where each tile goes in `room`, panes and holes, in their order.
    pub(super) fn tile_rects(&self, room: LayoutArea) -> Vec<Rect> {
        let (columns, rows) = self.axis_layouts(room);
        let (area, divider) = (room.area, room.divider);
        self.tiles
            .iter()
            .map(|tile| {
                let (x, width) = columns.span(tile.bounds.along(Direction::Columns), divider);
                let (y, height) = rows.span(tile.bounds.along(Direction::Rows), divider);
                Rect { x: area.x + x, y: area.y + y, width, height }
            })
            .collect()
    }

    /// Makes the places along `axis` what is shown in `room`, so that pins
    /// can change without moving anything.
    pub(super) fn rebase_along(&mut self, axis: Direction, room: LayoutArea) {
        let length = match axis {
            Direction::Columns => room.area.width,
            Direction::Rows => room.area.height,
        };
        if length == 0 {
            return;
        }
        let layout = AxisLayout::new(&self.tiles, axis, length, &self.floors(axis, room.minimum));
        let shown = |place: f64| layout.pixel(place) / length as f64;
        for tile in &mut self.tiles {
            let (start, end) = tile.bounds.along(axis);
            tile.bounds.set_along(axis, (shown(start), shown(end)));
        }
    }

    /// Makes the places what is shown in `room`, both ways.
    pub fn rebase(&mut self, room: LayoutArea) {
        self.rebase_along(Direction::Columns, room);
        self.rebase_along(Direction::Rows, room);
    }

    /// Pins `leaf` at the width and height it has in `room`, from side to
    /// side, or unpins it, without moving anything: the places become what
    /// is shown first. Returns whether it changed.
    pub fn toggle_pinned(&mut self, leaf: Leaf, room: LayoutArea) -> bool {
        let Some(index) = self.index_of(leaf) else { return false };
        self.rebase(room);
        let tile = &mut self.tiles[index];
        let pixels = |fraction: f64, length: u32| (fraction * length as f64).round().max(1.0) as u32;
        tile.pinned = match tile.pinned {
            Some(_) => None,
            None => Some((
                pixels(tile.bounds.length(Direction::Columns), room.area.width),
                pixels(tile.bounds.length(Direction::Rows), room.area.height),
            )),
        };
        true
    }
}
