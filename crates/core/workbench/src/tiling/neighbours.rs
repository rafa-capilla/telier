//! The pane or hole beside another, to move with the keyboard.

use super::{across, LayoutArea, Target, Tiling};
use crate::geometry::{Direction, Edge, Rect};

/// Two places nearer than this are the same one.
const SAME_PLACE: f64 = 1e-9;
/// Two parts of a side nearer than this are the same.
const SAME_SHARE: f64 = 0.02;

impl<Leaf: Copy + PartialEq> Tiling<Leaf> {
    /// The pane or hole that touches `from` on `edge`, laid out in `room`:
    /// of several, without those that only touch it a little (see
    /// [`faces`]), and going along that edge, the one nearest to the middle
    /// of the area, first by its nearest point and then by its middle; as near,
    /// the one nearest to the middle of `from`, in the same way; and then
    /// the one at the right, or the topmost.
    pub fn neighbour(&self, from: Target<Leaf>, edge: Edge, room: LayoutArea) -> Option<Target<Leaf>> {
        let own = self.target_index(from)?;
        let from = self.tiles[own].bounds;
        let side = across(edge.direction());
        let (start, end) = from.along(side);
        let shown = self.tile_rects(room);
        let span_of = |index: usize| span_along(shown[index], side);
        let mut beside: Vec<(usize, (f64, f64))> = (0..self.tiles.len())
            .filter(|&index| {
                let bounds = &self.tiles[index].bounds;
                let (other_start, other_end) = bounds.along(side);
                let touches = (bounds.side(edge.opposite()) - from.side(edge)).abs() < SAME_PLACE;
                touches && other_end.min(end) - other_start.max(start) > SAME_PLACE
            })
            .map(|index| (index, span_of(index)))
            .collect();
        let middle = middle_of(span_along(room.area, side));
        let own_span = span_of(own);
        let own_middle = middle_of(own_span);
        // Rounding to pixels does not make one nearer than its mirror image.
        let as_near = room.divider as f64 + 2.0;
        match beside.iter().any(|(_, span)| faces(own_span, *span, as_near)) {
            true => beside.retain(|(_, span)| faces(own_span, *span, as_near)),
            false => keep_nearest(&mut beside, SAME_SHARE, |span| -shared(own_span, span)),
        }
        keep_nearest(&mut beside, as_near, |span| distance_to(span, middle));
        keep_nearest(&mut beside, as_near, |span| (middle_of(span) - middle).abs());
        keep_nearest(&mut beside, as_near, |span| distance_to(span, own_middle));
        keep_nearest(&mut beside, as_near, |span| (middle_of(span) - own_middle).abs());
        beside.sort_by(|first, second| first.1 .0.total_cmp(&second.1 .0));
        let chosen = match side {
            Direction::Columns => beside.last(),
            Direction::Rows => beside.first(),
        };
        let tile = &self.tiles[chosen?.0];
        Some(match tile.leaf {
            Some(leaf) => Target::Pane(leaf),
            None => Target::Hole(tile.bounds),
        })
    }
}

/// What two spans share, as a part of the shorter one.
fn shared(first: (f64, f64), second: (f64, f64)) -> f64 {
    (first.1.min(second.1) - first.0.max(second.0)) / shorter(first, second)
}

fn shorter(first: (f64, f64), second: (f64, f64)) -> f64 {
    (first.1 - first.0).min(second.1 - second.0).max(1.0)
}

/// Whether two panes face each other, and do not only touch at a corner:
/// they share more than half of the shorter one. A pane between two, of
/// which it takes half each, does not face either.
fn faces(first: (f64, f64), second: (f64, f64), as_near: f64) -> bool {
    let shorter = shorter(first, second);
    shared(first, second) * shorter > shorter / 2.0 + as_near.min(shorter / 4.0)
}

/// Leaves the ones at the least distance, or less than `as_near` from it.
fn keep_nearest(panes: &mut Vec<(usize, (f64, f64))>, as_near: f64, distance: impl Fn((f64, f64)) -> f64) {
    let least = panes.iter().map(|(_, span)| distance(*span)).fold(f64::INFINITY, f64::min);
    panes.retain(|(_, span)| distance(*span) <= least + as_near);
}

fn middle_of((start, end): (f64, f64)) -> f64 {
    (start + end) / 2.0
}

/// How far `place` is from a span; inside it, nothing.
fn distance_to((start, end): (f64, f64), place: f64) -> f64 {
    (start - place).max(place - end).max(0.0)
}

fn span_along(rect: Rect, axis: Direction) -> (f64, f64) {
    match axis {
        Direction::Columns => (rect.x as f64, rect.right() as f64),
        Direction::Rows => (rect.y as f64, rect.bottom() as f64),
    }
}
